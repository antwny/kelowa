//! Icon resolution and caching.
//!
//! Icons are looked up in this order:
//! 1. the local cache,
//! 2. the icon themes exported by installed packages and Flatpaks,
//! 3. the remote URL declared by the catalog (downloaded once).

use std::path::{Path, PathBuf};
use std::time::Duration;

use kelowa_core::model::{AppEntry, IconRef};
use kelowa_core::{Error, Result};

/// Returns an already-cached icon file for the entry, without network access.
pub fn icon_path_for(cache_dir: &Path, entry: &AppEntry) -> Option<PathBuf> {
    if let IconRef::Local(path) = &entry.icon {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    // The filename must agree with the downloaded bytes. Older Kelowa builds
    // wrote every remote icon as `.png`, including SVGs, which some image
    // loaders consequently rendered as an empty placeholder.
    for extension in ["png", "svg", "webp", "jpg", "jpeg"] {
        let cached = cache_dir.join(format!("{}.{}", entry.icon_cache_key(), extension));
        if cached_icon_is_valid(&cached) {
            return Some(cached);
        }
    }
    system_icon(&entry.app_id)
}

/// Downloads the remote icon into the cache, or returns the local one.
///
/// The operation is idempotent: an existing cache file wins.
pub fn cache_icon(cache_dir: &Path, entry: &AppEntry) -> Result<PathBuf> {
    if let Some(path) = icon_path_for(cache_dir, entry) {
        return Ok(path);
    }
    let IconRef::Remote(url) = &entry.icon else {
        return Err(Error::Unsupported("no remote icon".into()));
    };
    if !kelowa_core::util::is_safe_https_url(url) {
        return Err(Error::UnsafePath(url.clone()));
    }
    std::fs::create_dir_all(cache_dir).map_err(|e| Error::io(cache_dir, e))?;
    let response = ureq::get(url)
        .header("User-Agent", "Kelowa/0.1")
        .config()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .call()
        .map_err(|e| Error::Network(e.to_string()))?;
    let mut body = response.into_body();
    let bytes = body
        .read_to_vec()
        .map_err(|e| Error::Network(e.to_string()))?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(Error::Verification("icon is larger than 4 MB".into()));
    }
    if bytes.len() < 8 || !looks_like_image(&bytes) {
        return Err(Error::Verification("icon is not a valid image".into()));
    }
    let extension = image_extension(&bytes).ok_or_else(|| {
        Error::Verification("icon format is not supported by the image renderer".into())
    })?;
    let dest = cache_dir.join(format!("{}.{}", entry.icon_cache_key(), extension));
    let tmp = dest.with_extension(format!("tmp.{}", std::process::id()));
    std::fs::write(&tmp, &bytes).map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, &dest).map_err(|e| Error::io(&dest, e))?;
    Ok(dest)
}

/// Cache a bounded number of HTTPS AppStream screenshots for one entry.
/// Failures are deliberately per-image: metadata often contains an obsolete
/// mirror alongside valid screenshots, and a bad mirror should not make the
/// application detail page unusable.
pub fn cache_screenshots(cache_dir: &Path, entry: &AppEntry, limit: usize) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(cache_dir).map_err(|e| Error::io(cache_dir, e))?;
    let mut cached = Vec::new();
    for (index, url) in entry.screenshots.iter().take(limit).enumerate() {
        if !kelowa_core::util::is_safe_https_url(url) {
            continue;
        }
        let stem = format!("{}-{index}", entry.icon_cache_key());
        if let Some(path) = ["png", "jpg", "webp", "svg"]
            .into_iter()
            .map(|extension| cache_dir.join(format!("{stem}.{extension}")))
            .find(|path| cached_icon_is_valid(path))
        {
            cached.push(path);
            continue;
        }
        let response = match ureq::get(url)
            .header("User-Agent", "Kelowa/0.1")
            .config()
            .timeout_global(Some(Duration::from_secs(25)))
            .build()
            .call()
        {
            Ok(response) => response,
            Err(_) => continue,
        };
        let bytes = match response.into_body().read_to_vec() {
            Ok(bytes) if bytes.len() <= 12 * 1024 * 1024 => bytes,
            _ => continue,
        };
        let Some(extension) = image_extension(&bytes) else {
            continue;
        };
        let path = cache_dir.join(format!("{stem}.{extension}"));
        let temporary = path.with_extension(format!("tmp.{}", std::process::id()));
        if std::fs::write(&temporary, &bytes).is_ok() && std::fs::rename(&temporary, &path).is_ok()
        {
            cached.push(path);
        } else {
            let _ = std::fs::remove_file(&temporary);
        }
    }
    Ok(cached)
}

