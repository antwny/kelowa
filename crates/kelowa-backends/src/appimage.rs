//! AppImage installation with verification and desktop integration.
//!
//! Kelowa never executes an AppImage during installation. The embedded
//! SquashFS is read as data to recover its desktop entry and icon.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use kelowa_core::model::{Backend, IconRef, InstalledApp, ProgressEvent};
use kelowa_core::util::safe_file_name;
use kelowa_core::{Error, Result};

use crate::download::{DownloadReport, DownloadRequest, download};
use crate::runner::{CancelToken, command_exists};

type ProgressCallback = Box<dyn FnMut(ProgressEvent) + Send>;

/// A thread-safe progress callback that can be cloned into blocking tasks.
#[derive(Clone)]
pub struct Progress(Arc<Mutex<ProgressCallback>>);

impl Progress {
    pub fn new(callback: impl FnMut(ProgressEvent) + Send + 'static) -> Self {
        Self(Arc::new(Mutex::new(Box::new(callback))))
    }

    pub fn emit(&self, event: ProgressEvent) {
        if let Ok(mut callback) = self.0.lock() {
            callback(event);
        }
    }
}

impl std::fmt::Debug for Progress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Progress")
    }
}

#[derive(Debug, Clone)]
pub struct AppImageRequest {
    pub version: String,
    pub url: String,
    pub app_id: String,
    pub name: String,
    pub summary: String,
    pub categories: Vec<String>,
    pub expected_sha256: Option<String>,
    pub icon_hint: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppImageOutcome {
    pub installed: InstalledApp,
    /// False when the release did not publish a digest. The UI must tell the
    /// user that the file was not verified.
    pub verified: bool,
    pub path: PathBuf,
    pub sha256: String,
}

pub async fn install(
    request: AppImageRequest,
    paths: &kelowa_core::paths::Paths,
    cancel: CancelToken,
    progress: Progress,
) -> Result<AppImageOutcome> {
    if request.app_id != safe_file_name(&request.app_id)
        || !kelowa_core::util::is_safe_token(&request.app_id)
    {
        return Err(Error::InvalidId(request.app_id));
    }
    let file_name = format!("{}.AppImage", safe_file_name(&request.app_id));
    let bin_dir = paths.local_bin_dir();
    std::fs::create_dir_all(&bin_dir).map_err(|e| Error::io(&bin_dir, e))?;
    let staging = tempfile::tempdir_in(&bin_dir).map_err(|e| Error::io(&bin_dir, e))?;
    let download_path = staging.path().join(&file_name);
    progress.emit(ProgressEvent::Stage(format!(
        "Downloading {}",
        request.name
    )));

    let download_progress = progress.clone();
    let report = download(
        DownloadRequest {
            url: request.url.clone(),
            destination: download_path.clone(),
            expected_sha256: request.expected_sha256.clone(),
            max_size: crate::download::DEFAULT_MAX_SIZE,
        },
        cancel.clone(),
        move |written, total| {
            let message = match total {
                Some(total) if total > 0 => format!(
                    "{} of {}",
                    kelowa_core::util::human_bytes(written),
                    kelowa_core::util::human_bytes(total)
                ),
                _ => kelowa_core::util::human_bytes(written),
            };
            match total.filter(|t| *t > 0) {
                Some(total) => download_progress.emit(ProgressEvent::Fraction(
                    (written as f32 / total as f32).clamp(0.0, 1.0),
                    message,
                )),
                None => download_progress.emit(ProgressEvent::Log(message)),
            }
        },
    )
    .await?;

    integrate(request, paths, cancel, progress, download_path, report).await
}

/// Integrates a file selected by the user without moving or changing the
/// original. The managed copy is validated before it becomes executable.
pub async fn install_local(
    source: &Path,
    request: AppImageRequest,
    paths: &kelowa_core::paths::Paths,
    cancel: CancelToken,
    progress: Progress,
) -> Result<AppImageOutcome> {
    let source = source.canonicalize().map_err(|e| Error::io(source, e))?;
    if !source.is_file()
        || !source
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.to_ascii_lowercase().ends_with(".appimage"))
    {
        return Err(Error::UnsafePath(source.display().to_string()));
    }
    let size = source.metadata().map_err(|e| Error::io(&source, e))?.len();
    if size == 0 || size > crate::download::DEFAULT_MAX_SIZE {
        return Err(Error::Verification("AppImage has an invalid size".into()));
    }
    let bin_dir = paths.local_bin_dir();
    std::fs::create_dir_all(&bin_dir).map_err(|e| Error::io(&bin_dir, e))?;
    let staging = tempfile::tempdir_in(&bin_dir).map_err(|e| Error::io(&bin_dir, e))?;
    let staged = staging
        .path()
        .join(format!("{}.AppImage", safe_file_name(&request.app_id)));
    progress.emit(ProgressEvent::Stage(format!(
        "Copying {}",
        source.display()
    )));
    let destination = staged.clone();
    let copy_cancel = cancel.clone();
    let copy_progress = progress.clone();
    let copied = tokio::task::spawn_blocking(move || -> Result<DownloadReport> {
        use sha2::{Digest, Sha256};
        let mut input = std::fs::File::open(&source).map_err(|e| Error::io(&source, e))?;
        let mut output =
            std::fs::File::create(&destination).map_err(|e| Error::io(&destination, e))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        let mut bytes = 0u64;
        loop {
            if copy_cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let count = input.read(&mut buffer).map_err(|e| Error::io(&source, e))?;
            if count == 0 {
                break;
            }
            bytes += count as u64;
            if bytes > crate::download::DEFAULT_MAX_SIZE {
                return Err(Error::Verification("AppImage exceeds size limit".into()));
            }
            output
                .write_all(&buffer[..count])
                .map_err(|e| Error::io(&destination, e))?;
            hasher.update(&buffer[..count]);
            copy_progress.emit(ProgressEvent::Fraction(
                (bytes as f32 / size as f32).clamp(0.0, 1.0),
                format!(
                    "{} of {}",
                    kelowa_core::util::human_bytes(bytes),
                    kelowa_core::util::human_bytes(size)
                ),
            ));
        }
        output.sync_all().map_err(|e| Error::io(&destination, e))?;
        Ok(DownloadReport {
            path: destination,
            bytes,
            sha256: hex::encode(hasher.finalize()),
            verified: false,
        })
    })
    .await
    .map_err(|e| Error::Other(format!("AppImage copy failed: {e}")))??;
    integrate(request, paths, cancel, progress, staged, copied).await
}

