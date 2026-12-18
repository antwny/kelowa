//! PkgForge AnyLinux metadata. The published JSON is a catalog, not a binary feed.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use kelowa_core::model::{AppEntry, Backend, IconRef};
use kelowa_core::{Error, Result};
use serde_json::Value;

const CATALOG_URL: &str = "https://pkgforge-dev.github.io/Anylinux-Metadata/catalog.json";
const MAX_SIZE: usize = 8 * 1024 * 1024;

pub fn fetch_catalog(cache_file: &Path, max_age: Duration) -> Result<Vec<AppEntry>> {
    let cached = std::fs::read(cache_file)
        .ok()
        .and_then(|bytes| parse(&bytes).ok());
    let fresh = std::fs::metadata(cache_file)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.elapsed().ok())
        .is_some_and(|age| age < max_age);
    if fresh && let Some(entries) = cached.as_ref() {
        return Ok(entries.clone());
    }
    let fetched = (|| {
        let response = ureq::get(CATALOG_URL)
            .header("User-Agent", "Kelowa/0.1 (PkgForge catalog)")
            .config()
            .timeout_global(Some(Duration::from_secs(45)))
            .build()
            .call()
            .map_err(|error| Error::Network(error.to_string()))?;
        let mut bytes = Vec::new();
        response
            .into_body()
            .into_reader()
            .take((MAX_SIZE + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| Error::Network(error.to_string()))?;
        if bytes.len() > MAX_SIZE {
            return Err(Error::Verification("PkgForge catalog exceeds 8 MB".into()));
        }
        let entries = parse(&bytes)?;
        if let Some(parent) = cache_file.parent() {
            std::fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
        }
        let temporary = cache_file.with_extension(format!("tmp.{}", std::process::id()));
        std::fs::write(&temporary, bytes).map_err(|error| Error::io(&temporary, error))?;
        std::fs::rename(&temporary, cache_file).map_err(|error| Error::io(cache_file, error))?;
        Ok(entries)
    })();
    fetched.or_else(|error| cached.ok_or(error))
}

fn parse(bytes: &[u8]) -> Result<Vec<AppEntry>> {
    let root: Value = serde_json::from_slice(bytes)
        .map_err(|error| Error::Verification(format!("invalid PkgForge JSON: {error}")))?;
    if root["version"].as_str() != Some("1.0.0") {
        return Err(Error::Verification(
            "unsupported PkgForge catalog version".into(),
        ));
    }
    let apps = root["apps"]
        .as_object()
        .ok_or_else(|| Error::Verification("PkgForge catalog has no apps".into()))?;
    if apps.is_empty() || apps.len() > 10_000 {
        return Err(Error::Verification("invalid PkgForge catalog size".into()));
    }
    let entries: Vec<_> = apps
        .iter()
        .filter_map(|(slug, app)| to_entry(slug, app))
        .collect();
    if entries.is_empty() {
        return Err(Error::Verification(
            "PkgForge catalog has no usable apps".into(),
        ));
    }
    Ok(entries)
}

fn to_entry(slug: &str, app: &Value) -> Option<AppEntry> {
    if !slug
        .chars()
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        return None;
    }
    let source = &app["releaseSource"];
    if source["type"].as_str()? != "github" {
        return None;
    }
    let repo = source["repository"].as_str()?;
    let (owner, name) = repo.split_once('/')?;
    let safe = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && part
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    };
    if !safe(owner) || !safe(name) {
        return None;
    }
    let metadata = &app["appstream"]["metadata"];
    let app_name = metadata["name"].as_str()?;
    if app_name.is_empty() || app_name.len() > 200 {
        return None;
    }
    let summary = metadata["summary"].as_str().unwrap_or_default();
    let github_id = format!(
        "github.{}",
        repo.to_ascii_lowercase()
            .replace('_', "__")
            .replace('.', "_d")
            .replace('/', ".")
    );
    let mut entry = AppEntry::new(Backend::AppImage, repo, github_id, app_name);
    entry.key = format!("appimage:pkgforge:{slug}");
    entry.catalog_provider = Some("PkgForge AnyLinux".into());
    entry.canonical_app_id = metadata["id"].as_str().map(str::to_owned);
    entry.origin = Some(
        match app["origin"]["type"].as_str() {
            Some("upstream") => "Official",
            _ => "Third-party",
        }
        .into(),
    );
    entry.summary = summary.chars().take(400).collect();
    entry.description = metadata["description"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| {
            block["content"].as_array().map(|parts| {
                parts
                    .iter()
                    .filter_map(|part| part["value"].as_str())
                    .collect::<Vec<_>>()
                    .join("")
            })
        })
        .take(12)
        .collect::<Vec<_>>()
        .join("\n\n");
    entry.developer = metadata["developer"]["name"]
        .as_str()
        .unwrap_or_default()
        .into();
    entry.license = metadata["projectLicense"]
        .as_str()
        .unwrap_or_default()
        .into();
    entry.categories = metadata["categories"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|value| value.as_str().map(str::to_owned))
        .take(20)
        .collect();
    entry.homepage = metadata["homepage"]
        .as_str()
        .filter(|url| kelowa_core::util::is_safe_https_url(url))
        .map(str::to_owned);
    entry.icon = app["appstream"]["media"]["icon"]
        .as_str()
        .filter(|url| kelowa_core::util::is_safe_https_url(url))
        .map(|url| IconRef::Remote(url.into()))
        .unwrap_or_default();
    entry.screenshots = app["appstream"]["media"]["screenshots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["source"].as_str())
        .filter(|url| kelowa_core::util::is_safe_https_url(url))
        .take(5)
        .map(str::to_owned)
        .collect();
    entry.release_url = Some(format!("https://github.com/{repo}/releases"));
    entry.asset_pattern = app["assets"][std::env::consts::ARCH]
        .as_str()
        .map(str::to_owned);
    entry.architecture = Some(std::env::consts::ARCH.into());
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn imports_github_manifest_and_preserves_source() {
        let json = br#"{"version":"1.0.0","apps":{"sample":{"appstream":{"metadata":{"id":"org.example.Sample","name":"Sample","summary":"A sample app","developer":{"name":"Example"},"projectLicense":"MIT","categories":["Utility"],"homepage":"https://example.org"},"media":{"icon":"https://example.org/icon.png","screenshots":[]}},"origin":{"type":"third-party"},"releaseSource":{"type":"github","repository":"example/sample-appimage"},"assets":{"x86_64":"Sample*.AppImage"}}}}"#;
        let entries = parse(json).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].package, "example/sample-appimage");
        assert_eq!(
            entries[0].canonical_app_id.as_deref(),
            Some("org.example.Sample")
        );
        assert_eq!(entries[0].origin.as_deref(), Some("Third-party"));
    }
}
