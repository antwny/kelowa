//! GitHub Releases integration.
//!
//! Uses the public REST API without authentication unless `GITHUB_TOKEN` (or
//! `KELOWA_GITHUB_TOKEN`) is present. Rate-limit responses are reported with
//! the reset time instead of being silently retried.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use kelowa_core::model::{Asset, Release};
use kelowa_core::{Error, Result};

const API: &str = "https://api.github.com";
const RELEASES_MAX_BYTES: u64 = 8 * 1024 * 1024;
const WEEKLY_TRENDING_URL: &str = "https://github.com/trending?since=weekly";
const MONTHLY_TRENDING_URL: &str = "https://github.com/trending?since=monthly";

pub fn repo_from_url(url: &str) -> Option<String> {
    let path = url.trim().strip_prefix("https://github.com/")?;
    let mut segments = path.split('/');
    let owner = segments.next()?;
    let name = segments.next()?.trim_end_matches(".git");
    let repo = format!("{owner}/{name}");
    validate_repo(&repo).ok()?;
    Some(repo)
}

#[derive(Debug, Clone, Default)]
pub struct GitHubClient {
    token: Option<String>,
    cache_dir: Option<PathBuf>,
    request_locks: Arc<Mutex<HashMap<String, Weak<tokio::sync::Mutex<()>>>>>,
    cooldown_until: Arc<Mutex<Option<std::time::Instant>>>,
}

impl GitHubClient {
    pub fn from_env() -> Self {
        let token = std::env::var("KELOWA_GITHUB_TOKEN")
            .or_else(|_| std::env::var("GITHUB_TOKEN"))
            .ok()
            .filter(|t| !t.trim().is_empty());
        Self {
            token,
            cache_dir: None,
            request_locks: Arc::default(),
            cooldown_until: Arc::default(),
        }
    }

    pub fn new(token: Option<String>) -> Self {
        Self {
            token,
            cache_dir: None,
            request_locks: Arc::default(),
            cooldown_until: Arc::default(),
        }
    }

    pub fn with_cache_dir(mut self, path: PathBuf) -> Self {
        self.cache_dir = Some(path);
        self
    }

    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    pub async fn search(&self, query: &str, limit: usize) -> Result<Vec<Repo>> {
        let query = query.trim().to_string();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!(
            "{API}/search/repositories?q={}&sort=stars&order=desc&per_page={}",
            urlencode(&query),
            limit.clamp(1, 50)
        );
        let body = self.get_json(url).await?;
        let parsed: SearchResponse = serde_json::from_str(&body)
            .map_err(|e| Error::Network(format!("unexpected GitHub response: {e}")))?;
        Ok(parsed
            .items
            .into_iter()
            .map(|item| Repo {
                full_name: item.full_name,
                name: item.name,
                description: item.description.unwrap_or_default(),
                html_url: item.html_url,
                stars: item.stargazers_count,
                language: item.language.unwrap_or_default(),
                license: item.license.map(|l| l.spdx_id).unwrap_or_default(),
                topics: item.topics,
                archived: item.archived,
                updated_at: item.updated_at,
                owner_avatar: item.owner.avatar_url,
                default_branch: item.default_branch,
            })
            .collect())
    }

    /// Reads GitHub's public weekly trending page instead of consuming the
    /// much more restrictive unauthenticated Search API quota.
    pub async fn weekly_trending(&self) -> Result<Vec<TrendingRepo>> {
        self.trending(WEEKLY_TRENDING_URL, "week").await
    }

    /// Reads GitHub's public monthly trending page without using Search API quota.
    pub async fn monthly_trending(&self) -> Result<Vec<TrendingRepo>> {
        self.trending(MONTHLY_TRENDING_URL, "month").await
    }

    async fn trending(&self, url: &'static str, period: &'static str) -> Result<Vec<TrendingRepo>> {
        let cache_dir = self
            .cache_dir
            .clone()
            .ok_or_else(|| Error::Other("GitHub discovery cache is not configured".into()))?;
        tokio::task::spawn_blocking(move || fetch_trending(&cache_dir, url, period))
            .await
            .map_err(|error| Error::Other(format!("GitHub trending task failed: {error}")))?
    }

    pub async fn latest_release(&self, repo: &str) -> Result<Release> {
        validate_repo(repo)?;
        let url = format!("{API}/repos/{repo}/releases/latest");
        let body = self.get_json(url).await?;
        let parsed: ReleaseJson = serde_json::from_str(&body)
            .map_err(|e| Error::Network(format!("unexpected GitHub response: {e}")))?;
        Ok(parsed.into_release(repo))
    }

