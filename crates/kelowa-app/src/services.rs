//! Background services: catalog loading, package operations and event fan-out.
//!
//! Everything here runs on a dedicated Tokio runtime. The UI only sends
//! requests and receives [`AppEvent`]s through a bounded channel.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::io::Read as _;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_channel::{Receiver, Sender};
use kelowa_backends::appimage::{AppImageRequest, Progress};
use kelowa_backends::apt::AptBackend;
use kelowa_backends::detect::{self, SystemInfo};
use kelowa_backends::download::{DownloadRequest, download};
use kelowa_backends::flatpak::{FlatpakBackend, FlatpakRemote};
use kelowa_backends::github::{GitHubClient, Repo, TrendingRepo};
use kelowa_backends::native;
use kelowa_backends::runner::CancelToken;
use kelowa_core::model::{
    AppEntry, Backend, IconRef, InstalledApp, ProgressEvent, Release, Update,
};

fn conversion_error(error: kelowa_core::Error, language: &str) -> kelowa_core::Error {
    use kelowa_core::Error;
    match (language, error) {
        ("pt-BR", Error::CommandMissing(tool)) => Error::Other(format!(
            "Ferramenta necessária não encontrada: {tool}. Instale bsdtar, readelf e mksquashfs ou use o Homebrew."
        )),
        ("es", Error::CommandMissing(tool)) => Error::Other(format!(
            "No se encontró la herramienta necesaria: {tool}. Instala bsdtar, readelf y mksquashfs o usa Homebrew."
        )),
        ("pt-BR", Error::Verification(detail))
            if detail.starts_with("Missing shared libraries:") =>
        {
            Error::Other(format!(
                "Bibliotecas compartilhadas ausentes:{}",
                detail.trim_start_matches("Missing shared libraries:")
            ))
        }
        ("es", Error::Verification(detail))
            if detail.starts_with("Missing shared libraries:") =>
        {
            Error::Other(format!(
                "Bibliotecas compartidas ausentes:{}",
                detail.trim_start_matches("Missing shared libraries:")
            ))
        }
        ("pt-BR", Error::Network(_) | Error::Http { .. }) => Error::Other(
            "Não foi possível baixar o runtime AppImage necessário. Verifique a conexão ou defina KELOWA_APPIMAGE_RUNTIME."
                .into(),
        ),
        ("es", Error::Network(_) | Error::Http { .. }) => Error::Other(
            "No se pudo descargar el runtime AppImage necesario. Comprueba la conexión o define KELOWA_APPIMAGE_RUNTIME."
                .into(),
        ),
        ("pt-BR", Error::Unsupported(detail)) => {
            Error::Other(format!("Conversão não suportada: {detail}"))
        }
        ("es", Error::Unsupported(detail)) => {
            Error::Other(format!("Conversión no compatible: {detail}"))
        }
        ("pt-BR", Error::Verification(detail)) => {
            Error::Other(format!("Falha na verificação da conversão: {detail}"))
        }
        ("es", Error::Verification(detail)) => {
            Error::Other(format!("Falló la verificación de la conversión: {detail}"))
        }
        (_, error) => error,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalPackageKind {
    AppImage,
    Flatpak,
    Deb,
    Rpm,
    Pacman,
}

impl LocalPackageKind {
    pub(crate) fn from_path(path: &std::path::Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?.to_ascii_lowercase();
        if name.ends_with(".appimage") {
            Some(Self::AppImage)
        } else if name.ends_with(".flatpak") || name.ends_with(".flatpakref") {
            Some(Self::Flatpak)
        } else if name.ends_with(".deb") {
            Some(Self::Deb)
        } else if name.ends_with(".rpm") {
            Some(Self::Rpm)
        } else if [".pkg.tar.zst", ".pkg.tar.xz", ".pkg.tar.gz"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        {
            Some(Self::Pacman)
        } else {
            None
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::AppImage => "AppImage",
            Self::Flatpak => "Flatpak",
            Self::Deb => "DEB",
            Self::Rpm => "RPM",
            Self::Pacman => "Pacman",
        }
    }
}

pub(crate) fn github_app_id(repo: &str) -> String {
    format!(
        "github.{}",
        repo.to_ascii_lowercase()
            .replace('_', "__")
            .replace('.', "_d")
            .replace('/', ".")
    )
}

/// GitHub repository names are case-insensitive, even though release asset URLs
/// preserve their original casing. Keep the host and release path strict.
fn release_asset_matches_repo(url: &str, repo: &str) -> bool {
    url.strip_prefix("https://github.com/")
        .and_then(|path| path.split_once("/releases/download/"))
        .is_some_and(|(asset_repo, _)| asset_repo.eq_ignore_ascii_case(repo))
}

pub(crate) fn install_operation_key(entry: &AppEntry) -> String {
    format!(
        "install:{}:{}:{}:{}",
        entry.backend.id(),
        entry.origin.as_deref().unwrap_or(""),
        entry.app_id,
        entry.package
    )
}

pub(crate) fn release_operation_matches_entry(key: &str, entry: &AppEntry) -> bool {
    let Some(operation_repo) = key
        .strip_prefix("release:")
        .and_then(|key| key.split_once(':').map(|(repo, _)| repo))
    else {
        return false;
    };
    repo_from_github_app_id(&entry.app_id)
        .or_else(|| repo_from_github_app_id(&entry.package))
        .or_else(|| {
            entry
                .homepage
                .as_deref()
                .and_then(kelowa_backends::github::repo_from_url)
        })
        .is_some_and(|repo| repo.eq_ignore_ascii_case(operation_repo))
}

/// Recovers a GitHub repository identity from the stable app id Kelowa stores
/// for release assets. Unknown or malformed ids are ignored.
pub(crate) fn repo_from_github_app_id(app_id: &str) -> Option<String> {
    let encoded = app_id.strip_prefix("github.")?;
    let (owner, name) = encoded.split_once('.')?;
    let decode = |part: &str| -> Option<String> {
        let bytes = part.as_bytes();
        let mut output = String::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b'_' {
                match bytes.get(index + 1) {
                    Some(b'_') => output.push('_'),
                    Some(b'd') => output.push('.'),
                    _ => return None,
                }
                index += 2;
            } else if bytes[index].is_ascii_alphanumeric() || bytes[index] == b'-' {
                output.push((bytes[index] as char).to_ascii_lowercase());
                index += 1;
            } else {
                return None;
            }
        }
        (!output.is_empty()).then_some(output)
    };
    let owner = decode(owner)?;
    let name = decode(name)?;
    kelowa_backends::github::repo_from_url(&format!("https://github.com/{owner}/{name}"))
}

/// Reduces an app name or identifier to lowercase alphanumerics so that
/// `MailCraft`, `mailcraft` and `io.github.vendor.mailcraft` can be compared.
pub(crate) fn identity_key(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// The repository name without its owner, normalised for identity matching.
pub(crate) fn repo_identity_key(repo: &str) -> String {
    repo.rsplit('/')
        .next()
        .map(identity_key)
        .unwrap_or_default()
}

/// Compare GitHub release tags with installed versions using the same rule as
/// the update feed, so the detail page cannot offer an already installed tag.
pub(crate) fn github_version_is_newer(latest: &str, current: &str) -> bool {
    fn parts(value: &str) -> Option<(Vec<u64>, bool)> {
        let value = value.trim().trim_start_matches(['v', 'V']);
        let value = value.split('+').next()?;
        let mut numeric = Vec::new();
        let mut suffix = false;
        for part in value.split(['.', '-']) {
            if let Ok(number) = part.parse::<u64>() {
                numeric.push(number);
            } else if !part.is_empty() && !numeric.is_empty() {
                suffix = true;
            } else {
                return None;
            }
        }
        (!numeric.is_empty()).then_some((numeric, suffix))
    }
    let (Some((mut latest, latest_pre)), Some((mut current, current_pre))) =
        (parts(latest), parts(current))
    else {
        return false;
    };
    let len = latest.len().max(current.len());
    latest.resize(len, 0);
    current.resize(len, 0);
    if latest_pre && current_pre {
        return false;
    }
    latest > current || (latest == current && current_pre && !latest_pre)
}

fn github_tag_is_prerelease(tag: &str) -> bool {
    tag.to_ascii_lowercase().split(['-', '.', '_']).any(|part| {
        matches!(
            part,
            "alpha" | "beta" | "rc" | "preview" | "nightly" | "dev"
        ) || ["alpha", "beta", "rc", "preview", "nightly"]
            .iter()
            .any(|prefix| {
                part.starts_with(prefix)
                    && part[prefix.len()..].chars().all(|ch| ch.is_ascii_digit())
            })
    })
}

pub(crate) fn github_repo_matches_installed(
    app: &InstalledApp,
    repo: &str,
    project_name: Option<&str>,
) -> bool {
    if app.app_id.eq_ignore_ascii_case(&github_app_id(repo)) {
        return true;
    }

    let repo_name = repo_identity_key(repo);
    let project_name = project_name.map(identity_key).unwrap_or_default();
    let matches_identity = |value: &str| {
        let value = identity_key(value);
        (!repo_name.is_empty() && value == repo_name)
            || (!project_name.is_empty() && value == project_name)
    };

    matches_identity(&app.name)
        || matches_identity(&app.package)
        || matches_identity(
            app.app_id
                .rsplit(['.', '-', '_'])
                .next()
                .unwrap_or_default(),
        )
        || matches_identity(
            app.package
                .rsplit(['.', '-', '_'])
                .next()
                .unwrap_or_default(),
        )
}
use kelowa_core::{Error, Paths, Result, Settings};

mod operations;
mod refresh;
use kelowa_database::{Database, DownloadRow};

const CATALOG_META_KEY: &str = "flathub_refreshed_at";

#[derive(Debug, Clone)]
pub enum AppEvent {
    Contributors(std::result::Result<Vec<Contributor>, String>),
    OpenLocalFile(PathBuf),
    WindowEffects(kelowa_desktop::effects::Capabilities),
    CatalogProgress(String),
    CatalogReady {
        recent: Vec<AppEntry>,
        categories: Vec<(String, usize)>,
        category_identities: Vec<(String, Vec<String>)>,
        catalog_identities: Vec<String>,
        count: usize,
    },
    CatalogError(String),
    Search {
        generation: u64,
        results: std::result::Result<Vec<AppEntry>, String>,
    },
    GithubSearch {
        generation: u64,
        results: std::result::Result<Vec<Repo>, String>,
    },
    Category {
        generation: u64,
        name: String,
        result: std::result::Result<Vec<AppEntry>, String>,
    },
    AurSearch(
        u64,
        std::result::Result<Vec<kelowa_backends::AurPackage>, String>,
    ),
    AptSearch {
        generation: u64,
        results: Vec<AppEntry>,
    },
    Installed(Vec<InstalledApp>),
    SystemPackages(Vec<InstalledApp>),
    Updates(Vec<Update>, bool),
    System(Box<SystemInfo>),
    Remotes(Vec<FlatpakRemote>),
    Icons(Vec<(String, PathBuf)>),
    Screenshots {
        key: String,
        paths: Vec<PathBuf>,
    },
    FlathubStats {
        app_id: String,
        installs_total: Option<u64>,
    },
    FlathubTrending(std::result::Result<Vec<kelowa_catalog::flathub::TrendingApp>, String>),
    FlathubPopular(std::result::Result<Vec<kelowa_catalog::flathub::TrendingApp>, String>),
    FeaturedSelection {
        generation: u64,
        entries: Vec<AppEntry>,
    },
    FeaturedScreenshot {
        key: String,
        visual: Option<crate::featured::FeaturedVisual>,
    },
    AppImageCatalog(std::result::Result<(Vec<AppEntry>, bool), String>),
    GithubScreenshots {
        repo: String,
        paths: Vec<PathBuf>,
        complete: bool,
    },
    GithubIcon {
        repo: String,
        path: Option<PathBuf>,
    },
    FlatpakMetadata {
        app_id: String,
        size: Option<u64>,
        license: Option<String>,
    },
    OperationStarted {
        id: u64,
        key: String,
        label: String,
    },
    OperationQueued {
        id: u64,
        key: String,
        label: String,
    },
    Operation {
        id: u64,
        event: ProgressEvent,
    },
    OperationDone {
        id: u64,
        ok: bool,
        message: String,
    },
    /// The active operation finished and no queued work remains.
    OperationsIdle,
    /// A previous run stopped while preparing Flathub. `in_transaction` is
    /// true when it happened inside the package-manager transaction.
    SetupInterrupted {
        in_transaction: bool,
    },
    /// A termination signal asked Kelowa to close after cancelling safely.
    QuitRequested,
    Downloads(Vec<DownloadRow>),
    OperationHistory(
        Vec<kelowa_database::OperationRow>,
        std::collections::HashMap<String, usize>,
    ),
    GithubResults(u64, Vec<Repo>),
    GithubTrending(std::result::Result<Vec<TrendingRepo>, String>),
    GithubMonthlyTrending(std::result::Result<Vec<TrendingRepo>, String>),
    GithubRepository(String, u64, Box<Repo>),
    GithubReadme(String, Option<String>),
    GithubReleases(String, u64, Vec<Release>),
    GithubError {
        repo: Option<String>,
        generation: Option<u64>,
        message: String,
    },
    Toast {
        message: String,
        ok: bool,
    },
    SelfUpdateCheck(Result<Option<String>, String>),
    InstallInterrupted(String),
}

#[derive(Debug, Clone)]
pub struct Contributor {
    pub login: String,
    pub html_url: String,
    pub avatar_path: Option<PathBuf>,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct GitHubContributorResponse {
    login: String,
    avatar_url: String,
    html_url: String,
    #[serde(rename = "type")]
    account_type: String,
}

pub struct Services {
    pub paths: Paths,
    pub db: Database,
    pub settings: Mutex<Settings>,
    save_tx: tokio::sync::watch::Sender<Settings>,
    pub tx: Sender<AppEvent>,
    pub runtime: tokio::runtime::Handle,
    pub github: GitHubClient,
    pub system: Mutex<Option<SystemInfo>>,
    refresh_gate: tokio::sync::Mutex<()>,
    active_cancel: Mutex<Option<(u64, CancelToken)>>,
    active_key: Mutex<Option<(u64, String)>>,
    operation_gate: Mutex<()>,
    operation_queue: Mutex<VecDeque<PendingOperation>>,
    next_op: AtomicU64,
    next_generation: AtomicU64,
    interrupted_install: Mutex<Option<String>>,
    interrupted_setup: Mutex<Option<bool>>,
}

struct PendingOperation {
    id: u64,
    key: String,
    label: String,
    cancel: CancelToken,
    future: Pin<Box<dyn Future<Output = kelowa_core::Result<String>> + Send>>,
}

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Services").finish_non_exhaustive()
    }
}

impl Services {
    pub fn new(
        paths: Paths,
        db: Database,
        settings: Settings,
        runtime: tokio::runtime::Handle,
        tx: Sender<AppEvent>,
        github: GitHubClient,
    ) -> Self {
        let _ = db.recover_operations(std::process::id());
        let interrupted_install = db.get_meta("active_install").ok().flatten();
        if interrupted_install.is_some() {
            let _ = db.set_meta("active_install", "");
        }
        // `active_setup` records how far the Flathub preparation got. A value
        // of "transaction" means it stopped inside a package-manager run.
        let interrupted_setup = db
            .get_meta("active_setup")
            .ok()
            .flatten()
            .filter(|stage| !stage.is_empty())
            .map(|stage| stage == "transaction");
        if interrupted_setup.is_some() {
            let _ = db.set_meta("active_setup", "");
        }
        let (save_tx, mut save_rx) = tokio::sync::watch::channel(settings.clone());
        let save_paths = paths.clone();
        let save_events = tx.clone();
        runtime.spawn(async move {
            while save_rx.changed().await.is_ok() {
                let settings = save_rx.borrow_and_update().clone();
                let paths = save_paths.clone();
                match tokio::task::spawn_blocking(move || settings.save(&paths)).await {
                    Ok(Ok(())) => {}
                    error => {
                        let _ = save_events
                            .send(AppEvent::Toast {
                                ok: false,
                                message: format!("Could not save preferences: {error:?}"),
                            })
                            .await;
                    }
                }
            }
        });
        Self {
            save_tx,
            paths,
            db,
            settings: Mutex::new(settings),
            tx,
            runtime,
            github,
            system: Mutex::new(None),
            refresh_gate: tokio::sync::Mutex::new(()),
            active_cancel: Mutex::new(None),
            active_key: Mutex::new(None),
            operation_gate: Mutex::new(()),
            operation_queue: Mutex::new(VecDeque::new()),
            next_op: AtomicU64::new(1 << 62),
            next_generation: AtomicU64::new(1),
            interrupted_install: Mutex::new(interrupted_install.filter(|label| !label.is_empty())),
            interrupted_setup: Mutex::new(interrupted_setup),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Fetches the repository contributor list once per application session.
    /// The request and avatar downloads run on the blocking pool so GitHub
    /// availability never delays the window or its other services.
    pub fn load_contributors(self: &Arc<Self>) {
        let tx = self.tx.clone();
        let cache = self.paths.app_cache_dir().join("contributors");
        self.runtime.spawn(async move {
            let cached_dir = cache.clone();
            if let Ok(Ok(cached)) =
                tokio::task::spawn_blocking(move || read_cached_contributors(&cached_dir)).await
                && !cached.is_empty()
            {
                let _ = tx.send(AppEvent::Contributors(Ok(cached))).await;
            }
            let result =
                tokio::task::spawn_blocking(move || fetch_kelowa_contributors_with_retry(&cache))
                    .await
                    .map_err(|error| format!("Contributor request failed: {error}"))
                    .and_then(|result| result);
            let _ = tx.send(AppEvent::Contributors(result)).await;
        });
    }

    pub fn update_settings(&self, settings: Settings) {
        if let Ok(mut current) = self.settings.lock() {
            self.save_tx.send_replace(settings.clone());
            *current = settings;
        }
    }

    pub fn next_generation(&self) -> u64 {
        self.next_generation.fetch_add(1, Ordering::SeqCst)
    }

    fn remote_name(&self) -> String {
        self.settings().flathub_remote
    }

    /// Loads cached data immediately, then refreshes everything in the
    /// background. The window is already visible when this runs.
    pub fn bootstrap(self: &Arc<Self>) {
        let services = self.clone();
        self.runtime.spawn(async move {
            let interrupted = services
                .interrupted_install
                .lock()
                .ok()
                .and_then(|mut recovered| recovered.take());
            if let Some(label) = interrupted {
                let _ = services.tx.send(AppEvent::InstallInterrupted(label)).await;
            }
            if let Some(in_transaction) = services
                .interrupted_setup
                .lock()
                .ok()
                .and_then(|mut recovered| recovered.take())
            {
                let _ = services
                    .tx
                    .send(AppEvent::SetupInterrupted { in_transaction })
                    .await;
            }
            let tx = services.tx.clone();
            let result = tokio::task::spawn_blocking(crate::updater::check_current)
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result);
            let _ = tx.send(AppEvent::SelfUpdateCheck(result)).await;
            services.emit_cached_catalog().await;
            // Discover feeds are independent from the full AppStream refresh.
            // Start them now so slow catalog downloads do not leave Discover
            // without trending content during startup.
            services.load_discover_trending();

            let system = detect::detect().await;
            if let Ok(mut slot) = services.system.lock() {
                *slot = Some(system.clone());
            }
            let _ = services.tx.send(AppEvent::System(Box::new(system))).await;

            tokio::join!(
                services.refresh_state(),
                services.maybe_refresh_catalog(false)
            );
            services.load_remotes().await;
            services.load_downloads();
            services.load_operation_history();
        });
    }

    /// Fetches public trend feeds once at startup. Both sources cache their
    /// compact responses locally, so browsing Discover does not add requests.
    pub(crate) fn load_discover_trending(self: &Arc<Self>) {
        let settings = self.settings();
        self.load_appimage_catalog();
        if settings.source_enabled(Backend::Flatpak) {
            let tx = self.tx.clone();
            let cache_file = self
                .paths
                .app_cache_dir()
                .join(format!("flathub-trending-{}.json", settings.language));
            let locale = settings.language.clone();
            self.runtime.spawn(async move {
                let result = tokio::task::spawn_blocking(move || {
                    kelowa_catalog::flathub::fetch_trending(
                        &cache_file,
                        &locale,
                        Duration::from_secs(12 * 60 * 60),
                    )
                })
                .await
                .map_err(|error| format!("Flathub trending task failed: {error}"))
                .and_then(|result| result.map_err(|error| error.user_message()));
                let _ = tx.send(AppEvent::FlathubTrending(result)).await;
            });
            let tx = self.tx.clone();
            let cache_file = self
                .paths
                .app_cache_dir()
                .join(format!("flathub-popular-{}.json", settings.language));
            let locale = settings.language.clone();
            self.runtime.spawn(async move {
                let result = tokio::task::spawn_blocking(move || {
                    kelowa_catalog::flathub::fetch_popular(
                        &cache_file,
                        &locale,
                        Duration::from_secs(12 * 60 * 60),
                    )
                })
                .await
                .map_err(|error| format!("Flathub popular task failed: {error}"))
                .and_then(|result| result.map_err(|error| error.user_message()));
                let _ = tx.send(AppEvent::FlathubPopular(result)).await;
            });
        }
        if settings.source_enabled(Backend::GitHub) {
            let tx = self.tx.clone();
            let github = self.github.clone();
            self.runtime.spawn(async move {
                let result = github
                    .monthly_trending()
                    .await
                    .map_err(|error| error.user_message());
                let _ = tx.send(AppEvent::GithubMonthlyTrending(result)).await;
            });
            let tx = self.tx.clone();
            let github = self.github.clone();
            self.runtime.spawn(async move {
                let result = github
                    .weekly_trending()
                    .await
                    .map_err(|error| error.user_message());
                let _ = tx.send(AppEvent::GithubTrending(result)).await;
            });
        }
    }

    pub fn select_flathub_featured(
        self: &Arc<Self>,
        generation: u64,
        trending: Vec<kelowa_catalog::flathub::TrendingApp>,
        popular: Vec<kelowa_catalog::flathub::TrendingApp>,
    ) {
        let db = self.db.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let entries = tokio::task::spawn_blocking(move || {
                let catalog = db
                    .backend_catalog(Backend::Flatpak, 20_000)
                    .unwrap_or_default();
                crate::featured::select(&db, &trending, &popular, catalog)
            })
            .await
            .unwrap_or_default();
            let _ = tx
                .send(AppEvent::FeaturedSelection {
                    generation,
                    entries,
                })
                .await;
        });
    }

    pub fn resolve_featured_screenshot(self: &Arc<Self>, key: String, paths: Vec<PathBuf>) {
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let visual = tokio::task::spawn_blocking(move || {
                paths
                    .into_iter()
                    .filter_map(|path| {
                        crate::featured::screenshot_quality(&path).map(|(score, width, height)| {
                            (
                                score,
                                crate::featured::FeaturedVisual {
                                    path,
                                    width,
                                    height,
                                },
                            )
                        })
                    })
                    .max_by(|left, right| left.0.total_cmp(&right.0))
                    .map(|(_, visual)| visual)
            })
            .await
            .ok()
            .flatten();
            let _ = tx.send(AppEvent::FeaturedScreenshot { key, visual }).await;
        });
    }

    pub fn load_appimage_catalog(self: &Arc<Self>) {
        self.load_appimage_catalog_with_age(Duration::from_secs(24 * 60 * 60));
    }

    pub fn refresh_appimage_catalog(self: &Arc<Self>) {
        self.load_appimage_catalog_with_age(Duration::ZERO);
    }

    fn load_appimage_catalog_with_age(self: &Arc<Self>, max_age: Duration) {
        if !self.settings().source_enabled(Backend::AppImage) {
            return;
        }
        let tx = self.tx.clone();
        let cache_file = self.paths.app_cache_dir().join("appimage-catalog.json");
        let pkgforge_cache = self.paths.app_cache_dir().join("pkgforge-catalog.json");
        self.runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                let vault = kelowa_catalog::appimage::fetch_catalog(&cache_file, max_age);
                let pkgforge = kelowa_catalog::pkgforge::fetch_catalog(&pkgforge_cache, max_age);
                let (mut entries, partial) = match (vault, pkgforge) {
                    (Ok(vault), Ok(pkgforge)) => {
                        let mut by_repo: std::collections::HashMap<String, AppEntry> = vault
                            .into_iter()
                            .map(|entry| (entry.package.to_ascii_lowercase(), entry))
                            .collect();
                        for entry in pkgforge {
                            by_repo.insert(entry.package.to_ascii_lowercase(), entry);
                        }
                        (by_repo.into_values().collect::<Vec<_>>(), false)
                    }
                    (Ok(entries), Err(error)) | (Err(error), Ok(entries)) => {
                        tracing::warn!(%error, "one AppImage catalog is unavailable");
                        (entries, true)
                    }
                    (Err(vault), Err(pkgforge)) => {
                        return Err(kelowa_core::Error::Network(format!(
                            "AppImage Vault: {vault}; PkgForge: {pkgforge}"
                        )));
                    }
                };
                entries.sort_by(|a, b| a.name.cmp(&b.name));
                let stale_cache = [&cache_file, &pkgforge_cache].iter().all(|path| {
                    std::fs::metadata(path)
                        .and_then(|metadata| metadata.modified())
                        .ok()
                        .and_then(|modified| modified.elapsed().ok())
                        .is_none_or(|age| age >= Duration::from_secs(24 * 60 * 60))
                });
                Ok((entries, partial || stale_cache))
            })
            .await
            .map_err(|error| format!("AppImage catalog task failed: {error}"))
            .and_then(|result| result.map_err(|error| error.user_message()));
            let _ = tx.send(AppEvent::AppImageCatalog(result)).await;
        });
    }

    async fn emit_cached_catalog(self: &Arc<Self>) {
        let db = self.db.clone();
        let result = tokio::task::spawn_blocking(move || {
            let count = db.catalog_count().unwrap_or(0);
            let recent = db.recently_updated(48).unwrap_or_default();
            let categories = db.categories().unwrap_or_default();
            let category_identities = db.category_identity_index().unwrap_or_default();
            let catalog_identities = db.catalog_identities().unwrap_or_default();
            (
                count,
                recent,
                categories,
                category_identities,
                catalog_identities,
            )
        })
        .await;
        if let Ok((count, recent, categories, category_identities, catalog_identities)) = result {
            let _ = self
                .tx
                .send(AppEvent::CatalogReady {
                    recent,
                    categories,
                    category_identities,
                    catalog_identities,
                    count,
                })
                .await;
        }
    }

    async fn maybe_refresh_catalog(self: &Arc<Self>, force: bool) {
        let settings = self.settings();
        if !settings.source_enabled(Backend::Flatpak) {
            return;
        }
        let local = kelowa_catalog::flathub::local_catalog(&settings.flathub_remote);
        let refresh_after = Duration::from_secs(settings.catalog_refresh_hours * 3600);
        let cache_file = self.paths.app_cache_dir().join("flathub-appstream.xml.gz");
        let count = {
            let db = self.db.clone();
            tokio::task::spawn_blocking(move || db.catalog_count().unwrap_or(0))
                .await
                .unwrap_or(0)
        };
        let cached_age = self
            .db
            .get_meta(CATALOG_META_KEY)
            .ok()
            .flatten()
            .and_then(|s| s.parse::<u64>().ok())
            .map(|time| Duration::from_secs(unix_now().saturating_sub(time)));
        let needs_refresh = count == 0 || cached_age.map(|age| age > refresh_after).unwrap_or(true);
        if !force && !needs_refresh {
            return;
        }
        let _ = self
            .tx
            .send(AppEvent::CatalogProgress(if count == 0 {
                "Loading application metadata".into()
            } else {
                "Refreshing the Flathub catalog".into()
            }))
            .await;

        let remote = settings.flathub_remote.clone();
        let path = cache_file.clone();
        let fetched = tokio::task::spawn_blocking(move || {
            if let Some(path) = local {
                return Ok(path);
            }
            if remote != "flathub" {
                return Err(Error::Unsupported(
                    "The selected remote has no local AppStream catalog".into(),
                ));
            }
            kelowa_catalog::fetch_flathub(&path, if force { Duration::ZERO } else { refresh_after })
        })
        .await;
        let path = match fetched {
            Ok(Ok(path)) => path,
            Ok(Err(error)) => {
                let _ = self
                    .tx
                    .send(AppEvent::CatalogError(error.user_message()))
                    .await;
                return;
            }
            Err(error) => {
                let _ = self
                    .tx
                    .send(AppEvent::CatalogError(format!(
                        "catalog task failed: {error}"
                    )))
                    .await;
                return;
            }
        };

        let _ = self
            .tx
            .send(AppEvent::CatalogProgress(
                "Parsing application metadata".into(),
            ))
            .await;
        let parse_path = path.clone();
        let entries = tokio::task::spawn_blocking(move || {
            let file = std::fs::File::open(&parse_path).map_err(|e| Error::io(&parse_path, e))?;
            let mut entries = kelowa_catalog::parse_flathub(std::io::BufReader::new(file))?;
            for entry in &mut entries {
                entry.origin = Some(settings.flathub_remote.clone());
                let dir = parse_path.parent().unwrap().join("icons");
                let icon = ["128x128", "64x64"]
                    .into_iter()
                    .map(|size| dir.join(size).join(format!("{}.png", entry.app_id)))
                    .find(|p| p.is_file());
                if let Some(icon) = icon {
                    entry.icon = IconRef::Local(icon.to_string_lossy().into_owned());
                } else if settings.flathub_remote != "flathub" {
                    entry.icon = IconRef::None;
                }
            }
            Ok::<_, Error>(entries)
        })
        .await;
        let entries = match entries {
            Ok(Ok(entries)) => entries,
            Ok(Err(error)) => {
                let _ = self
                    .tx
                    .send(AppEvent::CatalogError(error.user_message()))
                    .await;
                return;
            }
            Err(error) => {
                let _ = self
                    .tx
                    .send(AppEvent::CatalogError(format!(
                        "catalog task failed: {error}"
                    )))
                    .await;
                return;
            }
        };

        let entry_count = entries.len();
        let db = self.db.clone();
        let stored = tokio::task::spawn_blocking(move || {
            db.replace_backend_catalog(Backend::Flatpak, &entries)
        })
        .await;
        match stored {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                let _ = self
                    .tx
                    .send(AppEvent::CatalogError(error.user_message()))
                    .await;
                return;
            }
            Err(error) => {
                let _ = self
                    .tx
                    .send(AppEvent::CatalogError(format!(
                        "catalog write task failed: {error}"
                    )))
                    .await;
                return;
            }
        }
        let now = unix_now().to_string();
        let _ = self.db.set_meta(CATALOG_META_KEY, &now);

        let recent: Vec<AppEntry> = {
            let db = self.db.clone();
            tokio::task::spawn_blocking(move || db.recently_updated(48).unwrap_or_default())
                .await
                .unwrap_or_default()
        };
        let categories = {
            let db = self.db.clone();
            tokio::task::spawn_blocking(move || db.categories().unwrap_or_default())
                .await
                .unwrap_or_default()
        };
        let (category_identities, catalog_identities) = {
            let db = self.db.clone();
            tokio::task::spawn_blocking(move || {
                (
                    db.category_identity_index().unwrap_or_default(),
                    db.catalog_identities().unwrap_or_default(),
                )
            })
            .await
            .unwrap_or_default()
        };
        let _ = self
            .tx
            .send(AppEvent::CatalogReady {
                recent: recent.clone(),
                categories,
                category_identities,
                catalog_identities,
                count: entry_count,
            })
            .await;
        self.fetch_icons(recent);
    }

    pub fn refresh_catalog(self: &Arc<Self>) {
        let services = self.clone();
        self.runtime.spawn(async move {
            services.maybe_refresh_catalog(true).await;
        });
    }

    /// Loads every dpkg package on demand. This is a large list and is only
    /// requested when the user opens the system packages view.
    pub fn load_system_packages(self: &Arc<Self>) {
        let services = self.clone();
        self.runtime.spawn(async move {
            let mut apps = Vec::new();
            let preferred = services
                .system
                .lock()
                .ok()
                .and_then(|s| s.as_ref()?.native_backend());
            for backend in native::ADAPTERS
                .into_iter()
                .filter(|b| Some(b.source()) == preferred && b.available())
            {
                match backend.installed().await {
                    Ok(list) => apps.extend(list),
                    Err(error) => {
                        let _ = services
                            .tx
                            .send(AppEvent::Toast {
                                ok: false,
                                message: error.user_message(),
                            })
                            .await;
                    }
                }
            }
            let _ = services.tx.send(AppEvent::SystemPackages(apps)).await;
        });
    }

    pub async fn load_remotes(self: &Arc<Self>) {
        let remotes = if FlatpakBackend::available() {
            FlatpakBackend::new(self.remote_name())
                .remotes()
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let _ = self.tx.send(AppEvent::Remotes(remotes)).await;
    }

    pub fn load_downloads(self: &Arc<Self>) {
        self.load_downloads_limit(100);
    }

    pub fn load_downloads_limit(self: &Arc<Self>, limit: usize) {
        let db = self.db.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let history = tokio::task::spawn_blocking(move || db.download_history(limit))
                .await
                .unwrap_or(Ok(Vec::new()))
                .unwrap_or_default();
            let _ = tx.send(AppEvent::Downloads(history)).await;
        });
    }

    pub fn load_operation_history(self: &Arc<Self>) {
        self.load_operation_history_limit(100);
    }

    pub fn load_operation_history_limit(self: &Arc<Self>, limit: usize) {
        let db = self.db.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let rows = tokio::task::spawn_blocking(move || {
                Ok::<_, kelowa_core::Error>((
                    db.operation_history(limit)?,
                    db.operation_status_counts()?,
                ))
            })
            .await
            .ok()
            .and_then(|result| result.ok())
            .unwrap_or_default();
            let _ = tx.send(AppEvent::OperationHistory(rows.0, rows.1)).await;
        });
    }

    pub fn clear_downloads(self: &Arc<Self>) {
        if self.operation_active() {
            return;
        }
        let db = self.db.clone();
        let tx = self.tx.clone();
        let paths = self.paths.clone();
        let language = self.settings().language;
        self.runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                for row in db.download_history(usize::MAX)? {
                    if matches!(row.status.as_str(), "downloading" | "installing") {
                        continue;
                    }
                    remove_download_file(&paths.downloads_dir(), &row.path)?;
                    db.delete_download(row.id)?;
                }
                db.download_history(60)
            })
            .await;
            match result {
                Ok(Ok(rows)) => {
                    let _ = tx.send(AppEvent::Downloads(rows)).await;
                }
                _ => {
                    let _ = tx
                        .send(AppEvent::Toast {
                            ok: false,
                            message: if language == "pt-BR" {
                                "Não foi possível excluir os downloads"
                            } else if language == "es" {
                                "No se pudieron borrar las descargas"
                            } else {
                                "Could not delete downloads"
                            }
                            .into(),
                        })
                        .await;
                }
            }
        });
    }

    /// Remove completed download records without touching any file.
    pub fn clear_download_history(self: &Arc<Self>) {
        let db = self.db.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                for row in db.download_history(usize::MAX)? {
                    if !matches!(row.status.as_str(), "downloading" | "installing") {
                        db.delete_download(row.id)?;
                    }
                }
                db.download_history(100)
            })
            .await;
            match result {
                Ok(Ok(rows)) => {
                    let _ = tx.send(AppEvent::Downloads(rows)).await;
                }
                _ => {
                    let _ = tx
                        .send(AppEvent::Toast {
                            ok: false,
                            message: "Could not clear download history".into(),
                        })
                        .await;
                }
            }
        });
    }

    pub fn clear_operation_history(self: &Arc<Self>) {
        let db = self.db.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                db.clear_finished_operations()?;
                Ok::<_, kelowa_core::Error>((
                    db.operation_history(100)?,
                    db.operation_status_counts()?,
                ))
            })
            .await;
            match result {
                Ok(Ok((rows, counts))) => {
                    let _ = tx.send(AppEvent::OperationHistory(rows, counts)).await;
                }
                _ => {
                    let _ = tx
                        .send(AppEvent::Toast {
                            ok: false,
                            message: "Could not clear operation history".into(),
                        })
                        .await;
                }
            }
        });
    }

    pub fn forget_download(self: &Arc<Self>, id: i64) {
        let db = self.db.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                if let Some(row) = db
                    .download_history(usize::MAX)?
                    .into_iter()
                    .find(|row| row.id == id)
                {
                    if matches!(row.status.as_str(), "downloading" | "installing") {
                        return Err(kelowa_core::Error::Other("Download is still active".into()));
                    }
                    db.delete_download(id)?;
                }
                db.download_history(100)
            })
            .await;
            match result {
                Ok(Ok(rows)) => {
                    let _ = tx.send(AppEvent::Downloads(rows)).await;
                }
                _ => {
                    let _ = tx
                        .send(AppEvent::Toast {
                            ok: false,
                            message: "Could not remove download record".into(),
                        })
                        .await;
                }
            }
        });
    }

    pub fn delete_download(self: &Arc<Self>, id: i64) {
        if self.operation_active() {
            return;
        }
        let db = self.db.clone();
        let tx = self.tx.clone();
        let root = self.paths.downloads_dir();
        let language = self.settings().language;
        self.runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                if let Some(row) = db
                    .download_history(usize::MAX)?
                    .into_iter()
                    .find(|r| r.id == id)
                {
                    if matches!(row.status.as_str(), "downloading" | "installing") {
                        return Err(kelowa_core::Error::Other(
                            if language == "pt-BR" {
                                "O download ainda está em andamento"
                            } else if language == "es" {
                                "La descarga sigue en curso"
                            } else {
                                "Download is still active"
                            }
                            .into(),
                        ));
                    }
                    remove_download_file(&root, &row.path)?;
                    db.delete_download(id)?;
                }
                db.download_history(60)
            })
            .await;
            match result {
                Ok(Ok(rows)) => {
                    let _ = tx.send(AppEvent::Downloads(rows)).await;
                }
                Ok(Err(error)) => {
                    let _ = tx
                        .send(AppEvent::Toast {
                            ok: false,
                            message: error.user_message(),
                        })
                        .await;
                }
                Err(error) => {
                    let _ = tx
                        .send(AppEvent::Toast {
                            ok: false,
                            message: error.to_string(),
                        })
                        .await;
                }
            }
        });
    }

    pub fn open_downloads_directory(&self) -> kelowa_core::Result<()> {
        let path = self.paths.downloads_dir();
        std::fs::create_dir_all(&path).map_err(|e| kelowa_core::Error::io(&path, e))?;
        kelowa_desktop::launch::open_directory(&path)
    }

    pub fn open_file_location(&self, path: &std::path::Path) -> kelowa_core::Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| kelowa_core::Error::UnsafePath(path.display().to_string()))?;
        kelowa_desktop::launch::open_directory(parent)
    }

    /// Loads one category from the local catalog. This is a pure database
    /// read; it never touches the network.
    pub fn load_category(self: &Arc<Self>, category: String, generation: u64) {
        let db = self.db.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let name = category.clone();
            let result = tokio::task::spawn_blocking(move || db.by_category_group(&category))
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result.map_err(|error| error.user_message()));
            let _ = tx
                .send(AppEvent::Category {
                    generation,
                    name,
                    result,
                })
                .await;
        });
    }

    /// Schedules an installed/updates refresh without waiting for it.
    pub fn refresh_state_now(self: &Arc<Self>) {
        let services = self.clone();
        self.runtime.spawn(async move {
            services.refresh_state().await;
        });
    }

    pub fn search(self: &Arc<Self>, query: String, generation: u64) {
        let db = self.db.clone();
        let tx = self.tx.clone();
        let apt_query = query.clone();
        let github_query = query.clone();
        self.runtime.spawn(async move {
            let q = query.clone();
            let results = tokio::task::spawn_blocking(move || db.search(&q, 80))
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result.map_err(|error| error.user_message()));
            let _ = tx
                .send(AppEvent::Search {
                    generation,
                    results,
                })
                .await;
        });
        if self.settings().source_enabled(Backend::GitHub) {
            let client = self.github.clone();
            let tx = self.tx.clone();
            self.runtime.spawn(async move {
                let results = client
                    .search(&github_query, 18)
                    .await
                    .map_err(|error| error.user_message());
                let _ = tx
                    .send(AppEvent::GithubSearch {
                        generation,
                        results,
                    })
                    .await;
            });
        }
        if apt_query.trim().chars().count() >= 2 {
            let allow_native = self.allow_native_tools();
            let settings = self.settings();
            let tx = self.tx.clone();
            self.runtime.spawn(async move {
                let mut results = Vec::new();
                for backend in native::ADAPTERS.into_iter().filter(|b| {
                    allow_native && settings.source_enabled(b.source()) && b.available()
                }) {
                    match backend.search(&apt_query, 30).await {
                        Ok(packages) => results.extend(packages),
                        Err(error) => {
                            let _ = tx
                                .send(AppEvent::Toast {
                                    ok: false,
                                    message: error.user_message(),
                                })
                                .await;
                        }
                    }
                }
                let _ = tx
                    .send(AppEvent::AptSearch {
                        generation,
                        results,
                    })
                    .await;
            });
        }
    }

    /// Downloads icons for the given entries into the cache, in small batches.
    pub fn fetch_icons(self: &Arc<Self>, entries: Vec<AppEntry>) {
        let tx = self.tx.clone();
        let cache = self.paths.icon_cache_dir();
        self.runtime.spawn(async move {
            let mut batch = Vec::new();
            for entry in entries {
                if let Some(path) = kelowa_catalog::icons::icon_path_for(&cache, &entry) {
                    batch.push((entry.key.clone(), path));
                } else {
                    let cache = cache.clone();
                    let clone = entry.clone();
                    let result = tokio::task::spawn_blocking(move || {
                        kelowa_catalog::icons::cache_icon(&cache, &clone)
                    })
                    .await;
                    if let Ok(Ok(path)) = result {
                        batch.push((entry.key.clone(), path));
                    }
                }
                if batch.len() >= 8 {
                    let _ = tx.send(AppEvent::Icons(batch.clone())).await;
                    batch.clear();
                }
            }
            if !batch.is_empty() {
                let _ = tx.send(AppEvent::Icons(batch)).await;
            }
        });
    }

    /// Fetch AppStream screenshots into the local cache. These URLs are only
    /// ever rendered after HTTPS validation and an image signature check; a
    /// catalogue entry can therefore not make the UI display an arbitrary
    /// local file or executable payload.
    pub fn fetch_screenshots(self: &Arc<Self>, entry: AppEntry) {
        let tx = self.tx.clone();
        let cache = self.paths.app_cache_dir().join("screenshots");
        let db = self.db.clone();
        self.runtime.spawn(async move {
            let entry = if entry.screenshots.is_empty() {
                let key = entry.key.clone();
                let lookup_key = key.clone();
                match tokio::task::spawn_blocking(move || db.entry(&key)).await {
                    Ok(Ok(Some(catalog_entry))) => catalog_entry,
                    Ok(Ok(None)) => entry,
                    Ok(Err(error)) => {
                        tracing::warn!(%error, %lookup_key, "cannot load AppStream screenshots");
                        entry
                    }
                    Err(error) => {
                        tracing::warn!(%error, %lookup_key, "AppStream lookup task failed");
                        entry
                    }
                }
            } else {
                entry
            };
            if entry.screenshots.is_empty() {
                return;
            }
            let _ = tokio::task::spawn_blocking(move || {
                let mut cached_paths = Vec::new();
                for count in 1..=entry.screenshots.len().min(5) {
                    if let Ok(paths) =
                        kelowa_catalog::icons::cache_screenshots(&cache, &entry, count)
                    {
                        cached_paths = paths;
                    }
                }
                let _ = tx.send_blocking(AppEvent::Screenshots {
                    key: entry.key.clone(),
                    paths: cached_paths,
                });
            })
            .await;
        });
    }

    /// Bazaar uses this same public Flathub endpoint for its installation
    /// figures. Keep the request off the UI thread and show no metric if it
    /// fails, rather than inventing a count.
    pub fn fetch_flathub_stats(self: &Arc<Self>, app_id: String) {
        if app_id.is_empty()
            || app_id.len() > 200
            || !app_id
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        {
            return;
        }
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let requested_id = app_id.clone();
            let result = tokio::task::spawn_blocking(move || -> anyhow::Result<u64> {
                let url =
                    format!("https://flathub.org/api/v2/stats/{requested_id}?all=false&days=175");
                let response = ureq::get(&url)
                    .header("Accept", "application/json")
                    .header("User-Agent", "Kelowa/0.1")
                    .config()
                    .timeout_global(Some(Duration::from_secs(10)))
                    .build()
                    .call()?;
                let mut body = response.into_body();
                let json: serde_json::Value = serde_json::from_reader(body.as_reader())?;
                parse_flathub_stats(&json)
                    .ok_or_else(|| anyhow::anyhow!("missing Flathub total installation count"))
            })
            .await;
            let installs_total = result.ok().and_then(std::result::Result::ok);
            let _ = tx
                .send(AppEvent::FlathubStats {
                    app_id,
                    installs_total,
                })
                .await;
        });
    }

    pub fn fetch_flatpak_metadata(self: &Arc<Self>, app_id: String) {
        let backend = FlatpakBackend::new(self.remote_name());
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let (size, license) = backend
                .remote_metadata(&app_id)
                .await
                .unwrap_or((None, None));
            let _ = tx
                .send(AppEvent::FlatpakMetadata {
                    app_id,
                    size,
                    license,
                })
                .await;
        });
    }

    pub fn aur_search(&self, query: String, generation: u64) {
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = kelowa_backends::AurBackend
                .search(&query, 20)
                .await
                .map_err(|err| err.user_message());
            let _ = tx.send(AppEvent::AurSearch(generation, result)).await;
        });
    }

    pub fn github_search(self: &Arc<Self>, query: String, generation: u64) {
        let client = self.github.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match client.search(&query, 24).await {
                Ok(repos) => {
                    let _ = tx.send(AppEvent::GithubResults(generation, repos)).await;
                }
                Err(error) => {
                    let _ = tx
                        .send(AppEvent::GithubError {
                            repo: None,
                            generation: Some(generation),
                            message: error.user_message(),
                        })
                        .await;
                }
            }
        });
    }

    pub fn github_release(self: &Arc<Self>, repo: String, generation: u64) {
        let client = self.github.clone();
        let tx = self.tx.clone();
        let prereleases = self.settings().show_prereleases;
        let details_client = client.clone();
        let details_tx = tx.clone();
        let details_repo = repo.clone();
        self.runtime.spawn(async move {
            if let Ok(details) = details_client.repository(&details_repo).await {
                let _ = details_tx
                    .send(AppEvent::GithubRepository(
                        details_repo,
                        generation,
                        Box::new(details),
                    ))
                    .await;
            }
        });
        self.runtime.spawn(async move {
            match client.releases(&repo, 100).await {
                Ok(mut releases) => {
                    if !prereleases && releases.iter().any(|r| !r.prerelease) {
                        releases.retain(|r| !r.prerelease);
                    }
                    let _ = tx
                        .send(AppEvent::GithubReleases(repo, generation, releases))
                        .await;
                }
                Err(error) => {
                    let _ = tx
                        .send(AppEvent::GithubError {
                            repo: Some(repo),
                            generation: Some(generation),
                            message: error.user_message(),
                        })
                        .await;
                }
            }
        });
    }

    pub fn github_readme(self: &Arc<Self>, repo: String) {
        let client = self.github.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let markdown = client.readme(&repo).await.ok().flatten();
            let _ = tx.send(AppEvent::GithubReadme(repo, markdown)).await;
        });
    }

    pub fn github_screenshots(self: &Arc<Self>, repo: String) {
        let client = self.github.clone();
        let tx = self.tx.clone();
        let cache = self.paths.app_cache_dir().join("screenshots");
        self.runtime.spawn(async move {
            let mut paths = Vec::new();
            let safe_repo = repo
                .chars()
                .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
                .collect::<String>();
            let marker = cache.join(format!("github-{safe_repo}.complete"));
            if cache_is_fresh(&marker) {
                for index in 0..8 {
                    if let Some(path) = ["png", "jpg", "jpeg", "webp", "gif"]
                        .into_iter()
                        .map(|ext| cache.join(format!("github-{safe_repo}-{index}.{ext}")))
                        .find(|path| path.is_file())
                    {
                        paths.push(path);
                        let _ = tx.try_send(AppEvent::GithubScreenshots {
                            repo: repo.clone(),
                            paths: paths.clone(),
                            complete: false,
                        });
                    }
                }
                let _ = tx
                    .send(AppEvent::GithubScreenshots {
                        repo,
                        paths,
                        complete: true,
                    })
                    .await;
                return;
            }
            if let Ok(details) = client.repository(&repo).await {
                let _ = std::fs::create_dir_all(&cache);
                if let Ok(files) = std::fs::read_dir(&cache) {
                    for file in files.flatten() {
                        if file
                            .file_name()
                            .to_string_lossy()
                            .starts_with(&format!("github-{safe_repo}-"))
                        {
                            let _ = std::fs::remove_file(file.path());
                        }
                    }
                }
                let result = client
                    .screenshots(&repo, &details.default_branch, 8, |image| {
                        let path = cache.join(format!(
                            "github-{safe_repo}-{}.{}",
                            paths.len(),
                            image.extension
                        ));
                        if std::fs::write(&path, &image.bytes).is_ok() {
                            paths.push(path);
                            let _ = tx.try_send(AppEvent::GithubScreenshots {
                                repo: repo.clone(),
                                paths: paths.clone(),
                                complete: false,
                            });
                        }
                    })
                    .await;
                if result.is_ok() {
                    let _ = std::fs::write(marker, b"complete");
                }
            }
            let _ = tx
                .send(AppEvent::GithubScreenshots {
                    repo,
                    paths,
                    complete: true,
                })
                .await;
        });
    }

    pub fn github_icon(self: &Arc<Self>, repo: String) {
        let client = self.github.clone();
        let tx = self.tx.clone();
        let cache = self.paths.app_cache_dir().join("repo-icons");
        self.runtime.spawn(async move {
            let safe_repo = repo
                .chars()
                .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
                .collect::<String>();
            let cached = ["png", "jpg", "jpeg", "webp", "gif", "svg"]
                .into_iter()
                .map(|ext| cache.join(format!("{safe_repo}.{ext}")))
                .find(|path| cache_is_fresh(path));
            let path = if let Some(path) = cached {
                Some(path)
            } else {
                match client.application_icon(&repo).await {
                    Ok(Some(image)) => std::fs::create_dir_all(&cache).ok().and_then(|_| {
                        let path = cache.join(format!("{safe_repo}.{}", image.extension));
                        std::fs::write(&path, image.bytes).ok().map(|_| path)
                    }),
                    _ => None,
                }
            };
            let _ = tx.send(AppEvent::GithubIcon { repo, path }).await;
        });
    }

    pub fn cancel_operation(&self) {
        if let Ok(slot) = self.active_cancel.lock()
            && let Some((_, token)) = slot.as_ref()
        {
            token.cancel();
        }
    }

    pub fn operation_active(&self) -> bool {
        self.active_cancel
            .lock()
            .map(|slot| slot.is_some())
            .unwrap_or(false)
    }

    /// Cancels the active operation and waits, up to `grace`, for the child
    /// process group to exit. Used by the shutdown signal handler so a
    /// logout or `systemctl stop` never abandons a package transaction.
    pub async fn shutdown_operations(self: &Arc<Self>, grace: Duration) {
        if !self.operation_active() {
            return;
        }
        self.cancel_operation();
        let deadline = tokio::time::Instant::now() + grace;
        while self.operation_active() && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    pub fn update_kelowa(self: &Arc<Self>) -> u64 {
        let language = self.settings().language;
        self.start_operation("Updating Kelowa", move |cancel, progress| async move {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let update_progress = progress.clone();
            let update_cancel = cancel.clone();
            let update = tokio::task::spawn_blocking(move || {
                crate::updater::update_current_with_progress_and_cancel(
                    move |fraction, message| {
                        update_progress.emit(ProgressEvent::Fraction(fraction, message));
                    },
                    move || update_cancel.is_cancelled(),
                    &language,
                )
            })
            .await
            .map_err(|error| Error::Other(format!("Update task failed: {error}")))?
            .map_err(|error| {
                if cancel.is_cancelled() {
                    Error::Cancelled
                } else {
                    Error::Other(error)
                }
            })?;
            Ok(update)
        })
    }

    pub fn check_kelowa_updates(self: &Arc<Self>) {
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(crate::updater::check_current)
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result);
            let _ = tx.send(AppEvent::SelfUpdateCheck(result)).await;
        });
    }

    fn allow_native_tools(&self) -> bool {
        self.system
            .lock()
            .ok()
            .is_some_and(|system| system.as_ref().is_some_and(|host| !host.is_image_managed()))
    }

    /// Installs Flatpak through the detected native package manager (with its
    /// normal authentication prompt) and adds Flathub to the user's scope.
    pub fn setup_flatpak(self: &Arc<Self>) -> u64 {
        let distro = self
            .system
            .lock()
            .ok()
            .and_then(|system| system.as_ref().map(|system| system.distro_id.clone()))
            .unwrap_or_default();
        let manager_order = if distro.contains("arch") || distro.contains("cachy") {
            [Backend::Pacman, Backend::Dnf, Backend::Apt, Backend::Zypper]
        } else if distro.contains("debian") || distro.contains("ubuntu") {
            [Backend::Apt, Backend::Pacman, Backend::Dnf, Backend::Zypper]
        } else if distro.contains("fedora") {
            [Backend::Dnf, Backend::Pacman, Backend::Apt, Backend::Zypper]
        } else if distro.contains("suse") || distro.contains("opensuse") {
            [Backend::Zypper, Backend::Pacman, Backend::Dnf, Backend::Apt]
        } else {
            [Backend::Pacman, Backend::Apt, Backend::Dnf, Backend::Zypper]
        };
        let allow_native = self.allow_native_tools();
        let manager = manager_order
            .into_iter()
            .filter(|_| allow_native)
            .find(|source| native::adapter(*source).is_some_and(|adapter| adapter.available()));
        let services = self.clone();
        self.start_operation("Setting up Flathub", move |cancel, progress| async move {
            // Track the phase so an interrupted run can be explained on the
            // next launch instead of silently leaving the system half-done.
            let _ = services.db.set_meta("active_setup", "starting");
            let result: Result<String> = async {
                if !FlatpakBackend::available() {
                    let Some(manager) = manager else {
                        return Err(Error::Other(
                            "No supported system package manager was detected. Install Flatpak with your distribution's software manager, then retry.".into(),
                        ));
                    };
                    let adapter = native::adapter(manager).ok_or_else(|| {
                        Error::Other("The detected package manager is unavailable".into())
                    })?;
                    progress.emit(ProgressEvent::Stage(format!(
                        "Installing Flatpak with {}",
                        manager.label()
                    )));
                    let _ = services.db.set_meta("active_setup", "transaction");
                    progress.emit(ProgressEvent::Critical(true));
                    let outcome = adapter
                        .change("flatpak", true, &cancel, progress.clone())
                        .await;
                    progress.emit(ProgressEvent::Critical(false));
                    outcome?;
                }
                let _ = services.db.set_meta("active_setup", "flathub");
                progress.emit(ProgressEvent::Stage(
                    "Adding Flathub to your user installation".into(),
                ));
                FlatpakBackend::new("flathub")
                    .ensure_flathub_user_remote()
                    .await?;
                let system = detect::detect().await;
                if let Ok(mut slot) = services.system.lock() {
                    *slot = Some(system.clone());
                }
                let _ = services.tx.send(AppEvent::System(Box::new(system))).await;
                services.load_remotes().await;
                services.maybe_refresh_catalog(true).await;
                Ok("Flathub is ready for this user".into())
            }
            .await;
            let _ = services.db.set_meta("active_setup", "");
            result
        })
    }

    pub fn install_app(self: &Arc<Self>, entry: AppEntry) -> Option<u64> {
        if native::adapter(entry.backend).is_some() && !self.allow_native_tools() {
            return None;
        }
        if !self.settings().source_enabled(entry.backend) {
            let _ = self.tx.try_send(AppEvent::Toast {
                ok: false,
                message: "Enable this source in Sources to install applications".into(),
            });
            return None;
        }
        let name = entry.name.clone();
        let operation_key = install_operation_key(&entry);
        match entry.backend {
            Backend::Flatpak => {
                let backend = FlatpakBackend::new(self.remote_name());
                let id = entry.package.clone();
                let origin = entry.origin.clone();
                let label = format!("Installing {name}");
                Some(self.start_operation_key(
                    operation_key,
                    label,
                    move |cancel, progress| async move {
                        backend
                            .install(&id, origin.as_deref(), &cancel, |event| {
                                progress.emit(event)
                            })
                            .await?;
                        Ok(format!("{name} installed"))
                    },
                ))
            }
            source if native::adapter(source).is_some() => {
                let adapter = native::adapter(source)?;
                let package = entry.package.clone();
                Some(self.start_operation_key(
                    operation_key,
                    format!("Installing {name}"),
                    move |cancel, progress| async move {
                        adapter.change(&package, true, &cancel, progress).await?;
                        Ok(format!("{name} installed"))
                    },
                ))
            }
            Backend::AppImage => {
                let catalog_repo = entry.package.clone();
                let github = self.github.clone();
                let url = entry
                    .download_url
                    .clone()
                    .filter(|u| u.starts_with("https://"));
                if url.is_none() && entry.catalog_provider.as_deref() != Some("PkgForge AnyLinux") {
                    return None;
                }
                let asset_pattern = entry.asset_pattern.clone();
                let request = AppImageRequest {
                    version: entry.version.clone(),
                    url: url.unwrap_or_default(),
                    app_id: entry.app_id.clone(),
                    name: entry.name.clone(),
                    summary: entry.summary.clone(),
                    categories: entry.categories.clone(),
                    expected_sha256: entry.sha256.clone(),
                    icon_hint: match &entry.icon {
                        kelowa_core::model::IconRef::Local(path) => Some(path.into()),
                        _ => None,
                    },
                };
                let paths = self.paths.clone();
                let icon_entry = entry.clone();
                let db = self.db.clone();
                let label = format!("Installing {name}");
                Some(self.start_operation_key(
                    operation_key,
                    label,
                    move |cancel, progress| async move {
                        let mut request = request;
                        if request.url.is_empty() {
                            progress.emit(ProgressEvent::Stage(
                                "Finding the current AppImage release".into(),
                            ));
                            let release = github.latest_release(&catalog_repo).await?;
                            let asset = release
                                .assets
                                .into_iter()
                                .find(|asset| {
                                    asset.kind() == kelowa_core::model::AssetKind::AppImage
                                        && !asset.incompatible_architecture(std::env::consts::ARCH)
                                        && asset_pattern.as_deref().is_none_or(|pattern| {
                                            // PkgForge patterns may contain a single glob-like wildcard.
                                            let (prefix, suffix) =
                                                pattern.split_once('*').unwrap_or((pattern, ""));
                                            asset.name.starts_with(prefix)
                                                && asset.name.ends_with(suffix)
                                        })
                                })
                                .ok_or_else(|| {
                                    Error::Verification(
                                        "No compatible AppImage in this release".into(),
                                    )
                                })?;
                            request.url = asset.url;
                            request.version = release.tag;
                            request.expected_sha256 = asset.sha256;
                        }
                        if request.icon_hint.is_none() {
                            let cache = paths.icon_cache_dir();
                            request.icon_hint = tokio::task::spawn_blocking(move || {
                                kelowa_catalog::icons::cache_icon(&cache, &icon_entry).ok()
                            })
                            .await
                            .ok()
                            .flatten();
                        }
                        let row_id = db.record_download(kelowa_database::DownloadRecord {
                            name: &request.name,
                            path: "",
                            url: &request.url,
                            app_id: &request.app_id,
                            status: "installing",
                            size: None,
                            sha256: request.expected_sha256.as_deref(),
                            error: None,
                            owner_pid: std::process::id(),
                        })?;
                        let mut outcome = kelowa_backends::appimage::install(
                            request.clone(),
                            &paths,
                            cancel.clone(),
                            progress.clone(),
                        )
                        .await;
                        if matches!(outcome, Err(Error::Http { status: 404, .. }))
                            && request.url.starts_with(&format!(
                                "https://github.com/{catalog_repo}/releases/download/"
                            ))
                        {
                            progress.emit(ProgressEvent::Stage(
                                "Finding the current AppImage release".into(),
                            ));
                            if let Ok(release) = github.latest_release(&catalog_repo).await
                                && let Some(asset) = release.assets.into_iter().find(|asset| {
                                    asset.kind() == kelowa_core::model::AssetKind::AppImage
                                        && !asset.incompatible_architecture(std::env::consts::ARCH)
                                })
                            {
                                request.url = asset.url;
                                request.version = release.tag;
                                request.expected_sha256 = asset.sha256;
                                outcome = kelowa_backends::appimage::install(
                                    request, &paths, cancel, progress,
                                )
                                .await;
                            }
                        }
                        match outcome {
                            Ok(installed) => {
                                db.update_download(
                                    row_id,
                                    "installed",
                                    Some(&installed.path.to_string_lossy()),
                                    installed.installed.size,
                                    None,
                                    None,
                                )?;
                            }
                            Err(error) => {
                                let status = if matches!(error, kelowa_core::Error::Cancelled) {
                                    "cancelled"
                                } else {
                                    "failed"
                                };
                                db.update_download(
                                    row_id,
                                    status,
                                    None,
                                    None,
                                    None,
                                    Some(&error.user_message()),
                                )?;
                                return Err(error);
                            }
                        }
                        Ok(format!("{name} installed"))
                    },
                ))
            }
            _ => None,
        }
    }

    pub fn uninstall_app(
        self: &Arc<Self>,
        backend: Backend,
        app_id: String,
        package: String,
        name: String,
        scope: Option<String>,
    ) -> Option<u64> {
        if native::adapter(backend).is_some() && !self.allow_native_tools() {
            return None;
        }
        let operation_key = format!(
            "remove:{}:{}:{}",
            backend.id(),
            scope.as_deref().unwrap_or(""),
            package
        );
        match backend {
            Backend::Flatpak => {
                let backend = FlatpakBackend::new(self.remote_name());
                let label = format!("Removing {name}");
                Some(self.start_operation_key(
                    operation_key,
                    label,
                    move |cancel, progress| async move {
                        backend
                            .uninstall(&app_id, scope.as_deref(), &cancel, |event| {
                                progress.emit(event)
                            })
                            .await?;
                        Ok(format!("{name} removed"))
                    },
                ))
            }
            source if native::adapter(source).is_some() => {
                let adapter = native::adapter(source)?;

                Some(self.start_operation_key(
                    operation_key,
                    format!("Removing {name}"),
                    move |cancel, progress| async move {
                        adapter.change(&package, false, &cancel, progress).await?;
                        Ok(format!("{name} removed"))
                    },
                ))
            }
            Backend::AppImage => {
                let paths = self.paths.clone();
                let label = format!("Removing {name}");
                Some(self.start_operation_key(
                    operation_key,
                    label,
                    move |cancel, _progress| async move {
                        if cancel.is_cancelled() {
                            return Err(Error::Cancelled);
                        }
                        kelowa_backends::appimage::uninstall(&app_id, &paths)?;
                        Ok(format!("{name} removed"))
                    },
                ))
            }
            _ => None,
        }
    }

    pub fn update_item(self: &Arc<Self>, update: Update) -> Option<u64> {
        if native::adapter(update.backend).is_some() && !self.allow_native_tools() {
            return None;
        }
        if update.backend == Backend::GitHub {
            let release = update.github_release?;
            let asset_name = update.github_asset_name?;
            if release.tag != update.new_version || release.repo != update.package {
                return None;
            }
            let asset = release
                .assets
                .iter()
                .find(|asset| asset.name == asset_name)?;
            if asset.kind() != kelowa_core::model::AssetKind::AppImage
                || !asset.explicitly_matches_architecture(std::env::consts::ARCH)
                || !self.can_install_asset(asset.kind())
            {
                return None;
            }
            let icon_hint = match update.icon {
                IconRef::Local(path) => Some(PathBuf::from(path)),
                _ => None,
            };
            return self.install_release_asset_inner(
                update.package,
                release,
                asset_name,
                icon_hint,
                true,
                Some(update.name),
            );
        }
        let name = update.name.clone();
        let operation_key = format!(
            "update:{}:{}:{}",
            update.backend.id(),
            update.scope.as_deref().unwrap_or(""),
            update.package
        );
        match update.backend {
            Backend::Flatpak => {
                let backend = FlatpakBackend::new(self.remote_name());
                let package = update.package.clone();
                let scope = update.scope.clone();
                let label = format!("Updating {name}");
                Some(self.start_operation_key(
                    operation_key,
                    label,
                    move |cancel, progress| async move {
                        backend
                            .update(&package, scope.as_deref(), &cancel, |event| {
                                progress.emit(event)
                            })
                            .await?;
                        Ok(format!("{name} updated"))
                    },
                ))
            }
            Backend::Apt => {
                let backend = AptBackend;
                let package = update.package.clone();
                let label = format!("Updating {name}");
                Some(self.start_operation_key(
                    operation_key,
                    label,
                    move |cancel, progress| async move {
                        backend
                            .install(&package, &cancel, |event| progress.emit(event))
                            .await?;
                        Ok(format!("{name} updated"))
                    },
                ))
            }
            Backend::Dnf | Backend::Zypper => {
                let adapter = native::adapter(update.backend)?;
                let package = update.package.clone();
                let label = format!("Updating {name}");
                Some(self.start_operation_key(
                    operation_key,
                    label,
                    move |cancel, progress| async move {
                        adapter.change(&package, true, &cancel, progress).await?;
                        Ok(format!("{name} updated"))
                    },
                ))
            }
            _ => None,
        }
    }

    pub fn update_all(self: &Arc<Self>, backend: Backend) -> Option<u64> {
        if native::adapter(backend).is_some() && !self.allow_native_tools() {
            return None;
        }
        let operation_key = format!("update-all:{}", backend.id());
        match backend {
            Backend::Flatpak => {
                let backend = FlatpakBackend::new(self.remote_name());
                Some(self.start_operation_key(
                    operation_key,
                    "Updating Flatpak applications",
                    move |cancel, progress| async move {
                        backend
                            .update_all(&cancel, |event| progress.emit(event))
                            .await?;
                        Ok("Flatpak applications updated".to_string())
                    },
                ))
            }
            source if native::adapter(source).is_some() => {
                let adapter = native::adapter(source)?;
                Some(self.start_operation_key(
                    operation_key,
                    "Updating system packages",
                    move |cancel, progress| async move {
                        progress.emit(ProgressEvent::Critical(true));
                        let outcome = adapter.upgrade(&cancel, progress.clone()).await;
                        progress.emit(ProgressEvent::Critical(false));
                        outcome?;
                        Ok("System packages updated".into())
                    },
                ))
            }
            _ => None,
        }
    }

    pub fn refresh_sources(self: &Arc<Self>) {
        let services = self.clone();
        self.runtime.spawn(async move {
            let system = detect::detect().await;
            if let Ok(mut slot) = services.system.lock() {
                *slot = Some(system.clone());
            }
            let _ = services.tx.send(AppEvent::System(Box::new(system))).await;
            services.load_remotes().await;
        });
    }

    pub fn can_install_asset(&self, kind: kelowa_core::model::AssetKind) -> bool {
        use kelowa_core::model::AssetKind;
        let native = self
            .system
            .lock()
            .ok()
            .and_then(|s| s.as_ref()?.native_backend());
        let backend = match kind {
            AssetKind::Deb if native == Some(Backend::Apt) => Backend::Apt,
            AssetKind::AppImage => Backend::AppImage,
            AssetKind::Flatpak => {
                return self.settings().source_enabled(Backend::Flatpak)
                    && self
                        .system
                        .lock()
                        .ok()
                        .and_then(|s| s.as_ref()?.backend(Backend::Flatpak).map(|b| b.available))
                        .unwrap_or(false);
            }
            AssetKind::Rpm => {
                let system = self.system.lock().ok().and_then(|s| s.clone());
                let Some(system) = system else { return false };
                let Some(manager @ (Backend::Dnf | Backend::Zypper)) = system.native_backend()
                else {
                    return false;
                };
                return self.settings().source_enabled(manager)
                    && system.backend(manager).is_some_and(|b| b.available);
            }
            _ => return false,
        };
        self.settings().source_enabled(backend)
            && self
                .system
                .lock()
                .ok()
                .and_then(|s| s.as_ref()?.backend(backend).map(|b| b.available))
                .unwrap_or(false)
    }

    pub(crate) fn convert_package(self: &Arc<Self>, path: PathBuf) {
        let dir = self.paths.downloads_dir();
        let db = self.db.clone();
        let language = self.settings().language;
        let label = format!(
            "{}: {}",
            crate::ui::tr("Convert"),
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        self.start_operation_key(
            format!("convert:{}", path.display()),
            label,
            move |cancel, _| async move {
                let file = kelowa_backends::convert::package(&path, &dir, &cancel)
                    .await
                    .map_err(|error| conversion_error(error, &language))?;
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                db.record_download(kelowa_database::DownloadRecord {
                    name: &name,
                    path: &file.to_string_lossy(),
                    url: "",
                    app_id: "",
                    status: "downloaded",
                    size: file.metadata().ok().map(|meta| meta.len()),
                    sha256: None,
                    error: None,
                    owner_pid: std::process::id(),
                })?;
                Ok(file.display().to_string())
            },
        );
    }

    pub(crate) fn inspect_local_file(
        &self,
        path: &std::path::Path,
    ) -> kelowa_core::Result<(PathBuf, LocalPackageKind, u64)> {
        use kelowa_core::Error;
        let path = path.canonicalize().map_err(|e| Error::io(path, e))?;
        if !path.is_absolute() || !path.is_file() {
            return Err(Error::UnsafePath(path.display().to_string()));
        }
        let kind = LocalPackageKind::from_path(&path)
            .ok_or_else(|| Error::Unsupported("Unsupported local package format".into()))?;
        let native = self
            .system
            .lock()
            .ok()
            .and_then(|s| s.as_ref()?.native_backend());
        let available = match kind {
            LocalPackageKind::AppImage => true,
            LocalPackageKind::Flatpak => FlatpakBackend::available(),
            LocalPackageKind::Deb => native == Some(Backend::Apt) && AptBackend::available(),
            LocalPackageKind::Rpm => match native {
                Some(Backend::Dnf) => kelowa_backends::DnfBackend::available(),
                Some(Backend::Zypper) => kelowa_backends::ZypperBackend::available(),
                _ => false,
            },
            LocalPackageKind::Pacman => {
                native == Some(Backend::Pacman) && kelowa_backends::PacmanBackend::available()
            }
        };
        if !available {
            return Err(Error::Unsupported(format!(
                "{} package manager is unavailable on this system",
                kind.label()
            )));
        }
        let size = path.metadata().map_err(|e| Error::io(&path, e))?.len();
        if size == 0 || size > kelowa_backends::download::DEFAULT_MAX_SIZE {
            return Err(Error::Verification(
                "Local package has an invalid size".into(),
            ));
        }
        Ok((path, kind, size))
    }

    pub(crate) fn install_local_file(self: &Arc<Self>, path: PathBuf) -> Option<u64> {
        let (path, kind, size) = match self.inspect_local_file(&path) {
            Ok(info) => info,
            Err(error) => {
                let _ = self.tx.try_send(AppEvent::Toast {
                    message: error.user_message(),
                    ok: false,
                });
                return None;
            }
        };
        let name = path.file_name()?.to_string_lossy().into_owned();
        let app_id = format!(
            "local.{}",
            kelowa_core::util::safe_file_name(path.file_stem()?.to_str().unwrap_or("application"))
                .to_ascii_lowercase()
        );
        let db = self.db.clone();
        let paths = self.paths.clone();
        let native = self
            .system
            .lock()
            .ok()
            .and_then(|s| s.as_ref()?.native_backend());
        let label = format!("Installing {name}");
        let operation_key = format!("install-local:{}", path.display());
        Some(
            self.start_operation_key(operation_key, label, move |cancel, progress| async move {
                // Recheck the selected file immediately before passing it to a
                // package manager. The original remains owned by the user.
                if !path.is_file()
                    || LocalPackageKind::from_path(&path) != Some(kind)
                    || path.metadata().map(|metadata| metadata.len()).ok() != Some(size)
                {
                    return Err(kelowa_core::Error::UnsafePath(path.display().to_string()));
                }
                let path_text = path.to_string_lossy().into_owned();
                let existing = db.completed_download_by_path(&path_text)?;
                let row_id = if let Some(row) = existing {
                    db.update_download(row.id, "installing", None, None, None, None)?;
                    row.id
                } else {
                    db.record_download(kelowa_database::DownloadRecord {
                        name: &name,
                        path: &path_text,
                        url: "",
                        app_id: &app_id,
                        status: "installing",
                        size: Some(size),
                        sha256: None,
                        error: None,
                        owner_pid: std::process::id(),
                    })?
                };
                let result: kelowa_core::Result<Option<String>> = match kind {
                    LocalPackageKind::AppImage => {
                        let request = AppImageRequest {
                            version: String::new(),
                            url: String::new(),
                            app_id: app_id.clone(),
                            name: path
                                .file_stem()
                                .map(|stem| stem.to_string_lossy().into_owned())
                                .unwrap_or_else(|| name.clone()),
                            summary: String::new(),
                            categories: Vec::new(),
                            expected_sha256: None,
                            icon_hint: None,
                        };
                        kelowa_backends::appimage::install_local(
                            &path,
                            request,
                            &paths,
                            cancel,
                            progress.clone(),
                        )
                        .await
                        .map(|outcome| Some(outcome.sha256))
                    }
                    LocalPackageKind::Flatpak => FlatpakBackend::new("flathub")
                        .install_local(&path, &cancel, |event| progress.emit(event))
                        .await
                        .map(|_| None),
                    LocalPackageKind::Deb => AptBackend
                        .install_local(&path, &cancel, |event| progress.emit(event))
                        .await
                        .map(|_| None),
                    LocalPackageKind::Rpm => {
                        if native == Some(Backend::Dnf) {
                            kelowa_backends::DnfBackend
                                .install_local(&path, &cancel, |event| progress.emit(event))
                                .await
                                .map(|_| None)
                        } else {
                            kelowa_backends::ZypperBackend
                                .install_local(&path, &cancel, |event| progress.emit(event))
                                .await
                                .map(|_| None)
                        }
                    }
                    LocalPackageKind::Pacman => kelowa_backends::PacmanBackend
                        .install_local(&path, &cancel, |event| progress.emit(event))
                        .await
                        .map(|_| None),
                };
                match result {
                    Ok(sha256) => {
                        if kind == LocalPackageKind::AppImage {
                            db.set_download_app_id(row_id, &app_id)?;
                        }
                        db.update_download(
                            row_id,
                            "installed",
                            None,
                            Some(size),
                            sha256.as_deref(),
                            None,
                        )?;
                        Ok(format!("{name} installed"))
                    }
                    Err(error) => {
                        let status = if matches!(error, kelowa_core::Error::Cancelled) {
                            "cancelled"
                        } else {
                            "failed"
                        };
                        db.update_download(
                            row_id,
                            status,
                            None,
                            None,
                            None,
                            Some(&error.user_message()),
                        )?;
                        Err(error)
                    }
                }
            }),
        )
    }

    /// Downloads a GitHub release asset and installs it when the format is
    /// supported. Unknown formats are only saved.
    pub fn install_release_asset(
        self: &Arc<Self>,
        repo: String,
        release: Release,
        asset_name: String,
        icon_hint: Option<PathBuf>,
    ) -> Option<u64> {
        self.install_release_asset_inner(repo, release, asset_name, icon_hint, false, None)
    }

    fn install_release_asset_inner(
        self: &Arc<Self>,
        repo: String,
        release: Release,
        asset_name: String,
        icon_hint: Option<PathBuf>,
        updating: bool,
        installed_name: Option<String>,
    ) -> Option<u64> {
        let asset = release
            .assets
            .into_iter()
            .find(|asset| asset.name == asset_name)?;
        if !self.settings().source_enabled(Backend::GitHub) {
            return None;
        }
        if !release_asset_matches_repo(&asset.url, &repo) {
            let _ = self.tx.try_send(AppEvent::Toast {
                ok: false,
                message: "Asset URL does not match its release repository".into(),
            });
            return None;
        }
        let kind = asset.kind();
        let installable = self.can_install_asset(kind)
            && !asset.incompatible_architecture(std::env::consts::ARCH);
        let app_id = github_app_id(&repo);
        // Release titles often contain only a version (for example v0.50.1).
        // The repository identifies the application; the tag is its version.
        let name =
            installed_name.unwrap_or_else(|| repo.rsplit('/').next().unwrap_or(&repo).to_string());
        let db = self.db.clone();
        let paths = self.paths.clone();
        let github = self.github.clone();
        let system = self.system.lock().ok().and_then(|slot| slot.clone());
        let label = if installable && updating {
            format!("Updating {name}")
        } else if installable {
            format!("Installing {name}")
        } else {
            format!("Downloading {asset_name}")
        };
        let operation_key = format!("release:{}:{}:{}", repo, release.tag, asset_name);
        Some(
            self.start_operation_key(operation_key, label, move |cancel, progress| async move {
                if installable && kind == kelowa_core::model::AssetKind::AppImage {
                    let existing = if updating {
                        let id = app_id.clone();
                        tokio::task::spawn_blocking(move || {
                            kelowa_desktop::scan_desktop_entries()
                                .into_iter()
                                .find(|entry| entry.managed_by_kelowa && entry.app_id() == id)
                        })
                        .await
                        .ok()
                        .flatten()
                    } else {
                        None
                    };
                    let existing_icon = existing.as_ref().and_then(|entry| {
                        let path = PathBuf::from(&entry.icon);
                        path.is_file().then_some(path)
                    });
                    let icon_hint = if icon_hint.is_some() || existing_icon.is_some() {
                        icon_hint.or(existing_icon)
                    } else if let Ok(Some(image)) = github.application_icon(&repo).await {
                        let cache = paths.app_cache_dir().join("repo-icons");
                        std::fs::create_dir_all(&cache).ok().and_then(|_| {
                            let safe_repo = repo
                                .chars()
                                .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
                                .collect::<String>();
                            let path = cache.join(format!("{safe_repo}.{}", image.extension));
                            std::fs::write(&path, image.bytes).ok().map(|_| path)
                        })
                    } else {
                        None
                    };
                    let row_id = db.record_download(kelowa_database::DownloadRecord {
                        name: &asset.name,
                        path: "",
                        url: &asset.url,
                        app_id: &app_id,
                        status: "installing",
                        size: None,
                        sha256: asset.sha256.as_deref(),
                        error: None,
                        owner_pid: std::process::id(),
                    })?;
                    let request = AppImageRequest {
                        version: release.tag.clone(),
                        url: asset.url.clone(),
                        app_id: app_id.clone(),
                        name: name.clone(),
                        summary: existing
                            .as_ref()
                            .map(|entry| entry.comment.clone())
                            .unwrap_or_default(),
                        categories: existing
                            .as_ref()
                            .map(|entry| entry.categories.clone())
                            .unwrap_or_default(),
                        expected_sha256: asset.sha256.clone(),
                        icon_hint,
                    };
                    let result = kelowa_backends::appimage::install(
                        request,
                        &paths,
                        cancel,
                        progress.clone(),
                    )
                    .await;
                    let installed = match result {
                        Ok(installed) => installed,
                        Err(error) => {
                            let status = if matches!(error, Error::Cancelled) {
                                "cancelled"
                            } else {
                                "failed"
                            };
                            db.update_download(
                                row_id,
                                status,
                                None,
                                None,
                                None,
                                Some(&error.user_message()),
                            )?;
                            return Err(error);
                        }
                    };
                    db.update_download(
                        row_id,
                        "installed",
                        Some(&installed.path.to_string_lossy()),
                        installed.installed.size,
                        asset.sha256.as_deref(),
                        None,
                    )?;
                    return Ok(if updating {
                        format!("{name} updated")
                    } else {
                        format!("{name} installed")
                    });
                }
                let file_name = kelowa_core::util::safe_file_name(&asset.name);
                let destination = paths
                    .downloads_dir()
                    .join(&app_id)
                    .join(kelowa_core::util::safe_file_name(&release.tag))
                    .join(&file_name);
                let destination_text = destination.to_string_lossy().into_owned();
                let row_id = db.record_download(kelowa_database::DownloadRecord {
                    name: &asset.name,
                    path: &destination_text,
                    url: &asset.url,
                    app_id: &app_id,
                    status: "downloading",
                    size: None,
                    sha256: asset.sha256.as_deref(),
                    error: None,
                    owner_pid: std::process::id(),
                })?;
                let download_result = download(
                    DownloadRequest {
                        url: asset.url.clone(),
                        destination: destination.clone(),
                        expected_sha256: asset.sha256.clone(),
                        max_size: kelowa_backends::download::DEFAULT_MAX_SIZE,
                    },
                    cancel.clone(),
                    {
                        let progress = progress.clone();
                        move |written, total| {
                            let text = match total {
                                Some(total) if total > 0 => format!(
                                    "{} of {}",
                                    kelowa_core::util::human_bytes(written),
                                    kelowa_core::util::human_bytes(total)
                                ),
                                _ => kelowa_core::util::human_bytes(written),
                            };
                            match total.filter(|t| *t > 0) {
                                Some(total) => progress.emit(ProgressEvent::Fraction(
                                    (written as f32 / total as f32).clamp(0.0, 1.0),
                                    text,
                                )),
                                None => progress.emit(ProgressEvent::Log(text)),
                            }
                        }
                    },
                )
                .await;
                let report = match download_result {
                    Ok(report) => report,
                    Err(error) => {
                        let status = if matches!(error, Error::Cancelled) {
                            "cancelled"
                        } else {
                            "failed"
                        };
                        db.update_download(
                            row_id,
                            status,
                            None,
                            None,
                            None,
                            Some(&error.user_message()),
                        )?;
                        return Err(error);
                    }
                };
                let installing = installable
                    && matches!(
                        kind,
                        kelowa_core::model::AssetKind::Deb
                            | kelowa_core::model::AssetKind::Rpm
                            | kelowa_core::model::AssetKind::Flatpak
                    );
                let mut installed_package = if installing {
                    let path = report.path.clone();
                    tokio::task::spawn_blocking(move || local_package_id(kind, &path))
                        .await
                        .ok()
                        .flatten()
                } else {
                    None
                };
                db.update_download(
                    row_id,
                    if installing {
                        "installing"
                    } else {
                        "downloaded"
                    },
                    None,
                    Some(report.bytes),
                    Some(&report.sha256),
                    None,
                )?;
                let result: Result<String> = async {
                    match kind {
                        kelowa_core::model::AssetKind::Deb if installable => {
                            let backend = AptBackend;
                            backend
                                .install_local(&report.path, &cancel, |event| progress.emit(event))
                                .await?;
                            Ok(format!("{name} installed"))
                        }
                        kelowa_core::model::AssetKind::Rpm if installable => {
                            if system.as_ref().and_then(SystemInfo::native_backend)
                                == Some(Backend::Dnf)
                            {
                                kelowa_backends::DnfBackend
                                    .install_local(&report.path, &cancel, |event| {
                                        progress.emit(event)
                                    })
                                    .await?;
                            } else {
                                kelowa_backends::ZypperBackend
                                    .install_local(&report.path, &cancel, |event| {
                                        progress.emit(event)
                                    })
                                    .await?;
                            }
                            Ok(format!("{name} installed"))
                        }
                        kelowa_core::model::AssetKind::Flatpak if installable => {
                            let backend = kelowa_backends::FlatpakBackend::new("flathub");
                            let previous = backend.installed().await.unwrap_or_default();
                            backend
                                .install_local(&report.path, &cancel, |event| progress.emit(event))
                                .await?;
                            if let Ok(current) = backend.installed().await {
                                let added: Vec<_> = current
                                    .iter()
                                    .filter(|app| {
                                        !previous.iter().any(|old| {
                                            old.app_id == app.app_id && old.scope == app.scope
                                        })
                                    })
                                    .collect();
                                let identified = if added.len() == 1 {
                                    Some(added[0])
                                } else {
                                    let wanted = identity_key(&name);
                                    let matching: Vec<_> = current
                                        .iter()
                                        .filter(|app| {
                                            identity_key(&app.name) == wanted
                                                || identity_key(&app.app_id) == wanted
                                        })
                                        .collect();
                                    (matching.len() == 1).then(|| matching[0])
                                };
                                installed_package = identified.map(|app| app.app_id.clone());
                            }
                            Ok(format!("{name} installed"))
                        }
                        _ => Ok(format!(
                            "Saved to {}{}",
                            report.path.display(),
                            if report.verified {
                                " (checksum verified)"
                            } else {
                                " (no checksum published)"
                            }
                        )),
                    }
                }
                .await;
                if installing {
                    match &result {
                        Ok(_) => {
                            if let Some(package) = installed_package {
                                db.set_download_app_id(row_id, &package)?;
                            }
                            db.update_download(row_id, "installed", None, None, None, None)?;
                        }
                        Err(error) => {
                            let status = if matches!(error, Error::Cancelled) {
                                "cancelled"
                            } else {
                                "failed"
                            };
                            db.update_download(
                                row_id,
                                status,
                                None,
                                None,
                                None,
                                Some(&error.user_message()),
                            )?;
                        }
                    }
                }
                result
            }),
        )
    }

    pub fn open_url(&self, url: String) -> Result<()> {
        kelowa_desktop::launch::open_url(&url)
    }
}

