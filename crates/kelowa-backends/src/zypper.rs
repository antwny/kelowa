//! Zypper backend for openSUSE Leap and Tumbleweed.
//!
//! Read operations use `zypper` in XML output mode (--xmlout) for reliable
//! parsing. Write operations go through `pkexec zypper`.

use std::collections::HashMap;
use std::time::Duration;

use kelowa_core::model::{Backend, IconRef, InstalledApp, ProgressEvent, Update};
use kelowa_core::{Error, Result};

use crate::runner::{CancelToken, CommandSpec};

#[derive(Debug, Clone, Default)]
pub struct ZypperBackend;

impl ZypperBackend {
    pub fn available() -> bool {
        crate::runner::command_exists("zypper")
    }

    pub async fn install_local(
        &self,
        path: &std::path::Path,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        let text = path.to_string_lossy().to_string();
        if !path.is_absolute() || !text.to_ascii_lowercase().ends_with(".rpm") || !path.is_file() {
            return Err(Error::UnsafePath(text));
        }
        progress(ProgressEvent::Stage(format!(
            "Installing {}",
            path.display()
        )));
        let output = CommandSpec::new("zypper")
            .args(["--non-interactive", "--no-color", "install", "--", &text])
            .privileged()
            .timeout(Duration::from_secs(60 * 30))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()))
            })
            .await?;
        output.require_success("zypper install")?;
        progress(ProgressEvent::Done("Package installed".into()));
        Ok(())
    }

    /// Lists installed packages using `zypper packages --installed-only`.
    pub async fn installed(&self) -> Result<Vec<InstalledApp>> {
        // Output format (after header lines):
        //   S | Repository | Name | Version | Arch
        //   i | ...        | name | version | arch
        let output = CommandSpec::new("zypper")
            .args([
                "--non-interactive",
                "--no-color",
                "packages",
                "--installed-only",
            ])
            .timeout(Duration::from_secs(60))
            .output()
            .await?;
        if !output.success() {
            return Ok(Vec::new());
        }
        let mut apps = Vec::new();
        for line in output.stdout.lines() {
            // Skip header / separator lines
            if !line.starts_with("i ") && !line.starts_with("i+") {
                continue;
            }
            let cols: Vec<&str> = line.split('|').collect();
            if cols.len() < 4 {
                continue;
            }
            let name = cols[2].trim();
            if name.is_empty() || !kelowa_core::util::is_safe_token(name) {
                continue;
            }
            let version = cols[3].trim().to_string();
            apps.push(InstalledApp {
                key: format!("zypper:{name}"),
                app_id: name.to_string(),
                name: name.to_string(),
                version,
                backend: Backend::Zypper,
                scope: None,
                package: name.to_string(),
                size: None,
                icon: IconRef::None,
                summary: String::new(),
                installed_at: None,
            });
        }
        Ok(apps)
    }

    /// Checks for available updates using `zypper list-updates`.
    pub async fn updates(&self) -> Result<Vec<Update>> {
        let output = CommandSpec::new("zypper")
            .args(["--non-interactive", "--no-color", "list-updates"])
            .timeout(Duration::from_secs(120))
            .output()
            .await?;
        if !output.success() {
            return Ok(Vec::new());
        }
        // Output format:
        //   v | repo | name | current_ver | new_ver | arch
        let mut updates = Vec::new();
        for line in output.stdout.lines() {
            if !line.starts_with('v') {
                continue;
            }
            let cols: Vec<&str> = line.split('|').collect();
            if cols.len() < 5 {
                continue;
            }
            let name = cols[2].trim();
            if name.is_empty() || !kelowa_core::util::is_safe_token(name) {
                continue;
            }
            let current_version = cols[3].trim().to_string();
            let new_version = cols[4].trim().to_string();
            updates.push(Update {
                key: format!("zypper:{name}"),
                app_id: name.to_string(),
                name: name.to_string(),
                backend: Backend::Zypper,
                scope: None,
                package: name.to_string(),
                current_version,
                new_version,
                size: None,
                icon: IconRef::None,
                github_release: None,
                github_asset_name: None,
            });
        }
        Ok(updates)
    }

    /// Searches packages by name and summary.
    pub async fn search(&self, term: &str, limit: usize) -> Result<Vec<ZypperPackage>> {
        if term.trim().is_empty() {
            return Ok(Vec::new());
        }
        let output = CommandSpec::new("zypper")
            .args(["--non-interactive", "--no-color", "search", "--", term])
            .timeout(Duration::from_secs(30))
            .output()
            .await?;
        if !output.success() {
            return Ok(Vec::new());
        }
        // Output format (after separator lines):
        //   S | Name | Summary | Type
        let mut packages = Vec::new();
        let mut past_header = false;
        for line in output.stdout.lines() {
            if line.starts_with('-') {
                past_header = true;
                continue;
            }
            if !past_header {
                continue;
            }
            let cols: Vec<&str> = line.split('|').collect();
            if cols.len() < 3 {
                continue;
            }
            let name = cols[1].trim();
            if name.is_empty() || !kelowa_core::util::is_safe_token(name) {
                continue;
            }
            let summary = cols[2].trim().to_string();
            packages.push(ZypperPackage {
                name: name.to_string(),
                summary,
            });
            if packages.len() >= limit {
                break;
            }
        }
        Ok(packages)
    }

    pub async fn install(
        &self,
        package: &str,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        validate(package)?;
        progress(ProgressEvent::Stage(format!("Installing {package}")));
        let output = CommandSpec::new("zypper")
            .args(["--non-interactive", "--no-color", "install", "--", package])
            .privileged()
            .timeout(Duration::from_secs(60 * 30))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("zypper install")?;
        progress(ProgressEvent::Done(format!("{package} installed")));
        Ok(())
    }

    pub async fn uninstall(
        &self,
        package: &str,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        validate(package)?;
        progress(ProgressEvent::Stage(format!("Removing {package}")));
        let output = CommandSpec::new("zypper")
            .args(["--non-interactive", "--no-color", "remove", "--", package])
            .privileged()
            .timeout(Duration::from_secs(60 * 10))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("zypper remove")?;
        progress(ProgressEvent::Done(format!("{package} removed")));
        Ok(())
    }

    /// Applies all available updates.
    pub async fn update_all(
        &self,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        let distro = crate::detect::read_os_release();
        let verb = match distro.get("ID").map(String::as_str) {
            Some("opensuse-tumbleweed" | "opensuse-slowroll") => "dist-upgrade",
            Some("opensuse-leap" | "sles" | "sled") => "update",
            _ => return Err(Error::Unsupported("Unknown openSUSE upgrade policy".into())),
        };
        progress(ProgressEvent::Stage(format!("Running zypper {verb}")));
        let output = CommandSpec::new("zypper")
            .args(["--non-interactive", "--no-color", verb])
            .privileged()
            .timeout(Duration::from_secs(60 * 60))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("zypper update")?;
        progress(ProgressEvent::Done("All packages updated".into()));
        Ok(())
    }

    /// Refreshes all configured repositories.
    pub async fn refresh(
        &self,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        progress(ProgressEvent::Stage(
            "Refreshing Zypper repositories".into(),
        ));
        let output = CommandSpec::new("zypper")
            .args(["--non-interactive", "--no-color", "refresh"])
            .privileged()
            .timeout(Duration::from_secs(60 * 10))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("zypper refresh")?;
        progress(ProgressEvent::Done("Repositories refreshed".into()));
        Ok(())
    }

    pub async fn installed_versions(&self) -> Result<HashMap<String, String>> {
        let apps = self.installed().await?;
        Ok(apps
            .into_iter()
            .map(|app| (app.package, app.version))
            .collect())
    }
}

fn validate(package: &str) -> Result<()> {
    if kelowa_core::util::is_safe_token(package)
        && !package.contains('/')
        && package
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && package.len() <= 255
    {
        Ok(())
    } else {
        Err(Error::InvalidId(package.to_string()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ZypperPackage {
    pub name: String,
    pub summary: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_package_names() {
        assert!(validate("firefox").is_ok());
        assert!(validate("libQt5Core5").is_ok());
        assert!(validate("--non-interactive").is_err());
        assert!(validate("pkg; rm /").is_err());
    }

    #[test]
    fn parses_installed_line() {
        // "i  | main      | firefox          | 128.0  | x86_64"
        let line = "i  | main      | firefox          | 128.0  | x86_64";
        let cols: Vec<&str> = line.split('|').collect();
        assert_eq!(cols[2].trim(), "firefox");
        assert_eq!(cols[3].trim(), "128.0");
    }
}
