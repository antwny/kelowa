//! APT / dpkg backend for Debian-derived distributions.
//!
//! Read operations use `dpkg-query` and `apt-cache` (no privileges).
//! Write operations go through `pkexec` and `apt-get` with fixed arguments.

use std::collections::HashMap;
use std::time::Duration;

use kelowa_core::model::{Backend, IconRef, InstalledApp, ProgressEvent, Update};
use kelowa_core::{Error, Result};

use crate::runner::{CancelToken, CommandSpec, parse_percent};

#[derive(Debug, Clone, Default)]
pub struct AptBackend;

impl AptBackend {
    pub fn available() -> bool {
        crate::runner::command_exists("apt-get") && crate::runner::command_exists("dpkg-query")
    }

    pub async fn installed(&self) -> Result<Vec<InstalledApp>> {
        let output = CommandSpec::new("dpkg-query")
            .args([
                "-W",
                "-f=${Package}\\t${Version}\\t${Installed-Size}\\t${Status}\\n",
            ])
            .timeout(Duration::from_secs(45))
            .output()
            .await?
            .require_success("dpkg-query")?;
        let mut apps = Vec::new();
        for line in output.stdout.lines() {
            let columns: Vec<&str> = line.split('\t').collect();
            if columns.len() < 4 {
                continue;
            }
            if columns[3].split_whitespace().last() != Some("installed") {
                continue;
            }
            let package = columns[0].to_string();
            let size_kib: u64 = columns[2].parse().unwrap_or(0);
            apps.push(InstalledApp {
                key: format!("apt:{package}"),
                app_id: package.clone(),
                name: package.clone(),
                version: columns[1].to_string(),
                backend: Backend::Apt,
                scope: None,
                package,
                size: (size_kib > 0).then_some(size_kib * 1024),
                icon: IconRef::None,
                summary: String::new(),
                installed_at: None,
            });
        }
        Ok(apps)
    }

