//! Flatpak backend. Talks to `flatpak` with argv-separated commands and
//! parses its machine-readable column output.

use std::collections::HashMap;
use std::time::Duration;

use kelowa_core::model::{Backend, IconRef, InstalledApp, ProgressEvent, Update};
use kelowa_core::{Error, Result};

use crate::runner::{CancelToken, CommandSpec, parse_percent};

#[derive(Debug, Clone)]
pub struct FlatpakBackend {
    pub remote: String,
}

impl FlatpakBackend {
    pub fn new(remote: impl Into<String>) -> Self {
        Self {
            remote: remote.into(),
        }
    }

    pub fn available() -> bool {
        crate::runner::command_exists("flatpak")
    }

    pub async fn version(&self) -> Result<String> {
        let output = CommandSpec::new("flatpak")
            .arg("--version")
            .timeout(Duration::from_secs(10))
            .output()
            .await?;
        Ok(output.stdout.trim().to_string())
    }

    /// Reads current remote metadata for one app without changing its
    /// installation. Flatpak's Download Size and License fields are the
    /// authoritative values for a remote app when AppStream omits them.
    pub async fn remote_metadata(&self, app_id: &str) -> Result<(Option<u64>, Option<String>)> {
        validate_id(app_id)?;
        validate_id(&self.remote)?;
        let mut last_error = None;
        for scope in ["--user", "--system"] {
            let output = CommandSpec::new("flatpak")
                .args(["remote-info", scope, &self.remote, app_id])
                .timeout(Duration::from_secs(25))
                .output()
                .await?;
            if !output.success() {
                last_error = Some(output.stderr);
                continue;
            }
            let mut size = None;
            let mut license = None;
            for line in output.stdout.lines() {
                if let Some(value) = line.trim().strip_prefix("Download Size:") {
                    size = parse_flatpak_size(value.trim());
                } else if let Some(value) = line.trim().strip_prefix("License:") {
                    let value = value.trim();
                    if !value.is_empty() {
                        license = Some(value.to_string());
                    }
                }
            }
            return Ok((size, license));
        }
        Err(kelowa_core::Error::Other(last_error.unwrap_or_else(|| {
            "Flatpak remote metadata is unavailable".into()
        })))
    }

    pub async fn installed(&self) -> Result<Vec<InstalledApp>> {
        let output = CommandSpec::new("flatpak")
            .args([
                "list",
                "--app",
                "--columns=application,name,version,branch,origin,installation,size",
            ])
            .timeout(Duration::from_secs(30))
            .output()
            .await?
            .require_success("flatpak")?;
        let mut apps = Vec::new();
        for line in output.stdout.lines() {
            let columns: Vec<&str> = line.split('\t').collect();
            if columns.len() < 2 || columns[0].is_empty() {
                continue;
            }
            let app_id = columns[0].to_string();
            let scope = columns.get(5).copied().unwrap_or("system").trim();
            let scope = if scope.is_empty() { "system" } else { scope };
            apps.push(InstalledApp {
                key: format!("flatpak:{scope}:{app_id}"),
                app_id: app_id.clone(),
                name: columns.get(1).unwrap_or(&"").to_string(),
                version: columns.get(2).unwrap_or(&"").to_string(),
                backend: Backend::Flatpak,
                scope: Some(scope.to_string()),
                package: app_id,
                size: columns.get(6).and_then(|s| parse_flatpak_size(s)),
                icon: IconRef::None,
                summary: String::new(),
                installed_at: None,
            });
        }
        Ok(apps)
    }

    pub async fn updates(&self) -> Result<Vec<Update>> {
        let installed = self.installed().await?;
        let mut by_scope: HashMap<String, HashMap<String, InstalledApp>> = HashMap::new();
        for app in installed {
            let scope = app.scope.clone().unwrap_or_else(|| "system".into());
            by_scope
                .entry(scope)
                .or_default()
                .insert(app.app_id.clone(), app);
        }
        let mut updates = Vec::new();
        for (scope, apps) in by_scope {
            let output = CommandSpec::new("flatpak")
                .args([
                    "remote-ls",
                    &scope_arg(&scope)?,
                    "--updates",
                    "--app",
                    "--columns=application,version,branch,origin,download-size",
                ])
                .timeout(Duration::from_secs(60))
                .output()
                .await?
                .require_success("flatpak remote-ls --updates")?;
            for line in output.stdout.lines() {
                let columns: Vec<&str> = line.split('\t').collect();
                if columns.len() < 2 || columns[0].is_empty() {
                    continue;
                }
                let app_id = columns[0].to_string();
                let Some(current) = apps.get(&app_id) else {
                    continue;
                };
                let new_version = columns[1].to_string();
                if current.version == new_version {
                    continue;
                }
                updates.push(Update {
                    key: format!("flatpak:{scope}:{app_id}"),
                    app_id: app_id.clone(),
                    name: current.name.clone(),
                    backend: Backend::Flatpak,
                    scope: Some(scope.clone()),
                    package: app_id.clone(),
                    current_version: current.version.clone(),
                    new_version: new_version.clone(),
                    size: columns.get(4).and_then(|value| parse_flatpak_size(value)),
                    icon: IconRef::None,
                    github_release: None,
                    github_asset_name: None,
                });
            }
        }
        Ok(updates)
    }