    /// Cached Atom feed used to discover release tags for installed AppImages.
    pub async fn release_feed(&self, repo: &str) -> Result<String> {
        validate_repo(repo)?;
        self.get_text(
            format!("https://github.com/{repo}/releases.atom"),
            "application/atom+xml",
            256 * 1024,
        )
        .await
    }

    pub async fn repository(&self, repo: &str) -> Result<Repo> {
        validate_repo(repo)?;
        let body = self.get_json(format!("{API}/repos/{repo}")).await?;
        let item: RepoItem = serde_json::from_str(&body)
            .map_err(|e| Error::Network(format!("unexpected GitHub response: {e}")))?;
        Ok(item.into_repo())
    }

    pub async fn readme(&self, repo: &str) -> Result<Option<String>> {
        validate_repo(repo)?;
        let url = format!("{API}/repos/{repo}/readme");
        match self
            .get_text(url, "application/vnd.github.raw+json", 256 * 1024)
            .await
        {
            Ok(markdown) => Ok(Some(markdown)),
            Err(Error::Http { status: 404, .. }) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Fetches a bounded set of real application images from conventional
    /// screenshot, capture, or documentation image folders in a repository.
    pub async fn screenshots(
        &self,
        repo: &str,
        branch: &str,
        limit: usize,
        mut on_image: impl FnMut(RepoScreenshot),
    ) -> Result<()> {
        validate_repo(repo)?;
        if branch.is_empty() || branch.len() > 200 || branch.contains('\\') {
            return Err(Error::InvalidId(branch.to_string()));
        }
        let limit = limit.clamp(1, 12);
        let mut image_count = 0;
        let mut seen = HashSet::new();
        if let Ok(Some(readme)) = self.readme(repo).await {
            for target in readme
                .lines()
                .filter(|line| !line.trim_start().starts_with('>'))
                .flat_map(|line| {
                    readme_image_targets(line)
                        .into_iter()
                        .filter(move |target| likely_project_screenshot(line, target))
                })
                .take(24)
            {
                let Some(url) = resolve_image_url(repo, branch, &target) else {
                    continue;
                };
                if !seen.insert(url.clone()) {
                    continue;
                }
                if let Ok(bytes) = self.get_bytes(url).await
                    && let Some(extension) = image_extension(&bytes)
                    && extension != "svg"
                {
                    on_image(RepoScreenshot {
                        name: target,
                        extension,
                        bytes,
                    });
                    image_count += 1;
                }
                if image_count >= limit {
                    return Ok(());
                }
            }
        }
        let url = format!(
            "{API}/repos/{repo}/git/trees/{}?recursive=1",
            urlencode(branch)
        );
        let body = self.get_json(url).await?;
        let tree: TreeResponse = serde_json::from_str(&body)
            .map_err(|e| Error::Network(format!("unexpected GitHub tree response: {e}")))?;
        let candidates: Vec<_> = tree
            .tree
            .into_iter()
            .filter(|item| {
                item.kind == "blob"
                    && item.size.unwrap_or(0) <= 8 * 1024 * 1024
                    && is_project_screenshot(&item.path)
            })
            .take(limit.saturating_sub(image_count))
            .collect();
        for item in candidates {
            let path = item
                .path
                .split('/')
                .map(urlencode)
                .collect::<Vec<_>>()
                .join("/");
            let image_url = format!(
                "https://raw.githubusercontent.com/{repo}/{}/{path}",
                urlencode(branch)
            );
            if !seen.insert(image_url.clone()) {
                continue;
            }
            if let Ok(bytes) = self.get_bytes(image_url).await
                && let Some(extension) = image_extension(&bytes)
                && extension != "svg"
            {
                on_image(RepoScreenshot {
                    name: item.path,
                    extension,
                    bytes,
                });
            }
        }
        Ok(())
    }

    /// Use only a plausible project icon; a README screenshot, QR code, or
    /// repository owner's avatar must not impersonate the application icon.
    pub async fn application_icon(&self, repo: &str) -> Result<Option<RepoScreenshot>> {
        let details = self.repository(repo).await?;
        let readme = self.readme(repo).await.ok().flatten().unwrap_or_default();
        for target in readme.lines().take(80).flat_map(readme_image_targets) {
            if !likely_project_icon(&target) {
                continue;
            }
            let Some(url) = resolve_image_url(repo, &details.default_branch, &target) else {
                continue;
            };
            if let Ok(bytes) = self.get_bytes(url).await
                && let Some(extension) = image_extension(&bytes)
            {
                return Ok(Some(RepoScreenshot {
                    name: "application-icon".into(),
                    extension,
                    bytes,
                }));
            }
        }
        Ok(None)
    }

    pub async fn releases(&self, repo: &str, limit: usize) -> Result<Vec<Release>> {
        validate_repo(repo)?;
        let url = format!(
            "{API}/repos/{repo}/releases?per_page={}",
            limit.clamp(1, 100)
        );
        let body = self.get_releases_json(url).await?;
        let parsed: Vec<ReleaseJson> = serde_json::from_str(&body)
            .map_err(|e| Error::Network(format!("unexpected GitHub response: {e}")))?;
        Ok(parsed
            .into_iter()
            .map(|release| release.into_release(repo))
            .collect())
    }

    async fn get_json(&self, url: String) -> Result<String> {
        self.get_text(url, "application/vnd.github+json", 2 * 1024 * 1024)
            .await
    }

    async fn get_releases_json(&self, url: String) -> Result<String> {
        self.get_text(url, "application/vnd.github+json", RELEASES_MAX_BYTES)
            .await
    }

    async fn get_bytes(&self, url: String) -> Result<Vec<u8>> {
        tokio::task::spawn_blocking(move || {
            let response = ureq::get(&url)
                .header("User-Agent", "Kelowa/0.1")
                .config()
                .timeout_global(Some(Duration::from_secs(15)))
                .build()
                .call()
                .map_err(|e| Error::Network(e.to_string()))?;
            let mut reader = response.into_body().into_reader().take(8 * 1024 * 1024 + 1);
            let mut bytes = Vec::new();
            reader
                .read_to_end(&mut bytes)
                .map_err(|e| Error::Network(e.to_string()))?;
            if bytes.len() > 8 * 1024 * 1024 {
                return Err(Error::Network("Project screenshot exceeds 8 MB".into()));
            }
            Ok(bytes)
        })
        .await
        .map_err(|e| Error::Other(format!("GitHub image request failed: {e}")))?
    }

    async fn get_text(&self, url: String, accept: &'static str, max_bytes: u64) -> Result<String> {
        let lock = {
            let mut locks = self
                .request_locks
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            locks.retain(|_, lock| lock.strong_count() > 0);
            let key = format!("{accept}:{url}");
            if let Some(lock) = locks.get(&key).and_then(Weak::upgrade) {
                lock
            } else {
                let lock = Arc::new(tokio::sync::Mutex::new(()));
                locks.insert(key, Arc::downgrade(&lock));
                lock
            }
        };
        let _guard = lock.lock().await;
        let token = self.token.clone();
        let cache_dir = self.cache_dir.clone();
        let cooldown_until = self.cooldown_until.clone();
        tokio::task::spawn_blocking(move || {
            let cache_path = cache_dir.map(|dir| {
                let digest = Sha256::digest(format!("{accept}:{url}").as_bytes());
                dir.join(format!("{}.json", hex::encode(digest)))
            });
            let cached = cache_path.as_ref().and_then(|path| std::fs::read(path).ok())
                .and_then(|bytes| serde_json::from_slice::<CachedResponse>(&bytes).ok());
            let ttl = if url.contains("/search/") { 300 } else { 3600 };
            if let Some(entry) = &cached
                && entry.body.len() as u64 <= max_bytes
                && now_seconds().saturating_sub(entry.fetched_at) < ttl
            {
                return Ok(entry.body.clone());
            }
            if let Some(seconds) = cooldown_until.lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .as_ref().and_then(|until| until.checked_duration_since(std::time::Instant::now()))
                .map(|remaining| remaining.as_secs().max(1))
            {
                return Err(Error::Network(format!(
                    "GitHub rate limit reached. Try again in {seconds} s."
                )));
            }
            let mut request = ureq::get(&url)
                .header("Accept", accept)
                .header("X-GitHub-Api-Version", "2022-11-28")
                .header("User-Agent", "Kelowa/0.1");
            if let Some(token) = &token && url.starts_with("https://api.github.com/") {
                request = request.header("Authorization", &format!("Bearer {token}"));
            }
            if let Some(etag) = cached.as_ref().and_then(|entry| entry.etag.as_ref()) {
                request = request.header("If-None-Match", etag);
            }
            let response = request
                .config()
                .timeout_global(Some(Duration::from_secs(25)))
                .http_status_as_error(false)
                .build()
                .call()
                .map_err(|e| Error::Network(e.to_string()))?;
            let status = response.status().as_u16();
            if status == 304 && let Some(mut entry) = cached {
                    if entry.body.len() as u64 > max_bytes {
                        return Err(Error::Network("Cached GitHub document exceeds the display limit".into()));
                    }
                    entry.fetched_at = now_seconds();
                    save_cache(cache_path.as_ref(), &entry);
                    return Ok(entry.body);
            }
            let remaining = response.headers().get("x-ratelimit-remaining")
                .and_then(|v| v.to_str().ok());
            let retry_after = response.headers().get("retry-after")
                .and_then(|v| v.to_str().ok());
            if status == 429 || (status == 403 && (remaining == Some("0") || retry_after.is_some())) {
                let reset = response
                    .headers()
                    .get("x-ratelimit-reset")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok());
                let wait = retry_after.and_then(|value| value.parse::<u64>().ok())
                    .or_else(|| reset.map(|epoch| epoch.saturating_sub(now_seconds())))
                    .unwrap_or(60).clamp(1, 3600);
                *cooldown_until.lock().unwrap_or_else(|poison| poison.into_inner()) =
                    Some(std::time::Instant::now() + Duration::from_secs(wait));
                let when = retry_after.map(|seconds| format!("{seconds} s"))
                    .or_else(|| reset.map(|epoch| format!("{} s", epoch.saturating_sub(now_seconds()))))
                    .unwrap_or_else(|| "later".into());
                return Err(Error::Network(format!(
                    "GitHub rate limit reached (remaining: {}). Try again in {when}, or set GITHUB_TOKEN.", remaining.unwrap_or("?")
                )));
            }
            if !(200..300).contains(&status) {
                return Err(Error::Http {
                    status,
                    url: url.clone(),
                });
            }
            let etag = response.headers().get("etag")
                .and_then(|v| v.to_str().ok()).map(str::to_owned);
            let mut body = response.into_body().into_reader().take(max_bytes + 1);
            let mut text = String::new();
            body.read_to_string(&mut text)
                .map_err(|e| Error::Network(e.to_string()))?;
            if text.len() as u64 > max_bytes {
                return Err(Error::Network("GitHub document exceeds the display limit".into()));
            }
            save_cache(cache_path.as_ref(), &CachedResponse {
                fetched_at: now_seconds(), etag, body: text.clone(),
            });
            Ok(text)
        })
        .await
        .map_err(|e| Error::Other(format!("GitHub request task failed: {e}")))?
    }
}

#[derive(Serialize, Deserialize)]
struct CachedResponse {
    fetched_at: u64,
    etag: Option<String>,
    body: String,
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|time| time.as_secs())
        .unwrap_or(0)
}