/// Checks that a cache file's bytes actually match the format its extension
/// advertises. This discards stale entries written by older builds that saved
/// SVG payloads under a `.png` name.
fn cached_icon_is_valid(path: &Path) -> bool {
    use std::io::Read as _;

    let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 512];
    let Ok(read) = file.read(&mut head) else {
        return false;
    };
    let head = &head[..read];
    match extension.to_ascii_lowercase().as_str() {
        "png" => head.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => head.starts_with(b"\xff\xd8\xff"),
        "webp" => head.starts_with(b"RIFF") && head.len() > 12 && &head[8..12] == b"WEBP",
        "svg" => {
            let text = String::from_utf8_lossy(head);
            let text = text.trim_start_matches('\u{feff}').trim_start();
            text.starts_with("<svg") || text.starts_with("<?xml") || text.contains("<svg")
        }
        _ => false,
    }
}

fn looks_like_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"<svg")
        || (bytes.starts_with(b"RIFF") && bytes.len() > 12 && &bytes[8..12] == b"WEBP")
}

fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if bytes.starts_with(b"RIFF") && bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") {
        Some("svg")
    } else {
        None
    }
}

/// Looks for an icon with the application id in the XDG icon themes and the
/// Flatpak export directories.
pub fn system_icon(app_id: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let mut roots: Vec<PathBuf> = vec![
        PathBuf::from("/var/lib/flatpak/exports/share/icons"),
        PathBuf::from("/usr/share/icons"),
        PathBuf::from("/usr/share/pixmaps"),
        home.join(".local/share/flatpak/exports/share/icons"),
        home.join(".local/share/icons"),
        home.join(".icons"),
    ];
    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME") {
        roots.push(PathBuf::from(data_home).join("icons"));
    }
    let sizes = [
        "scalable", "512x512", "256x256", "128x128", "96x96", "64x64", "48x48",
    ];
    let names = [
        format!("{app_id}.png"),
        format!("{app_id}.svg"),
        format!("{}.png", app_id.to_lowercase()),
        format!("{}.svg", app_id.to_lowercase()),
    ];
    for root in &roots {
        if !root.is_dir() {
            continue;
        }
        if root.ends_with("pixmaps") {
            for name in &names {
                let candidate = root.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
            continue;
        }
        for size in sizes {
            let apps = root.join("hicolor").join(size).join("apps");
            for name in &names {
                let candidate = apps.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use kelowa_core::model::Backend;

    #[test]
    fn cache_key_is_safe() {
        let entry = AppEntry::new(
            Backend::Flatpak,
            "org.mozilla.firefox",
            "org.mozilla.firefox",
            "Firefox",
        );
        let key = entry.icon_cache_key();
        assert!(
            key.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        );
    }

    #[test]
    fn rejects_non_images() {
        assert!(!looks_like_image(b"hello world"));
        assert!(looks_like_image(b"\x89PNG\r\n\x1a\nrest"));
    }

    #[test]
    fn preserves_the_actual_image_extension() {
        assert_eq!(image_extension(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(image_extension(b"<svg viewBox='0 0 1 1'/>"), Some("svg"));
    }
}