    pub async fn remotes(&self) -> Result<Vec<FlatpakRemote>> {
        let output = CommandSpec::new("flatpak")
            .args(["remotes", "--columns=name,title,url,options"])
            .timeout(Duration::from_secs(15))
            .output()
            .await?
            .require_success("flatpak")?;
        let mut seen = std::collections::BTreeMap::new();
        for line in output.stdout.lines() {
            let columns: Vec<&str> = line.split('\t').collect();
            if columns.is_empty() || columns[0].is_empty() {
                continue;
            }
            let name = columns[0].to_string();
            // A remote can exist in both the user and system installations.
            // Keep both records; the UI must show their separate scopes.
            let options = columns.get(3).unwrap_or(&"").to_string();
            let scope = options.split(',').next().unwrap_or("");
            seen.entry((name.clone(), scope.to_string()))
                .or_insert(FlatpakRemote {
                    name,
                    title: columns.get(1).unwrap_or(&"").to_string(),
                    url: columns.get(2).unwrap_or(&"").to_string(),
                    options,
                });
        }
        Ok(seen.into_values().collect())
    }

    /// Adds the official Flathub remote to the current user's installation.
    /// This does not require administrator privileges and is safe to repeat.
    pub async fn ensure_flathub_user_remote(&self) -> Result<()> {
        let existing = CommandSpec::new("flatpak")
            .args(["remotes", "--user", "--columns=name"])
            .timeout(Duration::from_secs(15))
            .output()
            .await?
            .require_success("flatpak remotes")?;
        if existing.stdout.lines().any(|name| name.trim() == "flathub") {
            return Ok(());
        }
        CommandSpec::new("flatpak")
            .args([
                "remote-add",
                "--user",
                "--if-not-exists",
                "flathub",
                "https://dl.flathub.org/repo/flathub.flatpakrepo",
            ])
            .timeout(Duration::from_secs(60))
            .output()
            .await?
            .require_success("flatpak remote-add")?;
        Ok(())
    }

    /// Installs an app from the configured remote. Flatpak itself requests
    /// authorization through Polkit when a system installation is used.
    pub async fn install(
        &self,
        app_id: &str,
        origin: Option<&str>,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        validate_id(app_id)?;
        let remote = origin.unwrap_or(&self.remote);
        validate_id(remote)?;
        // The same remote is commonly configured in both installations.
        // Flatpak cannot choose between them in noninteractive mode. Prefer
        // the user's installation, which also avoids an unnecessary Polkit
        // prompt; otherwise use the system installation explicitly.
        let user_remotes = CommandSpec::new("flatpak")
            .args(["remotes", "--user", "--columns=name"])
            .timeout(Duration::from_secs(15))
            .output()
            .await?;
        let scope = if user_remotes
            .stdout
            .lines()
            .any(|name| name.trim() == remote)
        {
            "--user"
        } else {
            "--system"
        };
        progress(ProgressEvent::Stage(format!("Installing {app_id}")));
        let output = CommandSpec::new("flatpak")
            .args(["install", scope, "-y", remote, app_id])
            .timeout(Duration::from_secs(60 * 30))
            .stream(cancel, |line| {
                if let Some(fraction) = parse_percent(line) {
                    progress(ProgressEvent::Fraction(fraction, line.trim().to_string()));
                } else {
                    progress(ProgressEvent::Log(line.trim().to_string()));
                }
            })
            .await?;
        output.require_success("flatpak install")?;
        progress(ProgressEvent::Done(format!("{app_id} installed")));
        Ok(())
    }

    /// Installs a locally downloaded Flatpak bundle or ref through Flatpak's
    /// own verifier and package manager.
    pub async fn install_local(
        &self,
        path: &std::path::Path,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        let text = path.to_string_lossy().to_string();
        let lower = text.to_ascii_lowercase();
        if !path.is_absolute()
            || !(lower.ends_with(".flatpak") || lower.ends_with(".flatpakref"))
            || !path.is_file()
        {
            return Err(Error::UnsafePath(text));
        }
        progress(ProgressEvent::Stage(format!(
            "Installing {}",
            path.display()
        )));
        let output = CommandSpec::new("flatpak")
            .args(["install", "--user", "-y", "--", &text])
            .timeout(Duration::from_secs(60 * 30))
            .stream(cancel, |line| {
                if let Some(fraction) = parse_percent(line) {
                    progress(ProgressEvent::Fraction(fraction, line.trim().to_string()));
                } else {
                    progress(ProgressEvent::Log(line.trim().to_string()));
                }
            })
            .await?;
        output.require_success("flatpak install")?;
        progress(ProgressEvent::Done("Package installed".into()));
        Ok(())
    }