fn save_cache(path: Option<&PathBuf>, entry: &CachedResponse) {
    let Some(path) = path else { return };
    let Some(parent) = path.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(bytes) = serde_json::to_vec(entry) else {
        return;
    };
    if let Ok(mut temporary) = tempfile::NamedTempFile::new_in(parent) {
        use std::io::Write as _;
        if temporary.write_all(&bytes).is_ok() {
            let _ = temporary.persist(path);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Repo {
    pub full_name: String,
    pub name: String,
    pub description: String,
    pub html_url: String,
    pub stars: u64,
    pub language: String,
    pub license: String,
    pub topics: Vec<String>,
    pub archived: bool,
    pub updated_at: String,
    pub owner_avatar: String,
    pub default_branch: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrendingRepo {
    pub repo: Repo,
    pub stars_in_period: u64,
}

fn fetch_trending(
    cache_dir: &std::path::Path,
    url: &str,
    period: &str,
) -> Result<Vec<TrendingRepo>> {
    let cache_file = cache_dir.join(format!("github-trending-{period}.html"));
    if let Some(html) = read_fresh_trending_cache(&cache_file, Duration::from_secs(6 * 60 * 60)) {
        return parse_trending(&html, period);
    }
    let fetched = (|| {
        let response = ureq::get(url)
            .header("User-Agent", "Kelowa/0.1 (Linux application discovery)")
            .header("Accept", "text/html")
            .config()
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .call()
            .map_err(|error| Error::Network(format!("cannot load GitHub trending: {error}")))?;
        if response.status().as_u16() != 200 {
            return Err(Error::Http {
                status: response.status().as_u16(),
                url: url.into(),
            });
        }
        let html = response
            .into_body()
            .with_config()
            .limit(3 * 1024 * 1024)
            .read_to_vec()
            .map_err(|error| Error::Network(format!("cannot read GitHub trending: {error}")))?;
        let html = String::from_utf8(html)
            .map_err(|error| Error::Network(format!("GitHub trending was not UTF-8: {error}")))?;
        let repos = parse_trending(&html, period)?;
        std::fs::create_dir_all(cache_dir).map_err(|error| Error::io(cache_dir, error))?;
        let temp = cache_file.with_extension("part");
        std::fs::write(&temp, html.as_bytes()).map_err(|error| Error::io(&temp, error))?;
        std::fs::rename(&temp, &cache_file).map_err(|error| Error::io(&cache_file, error))?;
        Ok(repos)
    })();
    match fetched {
        Ok(repos) => Ok(repos),
        Err(error) => read_fresh_trending_cache(&cache_file, Duration::from_secs(7 * 24 * 60 * 60))
            .and_then(|html| parse_trending(&html, period).ok())
            .ok_or(error),
    }
}

fn read_fresh_trending_cache(path: &std::path::Path, max_age: Duration) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() == 0 || metadata.modified().ok()?.elapsed().ok()? >= max_age {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn parse_trending(html: &str, period: &str) -> Result<Vec<TrendingRepo>> {
    let mut repos = Vec::new();
    for article in html.split("<article").skip(1) {
        let block = article.split("</article>").next().unwrap_or_default();
        let heading_start = match block.find("<h2") {
            Some(index) => index,
            None => continue,
        };
        let heading_end = match block[heading_start..].find("</h2>") {
            Some(index) => heading_start + index,
            None => continue,
        };
        let heading = &block[heading_start..heading_end];
        let Some(href) = html_attribute(heading, "href=\"") else {
            continue;
        };
        let path = href.trim_matches('/');
        let mut segments = path.split('/');
        let (Some(owner), Some(name), None) = (segments.next(), segments.next(), segments.next())
        else {
            continue;
        };
        if owner.is_empty() || name.is_empty() {
            continue;
        }
        let full_name = format!("{owner}/{name}");
        let description = block[heading_end..]
            .find("<p")
            .and_then(|start| {
                let text = &block[heading_end + start..];
                let content_start = text.find('>')? + 1;
                let content_end = text[content_start..].find("</p>")? + content_start;
                Some(html_text(&text[content_start..content_end]))
            })
            .unwrap_or_default();
        let language = block
            .find("itemprop=\"programmingLanguage\"")
            .and_then(|start| {
                let text = &block[start..];
                let content_start = text.find('>')? + 1;
                let content_end = text[content_start..].find("</span>")? + content_start;
                Some(html_text(&text[content_start..content_end]))
            })
            .unwrap_or_default();
        let star_label = format!("stars this {period}");
        let stars_in_period = block
            .find(&star_label)
            .and_then(|end| block[..end].rfind('>').map(|start| &block[start + 1..end]))
            .map(|count| {
                count
                    .chars()
                    .filter(|character| character.is_ascii_digit())
                    .collect::<String>()
            })
            .and_then(|count| count.parse::<u64>().ok())
            .unwrap_or(0);
        let owner_avatar = block
            .find("Built by")
            .and_then(|start| html_attribute(&block[start..], "src=\""))
            .unwrap_or_default();
        repos.push(TrendingRepo {
            repo: Repo {
                full_name: full_name.clone(),
                name: name.to_string(),
                description,
                html_url: format!("https://github.com/{full_name}"),
                stars: 0,
                language,
                license: String::new(),
                topics: Vec::new(),
                archived: false,
                updated_at: String::new(),
                owner_avatar: owner_avatar.to_string(),
                default_branch: String::new(),
            },
            stars_in_period,
        });
    }
    if repos.is_empty() {
        return Err(Error::Network(
            "GitHub's trending page contained no repository entries".into(),
        ));
    }
    Ok(repos)
}

fn html_attribute<'a>(html: &'a str, attribute: &str) -> Option<&'a str> {
    let start = html.find(attribute)? + attribute.len();
    let end = html[start..].find('"')? + start;
    Some(&html[start..end])
}

fn html_text(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for character in html.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => text.push(character),
            _ => {}
        }
    }
    text.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl Repo {
    /// Picks assets that can plausibly run on this machine.
    pub fn matching_assets<'a>(&self, release: &'a Release) -> Vec<&'a Asset> {
        let arch = std::env::consts::ARCH;
        let arch_tokens: &[&str] = match arch {
            "x86_64" => &["x86_64", "amd64", "x64"],
            "aarch64" => &["aarch64", "arm64"],
            _ => &[""],
        };
        let mut matching: Vec<&Asset> = release
            .assets
            .iter()
            .filter(|asset| {
                let name = asset.name.to_ascii_lowercase();
                let arch_ok = arch_tokens.iter().any(|token| name.contains(token))
                    || !name.contains("aarch64")
                        && !name.contains("arm64")
                        && !name.contains("armhf")
                        && !name.contains("i686")
                        && !name.contains("x86_64")
                        && !name.contains("amd64");
                arch_ok
                    && !name.ends_with(".asc")
                    && !name.ends_with(".sha256")
                    && !name.ends_with(".sig")
            })
            .collect();
        // Prefer AppImage, then native packages, then everything else.
        matching.sort_by_key(|asset| match asset.kind() {
            kelowa_core::model::AssetKind::AppImage => 0,
            kelowa_core::model::AssetKind::Deb => 1,
            kelowa_core::model::AssetKind::Rpm => 2,
            kelowa_core::model::AssetKind::Flatpak => 3,
            kelowa_core::model::AssetKind::Archive => 4,
            kelowa_core::model::AssetKind::Other => 5,
        });
        matching
    }
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    items: Vec<RepoItem>,
}

