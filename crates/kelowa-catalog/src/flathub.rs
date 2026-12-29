//! Streaming parser for Flathub's AppStream catalog.
//!
//! The catalog is a single ~11 MB gzip file describing every application on
//! Flathub. Parsing is done in one pass with `quick-xml`, keeping only the
//! fields the store displays. No network access happens here.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use flate2::read::GzDecoder;
use kelowa_core::model::{AppEntry, Backend, IconRef};
use kelowa_core::{Error, Result};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

pub const FLATHUB_APPSTREAM_URL: &str =
    "https://dl.flathub.org/repo/appstream/x86_64/appstream.xml.gz";
const FLATHUB_COLLECTION_URL: &str = "https://flathub.org/api/v2/collection/";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TrendingApp {
    pub entry: AppEntry,
    pub installs_last_month: u64,
}

#[derive(serde::Deserialize)]
struct TrendingResponse {
    #[serde(default)]
    hits: Vec<TrendingHit>,
}

#[derive(serde::Deserialize)]
struct TrendingHit {
    app_id: String,
    name: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    icon: String,
    #[serde(default, deserialize_with = "deserialize_categories")]
    main_categories: Vec<String>,
    #[serde(default)]
    developer_name: String,
    #[serde(default)]
    project_license: String,
    #[serde(default)]
    installs_last_month: u64,
    #[serde(default)]
    updated_at: u64,
}

fn deserialize_categories<'de, D>(deserializer: D) -> std::result::Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Categories {
        List(Vec<String>),
        Text(String),
    }

    Ok(
        match <Categories as serde::Deserialize>::deserialize(deserializer)? {
            Categories::List(categories) => categories,
            Categories::Text(categories) => categories
                .split([',', ';'])
                .map(str::trim)
                .filter(|category| !category.is_empty())
                .map(str::to_owned)
                .collect(),
        },
    )
}

/// Fetch Flathub's own trending collection, which is ordered by its recent
/// install trend signal. The compact collection endpoint is cached locally so
/// opening Discover does not repeatedly query Flathub.
pub fn fetch_trending(
    cache_file: &Path,
    locale: &str,
    max_age: Duration,
) -> Result<Vec<TrendingApp>> {
    fetch_collection(cache_file, locale, max_age, "trending")
}

/// Flathub's current popular collection supplies the Essential apps shelf.
pub fn fetch_popular(
    cache_file: &Path,
    locale: &str,
    max_age: Duration,
) -> Result<Vec<TrendingApp>> {
    fetch_collection(cache_file, locale, max_age, "popular")
}

fn fetch_collection(
    cache_file: &Path,
    locale: &str,
    max_age: Duration,
    collection: &str,
) -> Result<Vec<TrendingApp>> {
    if let Some(entries) = read_trending_cache(cache_file, max_age) {
        return Ok(entries);
    }
    let locale = match locale {
        "es" | "pt-BR" => locale,
        _ => "en",
    };
    let url = format!("{FLATHUB_COLLECTION_URL}{collection}?page=1&per_page=24&locale={locale}");
    let fetched = (|| {
        let response = ureq::get(&url)
            .header("User-Agent", user_agent())
            .header("Accept", "application/json")
            .config()
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .call()
            .map_err(network_error)?;
        let bytes = response
            .into_body()
            .with_config()
            .limit(3 * 1024 * 1024)
            .read_to_vec()
            .map_err(|error| Error::Network(error.to_string()))?;
        parse_trending(&bytes)
    })();

    match fetched {
        Ok(entries) => {
            if let Some(parent) = cache_file.parent() {
                std::fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
            }
            let temp = cache_file.with_extension("part");
            let bytes = serde_json::to_vec(&entries).map_err(|error| {
                Error::Other(format!("cannot encode Flathub trending cache: {error}"))
            })?;
            std::fs::write(&temp, bytes).map_err(|error| Error::io(&temp, error))?;
            std::fs::rename(&temp, cache_file).map_err(|error| Error::io(cache_file, error))?;
            Ok(entries)
        }
        Err(error) => read_trending_cache(cache_file, Duration::MAX).ok_or(error),
    }
}