fn local_package_id(kind: kelowa_core::model::AssetKind, path: &std::path::Path) -> Option<String> {
    use kelowa_core::model::AssetKind;
    let output = match kind {
        AssetKind::Deb => std::process::Command::new("dpkg-deb")
            .arg("-f")
            .arg(path)
            .arg("Package")
            .output()
            .ok()?,
        AssetKind::Rpm => std::process::Command::new("rpm")
            .arg("-qp")
            .arg("--qf")
            .arg("%{NAME}")
            .arg(path)
            .output()
            .ok()?,
        _ => return None,
    };
    let package = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (output.status.success() && kelowa_core::util::is_safe_token(&package)).then_some(package)
}

fn fetch_kelowa_contributors_with_retry(
    cache: &std::path::Path,
) -> Result<Vec<Contributor>, String> {
    let mut last_error = None;
    for attempt in 0..3 {
        match fetch_kelowa_contributors(cache) {
            Ok(contributors) => return Ok(contributors),
            Err(error) => {
                let rate_limited = error.contains("rate limit") || error.contains("HTTP 403");
                last_error = Some(error);
                if rate_limited || attempt == 2 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(350 * (attempt + 1) as u64));
            }
        }
    }
    Err(last_error.unwrap_or_else(|| "GitHub contributors are unavailable.".into()))
}

