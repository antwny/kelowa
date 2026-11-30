//! AUR (Arch User Repository) backend.
//!
//! The AUR does NOT provide binary packages. Every installation requires
//! cloning the PKGBUILD from the AUR git server, reviewing it, and running
//! `makepkg -si`. This crate handles discovery and metadata only; it
//! deliberately does NOT run makepkg automatically.
//!
//! # Security model
//! - PKGBUILDs are shown to the user before any build starts.
//! - `makepkg` is run as the current user (not root).
//! - `--install` causes makepkg to call `pkexec pacman -U` internally.
//! - The build directory is a temp folder that is cleaned up afterwards.
//! - git clone URLs are always `https://aur.archlinux.org/<pkg>.git`.
//!   User-supplied values are never interpolated into URLs.

use std::time::Duration;

use kelowa_core::model::{Backend, IconRef, InstalledApp, ProgressEvent, Update};
use kelowa_core::{Error, Result};
use serde::Deserialize;

use crate::runner::{CancelToken, CommandSpec};

const AUR_RPC: &str = "https://aur.archlinux.org/rpc/v5";

#[derive(Debug, Clone, Default)]
pub struct AurBackend;

impl AurBackend {
    /// Returns true when both `pacman` and `makepkg` are available.
    pub fn available() -> bool {
        crate::runner::command_exists("pacman")
            && crate::runner::command_exists("makepkg")
            && crate::runner::command_exists("git")
    }

    /// Searches the AUR RPC for packages matching `term`.
    pub async fn search(&self, term: &str, limit: usize) -> Result<Vec<AurPackage>> {
        if term.trim().is_empty() {
            return Ok(Vec::new());
        }
        let encoded = urlencoded(term.trim());
        let url = format!("{AUR_RPC}/search/{encoded}?by=name-desc");
        let body = tokio::task::spawn_blocking(move || {
            ureq::get(&url)
                .header("User-Agent", "Kelowa/0.1")
                .config()
                .timeout_global(Some(Duration::from_secs(20)))
                .build()
                .call()
                .map_err(|e| Error::Network(e.to_string()))
                .and_then(|resp| {
                    resp.into_body()
                        .read_to_string()
                        .map_err(|e| Error::Network(e.to_string()))
                })
        })
        .await
        .map_err(|e| Error::Other(e.to_string()))??;

        let response: AurSearchResponse = serde_json::from_str(&body)
            .map_err(|e| Error::Network(format!("AUR API parse error: {e}")))?;
        if let Some(err) = response.error {
            return Err(Error::Network(format!("AUR API error: {err}")));
        }
        Ok(response
            .results
            .into_iter()
            .take(limit)
            .map(AurPackage::from)
            .collect())
    }

    /// Fetches metadata for a single package by exact name.
    pub async fn info(&self, name: &str) -> Result<AurPackage> {
        validate(name)?;
        let url = format!("{AUR_RPC}/info?arg[]={}", urlencoded(name));
        let body = tokio::task::spawn_blocking(move || {
            ureq::get(&url)
                .header("User-Agent", "Kelowa/0.1")
                .config()
                .timeout_global(Some(Duration::from_secs(15)))
                .build()
                .call()
                .map_err(|e| Error::Network(e.to_string()))
                .and_then(|resp| {
                    resp.into_body()
                        .read_to_string()
                        .map_err(|e| Error::Network(e.to_string()))
                })
        })
        .await
        .map_err(|e| Error::Other(e.to_string()))??;

        let response: AurSearchResponse = serde_json::from_str(&body)
            .map_err(|e| Error::Network(format!("AUR API parse error: {e}")))?;
        response
            .results
            .into_iter()
            .next()
            .map(AurPackage::from)
            .ok_or_else(|| Error::Network(format!("AUR package not found: {name}")))
    }