#[derive(Debug, Deserialize)]
struct RepoItem {
    full_name: String,
    name: String,
    description: Option<String>,
    html_url: String,
    stargazers_count: u64,
    language: Option<String>,
    license: Option<LicenseJson>,
    #[serde(default)]
    topics: Vec<String>,
    #[serde(default)]
    archived: bool,
    updated_at: String,
    owner: OwnerJson,
    #[serde(default)]
    default_branch: String,
}

#[derive(Debug, Clone)]
pub struct RepoScreenshot {
    pub name: String,
    pub extension: &'static str,
    pub bytes: Vec<u8>,
}

#[derive(Deserialize)]
struct TreeResponse {
    tree: Vec<TreeItem>,
}

#[derive(Deserialize)]
struct TreeItem {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    size: Option<u64>,
}

fn is_project_screenshot(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let image = [".png", ".jpg", ".jpeg", ".webp", ".gif"]
        .iter()
        .any(|extension| lower.ends_with(extension));
    let parts: Vec<_> = lower.split('/').collect();
    let screenshot_folder = parts.iter().any(|part| {
        part.contains("screenshot") || part.contains("capture") || part.contains("captura")
    });
    let docs_images = parts.iter().any(|part| matches!(*part, "docs" | "doc"))
        && parts
            .iter()
            .any(|part| matches!(*part, "images" | "img" | "screenshots" | "captures"));
    image && (screenshot_folder || docs_images)
}