fn read_cached_contributors(cache: &std::path::Path) -> Result<Vec<Contributor>, String> {
    let data = std::fs::read(cache.join("contributors.json"))
        .map_err(|error| format!("Could not read contributor cache: {error}"))?;
    let accounts: Vec<GitHubContributorResponse> = serde_json::from_slice(&data)
        .map_err(|error| format!("Could not parse contributor cache: {error}"))?;
    Ok(accounts
        .into_iter()
        .filter(|account| {
            account.account_type != "Bot" && !account.login.to_ascii_lowercase().ends_with("[bot]")
        })
        .enumerate()
        .map(|(index, account)| Contributor {
            avatar_path: (index < 11)
                .then(|| contributor_avatar_path(cache, &account.login))
                .filter(|path| path.is_file()),
            login: account.login,
            html_url: account.html_url,
        })
        .collect())
}

fn contributor_avatar_path(cache: &std::path::Path, login: &str) -> PathBuf {
    let safe_login: String = login
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    cache.join(format!("{safe_login}.png"))
}

fn fetch_kelowa_contributors(cache: &std::path::Path) -> Result<Vec<Contributor>, String> {
    let mut accounts = Vec::new();
    let mut page = 1usize;
    loop {
        let url = format!(
            "https://api.github.com/repos/antwny/kelowa/contributors?per_page=100&page={page}"
        );
        let response = ureq::get(&url)
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "Kelowa")
            .config()
            .timeout_global(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(7)))
            .http_status_as_error(false)
            .build()
            .call()
            .map_err(|error| format!("Could not connect to GitHub: {error}"))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(if status == 403 || status == 429 {
                "GitHub API rate limit reached. Try again later.".into()
            } else {
                format!("GitHub returned HTTP {status} while loading contributors.")
            });
        }
        let mut reader = response.into_body().into_reader().take(2 * 1024 * 1024 + 1);
        let mut text = String::new();
        reader
            .read_to_string(&mut text)
            .map_err(|error| format!("Could not read GitHub contributors: {error}"))?;
        if text.len() > 2 * 1024 * 1024 {
            return Err("GitHub contributor response exceeded 2 MB.".into());
        }
        let batch: Vec<GitHubContributorResponse> = serde_json::from_str(&text)
            .map_err(|error| format!("GitHub returned invalid contributor data: {error}"))?;
        let batch_len = batch.len();
        accounts.extend(batch.into_iter().filter(|account| {
            account.account_type != "Bot" && !account.login.to_ascii_lowercase().ends_with("[bot]")
        }));
        if batch_len < 100 {
            break;
        }
        page = page.saturating_add(1);
    }

    std::fs::create_dir_all(cache)
        .map_err(|error| format!("Could not create contributor cache: {error}"))?;
    std::fs::write(
        cache.join("contributors.json"),
        serde_json::to_vec(&accounts)
            .map_err(|error| format!("Could not encode contributor cache: {error}"))?,
    )
    .map_err(|error| format!("Could not save contributor cache: {error}"))?;
    let mut contributors = Vec::with_capacity(accounts.len());
    for (index, account) in accounts.into_iter().enumerate() {
        let avatar_path = if index < 11 {
            let path = contributor_avatar_path(cache, &account.login);
            let cached = path.is_file().then(|| path.clone());
            download_contributor_avatar(&account.avatar_url)
                .ok()
                .and_then(|bytes| std::fs::write(&path, bytes).ok().map(|_| path))
                .or(cached)
        } else {
            None
        };
        contributors.push(Contributor {
            login: account.login,
            html_url: account.html_url,
            avatar_path,
        });
    }
    Ok(contributors)
}