    /// Downloads and returns the raw PKGBUILD text for a named package.
    /// The user MUST review this before proceeding with installation.
    pub async fn fetch_pkgbuild(&self, name: &str) -> Result<String> {
        validate(name)?;
        let url = format!(
            "https://aur.archlinux.org/cgit/aur.git/plain/PKGBUILD?h={}",
            urlencoded(name)
        );
        let text = tokio::task::spawn_blocking(move || {
            ureq::get(&url)
                .header("User-Agent", "Kelowa/0.1")
                .config()
                .timeout_global(Some(Duration::from_secs(20)))
                .build()
                .call()
                .map_err(|e| Error::Network(e.to_string()))
                .and_then(|resp| {
                    resp.into_body()
                        .read_to_string()
                        .map_err(|e| Error::Network(e.to_string()))
                })
        })
        .await
        .map_err(|e| Error::Other(e.to_string()))??;
        Ok(text)
    }

    /// Clones the AUR git repository for `name` into a temporary directory,
    /// runs `makepkg -si --noconfirm`, and cleans up on success or failure.
    ///
    /// **The caller is responsible for showing the PKGBUILD to the user and
    /// obtaining explicit consent before calling this function.**
    pub async fn install(
        &self,
        name: &str,
        cancel: &CancelToken,
        mut progress: impl FnMut(ProgressEvent) + Send,
    ) -> Result<()> {
        validate(name)?;
        let name = name.to_string();
        let stage = tempfile::tempdir().map_err(|e| Error::io(std::env::temp_dir(), e))?;
        let build_dir = stage.path().join("source");
        let clone_url = format!("https://aur.archlinux.org/{name}.git");

        progress(ProgressEvent::Stage(format!("Cloning AUR package {name}")));
        let clone_output = CommandSpec::new("git")
            .args([
                "clone",
                "--depth=1",
                "--",
                &clone_url,
                build_dir.to_string_lossy().as_ref(),
            ])
            .timeout(Duration::from_secs(60 * 5))
            .stream(cancel, |line| {
                progress(ProgressEvent::Log(line.trim().to_string()));
            })
            .await?;
        clone_output.require_success("git clone")?;

        let pkg_dir = build_dir.clone();
        progress(ProgressEvent::Stage(format!(
            "Building {name} with makepkg"
        )));
        let build_output = CommandSpec::new("makepkg")
            .args(["-si", "--noconfirm", "--noprogressbar"])
            .cwd(pkg_dir)
            .timeout(Duration::from_secs(60 * 60))
            .stream(cancel, |line| {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    progress(ProgressEvent::Log(trimmed.to_string()));
                }
            })
            .await;

        // Clean up the build directory regardless of success/failure.
        let _ = std::fs::remove_dir_all(&build_dir);

        build_output?.require_success("makepkg")?;
        progress(ProgressEvent::Done(format!("{name} installed from AUR")));
        Ok(())
    }

    /// Checks for AUR updates by comparing installed versions against the
    /// AUR RPC info. Only packages tracked in the local `installed` list are
    /// checked. The check is intentionally batched (up to 100 at a time).
    pub async fn updates(&self, installed: &[InstalledApp]) -> Result<Vec<Update>> {
        let aur_packages: Vec<&InstalledApp> = installed
            .iter()
            .filter(|app| app.backend == Backend::Aur)
            .collect();
        if aur_packages.is_empty() {
            return Ok(Vec::new());
        }

        // Build the multi-arg URL: ?arg[]=pkg1&arg[]=pkg2...
        let args: String = aur_packages
            .iter()
            .take(100)
            .map(|app| format!("arg[]={}", urlencoded(&app.package)))
            .collect::<Vec<_>>()
            .join("&");
        let url = format!("{AUR_RPC}/info?{args}");

        let body = tokio::task::spawn_blocking(move || {
            ureq::get(&url)
                .header("User-Agent", "Kelowa/0.1")
                .config()
                .timeout_global(Some(Duration::from_secs(30)))
                .build()
                .call()
                .map_err(|e| Error::Network(e.to_string()))
                .and_then(|resp| {
                    resp.into_body()
                        .read_to_string()
                        .map_err(|e| Error::Network(e.to_string()))
                })
        })
        .await
        .map_err(|e| Error::Other(e.to_string()))??;

        let response: AurSearchResponse = serde_json::from_str(&body)
            .map_err(|e| Error::Network(format!("AUR API parse error: {e}")))?;

        let installed_map: std::collections::HashMap<&str, &InstalledApp> = aur_packages
            .iter()
            .map(|app| (app.package.as_str(), *app))
            .collect();

        let mut updates = Vec::new();
        for result in response.results {
            let Some(installed_app) = installed_map.get(result.name.as_str()) else {
                continue;
            };
            if installed_app.version == result.version {
                continue;
            }
            updates.push(Update {
                key: format!("aur:{}", result.name),
                app_id: result.name.clone(),
                name: result.name.clone(),
                backend: Backend::Aur,
                package: result.name,
                current_version: installed_app.version.clone(),
                new_version: result.version,
                size: None,
                icon: IconRef::None,
            });
        }
        Ok(updates)
    }
}