async fn integrate(
    request: AppImageRequest,
    paths: &kelowa_core::paths::Paths,
    cancel: CancelToken,
    progress: Progress,
    download_path: PathBuf,
    report: DownloadReport,
) -> Result<AppImageOutcome> {
    if request.app_id != safe_file_name(&request.app_id)
        || !kelowa_core::util::is_safe_token(&request.app_id)
    {
        return Err(Error::InvalidId(request.app_id));
    }
    let file_name = format!("{}.AppImage", request.app_id);
    let bin_dir = paths.local_bin_dir();
    if cancel.is_cancelled() {
        let _ = std::fs::remove_file(&download_path);
        return Err(Error::Cancelled);
    }

    progress.emit(ProgressEvent::Stage("Inspecting AppImage metadata".into()));
    let icon_cache = paths.icon_cache_dir();
    std::fs::create_dir_all(&icon_cache).map_err(|e| Error::io(&icon_cache, e))?;
    let metadata = {
        let path = download_path.clone();
        let app_id = request.app_id.clone();
        let icon_cache = icon_cache.clone();
        tokio::task::spawn_blocking(move || {
            let payload = inspect_payload(&path)?;
            match payload.filesystem {
                AppImageFilesystem::SquashFs => {
                    extract_metadata_rust(&path, payload.offset, &app_id, &icon_cache).or_else(
                        |_| {
                            if command_exists("unsquashfs") {
                                extract_metadata(&path, payload.offset, &app_id, &icon_cache)
                            } else {
                                Ok(ExtractedMetadata::default())
                            }
                        },
                    )
                }
                AppImageFilesystem::DwarFs => {
                    extract_metadata_dwarfs(&path, payload.offset, &app_id, &icon_cache)
                }
            }
        })
        .await
        .map_err(|e| Error::Other(format!("AppImage inspection failed: {e}")))??
    };

    let binary_path = bin_dir.join(&file_name);
    if binary_path.exists() || binary_path.is_symlink() {
        let entry = paths
            .applications_dir()
            .join(format!("{}.desktop", request.app_id));
        let content = std::fs::read_to_string(&entry).unwrap_or_default();
        if !content.lines().any(|line| line == "X-Kelowa-Managed=true")
            || !content
                .lines()
                .any(|line| line == format!("X-Kelowa-AppId={}", request.app_id))
        {
            return Err(Error::UnsafePath(binary_path.display().to_string()));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&download_path, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| Error::io(&download_path, e))?;
    }
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    progress.emit(ProgressEvent::Stage("Integrating with the desktop".into()));
    let icon_source = metadata.icon.as_ref().or(request.icon_hint.as_ref());
    let (icon_path, icon_backup) = if let Some(icon) = icon_source {
        match IconBackup::prepare(&request.app_id, icon) {
            Ok(backup) => match kelowa_desktop::entry::install_icon(&request.app_id, icon) {
                Ok(path) => (path, Some(backup)),
                Err(_) => (None, None),
            },
            Err(_) => (None, None),
        }
    } else {
        (None, None)
    };
    let name = if !metadata.name.is_empty() && (request.name.is_empty() || request.url.is_empty()) {
        metadata.name.clone()
    } else if request.name.is_empty() {
        request.app_id.clone()
    } else {
        request.name.clone()
    };
    let categories = if request.categories.is_empty() {
        metadata.categories.clone()
    } else {
        request.categories.clone()
    };
    let spec = kelowa_desktop::DesktopEntrySpec {
        app_id: request.app_id.clone(),
        name: name.clone(),
        comment: request.summary.clone(),
        exec: binary_path.clone(),
        icon: icon_path.clone(),
        categories,
        terminal: false,
        login: metadata.login.filter(|_| request.url.is_empty()),
        version: request.version.clone(),
    };
    if let Err(error) = publish_binary_and_entry(&download_path, &binary_path, || {
        kelowa_desktop::write_desktop_entry(&spec).map(|_| ())
    }) {
        if let Some(backup) = icon_backup {
            backup.rollback().map_err(|restore| {
                Error::Other(format!(
                    "AppImage publication failed ({error}); icon rollback failed ({restore})"
                ))
            })?;
        }
        return Err(error);
    }

    let installed = InstalledApp {
        key: format!("appimage:{}", request.app_id),
        app_id: request.app_id.clone(),
        name,
        version: request.version,
        backend: Backend::AppImage,
        scope: None,
        package: binary_path.to_string_lossy().into_owned(),
        size: Some(report.bytes),
        icon: icon_path
            .map(|p| IconRef::Local(p.to_string_lossy().into_owned()))
            .unwrap_or(IconRef::None),
        summary: request.summary,
        installed_at: Some(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        ),
    };
    progress.emit(ProgressEvent::Done(format!(
        "{} installed{}",
        request.app_id,
        if report.verified {
            " and verified"
        } else {
            " (no published checksum to verify)"
        }
    )));
    Ok(AppImageOutcome {
        installed,
        verified: report.verified,
        path: binary_path,
        sha256: report.sha256,
    })
}

