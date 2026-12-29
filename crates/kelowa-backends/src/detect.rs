//! Distribution and backend detection.

use kelowa_core::model::Backend;

#[derive(Debug, Clone, Default)]
pub struct SystemInfo {
    pub distro_id: String,
    pub distro_like: String,
    pub distro_name: String,
    pub version_id: String,
    pub session: String,
    pub pretty_name: String,
    pub kernel: String,
    pub architecture: String,
    pub backends: Vec<BackendStatus>,
    pub polkit_agent: bool,
    pub desktop: String,
}

impl SystemInfo {
    pub fn is_image_managed(&self) -> bool {
        self.distro_id == "bluefin"
            || self.distro_id.starts_with("bluefin-")
            || std::iter::once(self.distro_id.as_str())
                .chain(self.distro_like.split_whitespace())
                .any(|id| matches!(id, "org.gnome.os" | "gnomeos" | "gnome-os"))
    }

    pub fn native_backend(&self) -> Option<Backend> {
        if self.is_image_managed() {
            return None;
        }
        let family = format!("{} {}", self.distro_id, self.distro_like);
        let words: Vec<&str> = family.split_whitespace().collect();
        if words
            .iter()
            .any(|word| matches!(*word, "arch" | "cachyos" | "manjaro" | "endeavouros"))
        {
            Some(Backend::Pacman)
        } else if words.iter().any(|word| {
            matches!(
                *word,
                "debian" | "ubuntu" | "pop" | "linuxmint" | "elementary"
            )
        }) {
            Some(Backend::Apt)
        } else if words
            .iter()
            .any(|word| matches!(*word, "fedora" | "rhel" | "centos" | "rocky" | "almalinux"))
        {
            Some(Backend::Dnf)
        } else if words
            .iter()
            .any(|word| word.starts_with("opensuse") || matches!(*word, "sles" | "sled" | "suse"))
        {
            Some(Backend::Zypper)
        } else {
            None
        }
    }
    pub fn backend(&self, backend: Backend) -> Option<&BackendStatus> {
        self.backends
            .iter()
            .find(|status| status.backend == backend)
    }

    pub fn available_backends(&self) -> Vec<Backend> {
        self.backends
            .iter()
            .filter(|status| status.available)
            .map(|status| status.backend)
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BackendStatus {
    pub backend: Backend,
    pub available: bool,
    /// Version string reported by the tool, when cheap to obtain.
    pub version: Option<String>,
    /// Why the backend is unavailable, or what it needs.
    pub detail: String,
}

pub async fn detect() -> SystemInfo {
    let os_release = read_os_release();
    let distro_id = os_release.get("ID").cloned().unwrap_or_default();
    let distro_name = os_release.get("NAME").cloned().unwrap_or_default();
    let pretty_name = os_release
        .get("PRETTY_NAME")
        .cloned()
        .unwrap_or_else(|| distro_name.clone());
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("XDG_SESSION_DESKTOP"))
        .unwrap_or_else(|_| "unknown".into());
    let architecture = std::process::Command::new("uname")
        .arg("-m")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| std::env::consts::ARCH.to_string());

    let flatpak = if crate::runner::command_exists("flatpak") {
        let version = crate::flatpak::FlatpakBackend::new("flathub")
            .version()
            .await
            .ok();
        BackendStatus {
            backend: Backend::Flatpak,
            available: true,
            detail: version
                .as_ref()
                .map(|v| format!("Flatpak {v}"))
                .unwrap_or_else(|| "Flatpak installed".into()),
            version,
        }
    } else {
        unavailable(Backend::Flatpak, "flatpak is not installed")
    };

    let apt = if crate::apt::AptBackend::available() {
        BackendStatus {
            backend: Backend::Apt,
            available: true,
            version: None,
            detail: "dpkg and apt-get are available".into(),
        }
    } else {
        unavailable(Backend::Apt, "apt-get or dpkg-query is not installed")
    };

    let pacman = if crate::runner::command_exists("pacman") {
        BackendStatus {
            backend: Backend::Pacman,
            available: true,
            version: None,
            detail: "pacman is available".into(),
        }
    } else {
        unavailable(Backend::Pacman, "pacman is not installed")
    };

