//! AppImage discovery catalog sourced from the public AppImage Vault index.
//!
//! The index contains release metadata and links; AppImage binaries are still
//! downloaded from their owning GitHub repository when the user installs one.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use kelowa_core::model::{AppEntry, Backend, IconRef};
use kelowa_core::{Error, Result};
use serde::Deserialize;

const CATALOG_URL: &str = concat!(
    "https://raw.githubusercontent.com/metalmike17/appimage-vault/main/",
    "appimagevault/data/catalog.json"
);
const MAX_CATALOG_SIZE: usize = 40 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
struct Catalog {
    generated: u64,
    #[serde(default)]
    apps: Vec<CatalogApp>,
}

#[derive(Debug, Clone, Deserialize)]
struct CatalogApp {
    id: String,
    name: String,
    #[serde(default)]
    owner: String,
    #[serde(default)]
    desc: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    stars: u64,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    license: Option<String>,
    #[serde(default)]
    homepage: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    app_icon: Option<String>,
    #[serde(default)]
    version: String,
    #[serde(default)]
    released: u64,
    #[serde(default)]
    release_url: String,
    #[serde(default)]
    asset: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    url: String,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    screenshots: Vec<String>,
    #[serde(default)]
    glibc: Option<String>,
    #[serde(default)]
    prerelease: bool,
}

/// Load a recently cached index, or refresh it. If the network is unavailable,
/// a valid stale cache is retained and returned.
pub fn fetch_catalog(cache_file: &Path, max_age: Duration) -> Result<Vec<AppEntry>> {
    let cached = read_cache(cache_file).ok();
    if let Some((_, entries, cached_at)) = cached.as_ref()
        && std::time::SystemTime::now()
            .duration_since(*cached_at)
            .unwrap_or_default()
            < max_age
    {
        return Ok(entries.clone());
    }

    let fetched = fetch_bytes();
    match fetched.and_then(|bytes| {
        let (generated, entries) = parse_catalog(&bytes)?;
        if let Some(parent) = cache_file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        let temporary = cache_file.with_extension(format!("tmp.{}", std::process::id()));
        std::fs::write(&temporary, bytes).map_err(|e| Error::io(&temporary, e))?;
        std::fs::rename(&temporary, cache_file).map_err(|e| Error::io(cache_file, e))?;
        Ok((generated, entries))
    }) {
        Ok((_, entries)) => Ok(entries),
        Err(error) => cached
            .map(|(_, entries, _)| entries)
            .ok_or_else(|| Error::Network(format!("AppImage catalog unavailable: {error}"))),
    }
}

fn read_cache(path: &Path) -> Result<(u64, Vec<AppEntry>, std::time::SystemTime)> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    let cached_at = std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .map_err(|e| Error::io(path, e))?;
    let (generated, entries) = parse_catalog(&bytes)?;
    Ok((generated, entries, cached_at))
}