fn download_contributor_avatar(url: &str) -> Result<Vec<u8>, String> {
    let response = ureq::get(url)
        .header("User-Agent", "Kelowa")
        .config()
        .timeout_global(Some(Duration::from_secs(12)))
        .timeout_connect(Some(Duration::from_secs(7)))
        .build()
        .call()
        .map_err(|error| format!("Could not download contributor avatar: {error}"))?;
    let mut reader = response.into_body().into_reader().take(8 * 1024 * 1024 + 1);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read contributor avatar: {error}"))?;
    if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
        return Err("Contributor avatar was empty or exceeded 8 MB.".into());
    }
    Ok(bytes)
}

fn parse_flathub_stats(json: &serde_json::Value) -> Option<u64> {
    json.get("installs_total")?.as_u64()
}

fn remove_download_file(root: &std::path::Path, stored: &str) -> kelowa_core::Result<()> {
    if stored.is_empty() {
        return Ok(());
    }
    let file = std::path::Path::new(stored);
    let Ok(relative) = file.strip_prefix(root) else {
        // Installed AppImages live in the managed bin directory; deleting a
        // download record must never uninstall an application.
        return Ok(());
    };
    if !relative
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)))
    {
        return Err(kelowa_core::Error::UnsafePath(stored.into()));
    }
    if let Ok(parent) = file.parent().unwrap_or(root).canonicalize() {
        let root_real = root
            .canonicalize()
            .map_err(|e| kelowa_core::Error::io(root, e))?;
        if !parent.starts_with(root_real) {
            return Err(kelowa_core::Error::UnsafePath(stored.into()));
        }
    }
    match std::fs::remove_file(file) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(kelowa_core::Error::io(file, error)),
    }
}