/// Preserve the current icon while publishing its executable and desktop entry.
struct IconBackup {
    target: PathBuf,
    previous: Option<PathBuf>,
    _directory: tempfile::TempDir,
}

impl IconBackup {
    fn prepare(app_id: &str, source: &Path) -> Result<Self> {
        if !source.is_file() {
            return Err(Error::UnsafePath(source.display().to_string()));
        }
        let target = kelowa_desktop::entry::icon_install_target(app_id, source);
        Self::for_target(target)
    }

    fn for_target(target: PathBuf) -> Result<Self> {
        let parent = target
            .parent()
            .ok_or_else(|| Error::UnsafePath(target.display().to_string()))?;
        std::fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
        let directory = tempfile::tempdir_in(parent).map_err(|error| Error::io(parent, error))?;
        let previous = if target.exists() || target.is_symlink() {
            if target.is_symlink() {
                return Err(Error::UnsafePath(target.display().to_string()));
            }
            let backup = directory.path().join("previous-icon");
            std::fs::copy(&target, &backup).map_err(|error| Error::io(&target, error))?;
            Some(backup)
        } else {
            None
        };
        Ok(Self {
            target,
            previous,
            _directory: directory,
        })
    }

    fn rollback(self) -> Result<()> {
        if let Some(previous) = self.previous.as_ref() {
            std::fs::rename(previous, &self.target)
                .map_err(|error| Error::io(&self.target, error))?;
        } else if self.target.exists() {
            std::fs::remove_file(&self.target).map_err(|error| Error::io(&self.target, error))?;
        }
        Ok(())
    }
}

/// Keep the previous executable available until the desktop entry is published.
/// Both executable paths share a filesystem.
fn publish_binary_and_entry(
    staged: &Path,
    target: &Path,
    write_entry: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| Error::UnsafePath(target.display().to_string()))?;
    let rollback_dir = tempfile::tempdir_in(parent).map_err(|error| Error::io(parent, error))?;
    let previous = rollback_dir.path().join("previous.AppImage");
    let had_previous = target.exists() || target.is_symlink();
    if had_previous {
        std::fs::rename(target, &previous).map_err(|error| Error::io(target, error))?;
    }
    if let Err(error) = std::fs::rename(staged, target) {
        if had_previous {
            std::fs::rename(&previous, target).map_err(|restore| {
                Error::Other(format!(
                    "cannot install AppImage ({error}) or restore previous executable: {restore}"
                ))
            })?;
        }
        return Err(Error::io(target, error));
    }
    if let Err(error) = write_entry() {
        std::fs::remove_file(target).map_err(|remove| {
            Error::Other(format!(
                "desktop entry failed ({error}); cannot remove new executable: {remove}"
            ))
        })?;
        if had_previous {
            std::fs::rename(&previous, target).map_err(|restore| {
                Error::Other(format!(
                    "desktop entry failed ({error}); cannot restore previous executable: {restore}"
                ))
            })?;
        }
        return Err(error);
    }
    Ok(())
}

/// Removes the binary and the desktop entry Kelowa created.
pub fn uninstall(app_id: &str, paths: &kelowa_core::paths::Paths) -> Result<bool> {
    let binary = paths
        .local_bin_dir()
        .join(format!("{}.AppImage", safe_file_name(app_id)));
    if app_id != safe_file_name(app_id) || !kelowa_desktop::entry::remove_desktop_entry(app_id)? {
        return Err(Error::Verification("Missing managed desktop entry".into()));
    }
    let mut removed = true;
    if binary.is_file() {
        std::fs::remove_file(&binary).map_err(|e| Error::io(&binary, e))?;
        removed = true;
    }

    Ok(removed)
}