fn fetch_bytes() -> Result<Vec<u8>> {
    let url = std::env::var("KELOWA_APPIMAGE_CATALOG_URL").unwrap_or_else(|_| CATALOG_URL.into());
    if !kelowa_core::util::is_safe_https_url(&url) {
        return Err(Error::UnsafePath(url));
    }
    let response = ureq::get(&url)
        .header("User-Agent", "Kelowa/0.1 (AppImage catalog)")
        .header("Accept", "application/json")
        .config()
        .timeout_global(Some(Duration::from_secs(45)))
        .build()
        .call()
        .map_err(|e| Error::Network(e.to_string()))?;
    let reader = response.into_body().into_reader();
    let mut bytes = Vec::new();
    reader
        .take((MAX_CATALOG_SIZE + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::Network(e.to_string()))?;
    if bytes.len() > MAX_CATALOG_SIZE {
        return Err(Error::Verification("AppImage catalog exceeds 40 MB".into()));
    }
    Ok(bytes)
}

fn parse_catalog(bytes: &[u8]) -> Result<(u64, Vec<AppEntry>)> {
    let catalog: Catalog = serde_json::from_slice(bytes)
        .map_err(|e| Error::Verification(format!("invalid AppImage catalog: {e}")))?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    if catalog.generated == 0
        || catalog.generated > now + 24 * 60 * 60
        || catalog.apps.len() > 100_000
    {
        return Err(Error::Verification(
            "invalid AppImage catalog metadata".into(),
        ));
    }
    let entries = catalog
        .apps
        .into_iter()
        .filter_map(to_entry)
        .collect::<Vec<_>>();
    if entries.is_empty() {
        return Err(Error::Verification(
            "AppImage catalog contains no usable entries".into(),
        ));
    }
    Ok((catalog.generated, entries))
}

fn to_entry(app: CatalogApp) -> Option<AppEntry> {
    let mut parts = app.id.split('/');
    let owner = parts.next()?.to_owned();
    let repo = parts.next()?.to_owned();
    if parts.next().is_some()
        || !safe_component(&owner)
        || !safe_component(&repo)
        || !app.owner.eq_ignore_ascii_case(&owner)
        || app.name.len() > 200
        || app.desc.len() > 5_000
        || app.version.len() > 200
        || app.asset.len() > 255
        || app.url.len() > 2_000
        || app.release_url.len() > 2_000
        || !app.asset.to_ascii_lowercase().ends_with(".appimage")
        || !app.url.to_ascii_lowercase().starts_with(
            &format!("https://github.com/{owner}/{repo}/releases/download/").to_ascii_lowercase(),
        )
        || !app.release_url.to_ascii_lowercase().starts_with(
            &format!("https://github.com/{owner}/{repo}/releases/").to_ascii_lowercase(),
        )
    {
        return None;
    }
    let mut entry = AppEntry::new(
        Backend::AppImage,
        app.id.clone(),
        github_app_id(&app.id),
        if app.name.trim().is_empty() {
            repo.to_owned()
        } else {
            app.name.trim().to_owned()
        },
    );
    entry.catalog_provider = Some("AppImage Vault".into());
    entry.summary = app.desc.chars().take(400).collect();
    entry.description = entry.summary.clone();
    entry.developer = if app.owner.trim().is_empty() {
        owner.to_owned()
    } else {
        app.owner
    };
    entry.license = app.license.unwrap_or_default();
    entry.version = app.version;
    entry.categories = if app.category.is_empty() {
        vec!["Other".into()]
    } else {
        vec![app.category]
    };
    entry.icon = app
        .app_icon
        .filter(|url| safe_image_url(url))
        .or_else(|| app.icon.filter(|url| safe_image_url(url)))
        .map(IconRef::Remote)
        .unwrap_or(IconRef::None);
    entry.package = app.id;
    entry.homepage = app
        .homepage
        .filter(|url| url.starts_with("https://"))
        .or_else(|| Some(format!("https://github.com/{owner}/{repo}")));
    entry.release_url = Some(app.release_url);
    entry.updated_at = Some(app.released);
    entry.size = Some(app.size);
    entry.stars = Some(app.stars);
    entry.downloads = Some(app.downloads);
    entry.download_url = Some(app.url);
    entry.sha256 = app
        .sha256
        .filter(|sha| sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit()));
    entry.architecture = Some("x86_64".into());
    entry.prerelease = app.prerelease;
    entry.screenshots = app
        .screenshots
        .into_iter()
        .filter(|url| safe_image_url(url))
        .take(3)
        .collect();
    if let Some(glibc) = app.glibc.filter(|value| !value.is_empty()) {
        entry.origin = Some(format!("Requires glibc {glibc}"));
    }
    Some(entry)
}

fn github_app_id(repository: &str) -> String {
    let mut escaped = String::new();
    for character in repository.to_ascii_lowercase().chars() {
        match character {
            '/' => escaped.push('.'),
            '_' => escaped.push_str("__"),
            '.' => escaped.push_str("_d"),
            other => escaped.push(other),
        }
    }
    format!("github.{escaped}")
}

fn safe_component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && value != "."
        && value != ".."
}

fn safe_image_url(value: &str) -> bool {
    let Some(host) = value
        .strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
    else {
        return false;
    };
    matches!(host, "avatars.githubusercontent.com" | "appimage.github.io")
}