fn icon_for_desktop_entry(entry: &kelowa_desktop::DesktopEntry) -> IconRef {
    let icon = entry.icon.trim();
    if icon.starts_with('/') {
        if std::path::Path::new(icon).is_file() {
            return IconRef::Local(icon.to_string());
        }
    } else if !icon.is_empty()
        && let Some(path) = kelowa_catalog::icons::system_icon(icon)
    {
        return IconRef::Local(path.to_string_lossy().into_owned());
    }
    kelowa_catalog::icons::system_icon(&entry.app_id())
        .map(|path| IconRef::Local(path.to_string_lossy().into_owned()))
        .unwrap_or(IconRef::None)
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cache_is_fresh(path: &std::path::Path) -> bool {
    std::fs::metadata(path)
        .ok()
        .filter(|metadata| metadata.len() > 0)
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age < Duration::from_secs(24 * 3600))
}

/// Receives events in the UI.
pub fn event_channel() -> (Sender<AppEvent>, Receiver<AppEvent>) {
    async_channel::bounded(1024)
}

#[cfg(test)]
mod tests {
    use super::{
        LocalPackageKind, github_app_id, github_repo_matches_installed, github_tag_is_prerelease,
        github_version_is_newer, identity_key, install_operation_key, parse_flathub_stats,
        release_asset_matches_repo, release_operation_matches_entry, remove_download_file,
        repo_identity_key,
    };
    use kelowa_core::model::{AppEntry, Backend, IconRef, InstalledApp};