#[derive(Debug, Default)]
struct ExtractedMetadata {
    name: String,
    login: Option<kelowa_desktop::entry::LoginHandler>,
    categories: Vec<String>,
    icon: Option<PathBuf>,
}

const MAX_APPIMAGE_FILES: usize = 100_000;

fn extract_metadata_rust(
    appimage: &Path,
    offset: u64,
    app_id: &str,
    icon_cache: &Path,
) -> Result<ExtractedMetadata> {
    use backhand::{FilesystemReader, InnerNode};
    let mut file = std::fs::File::open(appimage).map_err(|e| Error::io(appimage, e))?;
    file.seek(SeekFrom::Start(offset + 4))
        .map_err(|e| Error::io(appimage, e))?;
    let mut count = [0u8; 4];
    file.read_exact(&mut count)
        .map_err(|e| Error::io(appimage, e))?;
    if u32::from_le_bytes(count) > MAX_APPIMAGE_FILES as u32 {
        return Err(Error::Verification(
            "AppImage contains too many files".into(),
        ));
    }
    let filesystem =
        FilesystemReader::from_reader_with_offset(std::io::BufReader::new(file), offset)
            .map_err(|e| Error::Verification(format!("Invalid AppImage filesystem: {e}")))?;
    let files: Vec<_> = filesystem
        .files()
        .filter_map(|node| {
            let path = node.fullpath.strip_prefix("/").ok()?.to_str()?;
            if path
                .split('/')
                .all(|part| !part.is_empty() && part != "." && part != "..")
            {
                Some((path.to_owned(), node))
            } else {
                None
            }
        })
        .collect();
    let read = |name: &str, limit: u64| -> Result<Vec<u8>> {
        let node = files
            .iter()
            .find(|(path, _)| path == name)
            .ok_or_else(|| Error::Verification("AppImage metadata is missing".into()))?
            .1;
        let InnerNode::File(file) = &node.inner else {
            return Err(Error::Verification(
                "AppImage metadata is not a regular file".into(),
            ));
        };
        let mut bytes = Vec::new();
        filesystem
            .file(file)
            .reader_checked()
            .map_err(|e| Error::Verification(e.to_string()))?
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| Error::Verification(e.to_string()))?;
        if bytes.len() as u64 > limit {
            return Err(Error::Verification("AppImage metadata is too large".into()));
        }
        Ok(bytes)
    };
    let mut metadata = ExtractedMetadata::default();
    let mut declared_icon = None;
    if let Some((desktop, _)) = files
        .iter()
        .find(|(path, _)| !path.contains('/') && path.ends_with(".desktop"))
        && let Ok(bytes) = read(desktop, 256 * 1024)
    {
        let text = String::from_utf8_lossy(&bytes);
        metadata.read_identity(&text);
        declared_icon = desktop_value(&text, "Icon");
        metadata.categories = desktop_value(&text, "Categories")
            .unwrap_or_default()
            .split(';')
            .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
            .map(str::to_owned)
            .collect();
    }
    let names: Vec<String> = files.iter().map(|(path, _)| path.clone()).collect();
    if let Some(icon) = pick_icon(&names, declared_icon.as_deref())
        && let Ok(bytes) = read(&icon, 4 * 1024 * 1024)
        && let Some(extension) = valid_icon_extension(&icon, &bytes)
    {
        let dest = icon_cache.join(format!("{app_id}-appimage.{extension}"));
        let mut tmp =
            tempfile::NamedTempFile::new_in(icon_cache).map_err(|e| Error::io(icon_cache, e))?;
        tmp.write_all(&bytes).map_err(|e| Error::io(&dest, e))?;
        tmp.persist(&dest).map_err(|e| Error::io(&dest, e.error))?;
        metadata.icon = Some(dest);
    }
    Ok(metadata)
}

