use serde::{Deserialize, Serialize};

/// Every package source Kelowa can talk to.
///
/// The order is the order used in the Sources page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    Flatpak,
    Apt,
    Pacman,
    Aur,
    Dnf,
    Zypper,
    AppImage,
    GitHub,
    Desktop,
}

impl Backend {
    pub const ALL: [Backend; 8] = [
        Backend::Flatpak,
        Backend::Apt,
        Backend::Pacman,
        Backend::Aur,
        Backend::Dnf,
        Backend::Zypper,
        Backend::AppImage,
        Backend::GitHub,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Backend::Flatpak => "flatpak",
            Backend::Apt => "apt",
            Backend::Pacman => "pacman",
            Backend::Aur => "aur",
            Backend::Dnf => "dnf",
            Backend::Zypper => "zypper",
            Backend::AppImage => "appimage",
            Backend::Desktop => "desktop",
            Backend::GitHub => "github",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Backend::Flatpak => "Flatpak",
            Backend::Apt => "APT / DEB",
            Backend::Pacman => "Pacman",
            Backend::Aur => "AUR",
            Backend::Dnf => "DNF / RPM",
            Backend::Zypper => "Zypper",
            Backend::AppImage => "AppImage",
            Backend::Desktop => "Desktop entry",
            Backend::GitHub => "GitHub Releases",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Backend::Flatpak => "Flathub and other Flatpak remotes",
            Backend::Apt => "Debian and Ubuntu packages",
            Backend::Pacman => "Arch Linux official repositories",
            Backend::Aur => "Arch User Repository, built locally",
            Backend::Dnf => "Fedora and RHEL packages",
            Backend::Zypper => "openSUSE packages",
            Backend::AppImage => "Portable applications integrated into your desktop",
            Backend::Desktop => "Application registered with the desktop",
            Backend::GitHub => "Release assets from GitHub projects",
        }
    }

    /// Sources whose packages are managed by the system package manager and
    /// therefore require an elevation prompt for changes.
    pub fn needs_privilege(self) -> bool {
        matches!(
            self,
            Backend::Apt | Backend::Pacman | Backend::Dnf | Backend::Zypper
        )
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "flatpak" => Backend::Flatpak,
            "apt" => Backend::Apt,
            "pacman" => Backend::Pacman,
            "aur" => Backend::Aur,
            "dnf" => Backend::Dnf,
            "zypper" => Backend::Zypper,
            "appimage" => Backend::AppImage,
            "desktop" => Backend::Desktop,
            "github" => Backend::GitHub,
            _ => return None,
        })
    }
}

impl std::fmt::Display for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// Where an application icon comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
#[derive(Default)]
pub enum IconRef {
    /// HTTPS URL downloaded into the icon cache.
    Remote(String),
    /// Absolute path on disk (already validated by the catalog).
    Local(String),
    /// No icon is known; the UI draws a deterministic monogram instead.
    #[default]
    None,
}

/// One application as the store understands it.
///
/// `key` is unique across every source. `app_id` is the canonical desktop
/// identity used to deduplicate the same application published by different
/// sources (for example a Flatpak and an APT package).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppEntry {
    pub key: String,
    pub app_id: String,
    pub name: String,
    pub summary: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub developer: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub icon: IconRef,
    #[serde(default)]
    pub categories: Vec<String>,
    pub backend: Backend,
    #[serde(default)]
    pub package: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub screenshots: Vec<String>,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub installed_version: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub origin: Option<String>,
    /// Catalog that supplied this AppImage variant (distinct from its backend).
    #[serde(default)]
    pub catalog_provider: Option<String>,
    /// AppStream identity shared across package formats, when known.
    #[serde(default)]
    pub canonical_app_id: Option<String>,
    /// Optional filename pattern supplied by the catalog for this architecture.
    #[serde(default)]
    pub asset_pattern: Option<String>,
    #[serde(default)]
    pub stars: Option<u64>,
    #[serde(default)]
    pub release_url: Option<String>,
    #[serde(default)]
    pub updated_at: Option<u64>,
    /// Direct asset URL for sources such as GitHub Releases.
    #[serde(default)]
    pub download_url: Option<String>,
    /// Published SHA-256 digest for a downloadable asset, when available.
    #[serde(default)]
    pub sha256: Option<String>,
    /// Download count reported by the source, when available.
    #[serde(default)]
    pub downloads: Option<u64>,
    /// Target architecture declared by the source, when known.
    #[serde(default)]
    pub architecture: Option<String>,
    /// Whether this entry points to a prerelease.
    #[serde(default)]
    pub prerelease: bool,
}

impl AppEntry {
    pub fn new(
        backend: Backend,
        package: impl Into<String>,
        app_id: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        let package = package.into();
        let app_id = app_id.into();
        let key = format!("{}:{package}", backend.id());
        Self {
            key,
            app_id,
            name: name.into(),
            summary: String::new(),
            description: String::new(),
            developer: String::new(),
            license: String::new(),
            version: String::new(),
            icon: IconRef::None,
            categories: Vec::new(),
            backend,
            package,
            homepage: None,
            screenshots: Vec::new(),
            installed: false,
            installed_version: None,
            size: None,
            origin: None,
            catalog_provider: None,
            canonical_app_id: None,
            asset_pattern: None,
            stars: None,
            release_url: None,
            updated_at: None,
            download_url: None,
            sha256: None,
            downloads: None,
            architecture: None,
            prerelease: false,
        }
    }