    pub async fn uninstall(
        &self,
        app_id: &str,
        scope: Option<&str>,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        validate_id(app_id)?;
        let scope = scope.map(scope_arg).transpose()?;
        progress(ProgressEvent::Stage(format!("Removing {app_id}")));
        let mut command = CommandSpec::new("flatpak").arg("uninstall");
        if let Some(scope) = scope {
            command = command.arg(scope);
        }
        let output = command
            .args(["--noninteractive", "-y", app_id])
            .timeout(Duration::from_secs(60 * 10))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        output.require_success("flatpak uninstall")?;
        progress(ProgressEvent::Done(format!("{app_id} removed")));
        Ok(())
    }

    pub async fn update(
        &self,
        app_id: &str,
        scope: Option<&str>,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        validate_id(app_id)?;
        let scope = scope.map(scope_arg).transpose()?;
        progress(ProgressEvent::Stage(format!("Updating {app_id}")));
        let mut command = CommandSpec::new("flatpak").arg("update");
        if let Some(scope) = scope {
            command = command.arg(scope);
        }
        let output = command
            .args(["--noninteractive", "-y", app_id])
            .timeout(Duration::from_secs(60 * 30))
            .stream(cancel, |line| {
                if let Some(fraction) = parse_percent(line) {
                    progress(ProgressEvent::Fraction(fraction, line.trim().to_string()));
                } else {
                    progress(ProgressEvent::Log(line.trim().to_string()));
                }
            })
            .await?;
        output.require_success("flatpak update")?;
        progress(ProgressEvent::Done(format!("{app_id} updated")));
        Ok(())
    }

    pub async fn update_all(
        &self,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        progress(ProgressEvent::Stage("Updating Flatpak applications".into()));
        let output = CommandSpec::new("flatpak")
            .args(["update", "--noninteractive", "-y"])
            .timeout(Duration::from_secs(60 * 60))
            .stream(cancel, |line| {
                if let Some(fraction) = parse_percent(line) {
                    progress(ProgressEvent::Fraction(fraction, line.trim().to_string()));
                } else {
                    progress(ProgressEvent::Log(line.trim().to_string()));
                }
            })
            .await?;
        output.require_success("flatpak update")?;
        progress(ProgressEvent::Done("Flatpak updates installed".into()));
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlatpakRemote {
    pub name: String,
    pub title: String,
    pub url: String,
    pub options: String,
}

fn validate_id(id: &str) -> Result<()> {
    if kelowa_core::util::is_safe_token(id) && id.len() <= 255 {
        Ok(())
    } else {
        Err(Error::InvalidId(id.to_string()))
    }
}

fn scope_arg(scope: &str) -> Result<String> {
    match scope {
        "user" => Ok("--user".into()),
        "system" => Ok("--system".into()),
        name if !name.is_empty()
            && name.len() <= 100
            && name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_')) =>
        {
            Ok(format!("--installation={name}"))
        }
        _ => Err(Error::InvalidId(scope.into())),
    }
}

/// Flatpak prints sizes such as `26.9 MB`, sometimes with a narrow
/// non-breaking space that becomes `?` in C locale output.
pub fn parse_flatpak_size(value: &str) -> Option<u64> {
    let cleaned: String = value
        .chars()
        .map(|c| {
            if c.is_ascii_digit() || c == '.' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let number: f64 = cleaned.split_whitespace().next()?.parse().ok()?;
    let unit_start = value.find(|c: char| c.is_ascii_alphabetic())?;
    let unit: String = value[unit_start..]
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect::<String>()
        .to_ascii_lowercase();
    let multiplier = match unit.as_str() {
        "b" | "byte" | "bytes" => 1.0,
        "kb" | "kib" => 1000.0,
        "mb" | "mib" => 1_000_000.0,
        "gb" | "gib" => 1_000_000_000.0,
        "tb" | "tib" => 1_000_000_000_000.0,
        _ => return None,
    };
    Some((number * multiplier) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_flatpak_size("26.9?MB"), Some(26_900_000));
        assert_eq!(parse_flatpak_size("1.2 GB"), Some(1_200_000_000));
        assert_eq!(parse_flatpak_size("512 kB"), Some(512_000));
        assert_eq!(parse_flatpak_size(""), None);
    }

    #[test]
    fn rejects_unsafe_ids() {
        assert!(validate_id("org.mozilla.firefox").is_ok());
        assert!(validate_id("--user").is_err());
        assert!(validate_id("a b").is_err());
    }
}