fn read_trending_cache(path: &Path, max_age: Duration) -> Option<Vec<TrendingApp>> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() == 0 || metadata.modified().ok()?.elapsed().ok()? >= max_age {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn parse_trending(bytes: &[u8]) -> Result<Vec<TrendingApp>> {
    let response: TrendingResponse = serde_json::from_slice(bytes).map_err(|error| {
        Error::Network(format!("unexpected Flathub trending response: {error}"))
    })?;
    let mut entries = Vec::new();
    for hit in response.hits {
        if hit.app_id.is_empty() || hit.name.trim().is_empty() {
            continue;
        }
        let mut entry = AppEntry::new(Backend::Flatpak, &hit.app_id, &hit.app_id, &hit.name);
        entry.summary = hit.summary;
        entry.description = normalize_description(&hit.description);
        entry.developer = hit.developer_name;
        entry.license = hit.project_license;
        entry.categories = hit.main_categories;
        entry.updated_at = (hit.updated_at > 0).then_some(hit.updated_at);
        entry.origin = Some("flathub".into());
        if hit.icon.starts_with("https://dl.flathub.org/") {
            entry.icon = IconRef::Remote(hit.icon);
        }
        entries.push(TrendingApp {
            entry,
            installs_last_month: hit.installs_last_month,
        });
    }
    if entries.is_empty() {
        return Err(Error::Network(
            "Flathub returned no trending applications".into(),
        ));
    }
    Ok(entries)
}

/// Metadata already imported and verified by the host's Flatpak installation.
pub fn local_catalog(remote: &str) -> Option<PathBuf> {
    if remote.is_empty()
        || !remote
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    {
        return None;
    }
    let base = kelowa_core::Paths::resolve().data_home;
    [base.join("flatpak"), PathBuf::from("/var/lib/flatpak")]
        .into_iter()
        .map(|root| {
            root.join("appstream")
                .join(remote)
                .join(std::env::consts::ARCH)
                .join("active/appstream.xml.gz")
        })
        .find(|p| p.is_file())
}

/// Downloads the Flathub catalog into `cache_file`, reusing a file younger
/// than `max_age`. Returns the path to the gzip file.
pub fn fetch_flathub(cache_file: &Path, max_age: Duration) -> Result<PathBuf> {
    if let Ok(meta) = std::fs::metadata(cache_file)
        && let Ok(modified) = meta.modified()
        && SystemTime::now()
            .duration_since(modified)
            .unwrap_or_default()
            < max_age
        && meta.len() > 1_000_000
    {
        return Ok(cache_file.to_path_buf());
    }
    if let Some(parent) = cache_file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    tracing::info!("downloading Flathub AppStream catalog");
    let response = ureq::get(FLATHUB_APPSTREAM_URL)
        .header("User-Agent", user_agent())
        .call()
        .map_err(network_error)?;
    let mut body = response.into_body();
    let bytes = body
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| Error::Network(e.to_string()))?;
    if bytes.len() < 100_000 {
        return Err(Error::Network(format!(
            "Flathub catalog is unexpectedly small ({} bytes)",
            bytes.len()
        )));
    }
    let tmp = cache_file.with_extension("part");
    std::fs::write(&tmp, &bytes).map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, cache_file).map_err(|e| Error::io(cache_file, e))?;
    Ok(cache_file.to_path_buf())
}

/// Parses a gzip-compressed Flathub catalog.
pub fn parse_flathub<R: Read>(reader: R) -> Result<Vec<AppEntry>> {
    let gz = GzDecoder::new(reader);
    parse_reader(BufReader::new(LimitedReader::new(gz, 256 * 1024 * 1024)))
}

struct LimitedReader<R> {
    inner: R,
    remaining: usize,
}

impl<R> LimitedReader<R> {
    fn new(inner: R, remaining: usize) -> Self {
        Self { inner, remaining }
    }
}

impl<R: Read> Read for LimitedReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.remaining == 0 {
            return Err(std::io::Error::other("AppStream XML exceeds 256 MiB"));
        }
        let length = buffer.len().min(self.remaining);
        let count = self.inner.read(&mut buffer[..length])?;
        self.remaining -= count;
        Ok(count)
    }
}