fn extract_metadata_dwarfs(
    appimage: &Path,
    offset: u64,
    app_id: &str,
    icon_cache: &Path,
) -> Result<ExtractedMetadata> {
    use squishy::dwarfs::{DwarFS, DwarFSEntryKind};

    let filesystem = DwarFS::from_path_with_offset(appimage, offset)
        .map_err(|e| Error::Verification(format!("Invalid DwarFS AppImage filesystem: {e}")))?;
    let mut files = Vec::new();
    let mut entry_count = 0;
    for entry in filesystem.entries() {
        entry_count += 1;
        if entry_count > MAX_APPIMAGE_FILES {
            return Err(Error::Verification(
                "AppImage contains too many files".into(),
            ));
        }
        let Some(path) = entry.path.strip_prefix("/").ok().and_then(Path::to_str) else {
            continue;
        };
        if !path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        {
            continue;
        }
        files.push((path.to_owned(), entry.path, entry.size, entry.kind));
    }

    let mut filesystem = filesystem;
    let mut read = |name: &str, limit: u64| -> Result<Vec<u8>> {
        let (_, path, size, kind) = files
            .iter()
            .find(|(path, _, _, _)| path == name)
            .ok_or_else(|| Error::Verification("AppImage metadata is missing".into()))?;
        if *kind != DwarFSEntryKind::File {
            return Err(Error::Verification(
                "AppImage metadata is not a regular file".into(),
            ));
        }
        if *size > limit {
            return Err(Error::Verification("AppImage metadata is too large".into()));
        }
        let bytes = filesystem
            .read_file(path)
            .map_err(|e| Error::Verification(format!("Could not read DwarFS metadata: {e}")))?;
        if bytes.len() as u64 > limit {
            return Err(Error::Verification("AppImage metadata is too large".into()));
        }
        Ok(bytes)
    };

    let mut metadata = ExtractedMetadata::default();
    let mut declared_icon = None;
    if let Some((desktop, _, _, _)) = files.iter().find(|(path, _, _, kind)| {
        !path.contains('/') && path.ends_with(".desktop") && *kind == DwarFSEntryKind::File
    }) && let Ok(bytes) = read(desktop, 256 * 1024)
    {
        let text = String::from_utf8_lossy(&bytes);
        metadata.read_identity(&text);
        declared_icon = desktop_value(&text, "Icon");
        metadata.categories = desktop_value(&text, "Categories")
            .unwrap_or_default()
            .split(';')
            .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
            .map(str::to_owned)
            .collect();
    }
    let names: Vec<String> = files.iter().map(|(path, _, _, _)| path.clone()).collect();
    if let Some(icon) = pick_icon(&names, declared_icon.as_deref())
        && let Ok(bytes) = read(&icon, 4 * 1024 * 1024)
        && let Some(extension) = valid_icon_extension(&icon, &bytes)
    {
        let dest = icon_cache.join(format!("{app_id}-appimage.{extension}"));
        let mut tmp =
            tempfile::NamedTempFile::new_in(icon_cache).map_err(|e| Error::io(icon_cache, e))?;
        tmp.write_all(&bytes).map_err(|e| Error::io(&dest, e))?;
        tmp.persist(&dest).map_err(|e| Error::io(&dest, e.error))?;
        metadata.icon = Some(dest);
    }
    Ok(metadata)
}

fn extract_metadata(
    appimage: &Path,
    offset: u64,
    app_id: &str,
    icon_cache: &Path,
) -> Result<ExtractedMetadata> {
    if !command_exists("unsquashfs") {
        return Err(Error::CommandMissing("unsquashfs".into()));
    }
    let offset = offset.to_string();
    let read = |mode: &str, member: Option<&str>, limit: usize| -> Result<Vec<u8>> {
        use std::process::{Command, Stdio};
        let mut cmd = Command::new("unsquashfs");
        cmd.args(["-offset", &offset, "-no-wildcards", mode])
            .arg(appimage);
        if let Some(member) = member {
            cmd.arg(member);
        }
        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| Error::io(appimage, e))?;
        let mut bytes = Vec::new();
        let count = child
            .stdout
            .take()
            .unwrap()
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes);
        if count.is_err() || bytes.len() > limit {
            let _ = child.kill();
        }
        let status = child.wait().map_err(|e| Error::io(appimage, e))?;
        count.map_err(|e| Error::io(appimage, e))?;
        if !status.success() || bytes.len() > limit {
            return Err(Error::Verification(
                "Invalid or oversized AppImage metadata".into(),
            ));
        }
        Ok(bytes)
    };
    let listing = read("-l", None, 8 * 1024 * 1024)?;
    let files: Vec<String> = String::from_utf8_lossy(&listing)
        .lines()
        .filter_map(|line| line.strip_prefix("squashfs-root/"))
        .filter(|file| {
            file.split('/')
                .all(|part| !part.is_empty() && part != "." && part != "..")
        })
        .map(str::to_owned)
        .collect();
    let mut metadata = ExtractedMetadata::default();
    let mut declared_icon = None;
    if let Some(file) = files
        .iter()
        .find(|f| !f.contains('/') && f.ends_with(".desktop"))
    {
        let bytes = read("-cat", Some(file), 256 * 1024)?;
        let text = String::from_utf8_lossy(&bytes);
        metadata.read_identity(&text);
        declared_icon = desktop_value(&text, "Icon");
        metadata.categories = desktop_value(&text, "Categories")
            .unwrap_or_default()
            .split(';')
            .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
            .map(str::to_owned)
            .collect();
    }
    if let Some(icon) = pick_icon(&files, declared_icon.as_deref())
        && let Ok(bytes) = read("-cat", Some(&icon), 4 * 1024 * 1024)
        && let Some(extension) = valid_icon_extension(&icon, &bytes)
    {
        let dest = icon_cache.join(format!("{app_id}-appimage.{extension}"));
        let mut tmp =
            tempfile::NamedTempFile::new_in(icon_cache).map_err(|e| Error::io(icon_cache, e))?;
        tmp.write_all(&bytes).map_err(|e| Error::io(&dest, e))?;
        tmp.persist(&dest).map_err(|e| Error::io(&dest, e.error))?;
        metadata.icon = Some(dest);
    }
    Ok(metadata)
}