    #[test]
    fn installation_keys_distinguish_same_name_across_sources() {
        let mut first = AppEntry::new(
            Backend::Flatpak,
            "org.example.Editor",
            "org.example.Editor",
            "Editor",
        );
        first.origin = Some("flathub".into());
        let mut second = first.clone();
        second.origin = Some("other-remote".into());
        let third = AppEntry::new(
            Backend::AppImage,
            "org.example.Editor",
            "org.example.Editor",
            "Editor",
        );
        assert_ne!(
            install_operation_key(&first),
            install_operation_key(&second)
        );
        assert_ne!(install_operation_key(&first), install_operation_key(&third));
    }

    #[test]
    fn github_app_ids_are_stable_and_unescaped() {
        assert_eq!(
            github_app_id("ucslabs/mailcraft"),
            "github.ucslabs.mailcraft"
        );
        assert_eq!(
            github_app_id("Owner/Some_Project.name"),
            "github.owner.some__project_dname"
        );
    }

    #[test]
    fn release_asset_urls_accept_canonical_github_casing_only_for_the_same_repo() {
        let repo = "owner/myapp";
        assert!(release_asset_matches_repo(
            "https://github.com/Owner/MyApp/releases/download/v1/myapp.AppImage",
            repo
        ));
        assert!(release_asset_matches_repo(
            "https://github.com/owner/myapp/releases/download/v1/myapp.AppImage",
            repo
        ));
        for url in [
            "https://github.com/owner/other/releases/download/v1/myapp.AppImage",
            "https://github.com/owner/myapp-evil/releases/download/v1/myapp.AppImage",
            "https://github.com/owner/myapp/other/releases/download/v1/myapp.AppImage",
            "https://github.com/owner/myapp/releases/other/v1/myapp.AppImage",
            "https://github.com.evil.test/owner/myapp/releases/download/v1/myapp.AppImage",
            "http://github.com/owner/myapp/releases/download/v1/myapp.AppImage",
        ] {
            assert!(!release_asset_matches_repo(url, repo), "{url}");
        }
    }