fn likely_project_screenshot(line: &str, target: &str) -> bool {
    let context = format!("{} {}", line, target).to_ascii_lowercase();
    if [
        "qr",
        "qrcode",
        "sponsor",
        "donate",
        "badge",
        "shield",
        "logo",
        "avatar",
        "icon",
        "banner",
        "githubusercontent.com/u/",
    ]
    .iter()
    .any(|word| context.contains(word))
    {
        return false;
    }
    [
        "screenshot",
        "screen-shot",
        "capture",
        "captura",
        "demo",
        "preview",
        "interface",
        "screencast",
        "ui/",
    ]
    .iter()
    .any(|word| context.contains(word))
}

fn likely_project_icon(target: &str) -> bool {
    let lower = target.to_ascii_lowercase();
    ["icon", "logo", "app-logo", "application-logo"]
        .iter()
        .any(|word| lower.contains(word))
        && !["badge", "shield", "sponsor", "donate", "qr", "banner"]
            .iter()
            .any(|word| lower.contains(word))
}

fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if std::str::from_utf8(&bytes[..bytes.len().min(512)])
        .ok()
        .is_some_and(|text| text.trim_start().starts_with("<svg") || text.contains("<svg"))
    {
        Some("svg")
    } else {
        None
    }
}

fn readme_image_targets(line: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find("![") {
        let Some(open) = rest[start..].find("](") else {
            break;
        };
        let tail = &rest[start + open + 2..];
        let Some(end) = tail.find(')') else { break };
        targets.push(
            tail[..end]
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_matches(['<', '>'])
                .to_string(),
        );
        rest = &tail[end + 1..];
    }
    let mut rest = line;
    while let Some(start) = rest.to_ascii_lowercase().find("<img") {
        let tail = &rest[start..];
        let Some(end) = tail.find('>') else { break };
        let tag = &tail[..end];
        if let Some(source) = tag.find("src=") {
            let value = tag[source + 4..].trim_start();
            if let Some(quote) = value.chars().next().filter(|c| *c == '"' || *c == '\u{27}')
                && let Some(close) = value[1..].find(quote)
            {
                targets.push(value[1..close + 1].to_string());
            }
        }
        rest = &tail[end + 1..];
    }
    targets
        .into_iter()
        .filter(|target| {
            let lower = target.to_ascii_lowercase();
            !target.is_empty()
                && !lower.starts_with("data:")
                && !lower.contains("badge")
                && !lower.contains("shield")
                && !lower.contains("travis-ci")
        })
        .collect()
}