fn pick_icon(files: &[String], declared: Option<&str>) -> Option<String> {
    let declared = declared.and_then(|value| {
        std::path::Path::new(value)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .map(str::to_owned)
    });
    let mut candidates: Vec<&String> = files
        .iter()
        .filter(|f| f.ends_with(".png") || f.ends_with(".svg"))
        .collect();
    candidates.sort_by_key(|f| {
        let stem = std::path::Path::new(f)
            .file_stem()
            .and_then(|stem| stem.to_str());
        let matches_declared = declared.as_deref().is_some_and(|name| stem == Some(name));
        let in_apps_dir = f.contains("/apps/") || !f.contains('/');
        let size = f
            .split('/')
            .filter_map(|part| part.split_once('x'))
            .filter_map(|(w, _)| w.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        let png = f.ends_with(".png");
        (matches_declared, in_apps_dir, size, png)
    });
    candidates.last().map(|s| (*s).clone())
}

fn valid_icon_extension(path: &str, bytes: &[u8]) -> Option<&'static str> {
    if path.ends_with(".png") && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if path.ends_with(".svg") {
        let prefix = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
        if prefix.contains("<svg") {
            return Some("svg");
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AppImageFilesystem {
    SquashFs,
    DwarFs,
}

struct AppImagePayload {
    offset: u64,
    filesystem: AppImageFilesystem,
}

/// Type 2 AppImages embed their filesystem after the ELF runtime section table.
fn inspect_payload(path: &Path) -> Result<AppImagePayload> {
    let invalid = || Error::Verification("Not a complete native ELF64 type 2 AppImage".into());
    let mut file = std::fs::File::open(path).map_err(|e| Error::io(path, e))?;
    let mut header = [0u8; 64];
    file.read_exact(&mut header).map_err(|_| invalid())?;
    let machine = u16::from_le_bytes([header[18], header[19]]);
    if &header[..6] != b"\x7fELF\x02\x01" {
        return Err(invalid());
    }
    if &header[8..10] != b"AI" || header[10] != 2 {
        return Err(Error::Unsupported(
            "Kelowa supports native type 2 AppImages, not this AppImage runtime format".into(),
        ));
    }
    if !matches!(
        (std::env::consts::ARCH, machine),
        ("x86_64", 62) | ("aarch64", 183)
    ) {
        return Err(Error::Unsupported(
            "AppImage architecture does not match this system".into(),
        ));
    }
    let section = u64::from_le_bytes(header[40..48].try_into().unwrap());
    let size = u16::from_le_bytes([header[58], header[59]]);
    let count = u16::from_le_bytes([header[60], header[61]]);
    if section < 64 || size != 64 || count == 0 {
        return Err(invalid());
    }
    let offset = section
        .checked_add(u64::from(size) * u64::from(count))
        .ok_or_else(invalid)?;
    file.seek(SeekFrom::Start(offset)).map_err(|_| invalid())?;
    let mut magic = [0; 8];
    file.read_exact(&mut magic).map_err(|_| invalid())?;
    let filesystem = if &magic[..4] == b"hsqs" {
        AppImageFilesystem::SquashFs
    } else if &magic[..6] == b"DWARFS" {
        let version = (magic[6], magic[7]);
        if version.0 != 2 || !(3..=5).contains(&version.1) {
            return Err(Error::Unsupported(format!(
                "DwarFS version {}.{} is not supported (supported versions: 2.3–2.5)",
                version.0, version.1
            )));
        }
        AppImageFilesystem::DwarFs
    } else {
        return Err(Error::Unsupported(
            "AppImage embeds an unrecognized filesystem; Kelowa supports SquashFS and DwarFS 2.3–2.5"
                .into(),
        ));
    };
    Ok(AppImagePayload { offset, filesystem })
}

impl ExtractedMetadata {
    fn read_identity(&mut self, text: &str) {
        self.name = desktop_value(text, "Name").unwrap_or_default();
        self.login = match desktop_value(text, "Exec").as_deref() {
            Some("AppRun %u" | "AppRun %U") => desktop_value(text, "MimeType")
                .and_then(|mime| kelowa_desktop::entry::LoginHandler::declared(&self.name, &mime)),
            _ => None,
        };
    }
}

fn desktop_value(text: &str, key: &str) -> Option<String> {
    let mut in_main = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        if let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            return Some(v.trim().to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn appimage_with_payload(machine: u16, payload: &[u8]) -> tempfile::NamedTempFile {
        use std::io::Write;

        let mut image = tempfile::NamedTempFile::new().unwrap();
        let mut header = [0u8; 64];
        header[..6].copy_from_slice(b"\x7fELF\x02\x01");
        header[8..11].copy_from_slice(b"AI\x02");
        header[18..20].copy_from_slice(&machine.to_le_bytes());
        header[40..48].copy_from_slice(&64u64.to_le_bytes());
        header[58..60].copy_from_slice(&64u16.to_le_bytes());
        header[60..62].copy_from_slice(&1u16.to_le_bytes());
        image.write_all(&header).unwrap();
        image.write_all(&[0; 64]).unwrap();
        image.write_all(payload).unwrap();
        image.flush().unwrap();
        image
    }

    fn host_machine() -> u16 {
        match std::env::consts::ARCH {
            "x86_64" => 62,
            "aarch64" => 183,
            _ => panic!("unsupported test architecture"),
        }
    }

    #[test]
    fn failed_desktop_publication_restores_previous_appimage() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("app.AppImage");
        let staged = dir.path().join("new.AppImage");
        std::fs::write(&target, b"previous").unwrap();
        std::fs::write(&staged, b"candidate").unwrap();
        assert!(
            publish_binary_and_entry(&staged, &target, || {
                Err(Error::Other("desktop write failed".into()))
            })
            .is_err()
        );
        assert_eq!(std::fs::read(&target).unwrap(), b"previous");
    }

    #[test]
    fn failed_first_desktop_publication_leaves_no_executable() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("app.AppImage");
        let staged = dir.path().join("new.AppImage");
        std::fs::write(&staged, b"candidate").unwrap();
        assert!(
            publish_binary_and_entry(&staged, &target, || {
                Err(Error::Other("desktop write failed".into()))
            })
            .is_err()
        );
        assert!(!target.exists());
    }

    #[test]
    fn icon_rollback_restores_existing_icon_and_removes_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join("existing.svg");
        std::fs::write(&existing, b"old icon").unwrap();
        let backup = IconBackup::for_target(existing.clone()).unwrap();
        std::fs::write(&existing, b"new icon").unwrap();
        backup.rollback().unwrap();
        assert_eq!(std::fs::read(&existing).unwrap(), b"old icon");

        let fresh = dir.path().join("fresh.svg");
        let backup = IconBackup::for_target(fresh.clone()).unwrap();
        std::fs::write(&fresh, b"new icon").unwrap();
        backup.rollback().unwrap();
        assert!(!fresh.exists());
    }

    #[test]
    fn rejects_renamed_executables_before_integration() {
        let temp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(temp.path(), [0; 128]).unwrap();
        assert!(inspect_payload(temp.path()).is_err());
    }

    #[test]
    fn recognizes_supported_appimage_filesystems() {
        let squashfs = appimage_with_payload(host_machine(), b"hsqs\0\0\0\0");
        assert_eq!(
            inspect_payload(squashfs.path()).unwrap().filesystem,
            AppImageFilesystem::SquashFs
        );

        let dwarfs = appimage_with_payload(host_machine(), b"DWARFS\x02\x05");
        assert_eq!(
            inspect_payload(dwarfs.path()).unwrap().filesystem,
            AppImageFilesystem::DwarFs
        );
    }

    #[test]
    fn reports_unsupported_appimage_filesystems_separately() {
        let image = appimage_with_payload(host_machine(), b"UNKNOWN!");
        assert!(matches!(
            inspect_payload(image.path()),
            Err(Error::Unsupported(_))
        ));
    }

    #[test]
    fn rejects_wrong_architecture_and_truncated_payloads() {
        let other_machine = if host_machine() == 62 { 183 } else { 62 };
        let wrong_architecture = appimage_with_payload(other_machine, b"hsqs\0\0\0\0");
        assert!(matches!(
            inspect_payload(wrong_architecture.path()),
            Err(Error::Unsupported(_))
        ));

        let truncated = appimage_with_payload(host_machine(), b"");
        assert!(matches!(
            inspect_payload(truncated.path()),
            Err(Error::Verification(_))
        ));
    }

    #[test]
    fn rejects_malformed_dwarfs_payloads() {
        let image = appimage_with_payload(host_machine(), b"DWARFS\x02\x05");
        let cache = tempfile::tempdir().unwrap();
        assert!(matches!(
            extract_metadata_dwarfs(image.path(), 128, "example", cache.path()),
            Err(Error::Verification(_))
        ));
    }

    #[test]
    fn reads_desktop_values() {
        let mut metadata = ExtractedMetadata::default();
        metadata.read_identity(
            "[Desktop Entry]\nName=Lumo\nExec=AppRun %u\nMimeType=x-scheme-handler/proton-lumo;",
        );
        assert_eq!(
            metadata.login.unwrap().mime(),
            "x-scheme-handler/proton-lumo"
        );
        metadata.read_identity(
            "[Desktop Entry]\nName=Lumo\nExec=AppRun %F\nMimeType=x-scheme-handler/proton-lumo;",
        );
        assert!(metadata.login.is_none());
        let text = "[Desktop Entry]\nName=Example\nCategories=Utility;Network;\n";
        assert_eq!(desktop_value(text, "Name").as_deref(), Some("Example"));
        assert_eq!(
            desktop_value(text, "Categories").as_deref(),
            Some("Utility;Network;")
        );
    }

    #[test]
    fn picks_highest_resolution_icon() {
        let files = vec![
            "usr/share/icons/hicolor/48x48/apps/app.png".to_string(),
            "usr/share/icons/hicolor/256x256/apps/app.png".to_string(),
        ];
        assert_eq!(
            pick_icon(&files, None).as_deref(),
            Some("usr/share/icons/hicolor/256x256/apps/app.png")
        );
    }

    #[test]
    fn accepts_embedded_svg_icon() {
        let files = vec!["usr/share/icons/hicolor/scalable/apps/app.svg".to_string()];
        assert_eq!(
            pick_icon(&files, Some("app")).as_deref(),
            Some(files[0].as_str())
        );
        assert_eq!(
            valid_icon_extension(&files[0], b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            Some("svg")
        );
    }

    #[test]
    fn prefers_icon_named_by_embedded_desktop_entry() {
        let files = vec![
            "usr/share/icons/hicolor/512x512/apps/unrelated.png".to_string(),
            "usr/share/icons/hicolor/128x128/apps/orca.png".to_string(),
        ];
        assert_eq!(
            pick_icon(&files, Some("orca")).as_deref(),
            Some(files[1].as_str())
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_embedded_icon_without_unsquashfs() {
        let temp = tempfile::tempdir().unwrap();
        let mut squashfs = backhand::FilesystemWriter::default();
        let header = backhand::NodeHeader::default();
        squashfs
            .push_file(
                std::io::Cursor::new(
                    b"[Desktop Entry]\nName=Own name\nIcon=own-icon\nCategories=Utility;\n"
                        .to_vec(),
                ),
                "example.desktop",
                header,
            )
            .unwrap();
        squashfs.push_dir("usr", header).unwrap();
        squashfs.push_dir("usr/share", header).unwrap();
        squashfs.push_dir("usr/share/icons", header).unwrap();
        squashfs.push_dir("usr/share/icons/apps", header).unwrap();
        squashfs
            .push_file(
                std::io::Cursor::new(b"\x89PNG\r\n\x1a\nicon".to_vec()),
                "usr/share/icons/apps/own-icon.png",
                header,
            )
            .unwrap();
        let mut payload = std::io::Cursor::new(Vec::new());
        squashfs.write(&mut payload).unwrap();
        let mut image = vec![0u8; 128];
        image[..6].copy_from_slice(b"\x7fELF\x02\x01");
        image[8..11].copy_from_slice(b"AI\x02");
        image[18] = if cfg!(target_arch = "aarch64") {
            183
        } else {
            62
        };
        image[40] = 64;
        image[58] = 64;
        image[60] = 1;
        image.extend(payload.into_inner());
        let appimage = temp.path().join("example.AppImage");
        std::fs::write(&appimage, image).unwrap();
        let offset = inspect_payload(&appimage).unwrap().offset;
        let metadata =
            extract_metadata_rust(&appimage, offset, "local.example", temp.path()).unwrap();
        assert_eq!(metadata.name, "Own name");
        assert_eq!(metadata.categories, ["Utility"]);
        assert_eq!(
            std::fs::read(metadata.icon.unwrap()).unwrap(),
            b"\x89PNG\r\n\x1a\nicon"
        );
    }
}

#[cfg(all(
    test,
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod integration {
    use super::*;

    // Opt in on builders with squashfs-tools installed. The synthetic ELF is never executed.
    #[test]
    #[ignore = "requires mksquashfs and unsquashfs"]
    fn reads_real_squashfs_image() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("appdir");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(
            root.join("org.example.Editor.desktop"),
            "[Desktop Entry]\nType=Application\nName=Example editor\nCategories=Graphics;\n",
        )
        .unwrap();
        let payload = tmp.path().join("filesystem");
        assert!(
            std::process::Command::new("mksquashfs")
                .arg(&root)
                .arg(&payload)
                .args(["-noappend", "-processors", "1", "-quiet"])
                .status()
                .unwrap()
                .success()
        );
        let mut header = vec![0; 128];
        header[..6].copy_from_slice(b"\x7fELF\x02\x01");
        header[8..11].copy_from_slice(b"AI\x02");
        header[18] = if cfg!(target_arch = "aarch64") {
            183
        } else {
            62
        };
        header[40] = 64;
        header[58] = 64;
        header[60] = 1;
        header.extend(std::fs::read(payload).unwrap());
        let image = tmp.path().join("test.AppImage");
        std::fs::write(&image, header).unwrap();
        let offset = inspect_payload(&image).unwrap().offset;
        let metadata = extract_metadata(&image, offset, "org.example.Editor", tmp.path()).unwrap();
        assert_eq!(metadata.name, "Example editor");
        assert_eq!(metadata.categories, vec!["Graphics"]);
    }
}
