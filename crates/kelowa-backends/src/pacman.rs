//! Pacman backend for Arch Linux and derivatives (CachyOS, EndeavourOS, etc.).
//!
//! Read operations use `pacman` and `pacman -Q` without privilege.
//! Write operations go through `pkexec pacman` with fixed arguments.
//!
//! # Safety invariant
//! Arch Linux follows a rolling-release model. Partial upgrades are
//! explicitly unsupported and can break the system. The only supported
//! upgrade path is a full-system upgrade (`pacman -Syu`). Kelowa never
//! runs `pacman -S <pkg>` for a package that is already installed at a
//! different version without first running the full upgrade.

use std::collections::HashMap;
use std::time::Duration;

use kelowa_core::model::{Backend, IconRef, InstalledApp, ProgressEvent, Update};
use kelowa_core::{Error, Result};

use crate::runner::{CancelToken, CommandSpec};

#[derive(Debug, Clone, Default)]
pub struct PacmanBackend;

impl PacmanBackend {
    pub fn available() -> bool {
        crate::runner::command_exists("pacman")
    }

    pub async fn install_local(
        &self,
        path: &std::path::Path,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        let text = path.to_string_lossy().to_string();
        let lower = text.to_ascii_lowercase();
        if !path.is_absolute()
            || !path.is_file()
            || ![".pkg.tar.zst", ".pkg.tar.xz", ".pkg.tar.gz"]
                .iter()
                .any(|suffix| lower.ends_with(suffix))
        {
            return Err(Error::UnsafePath(text));
        }
        progress(ProgressEvent::Stage(format!(
            "Installing {}",
            path.display()
        )));
        let output = CommandSpec::new("pacman")
            .args(["-U", "--noconfirm", "--", &text])
            .privileged()
            .timeout(Duration::from_secs(60 * 30))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()))
            })
            .await?;
        output.require_success("pacman -U")?;
        progress(ProgressEvent::Done("Package installed".into()));
        Ok(())
    }

    /// Lists all explicitly and dependency-installed native packages.
    pub async fn installed(&self) -> Result<Vec<InstalledApp>> {
        let output = CommandSpec::new("pacman")
            .args(["-Q"])
            .timeout(Duration::from_secs(30))
            .output()
            .await?
            .require_success("pacman -Q")?;
        let mut apps = Vec::new();
        for line in output.stdout.lines() {
            let mut parts = line.splitn(2, ' ');
            let name = match parts.next() {
                Some(n) if !n.is_empty() => n.to_string(),
                _ => continue,
            };
            let version = parts.next().unwrap_or("").trim().to_string();
            apps.push(InstalledApp {
                key: format!("pacman:{name}"),
                app_id: name.clone(),
                name: name.clone(),
                version,
                backend: Backend::Pacman,
                scope: None,
                package: name,
                size: None,
                icon: IconRef::None,
                summary: String::new(),
                installed_at: None,
            });
        }
        Ok(apps)
    }

    /// Returns detailed info for one package (installed or in repos).
    pub async fn info(&self, package: &str) -> Result<PacmanInfo> {
        validate(package)?;
        // Try local database first (faster), fall back to sync DB.
        let local = CommandSpec::new("pacman")
            .args(["-Qi", "--", package])
            .timeout(Duration::from_secs(10))
            .output()
            .await?;
        let output = if local.success() {
            local
        } else {
            CommandSpec::new("pacman")
                .args(["-Si", "--", package])
                .timeout(Duration::from_secs(20))
                .output()
                .await?
                .require_success("pacman -Si")?
        };
        Ok(parse_info(&output.stdout, package))
    }

    /// Searches both name and description in the sync databases.
    pub async fn search(&self, term: &str, limit: usize) -> Result<Vec<PacmanPackage>> {
        if term.trim().is_empty() {
            return Ok(Vec::new());
        }
        let output = CommandSpec::new("pacman")
            .args(["-Ss", "--", term])
            .timeout(Duration::from_secs(30))
            .output()
            .await?;
        if !output.success() {
            return Ok(Vec::new());
        }
        Ok(parse_search_output(&output.stdout, limit))
    }

    /// Checks for available upgrades using the local sync DB only (no network).
    pub async fn updates(&self) -> Result<Vec<Update>> {
        let output = CommandSpec::new("pacman")
            .args(["-Qu"])
            .timeout(Duration::from_secs(30))
            .output()
            .await?;
        if !output.success() {
            return Ok(Vec::new());
        }
        let mut updates = Vec::new();
        for line in output.stdout.lines() {
            // Format: name current_version -> new_version
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 4 {
                continue;
            }
            let name = parts[0];
            if !kelowa_core::util::is_safe_token(name) {
                continue;
            }
            let current_version = parts[1].to_string();
            let new_version = parts[3].to_string();
            updates.push(Update {
                key: format!("pacman:{name}"),
                app_id: name.to_string(),
                name: name.to_string(),
                backend: Backend::Pacman,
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

    /// Full-system upgrade. This is the ONLY safe upgrade path on Arch.
    /// Partial upgrades (`-S <pkg>` without `-u`) are intentionally not
    /// exposed to prevent system breakage.
    pub async fn upgrade_system(
        &self,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        progress(ProgressEvent::Stage(
            "Upgrading system (pacman -Syu)".into(),
        ));
        let output = CommandSpec::new("pacman")
            .args(["-Syu", "--noconfirm"])
            .privileged()
            .timeout(Duration::from_secs(60 * 60))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("pacman -Syu")?;
        progress(ProgressEvent::Done("System upgraded".into()));
        Ok(())
    }

    /// Installs a package. Only safe to call when the system is fully
    /// up-to-date (i.e., after `upgrade_system`).
    pub async fn install(
        &self,
        package: &str,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        validate(package)?;
        progress(ProgressEvent::Stage(format!(
            "Upgrading the system and installing {package}"
        )));
        let output = CommandSpec::new("pacman")
            .args(["-Syu", "--noconfirm", "--needed", "--", package])
            .privileged()
            // A full `-Syu` can legitimately take longer than half an hour;
            // timing out mid-transaction is worse than waiting.
            .timeout(Duration::from_secs(60 * 60))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("pacman -Syu")?;
        progress(ProgressEvent::Done(format!("{package} installed")));
        Ok(())
    }

    /// Removes a package and its unneeded orphan dependencies.
    pub async fn uninstall(
        &self,
        package: &str,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        validate(package)?;
        progress(ProgressEvent::Stage(format!("Removing {package}")));
        let output = CommandSpec::new("pacman")
            .args(["-Rs", "--noconfirm", "--", package])
            .privileged()
            .timeout(Duration::from_secs(60 * 10))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("pacman -Rs")?;
        progress(ProgressEvent::Done(format!("{package} removed")));
        Ok(())
    }

    /// Returns a map of installed package → version for quick lookup.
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

fn parse_info(text: &str, fallback_name: &str) -> PacmanInfo {
    let mut info = PacmanInfo {
        name: fallback_name.to_string(),
        ..Default::default()
    };
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "Name" => info.name = value.to_string(),
            "Version" => info.version = value.to_string(),
            "Description" => info.description = value.to_string(),
            "URL" => info.url = Some(value.to_string()),
            "Installed Size" => info.installed_size = parse_pacman_size(value),
            "Download Size" => info.download_size = parse_pacman_size(value),
            "Licenses" => info.licenses = value.to_string(),
            "Groups" => info.groups = value.to_string(),
            _ => {}
        }
    }
    info
}

/// Parses search output lines like:
///   repo/name version (groups) [installed: version]
///       description text
fn parse_search_output(text: &str, limit: usize) -> Vec<PacmanPackage> {
    let mut packages = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(header) = lines.next() {
        if header.starts_with(|c: char| c.is_whitespace()) {
            continue;
        }
        // header: repo/name version ...
        let Some((repo_name, rest)) = header.split_once('/') else {
            continue;
        };
        let _ = repo_name; // repo not used further
        let mut parts = rest.splitn(2, ' ');
        let name = match parts.next() {
            Some(n) if !n.is_empty() && kelowa_core::util::is_safe_token(n) => n.to_string(),
            _ => continue,
        };
        let version = parts
            .next()
            .and_then(|r| r.split_whitespace().next())
            .unwrap_or("")
            .to_string();
        // next line is the description (indented)
        let summary = lines
            .next_if(|l| l.starts_with(|c: char| c.is_whitespace()))
            .map(|l| l.trim().to_string())
            .unwrap_or_default();
        packages.push(PacmanPackage {
            name,
            version,
            summary,
        });
        if packages.len() >= limit {
            break;
        }
    }
    packages
}

fn parse_pacman_size(value: &str) -> Option<u64> {
    // Formats: "12.34 MiB", "1.00 GiB", "512.00 KiB"
    let mut parts = value.split_whitespace();
    let number: f64 = parts.next()?.parse().ok()?;
    let unit = parts.next()?.to_ascii_lowercase();
    let multiplier = match unit.as_str() {
        "b" => 1.0,
        "kib" => 1024.0,
        "mib" => 1024.0 * 1024.0,
        "gib" => 1024.0 * 1024.0 * 1024.0,
        "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        // pacman also uses non-IEC units sometimes
        "kb" => 1000.0,
        "mb" => 1_000_000.0,
        "gb" => 1_000_000_000.0,
        _ => return None,
    };
    Some((number * multiplier) as u64)
}

#[derive(Debug, Clone, Default)]
pub struct PacmanInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub url: Option<String>,
    pub installed_size: Option<u64>,
    pub download_size: Option<u64>,
    pub licenses: String,
    pub groups: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PacmanPackage {
    pub name: String,
    pub version: String,
    pub summary: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_package_names() {
        assert!(validate("firefox").is_ok());
        assert!(validate("lib32-glibc").is_ok());
        assert!(validate("linux-lts").is_ok());
        assert!(validate("--query").is_err());
        assert!(validate("pkg; rm -rf /").is_err());
    }

    #[test]
    fn parses_pacman_sizes() {
        assert_eq!(parse_pacman_size("12.34 MiB"), Some(12_939_427));
        assert_eq!(parse_pacman_size("1.00 GiB"), Some(1_073_741_824));
        assert_eq!(parse_pacman_size("512.00 KiB"), Some(524_288));
        assert_eq!(parse_pacman_size(""), None);
    }

    #[test]
    fn parses_search_output_correctly() {
        let text = "core/bash 5.2.015-1 (base)\n    The GNU Bourne Again shell\nextra/zsh 5.9-5\n    A very advanced and programmable command interpreter (shell) for UNIX\n";
        let results = parse_search_output(text, 50);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].name, "bash");
        assert_eq!(results[0].version, "5.2.015-1");
        assert_eq!(results[1].name, "zsh");
    }

    #[test]
    fn parses_updates_format() {
        // `pacman -Qu` output: "name current_ver -> new_ver"
        let line = "firefox 128.0-1 -> 129.0-1";
        let parts: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(parts[0], "firefox");
        assert_eq!(parts[1], "128.0-1");
        assert_eq!(parts[3], "129.0-1");
    }
}