fn resolve_image_url(repo: &str, branch: &str, target: &str) -> Option<String> {
    if target.starts_with("https://") {
        let rest = target.strip_prefix("https://")?;
        if let Some(path) = rest.strip_prefix(&format!("github.com/{repo}/blob/")) {
            let (revision, file) = path.split_once('/')?;
            return Some(format!(
                "https://raw.githubusercontent.com/{repo}/{revision}/{file}"
            ));
        }
        if let Some(path) = rest.strip_prefix(&format!("github.com/{repo}/raw/")) {
            let (revision, file) = path.split_once('/')?;
            return Some(format!(
                "https://raw.githubusercontent.com/{repo}/{revision}/{file}"
            ));
        }
        if [
            "raw.githubusercontent.com/",
            "avatars.githubusercontent.com/",
            "user-images.githubusercontent.com/",
            "github.com/",
            "githubusercontent.com/",
        ]
        .iter()
        .any(|host| rest.starts_with(host))
        {
            return Some(target.to_string());
        }
        return None;
    }
    if target.starts_with('/')
        || target.starts_with("../")
        || target.contains('?')
        || target.contains('#')
    {
        return None;
    }
    let path = target
        .trim_start_matches("./")
        .split('/')
        .map(urlencode)
        .collect::<Vec<_>>()
        .join("/");
    Some(format!(
        "https://raw.githubusercontent.com/{repo}/{}/{path}",
        urlencode(branch)
    ))
}