    #[test]
    fn github_update_button_only_appears_for_newer_releases() {
        assert!(!github_version_is_newer("v1.2.3", "1.2.3"));
        assert!(!github_version_is_newer("v1.2.3", "v1.2.3"));
        assert!(!github_version_is_newer("v1.2.2", "1.2.3"));
        assert!(!github_version_is_newer("v1.2.4", ""));
        assert!(!github_version_is_newer("v1.2.4", "Unknown"));
        assert!(github_version_is_newer("v1.2.4", "1.2.3"));
        assert!(github_version_is_newer("v1.2.3.1", "1.2.3"));
        assert!(github_version_is_newer("v1.2.3", "v1.2.3-rc1"));
        assert!(!github_version_is_newer("v1.2.3-beta2", "v1.2.3"));
        assert!(!github_version_is_newer("v1.2.3-beta2", "v1.2.3-beta1"));
        assert!(!github_version_is_newer("v1.2.3", "v1.2.3.1"));
        assert!(github_version_is_newer("2026-12-18", "2026-12-17"));
        assert!(github_tag_is_prerelease("v1.2.3-beta2"));
        assert!(!github_tag_is_prerelease("2026-12-18"));
    }

    #[test]
    fn github_release_operation_matches_its_detail_entry() {
        let repo = "ucslabs/mailcraft";
        let entry = AppEntry::new(Backend::AppImage, repo, github_app_id(repo), "MailCraft");
        assert!(release_operation_matches_entry(
            "release:ucslabs/mailcraft:v1.2:mailcraft.AppImage",
            &entry
        ));
        assert!(!release_operation_matches_entry(
            "release:another/project:v1.2:mailcraft.AppImage",
            &entry
        ));
        assert!(!release_operation_matches_entry(
            "install:appimage:::mailcraft.AppImage",
            &entry
        ));
    }