fn parse_reader<R: BufRead>(reader: R) -> Result<Vec<AppEntry>> {
    let mut xml = Reader::from_reader(reader);
    let mut buf = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut text = String::new();
    let mut current: Option<Builder> = None;
    let mut out = Vec::new();

    loop {
        match xml.read_event_into(&mut buf) {
            Ok(Event::Start(start)) => {
                if attr(&start, "xml:lang").is_some()
                    || (start.name().as_ref() == b"url"
                        && attr(&start, "type").as_deref() != Some("homepage"))
                    || (start.name().as_ref() == b"component"
                        && !matches!(
                            attr(&start, "type").as_deref(),
                            Some("desktop-application" | "desktop")
                        ))
                {
                    xml.read_to_end_into(start.to_end().name(), &mut Vec::new())
                        .map_err(|e| Error::Other(e.to_string()))?;
                    continue;
                }
                let name = local_name(start.name().as_ref());
                stack.push(name.clone());
                if stack.len() == 2 && name == "component" {
                    current = Some(Builder::default());
                } else if let Some(builder) = current.as_mut() {
                    builder.on_start(&stack, &start);
                }
                text.clear();
            }
            Ok(Event::Empty(start)) => {
                if let Some(builder) = current.as_mut() {
                    let mut probe = stack.clone();
                    probe.push(local_name(start.name().as_ref()));
                    builder.on_empty(&probe, &start);
                }
            }
            Ok(Event::Text(value)) => {
                if let Some(builder) = current.as_mut()
                    && let Ok(decoded) = value.decode()
                {
                    if stack.iter().any(|s| s == "description") {
                        builder.push_description(&decoded);
                    } else {
                        text.push_str(&decoded);
                    }
                }
            }
            Ok(Event::GeneralRef(reference)) => {
                let value = reference
                    .resolve_char_ref()
                    .ok()
                    .flatten()
                    .map(|c| c.to_string())
                    .or_else(|| {
                        reference.decode().ok().and_then(|s| {
                            quick_xml::escape::resolve_predefined_entity(&s).map(str::to_owned)
                        })
                    });
                if let (Some(builder), Some(value)) = (current.as_mut(), value) {
                    if stack.iter().any(|s| s == "description") {
                        builder.push_description(&value);
                    } else {
                        text.push_str(&value);
                    }
                }
            }
            Ok(Event::CData(value)) => {
                if let Some(builder) = current.as_mut() {
                    let decoded = String::from_utf8_lossy(&value);
                    if stack.iter().any(|s| s == "description") {
                        builder.push_description(&decoded);
                    } else {
                        text.push_str(&decoded);
                    }
                }
            }
            Ok(Event::End(end)) => {
                let name = local_name(end.name().as_ref());
                if let Some(builder) = current.as_mut() {
                    builder.on_end(&stack, &name, text.trim());
                }
                stack.pop();
                text.clear();
                if name == "component"
                    && let Some(builder) = current.take()
                    && let Some(entry) = builder.build()
                {
                    out.push(entry);
                    if out.len() > 100_000 {
                        return Err(Error::Verification(
                            "AppStream catalog has too many applications".into(),
                        ));
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(error) => {
                return Err(Error::Other(format!(
                    "Flathub catalog is malformed: {error}"
                )));
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

#[derive(Default)]
struct Builder {
    id: String,
    name: String,
    summary: String,
    description: String,
    developer: String,
    license: String,
    categories: Vec<String>,
    homepage: Option<String>,
    screenshots: Vec<String>,
    icon_file: Option<String>,
    updated_at: Option<u64>,
    release_version: Option<String>,
    capture_screenshot: bool,
}

impl Builder {
    fn on_start(&mut self, stack: &[String], start: &BytesStart<'_>) {
        let path: Vec<&str> = stack.iter().map(String::as_str).collect();
        if path.ends_with(&["description", "p"])
            || path.ends_with(&["ul", "li"])
            || path.ends_with(&["ol", "li"])
        {
            self.description.push('\n');
            if path.last() == Some(&"li") {
                self.description.push_str("• ");
            }
        } else if path.ends_with(&["releases", "release"]) {
            self.read_release(start);
        } else if path.ends_with(&["screenshots", "screenshot", "image"])
            && attr(start, "type").as_deref() == Some("source")
        {
            self.capture_screenshot = true;
        }
    }

    fn on_empty(&mut self, stack: &[String], start: &BytesStart<'_>) {
        let path: Vec<&str> = stack.iter().map(String::as_str).collect();
        if path.ends_with(&["releases", "release"]) {
            self.read_release(start);
        }
    }

    fn push_description(&mut self, text: &str) {
        for ch in text.chars() {
            if ch == '\n' || ch == '\t' {
                self.description.push(' ');
            } else {
                self.description.push(ch);
            }
        }
    }

    fn on_end(&mut self, stack: &[String], name: &str, text: &str) {
        let path: Vec<&str> = stack.iter().map(String::as_str).collect();
        if path.ends_with(&["screenshots", "screenshot", "image"]) {
            if self.capture_screenshot {
                if text.starts_with("https://") && self.screenshots.len() < 6 {
                    self.screenshots.push(text.to_string());
                }
                self.capture_screenshot = false;
            }
            return;
        }
        if path.ends_with(&["description", "p"])
            || path.ends_with(&["ul", "li"])
            || path.ends_with(&["ol", "li"])
        {
            self.description.push('\n');
            return;
        }
        let is_leaf = matches!(
            path.as_slice(),
            ["components", "component", "id"]
                | ["components", "component", "name"]
                | ["components", "component", "summary"]
                | ["components", "component", "project_license"]
                | ["components", "component", "developer", "name"]
                | ["components", "component", "categories", "category"]
                | ["components", "component", "url"]
                | ["components", "component", "icon"]
        );
        if !is_leaf {
            return;
        }
        match name {
            "id" => self.id = text.to_string(),
            "name" if path.len() == 3 => self.name = text.to_string(),
            "summary" if path.len() == 3 => self.summary = text.to_string(),
            "project_license" => self.license = text.to_string(),
            "name" if path.len() == 4 => self.developer = text.to_string(),
            "category" if !text.is_empty() => {
                self.categories.push(text.to_string());
            }
            "url" if text.starts_with("https://") => {
                self.homepage = Some(text.to_string());
            }
            "icon" if (text.ends_with(".png") || text.ends_with(".svg")) => {
                self.icon_file = Some(text.to_string());
            }
            _ => {}
        }
    }

    fn read_release(&mut self, start: &BytesStart<'_>) {
        let stamp = attr(start, "timestamp")
            .and_then(|v| v.parse::<u64>().ok())
            .or_else(|| attr(start, "date").and_then(|d| date_to_unix(&d)));
        if self.release_version.is_none() || stamp > self.updated_at {
            self.release_version = attr(start, "version");
            self.updated_at = stamp;
        }
    }

    fn build(self) -> Option<AppEntry> {
        if self.id.is_empty()
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            || self.name.is_empty()
        {
            return None;
        }
        let mut entry = AppEntry::new(Backend::Flatpak, &self.id, &self.id, self.name);
        entry.summary = self.summary;
        entry.description = normalize_description(&self.description);
        entry.developer = self.developer;
        entry.license = self.license;
        entry.version = self.release_version.unwrap_or_else(|| "latest".into());
        entry.categories = self.categories;
        entry.homepage = self.homepage;
        entry.screenshots = self.screenshots;
        entry.updated_at = self.updated_at;
        entry.origin = Some("flathub".into());
        entry.icon = if self.icon_file.is_some() {
            IconRef::Remote(format!(
                "https://dl.flathub.org/repo/appstream/x86_64/icons/128x128/{}.png",
                self.id
            ))
        } else {
            IconRef::None
        };
        Some(entry)
    }
}

fn local_name(raw: &[u8]) -> String {
    let name = raw.rsplit(|b| *b == b':').next().unwrap_or(raw);
    String::from_utf8_lossy(name).into_owned()
}

fn attr(start: &BytesStart<'_>, key: &str) -> Option<String> {
    start
        .attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key.as_bytes())
        .and_then(|a| String::from_utf8(a.value.to_vec()).ok())
}

fn normalize_description(raw: &str) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !out.is_empty() && !trimmed.starts_with('•') {
            out.push('\n');
        }
        for ch in trimmed.chars() {
            if ch.is_whitespace() {
                if !last_space {
                    out.push(' ');
                    last_space = true;
                }
            } else {
                out.push(ch);
                last_space = false;
            }
        }
        if !trimmed.starts_with('•') {
            out.push('\n');
        }
    }
    out.trim().to_string()
}

fn date_to_unix(date: &str) -> Option<u64> {
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days.max(0) as u64) * 86_400)
}

fn user_agent() -> String {
    format!("Kelowa/{}", env!("CARGO_PKG_VERSION"))
}

pub(crate) fn network_error(error: ureq::Error) -> Error {
    Error::Network(error.to_string())
}

/// Maps a category identifier to a human label.
pub fn category_label(id: &str) -> String {
    const KNOWN: &[(&str, &str)] = &[
        ("AudioVideo", "Audio & Video"),
        ("Audio", "Audio"),
        ("Video", "Video"),
        ("Development", "Development"),
        ("Education", "Education"),
        ("Game", "Games"),
        ("Graphics", "Graphics"),
        ("Network", "Internet"),
        ("Office", "Office"),
        ("Science", "Science"),
        ("System", "System"),
        ("Settings", "Settings"),
        ("Utility", "Utilities"),
    ];
    for (key, label) in KNOWN {
        if id.eq_ignore_ascii_case(key) {
            return (*label).to_string();
        }
    }
    id.to_string()
}

/// Groups AppStream categories into the store's top-level categories.
pub fn primary_categories(entries: &[AppEntry]) -> Vec<(String, usize)> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for entry in entries {
        if let Some(category) = entry.categories.first() {
            *counts.entry(category.as_str()).or_default() += 1;
        }
    }
    let mut out: Vec<(String, usize)> = counts
        .into_iter()
        .map(|(k, v)| (category_label(k), v))
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const SAMPLE: &str = r#"<?xml version="1.0"?>
<components version="0.8" origin="flatpak">
  <component type="desktop-application">
    <id>org.example.App</id>
    <name>Example</name>
    <summary>A test application</summary>
    <developer><name>Example Team</name></developer>
    <project_license>MIT</project_license>
    <description><p>First paragraph.</p><ul><li>One</li><li>Two</li></ul></description>
    <icon type="cached" width="128" height="128">org.example.App.png</icon>
    <categories><category>Network</category><category>AudioVideo</category></categories>
    <url type="homepage">https://example.org</url>
    <screenshots>
      <screenshot type="default"><image type="source" width="800" height="600">https://example.org/shot.png</image></screenshot>
    </screenshots>
    <releases><release version="2.1" date="2024-05-01"/></releases>
  </component>
</components>"#;

    #[test]
    fn parses_component_fields() {
        let entries = parse_reader(Cursor::new(SAMPLE)).unwrap();
        assert_eq!(entries.len(), 1);
        let app = &entries[0];
        assert_eq!(app.name, "Example");
        assert_eq!(app.developer, "Example Team");
        assert_eq!(app.license, "MIT");
        assert_eq!(app.version, "2.1");
        assert_eq!(app.categories, vec!["Network", "AudioVideo"]);
        assert_eq!(app.homepage.as_deref(), Some("https://example.org"));
        assert_eq!(app.screenshots.len(), 1);
        assert!(app.description.contains("First paragraph."));
        assert!(app.description.contains("• One"));
        assert!(matches!(app.icon, IconRef::Remote(_)));
        assert!(app.updated_at.is_some());
    }

    #[test]
    fn skips_components_without_id() {
        let xml = "<components><component><name>No id</name></component></components>";
        assert!(parse_reader(Cursor::new(xml)).unwrap().is_empty());
    }

    #[test]
    fn parses_flathub_trending_app_metrics() {
        let json = br#"{"hits":[{"app_id":"org.example.App","name":"Example","summary":"A test app","description":"Details","icon":"https://dl.flathub.org/media/example.png","main_categories":"Utility","installs_last_month":1234,"updated_at":1790000000}]}"#;
        let apps = parse_trending(json).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].entry.app_id, "org.example.App");
        assert_eq!(apps[0].entry.summary, "A test app");
        assert_eq!(apps[0].entry.categories, vec!["Utility"]);
        assert_eq!(apps[0].installs_last_month, 1234);
        assert!(matches!(apps[0].entry.icon, IconRef::Remote(_)));
    }

    #[test]
    fn parses_dates() {
        assert_eq!(date_to_unix("1970-01-02"), Some(86_400));
        assert_eq!(date_to_unix("not-a-date"), None);
    }
}