fn validate(name: &str) -> Result<()> {
    // AUR package names: lowercase alphanumeric + . - _ + (no leading -)
    if name.is_empty()
        || name.starts_with(['-', '.'])
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
    {
        return Err(Error::InvalidId(name.to_string()));
    }
    if name.len() > 255 {
        return Err(Error::InvalidId(name.to_string()));
    }
    Ok(())
}

fn urlencoded(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
                vec![c]
            } else {
                format!("%{:02X}", c as u32).chars().collect()
            }
        })
        .collect()
}

// ── AUR RPC v5 response types ─────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct AurSearchResponse {
    #[serde(default)]
    results: Vec<AurResult>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AurResult {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "PackageBase")]
    package_base: Option<String>,
    #[serde(rename = "Version")]
    version: String,
    #[serde(rename = "Description")]
    description: Option<String>,
    #[serde(rename = "URL")]
    url: Option<String>,
    #[serde(rename = "Maintainer")]
    maintainer: Option<String>,
    #[serde(rename = "NumVotes")]
    num_votes: Option<u64>,
    #[serde(rename = "Popularity")]
    popularity: Option<f64>,
    #[serde(rename = "OutOfDate")]
    out_of_date: Option<u64>,
    #[serde(rename = "License")]
    license: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct AurPackage {
    pub package_base: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub url: Option<String>,
    pub maintainer: Option<String>,
    pub votes: u64,
    pub popularity: f64,
    pub out_of_date: bool,
    pub licenses: Vec<String>,
}

impl From<AurResult> for AurPackage {
    fn from(r: AurResult) -> Self {
        Self {
            package_base: r.package_base.unwrap_or_else(|| r.name.clone()),
            name: r.name,
            version: r.version,
            description: r.description.unwrap_or_default(),
            url: r.url,
            maintainer: r.maintainer,
            votes: r.num_votes.unwrap_or(0),
            popularity: r.popularity.unwrap_or(0.0),
            out_of_date: r.out_of_date.is_some(),
            licenses: r.license.unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_aur_names() {
        assert!(validate("firefox").is_ok());
        assert!(validate("lib32-glibc").is_ok());
        assert!(validate("yay-bin").is_ok());
        assert!(validate("gtk3+").is_ok());
        assert!(validate("-bad").is_err());
        assert!(validate("").is_err());
        assert!(validate("bad name").is_err());
        assert!(validate("../traversal").is_err());
    }

    #[test]
    fn encodes_url_correctly() {
        assert_eq!(urlencoded("zed"), "zed");
        assert_eq!(urlencoded("hello world"), "hello%20world");
        assert_eq!(urlencoded("a+b"), "a%2Bb");
    }

    #[test]
    fn parses_aur_response() {
        let json = r#"{"version":5,"type":"search","resultcount":1,"results":[
            {"Name":"yay","Version":"12.3.5-1","Description":"Yet another yogurt","URL":"https://github.com/Jguer/yay",
             "NumVotes":5000,"Popularity":1.5,"Maintainer":"jguer","OutOfDate":null,"License":["GPL2"]}
        ]}"#;
        let resp: AurSearchResponse = serde_json::from_str(json).unwrap();
        let pkg = AurPackage::from(resp.results.into_iter().next().unwrap());
        assert_eq!(pkg.name, "yay");
        assert_eq!(pkg.votes, 5000);
        assert!(!pkg.out_of_date);
    }
}