    #[test]
    fn identities_compare_upstream_names_and_desktop_ids() {
        assert_eq!(identity_key("MailCraft"), "mailcraft");
        assert_eq!(
            identity_key("io.github.billsecond.mailcraft"),
            "iogithubbillsecondmailcraft"
        );
        assert_eq!(repo_identity_key("ucslabs/mailcraft"), "mailcraft");
        assert_eq!(repo_identity_key("ucslabs/MailCraft"), "mailcraft");
    }

    #[test]
    fn github_repo_matches_upstream_desktop_app_ids() {
        let installed = InstalledApp {
            key: "desktop:io.github.billsecond.mailcraft".into(),
            app_id: "io.github.billsecond.mailcraft".into(),
            name: "MailCraft".into(),
            version: "0.15.0".into(),
            backend: Backend::Desktop,
            scope: None,
            package: "io.github.billsecond.mailcraft".into(),
            size: None,
            icon: IconRef::None,
            summary: String::new(),
            installed_at: None,
        };
        assert!(github_repo_matches_installed(
            &installed,
            "ucslabs/mailcraft",
            None
        ));
        assert!(!github_repo_matches_installed(
            &installed,
            "other/project",
            None
        ));
    }

    #[test]
    fn flathub_total_requires_a_real_numeric_field() {
        let valid = serde_json::json!({"installs_last_month": 17701, "installs_total": 737219});
        assert_eq!(parse_flathub_stats(&valid), Some(737219));
        assert_eq!(
            parse_flathub_stats(&serde_json::json!({"installs_total": 737219})),
            Some(737219)
        );
        assert_eq!(
            parse_flathub_stats(&serde_json::json!({"installs_total": "737k"})),
            None
        );
    }

    #[test]
    fn download_cleanup_stays_inside_download_directory() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("downloads");
        std::fs::create_dir(&root).unwrap();
        let downloaded = root.join("release.AppImage");
        let installed = temp.path().join("installed.AppImage");
        std::fs::write(&downloaded, b"download").unwrap();
        std::fs::write(&installed, b"installed").unwrap();
        remove_download_file(&root, &installed.to_string_lossy()).unwrap();
        assert!(installed.exists());
        assert!(
            remove_download_file(&root, &root.join("../installed.AppImage").to_string_lossy())
                .is_err()
        );
        remove_download_file(&root, &downloaded.to_string_lossy()).unwrap();
        assert!(!downloaded.exists());
    }

    #[test]
    fn recognizes_only_supported_local_package_extensions() {
        use std::path::Path;
        assert_eq!(
            LocalPackageKind::from_path(Path::new("Orca-x86_64.AppImage")),
            Some(LocalPackageKind::AppImage)
        );
        assert_eq!(
            LocalPackageKind::from_path(Path::new("app.flatpakref")),
            Some(LocalPackageKind::Flatpak)
        );
        assert_eq!(
            LocalPackageKind::from_path(Path::new("package.pkg.tar.zst")),
            Some(LocalPackageKind::Pacman)
        );
        assert_eq!(LocalPackageKind::from_path(Path::new("notes.txt")), None);
    }
}