    /// Conservative recognition of exact SPDX identifiers declared by AppStream.
    pub fn foss_license(&self) -> bool {
        matches!(
            self.license.as_str(),
            "MIT"
                | "Apache-2.0"
                | "MPL-2.0"
                | "ISC"
                | "BSD-2-Clause"
                | "BSD-3-Clause"
                | "GPL-2.0-only"
                | "GPL-2.0-or-later"
                | "GPL-3.0-only"
                | "GPL-3.0-or-later"
                | "LGPL-2.1-only"
                | "LGPL-2.1-or-later"
                | "LGPL-3.0-only"
                | "LGPL-3.0-or-later"
                | "AGPL-3.0-only"
                | "AGPL-3.0-or-later"
        )
    }

    /// A stable, filesystem-safe cache file name for the icon.
    pub fn icon_cache_key(&self) -> String {
        let mut out = String::with_capacity(self.key.len());
        for ch in self.key.chars() {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                out.push(ch);
            } else {
                out.push('_');
            }
        }
        out
    }

    pub fn primary_category(&self) -> &str {
        self.categories
            .first()
            .map(String::as_str)
            .unwrap_or("Other")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstalledApp {
    pub key: String,
    pub app_id: String,
    pub name: String,
    pub version: String,
    pub backend: Backend,
    #[serde(default)]
    pub scope: Option<String>,
    pub package: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub icon: IconRef,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub installed_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Update {
    pub key: String,
    pub app_id: String,
    pub name: String,
    pub backend: Backend,
    #[serde(default)]
    pub scope: Option<String>,
    pub package: String,
    pub current_version: String,
    pub new_version: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub icon: IconRef,
    #[serde(default)]
    pub github_release: Option<Release>,
    #[serde(default)]
    pub github_asset_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub repo: String,
    pub tag: String,
    pub name: String,
    pub body: String,
    pub published_at: String,
    pub html_url: String,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub content_type: String,
    #[serde(default)]
    pub download_count: u64,
}

impl Asset {
    fn filename_architectures(&self) -> Vec<&'static str> {
        let name = self.name.to_ascii_lowercase().replace("x86_64", "amd64");
        name.split(|c: char| !c.is_ascii_alphanumeric())
            .filter_map(|token| match token {
                "amd64" | "x64" => Some("x86_64"),
                "arm64" | "aarch64" => Some("aarch64"),
                "armv7" | "armhf" => Some("arm"),
                "i386" | "i586" | "i686" => Some("x86"),
                "riscv64" => Some("riscv64"),
                _ => None,
            })
            .collect()
    }

    /// An automatic replacement needs an explicit architecture match in the asset name.
    pub fn explicitly_matches_architecture(&self, host: &str) -> bool {
        self.filename_architectures().contains(&host)
    }

    /// Hints can exclude a known mismatch. Binary headers determine whether installation proceeds.
    pub fn incompatible_architecture(&self, host: &str) -> bool {
        let architectures = self.filename_architectures();
        !architectures.is_empty() && !architectures.contains(&host)
    }

    /// Best-effort classification used to present available formats.
    pub fn kind(&self) -> AssetKind {
        let name = self.name.to_ascii_lowercase();
        if name.ends_with(".appimage") {
            AssetKind::AppImage
        } else if name.ends_with(".deb") {
            AssetKind::Deb
        } else if name.ends_with(".rpm") {
            AssetKind::Rpm
        } else if name.ends_with(".flatpak") || name.ends_with(".flatpakref") {
            AssetKind::Flatpak
        } else if name.ends_with(".tar.gz")
            || name.ends_with(".tar.xz")
            || name.ends_with(".tar.zst")
            || name.ends_with(".zip")
        {
            AssetKind::Archive
        } else {
            AssetKind::Other
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    AppImage,
    Deb,
    Rpm,
    Flatpak,
    Archive,
    Other,
}

impl AssetKind {
    pub fn label(self) -> &'static str {
        match self {
            AssetKind::AppImage => "AppImage",
            AssetKind::Deb => "DEB",
            AssetKind::Rpm => "RPM",
            AssetKind::Flatpak => "Flatpak",
            AssetKind::Archive => "Archive",
            AssetKind::Other => "File",
        }
    }

    /// Whether Kelowa can install this asset by itself. Archives and unknown
    /// files are offered as downloads, never silently executed.
    pub fn is_installable(self) -> bool {
        matches!(self, AssetKind::AppImage | AssetKind::Deb)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub count: usize,
}

/// Progress reported by an operation. The UI renders exactly this; it never
/// invents intermediate steps.
#[derive(Debug, Clone, PartialEq)]
pub enum ProgressEvent {
    /// A line of real output from the underlying tool.
    Log(String),
    /// A measurable fraction in `0.0..=1.0`, when the tool reports one.
    Fraction(f32, String),
    /// A stage change without a measurable fraction.
    Stage(String),
    /// The operation is inside a package-manager transaction. Interrupting it
    /// now can leave the package database half-written, so the UI warns first.
    Critical(bool),
    Done(String),
    Failed(String),
}