impl RepoItem {
    fn into_repo(self) -> Repo {
        Repo {
            full_name: self.full_name,
            name: self.name,
            description: self.description.unwrap_or_default(),
            html_url: self.html_url,
            stars: self.stargazers_count,
            language: self.language.unwrap_or_default(),
            license: self
                .license
                .map(|license| license.spdx_id)
                .unwrap_or_default(),
            topics: self.topics,
            archived: self.archived,
            updated_at: self.updated_at,
            owner_avatar: self.owner.avatar_url,
            default_branch: self.default_branch,
        }
    }
}

#[derive(Debug, Deserialize)]
struct OwnerJson {
    avatar_url: String,
}

#[derive(Debug, Deserialize)]
struct LicenseJson {
    spdx_id: String,
}

#[derive(Debug, Deserialize)]
struct ReleaseJson {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    html_url: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<AssetJson>,
}

#[derive(Debug, Deserialize)]
struct AssetJson {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    content_type: String,
    #[serde(default)]
    download_count: u64,
    #[serde(default)]
    digest: Option<String>,
}

impl ReleaseJson {
    fn into_release(self, repo: &str) -> Release {
        Release {
            repo: repo.to_string(),
            tag: self.tag_name,
            name: self.name.unwrap_or_default(),
            body: self.body.unwrap_or_default(),
            published_at: self.published_at.unwrap_or_default(),
            html_url: self.html_url,
            prerelease: self.prerelease,
            assets: self
                .assets
                .into_iter()
                .map(|asset| Asset {
                    sha256: asset
                        .digest
                        .as_deref()
                        .and_then(|d| d.strip_prefix("sha256:"))
                        .map(|s| s.to_string()),
                    name: asset.name,
                    url: asset.browser_download_url,
                    size: asset.size,
                    content_type: asset.content_type,
                    download_count: asset.download_count,
                })
                .collect(),
        }
    }
}

pub fn validate_repo(repo: &str) -> Result<()> {
    let parts: Vec<&str> = repo.split('/').collect();
    let valid = parts.len() == 2
        && parts.iter().all(|part| {
            !matches!(*part, "" | "." | "..")
                && part.len() <= 100
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        });
    if valid {
        Ok(())
    } else {
        Err(Error::InvalidId(repo.to_string()))
    }
}