    // Kelowa exposes AUR search, which only needs an Arch-based host. Local
    // builds are deliberately not part of this integration.
    let arch_family = SystemInfo {
        distro_id: distro_id.clone(),
        distro_like: os_release.get("ID_LIKE").cloned().unwrap_or_default(),
        ..Default::default()
    }
    .native_backend()
        == Some(Backend::Pacman);
    let aur_ready = arch_family && crate::aur::AurBackend::available();
    let aur = if aur_ready {
        BackendStatus {
            backend: Backend::Aur,
            available: true,
            version: None,
            detail: "AUR search is available on this system".into(),
        }
    } else {
        unavailable(Backend::Aur, "requires an Arch-based system with pacman")
    };

    let dnf = if crate::dnf::DnfBackend::available() {
        BackendStatus {
            backend: Backend::Dnf,
            available: true,
            version: None,
            detail: "dnf is available".into(),
        }
    } else {
        unavailable(Backend::Dnf, "dnf is not installed")
    };

    let zypper = if crate::zypper::ZypperBackend::available() {
        BackendStatus {
            backend: Backend::Zypper,
            available: true,
            version: None,
            detail: "zypper is available".into(),
        }
    } else {
        unavailable(Backend::Zypper, "zypper is not installed")
    };

    let appimage = BackendStatus {
        backend: Backend::AppImage,
        available: true,
        version: None,
        detail: "AppImages are integrated through XDG".into(),
    };

    let github = BackendStatus {
        backend: Backend::GitHub,
        available: true,
        version: None,
        detail: "Public GitHub API; set GITHUB_TOKEN for a higher rate limit".into(),
    };

    let mut system = SystemInfo {
        version_id: os_release.get("VERSION_ID").cloned().unwrap_or_default(),
        distro_like: os_release.get("ID_LIKE").cloned().unwrap_or_default(),
        session: std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".into()),
        distro_id,
        distro_name,
        pretty_name,
        kernel,
        architecture,
        backends: vec![flatpak, apt, pacman, aur, dnf, zypper, appimage, github],
        polkit_agent: polkit_agent_running(),
        desktop,
    };
    if system.is_image_managed() {
        for status in &mut system.backends {
            if crate::native::adapter(status.backend).is_some() {
                *status = unavailable(
                    status.backend,
                    "Image-managed host; use Flatpak or AppImage",
                );
            }
        }
    }
    system
}

fn unavailable(backend: Backend, detail: &str) -> BackendStatus {
    BackendStatus {
        backend,
        available: false,
        version: None,
        detail: detail.to_string(),
    }
}

pub(crate) fn read_os_release() -> std::collections::HashMap<String, String> {
    let text = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .unwrap_or_default();
    parse_os_release(&text)
}

fn parse_os_release(text: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        if let Some((key, value)) = line.split_once('=') {
            map.insert(
                key.trim().to_string(),
                value.trim().trim_matches(['"', '\'']).to_string(),
            );
        }
    }
    map
}

/// Best-effort detection of a running Polkit authentication agent. Without
/// one, `pkexec` cannot show a password dialog in a graphical session.
pub fn polkit_agent_running() -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let comm = entry.path().join("comm");
        if let Ok(comm) = std::fs::read_to_string(comm) {
            let comm = comm.trim().to_ascii_lowercase();
            if comm.contains("polkit") {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_distribution_identity_without_shell_evaluation() {
        let parsed = parse_os_release(
            "ID=cachyos\nID_LIKE=arch\nNAME='CachyOS Linux'\n# NOTE=ignored\nVERSION_ID=2026",
        );
        assert_eq!(parsed["ID"], "cachyos");
        assert_eq!(parsed["NAME"], "CachyOS Linux");
        assert_eq!(parsed["VERSION_ID"], "2026");
        assert_eq!(parsed.len(), 4);
    }

    #[test]
    fn selects_native_manager_from_distribution_family() {
        for (id, like, expected) in [
            ("ubuntu", "debian", Some(Backend::Apt)),
            ("cachyos", "arch", Some(Backend::Pacman)),
            ("fedora", "", Some(Backend::Dnf)),
            ("bluefin", "fedora", None),
            ("bluefin-dakota", "org.gnome.os", None),
            ("org.gnome.os", "debian", None),
            ("derivative", "fedora org.gnome.os", None),
            ("opensuse-tumbleweed", "suse", Some(Backend::Zypper)),
            ("unknown", "", None),
        ] {
            let system = SystemInfo {
                distro_id: id.into(),
                distro_like: like.into(),
                ..Default::default()
            };
            assert_eq!(system.native_backend(), expected, "{id}");
        }
    }
}
