//! DNF backend for Fedora and RHEL-compatible distributions.
//!
//! Read operations use `dnf` without elevation.
//! Write operations go through `pkexec dnf` with fixed arguments.

use std::collections::HashMap;
use std::time::Duration;

use kelowa_core::model::{Backend, IconRef, InstalledApp, ProgressEvent, Update};
use kelowa_core::{Error, Result};

use crate::runner::{CancelToken, CommandSpec};

#[derive(Debug, Clone, Default)]
pub struct DnfBackend;

impl DnfBackend {
    pub fn available() -> bool {
        crate::runner::command_exists("dnf")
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
        let output = CommandSpec::new("dnf")
            .args(["install", "-y", "--color=never", "--", &text])
            .privileged()
            .timeout(Duration::from_secs(60 * 30))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()))
            })
            .await?;
        output.require_success("dnf install")?;
        progress(ProgressEvent::Done("Package installed".into()));
        Ok(())
    }

    /// Lists all installed RPM packages.
    pub async fn installed(&self) -> Result<Vec<InstalledApp>> {
        // `dnf list --installed` output format:
        //   Name.arch  version-release  repo
        let output = CommandSpec::new("dnf")
            .args(["list", "--installed", "--color=never", "--quiet"])
            .timeout(Duration::from_secs(60))
            .output()
            .await?;
        if !output.success() {
            return Ok(Vec::new());
        }
        let mut apps = Vec::new();
        for line in output.stdout.lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 2 {
                continue;
            }
            // "name.arch" → split at last '.'
            let name_arch = cols[0];
            let name = if let Some(pos) = name_arch.rfind('.') {
                &name_arch[..pos]
            } else {
                name_arch
            };
            if name.is_empty() || name == "Name" {
                continue; // skip header
            }
            let version = cols[1].to_string();
            apps.push(InstalledApp {
                key: format!("dnf:{name}"),
                app_id: name.to_string(),
                name: name.to_string(),
                version,
                backend: Backend::Dnf,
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

    /// Checks for available upgrades (reads local metadata, no network).
    pub async fn updates(&self) -> Result<Vec<Update>> {
        let output = CommandSpec::new("dnf")
            .args(["check-update", "--color=never", "--quiet"])
            .timeout(Duration::from_secs(120))
            .output()
            .await?;
        // `dnf check-update` exits with code 100 when updates are available.
        // Exit code 0 means no updates. Any other non-zero code means error,
        // but we can still parse whatever output we got.
        // `ExitStatus::code()` returns None on signal termination; treat that as error.
        let exit = output.status.code().unwrap_or(1);
        if exit != 0 && exit != 100 {
            return Ok(Vec::new());
        }
        let mut updates = Vec::new();
        for line in output.stdout.lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 2 {
                continue;
            }
            let name_arch = cols[0];
            // Strip .arch suffix
            let name = if let Some(pos) = name_arch.rfind('.') {
                &name_arch[..pos]
            } else {
                name_arch
            };
            if name.is_empty() || name == "Last" || name == "Obsoleting" || name.starts_with('-') {
                continue;
            }
            let new_version = cols[1].to_string();
            updates.push(Update {
                key: format!("dnf:{name}"),
                app_id: name.to_string(),
                name: name.to_string(),
                backend: Backend::Dnf,
                scope: None,
                package: name.to_string(),
                current_version: String::new(), // filled in by the UI from installed list
                new_version,
                size: None,
                icon: IconRef::None,
                github_release: None,
                github_asset_name: None,
            });
        }
        Ok(updates)
    }

    /// Searches package names.
    pub async fn search(&self, term: &str, limit: usize) -> Result<Vec<DnfPackage>> {
        if term.trim().is_empty() {
            return Ok(Vec::new());
        }
        let output = CommandSpec::new("dnf")
            .args(["search", "--color=never", "--quiet", "--", term])
            .timeout(Duration::from_secs(60))
            .output()
            .await?;
        if !output.success() {
            return Ok(Vec::new());
        }
        let mut packages = Vec::new();
        // Output format:
        //   name.arch : summary
        //   name.arch : summary
        // The first section header ("=== N matched: keyword ===") is skipped.
        let mut in_results = false;
        for line in output.stdout.lines() {
            if line.starts_with('=') {
                in_results = true;
                continue;
            }
            if !in_results {
                // Some versions omit the section header
                if line.contains(" : ") {
                    in_results = true;
                } else {
                    continue;
                }
            }
            let Some((name_arch, summary)) = line.split_once(" : ") else {
                continue;
            };
            let name_arch = name_arch.trim();
            let name = if let Some(pos) = name_arch.rfind('.') {
                &name_arch[..pos]
            } else {
                name_arch
            };
            if name.is_empty() || !kelowa_core::util::is_safe_token(name) {
                continue;
            }
            packages.push(DnfPackage {
                name: name.to_string(),
                summary: summary.trim().to_string(),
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
        let output = CommandSpec::new("dnf")
            .args(["install", "-y", "--color=never", "--", package])
            .privileged()
            .timeout(Duration::from_secs(60 * 30))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("dnf install")?;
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
        let output = CommandSpec::new("dnf")
            .args(["remove", "-y", "--color=never", "--", package])
            .privileged()
            .timeout(Duration::from_secs(60 * 10))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("dnf remove")?;
        progress(ProgressEvent::Done(format!("{package} removed")));
        Ok(())
    }

    /// Upgrades all packages that have available updates.
    pub async fn upgrade_all(
        &self,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        progress(ProgressEvent::Stage("Upgrading all packages".into()));
        let output = CommandSpec::new("dnf")
            .args(["upgrade", "-y", "--color=never"])
            .privileged()
            .timeout(Duration::from_secs(60 * 60))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("dnf upgrade")?;
        progress(ProgressEvent::Done("All packages upgraded".into()));
        Ok(())
    }

    /// Refreshes package metadata from configured repositories.
    pub async fn refresh(
        &self,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        progress(ProgressEvent::Stage("Refreshing DNF metadata".into()));
        let output = CommandSpec::new("dnf")
            .args(["makecache", "--color=never"])
            .privileged()
            .timeout(Duration::from_secs(60 * 10))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("dnf makecache")?;
        progress(ProgressEvent::Done("DNF metadata refreshed".into()));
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
pub struct DnfPackage {
    pub name: String,
    pub summary: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_package_names() {
        assert!(validate("firefox").is_ok());
        assert!(validate("glibc-devel").is_ok());
        assert!(validate("; rm -rf /").is_err());
        assert!(validate("--assumeyes").is_err());
    }

    #[test]
    fn parses_name_arch() {
        let name_arch = "firefox.x86_64";
        let name = if let Some(pos) = name_arch.rfind('.') {
            &name_arch[..pos]
        } else {
            name_arch
        };
        assert_eq!(name, "firefox");
    }
}