fn urlencode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readme_gallery_selection_keeps_interface_images_and_rejects_promotions() {
        assert!(likely_project_screenshot(
            "![Main interface](docs/screenshots/main.png)",
            "docs/screenshots/main.png"
        ));
        assert!(likely_project_screenshot(
            "![Demo](assets/vertical.gif)",
            "assets/vertical.gif"
        ));
        assert!(!likely_project_screenshot(
            "![Sponsor QR](assets/qr.png)",
            "assets/qr.png"
        ));
        assert!(!likely_project_screenshot(
            "![Logo](assets/logo.png)",
            "assets/logo.png"
        ));
        assert!(likely_project_icon("assets/app-icon.png"));
        assert!(!likely_project_icon("assets/sponsor-avatar.png"));
    }

    fn one_response(response: &'static str) -> String {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let _ = stream.read(&mut request);
            stream.write_all(response.as_bytes()).unwrap();
        });
        format!("http://{address}/test")
    }

    #[tokio::test]
    async fn distinguishes_forbidden_from_rate_limit() {
        let client = GitHubClient::new(None);
        let forbidden = one_response("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
        assert!(matches!(
            client.get_text(forbidden, "text/plain", 1024).await,
            Err(Error::Http { status: 403, .. })
        ));
        let limited = one_response(
            "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 42\r\nContent-Length: 0\r\n\r\n",
        );
        let error = client
            .get_text(limited, "text/plain", 1024)
            .await
            .unwrap_err();
        assert!(error.user_message().contains("42"));
    }

    #[tokio::test]
    async fn reuses_cached_response_without_another_request() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            use std::io::{Read as _, Write as _};
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let _ = stream.read(&mut request);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nETag: \"abc\"\r\n\r\nhello")
                .unwrap();
        });
        let cache = tempfile::tempdir().unwrap();
        let client = GitHubClient::new(None).with_cache_dir(cache.path().to_path_buf());
        let url = format!("http://{address}/test");
        assert_eq!(
            client
                .get_text(url.clone(), "text/plain", 1024)
                .await
                .unwrap(),
            "hello"
        );
        assert_eq!(
            client.get_text(url, "text/plain", 1024).await.unwrap(),
            "hello"
        );
    }

    #[tokio::test]
    async fn accepts_large_release_api_documents() {
        let body = "x".repeat(2 * 1024 * 1024 + 1);
        let response = Box::leak(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .into_boxed_str(),
        );
        let url = one_response(response);
        let client = GitHubClient::new(None);

        assert_eq!(
            client.get_releases_json(url).await.unwrap().len(),
            body.len()
        );
    }

    #[test]
    fn validates_repositories() {
        assert!(validate_repo("owner/repo").is_ok());
        assert!(validate_repo("owner").is_err());
        assert!(validate_repo("../etc/passwd").is_err());
        assert!(validate_repo("owner/repo/extra").is_err());
    }

    #[test]
    fn recognizes_repository_homepages() {
        assert_eq!(
            repo_from_url("https://github.com/owner/repo/"),
            Some("owner/repo".into())
        );
        assert_eq!(
            repo_from_url("https://github.com/owner/repo.git"),
            Some("owner/repo".into())
        );
        assert_eq!(repo_from_url("https://example.org/owner/repo"), None);
        assert_eq!(
            repo_from_url("https://github.com/owner/repo?tab=readme"),
            None
        );
    }

    #[test]
    fn encodes_queries() {
        assert_eq!(urlencode("hello world"), "hello+world");
        assert_eq!(urlencode("a&b"), "a%26b");
    }

    #[test]
    fn parses_release_assets() {
        let json = r#"{
            "tag_name":"v1.0","name":"One","body":"notes","published_at":"2024-01-01T00:00:00Z",
            "html_url":"https://github.com/o/r/releases/tag/v1.0","prerelease":false,
            "assets":[{"name":"App-x86_64.AppImage","browser_download_url":"https://example.org/a",
                       "size":10,"content_type":"application/octet-stream","download_count":3,
                       "digest":"sha256:abcd"}]
        }"#;
        let parsed: ReleaseJson = serde_json::from_str(json).unwrap();
        let release = parsed.into_release("o/r");
        assert_eq!(release.assets[0].sha256.as_deref(), Some("abcd"));
        assert_eq!(
            release.assets[0].kind(),
            kelowa_core::model::AssetKind::AppImage
        );
    }

    #[test]
    fn parses_weekly_trending_repositories_and_star_gain() {
        let html = r#"
          <article class="Box-row">
            <h2><a href="/owner/linux-app">owner / linux-app</a></h2>
            <p>A useful &amp; friendly Linux application.</p>
            <span itemprop="programmingLanguage">Rust</span>
            <span>1,234 stars this week</span>
            <span>Built by <img src="https://avatars.githubusercontent.com/u/1?v=4" /></span>
          </article>
        "#;
        let results = parse_trending(html, "week").unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].repo.full_name, "owner/linux-app");
        assert_eq!(
            results[0].repo.description,
            "A useful & friendly Linux application."
        );
        assert_eq!(results[0].repo.language, "Rust");
        assert_eq!(results[0].stars_in_period, 1234);
        assert_eq!(
            results[0].repo.owner_avatar,
            "https://avatars.githubusercontent.com/u/1?v=4"
        );
    }
}