    /// Updates available from the package lists already on disk. This never
    /// touches the network.
    pub async fn updates(&self) -> Result<Vec<Update>> {
        let output = CommandSpec::new("apt")
            .args(["list", "--upgradable"])
            .timeout(Duration::from_secs(60))
            .output()
            .await?;
        if !output.success() {
            return Ok(Vec::new());
        }
        let mut updates = Vec::new();
        for line in output.stdout.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with("Listing") || line.starts_with("WARNING") {
                continue;
            }
            let Some((package, rest)) = line.split_once('/') else {
                continue;
            };
            if package.is_empty() || !kelowa_core::util::is_safe_token(package) {
                continue;
            }
            let mut parts = rest.split_whitespace();
            let _repo = parts.next();
            let new_version = parts.next().unwrap_or("").to_string();
            let _arch = parts.next();
            let current_version = line
                .split("[upgradable from:")
                .nth(1)
                .and_then(|tail| tail.split(']').next())
                .map(|v| v.trim().to_string())
                .unwrap_or_default();
            updates.push(Update {
                key: format!("apt:{package}"),
                app_id: package.to_string(),
                name: package.to_string(),
                backend: Backend::Apt,
                scope: None,
                package: package.to_string(),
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

    /// Searches package names and summaries. Results are real APT packages,
    /// including command-line tools; the UI labels them as system packages.
    pub async fn search(&self, term: &str, limit: usize) -> Result<Vec<AptPackage>> {
        if term.trim().is_empty() {
            return Ok(Vec::new());
        }
        let output = CommandSpec::new("apt-cache")
            .args(["search", "--names-only", term])
            .timeout(Duration::from_secs(20))
            .output()
            .await?;
        if !output.success() {
            return Ok(Vec::new());
        }
        let mut packages = Vec::new();
        for line in output.stdout.lines() {
            let Some((name, summary)) = line.split_once(" - ") else {
                continue;
            };
            if name.contains(' ') || !kelowa_core::util::is_safe_token(name) {
                continue;
            }
            packages.push(AptPackage {
                name: name.to_string(),
                summary: summary.trim().to_string(),
            });
            if packages.len() >= limit {
                break;
            }
        }
        Ok(packages)
    }

    pub async fn info(&self, package: &str) -> Result<AptPackageInfo> {
        if !kelowa_core::util::is_safe_token(package) {
            return Err(Error::InvalidId(package.to_string()));
        }
        let output = CommandSpec::new("apt-cache")
            .args(["show", "--", package])
            .timeout(Duration::from_secs(15))
            .output()
            .await?
            .require_success("apt-cache")?;
        let stanza = output
            .stdout
            .split("\n\n")
            .find(|block| block.contains("Package:"))
            .unwrap_or(&output.stdout);
        let mut info = AptPackageInfo {
            name: package.to_string(),
            ..Default::default()
        };
        let mut description_lines: Vec<String> = Vec::new();
        let mut in_description = false;
        for line in stanza.lines() {
            if in_description {
                if let Some(rest) = line.strip_prefix(' ') {
                    description_lines.push(rest.trim().to_string());
                    continue;
                }
                in_description = false;
            }
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();
            match key {
                "Version" => info.version = value.to_string(),
                "Homepage" => info.homepage = Some(value.to_string()),
                "Section" => info.section = value.to_string(),
                "Installed-Size" => {
                    info.installed_size = value.parse::<u64>().ok().map(|kib| kib * 1024)
                }
                "Description" => {
                    info.summary = value.to_string();
                    in_description = true;
                }
                _ => {}
            }
        }
        info.description = description_lines.join("\n");
        Ok(info)
    }

    pub async fn install(
        &self,
        package: &str,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        validate(package)?;
        progress(ProgressEvent::Stage(format!("Installing {package}")));
        let output = CommandSpec::new("apt-get")
            .args([
                "install",
                "-y",
                "--no-install-recommends",
                "-o",
                "Dpkg::Options::=--force-confdef",
                "-o",
                "Dpkg::Options::=--force-confold",
                "--",
                package,
            ])
            .privileged()
            .timeout(Duration::from_secs(60 * 30))
            .stream(cancel, |line| {
                if let Some(fraction) = parse_percent(line) {
                    progress(ProgressEvent::Fraction(fraction, line.trim().to_string()));
                } else {
                    progress(ProgressEvent::Log(line.trim().to_string()));
                }
            })
            .await?;
        output.require_success("apt-get install")?;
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
        let output = CommandSpec::new("apt-get")
            .args(["remove", "-y", "--", package])
            .privileged()
            .timeout(Duration::from_secs(60 * 10))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("apt-get remove")?;
        progress(ProgressEvent::Done(format!("{package} removed")));
        Ok(())
    }

    pub async fn update_all(
        &self,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        progress(ProgressEvent::Stage("Updating system packages".into()));
        let output = CommandSpec::new("apt-get")
            .args([
                "upgrade",
                "-y",
                "-o",
                "Dpkg::Options::=--force-confdef",
                "-o",
                "Dpkg::Options::=--force-confold",
            ])
            .privileged()
            .timeout(Duration::from_secs(60 * 60))
            .stream(cancel, |line| {
                if let Some(fraction) = parse_percent(line) {
                    progress(ProgressEvent::Fraction(fraction, line.trim().to_string()));
                } else {
                    progress(ProgressEvent::Log(line.trim().to_string()));
                }
            })
            .await?;
        output.require_success("apt-get upgrade")?;
        progress(ProgressEvent::Done("System packages updated".into()));
        Ok(())
    }

    /// Installs a downloaded `.deb` with `apt-get`, which resolves its
    /// dependencies. The path must be absolute and end in `.deb`.
    pub async fn install_local(
        &self,
        path: &std::path::Path,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        let text = path.to_string_lossy().to_string();
        if !path.is_absolute() || !text.to_ascii_lowercase().ends_with(".deb") || !path.is_file() {
            return Err(Error::UnsafePath(text));
        }
        let architecture = CommandSpec::new("dpkg-deb")
            .args(["--field", &text, "Architecture"])
            .output()
            .await?
            .require_success("dpkg-deb")?;
        let host = CommandSpec::new("dpkg")
            .arg("--print-architecture")
            .output()
            .await?
            .require_success("dpkg")?;
        if architecture.stdout.trim() != "all" && architecture.stdout.trim() != host.stdout.trim() {
            return Err(Error::Verification(
                "DEB architecture does not match this system".into(),
            ));
        }
        progress(ProgressEvent::Stage(format!(
            "Installing {}",
            path.display()
        )));
        let output = CommandSpec::new("apt-get")
            .args(["install", "-y", "--", &text])
            .privileged()
            .timeout(Duration::from_secs(60 * 20))
            .stream(cancel, |line| {
                if let Some(fraction) = parse_percent(line) {
                    progress(ProgressEvent::Fraction(fraction, line.trim().to_string()));
                } else {
                    progress(ProgressEvent::Log(line.trim().to_string()));
                }
            })
            .await?;
        output.require_success("apt-get install")?;
        progress(ProgressEvent::Done("Package installed".into()));
        Ok(())
    }

    /// Refreshes APT metadata. Requires authorization because it writes to
    /// `/var/lib/apt/lists`.
    pub async fn refresh(
        &self,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        progress(ProgressEvent::Stage("Refreshing APT package lists".into()));
        let output = CommandSpec::new("apt-get")
            .args(["update"])
            .privileged()
            .timeout(Duration::from_secs(60 * 10))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("apt-get update")?;
        progress(ProgressEvent::Done("Package lists refreshed".into()));
        Ok(())
    }

    /// Finds the APT package that owns a desktop file, when `dpkg -S` knows.
    pub async fn package_for_desktop_file(&self, path: &str) -> Result<Option<String>> {
        let output = CommandSpec::new("dpkg-query")
            .args(["-S", path])
            .timeout(Duration::from_secs(10))
            .output()
            .await?;
        if !output.success() {
            return Ok(None);
        }
        Ok(output
            .stdout
            .split(':')
            .next()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()))
    }

    /// Versions installed for each package, used to enrich search results.
    pub async fn installed_versions(&self) -> Result<HashMap<String, String>> {
        let apps = self.installed().await?;
        Ok(apps
            .into_iter()
            .map(|app| (app.package, app.version))
            .collect())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AptPackage {
    pub name: String,
    pub summary: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AptPackageInfo {
    pub name: String,
    pub version: String,
    pub summary: String,
    pub description: String,
    pub homepage: Option<String>,
    pub section: String,
    pub installed_size: Option<u64>,
}

fn validate(package: &str) -> Result<()> {
    if kelowa_core::util::is_safe_token(package)
        && !package.contains('/')
        && package
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
    {
        Ok(())
    } else {
        Err(Error::InvalidId(package.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_package_names() {
        assert!(validate("firefox").is_ok());
        assert!(validate("libgtk-3-0").is_ok());
        assert!(validate("-o").is_err());
        assert!(validate("a;rm -rf /").is_err());
    }
}
