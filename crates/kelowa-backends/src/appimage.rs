//! AppImage installation with verification and desktop integration.
//!
//! Kelowa never executes a downloaded AppImage. The payload is inspected with
//! `unsquashfs` (after locating the embedded SquashFS), the icon and desktop
//! metadata are extracted, and only then is the file marked executable.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use kelowa_core::model::{Backend, IconRef, InstalledApp, ProgressEvent};
use kelowa_core::util::safe_file_name;
use kelowa_core::{Error, Result};

use crate::download::{DownloadRequest, download};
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
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppImageOutcome {
    pub installed: InstalledApp,
    /// False when the release did not publish a digest. The UI must tell the
    /// user that the file was not verified.
    pub verified: bool,
    pub path: PathBuf,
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
        tokio::task::spawn_blocking(move || extract_metadata(&path, &app_id, &icon_cache))
            .await
            .map_err(|e| Error::Other(format!("AppImage inspection failed: {e}")))??
    };

    let binary_path = bin_dir.join(&file_name);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&download_path, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| Error::io(&download_path, e))?;
    }
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    // Publish only a complete binary. A pre-existing installation is preserved.
    std::fs::hard_link(&download_path, &binary_path).map_err(|e| Error::io(&binary_path, e))?;

    progress.emit(ProgressEvent::Stage("Integrating with the desktop".into()));
    let icon_path = metadata.icon.as_ref().and_then(|icon| {
        kelowa_desktop::entry::install_icon(&request.app_id, icon)
            .ok()
            .flatten()
    });
    let name = if request.name.is_empty() {
        metadata.name.clone()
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
        version: request.version.clone(),
    };
    if let Err(error) = kelowa_desktop::write_desktop_entry(&spec) {
        let _ = std::fs::remove_file(&binary_path);
        return Err(error);
    }

    let installed = InstalledApp {
        key: format!("appimage:{}", request.app_id),
        app_id: request.app_id.clone(),
        name,
        version: request.version,
        backend: Backend::AppImage,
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
    })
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
    categories: Vec<String>,
    icon: Option<PathBuf>,
}

fn extract_metadata(appimage: &Path, app_id: &str, icon_cache: &Path) -> Result<ExtractedMetadata> {
    let offset = payload_offset(appimage)?;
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
    if let Some(file) = files
        .iter()
        .find(|f| !f.contains('/') && f.ends_with(".desktop"))
    {
        let bytes = read("-cat", Some(file), 256 * 1024)?;
        let text = String::from_utf8_lossy(&bytes);
        metadata.name = desktop_value(&text, "Name").unwrap_or_default();
        metadata.categories = desktop_value(&text, "Categories")
            .unwrap_or_default()
            .split(';')
            .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
            .map(str::to_owned)
            .collect();
    }
    if let Some(icon) = pick_icon(&files)
        && let Ok(bytes) = read("-cat", Some(&icon), 4 * 1024 * 1024)
        && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
    {
        let dest = icon_cache.join(format!("{app_id}-appimage.png"));
        let mut tmp =
            tempfile::NamedTempFile::new_in(icon_cache).map_err(|e| Error::io(icon_cache, e))?;
        tmp.write_all(&bytes).map_err(|e| Error::io(&dest, e))?;
        tmp.persist(&dest).map_err(|e| Error::io(&dest, e.error))?;
        metadata.icon = Some(dest);
    }
    Ok(metadata)
}

fn pick_icon(files: &[String]) -> Option<String> {
    let mut candidates: Vec<&String> = files.iter().filter(|f| f.ends_with(".png")).collect();
    candidates.sort_by_key(|f| {
        let extension_score = if f.ends_with(".svg") { 1 } else { 0 };
        let size = f
            .split('/')
            .filter_map(|part| part.split_once('x'))
            .filter_map(|(w, _)| w.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        (size, extension_score)
    });
    candidates.last().map(|s| (*s).clone())
}

/// Type 2 AppImages embed SquashFS immediately after the runtime section table.
fn payload_offset(path: &Path) -> Result<u64> {
    let invalid =
        || Error::Verification("Expected a native ELF64 type 2 AppImage with SquashFS".into());
    let mut file = std::fs::File::open(path).map_err(|e| Error::io(path, e))?;
    let mut header = [0u8; 64];
    file.read_exact(&mut header).map_err(|_| invalid())?;
    let machine = u16::from_le_bytes([header[18], header[19]]);
    if &header[..6] != b"\x7fELF\x02\x01"
        || &header[8..11] != b"AI\x02"
        || !matches!(
            (std::env::consts::ARCH, machine),
            ("x86_64", 62) | ("aarch64", 183)
        )
    {
        return Err(invalid());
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
    let mut magic = [0; 4];
    file.read_exact(&mut magic).map_err(|_| invalid())?;
    if &magic != b"hsqs" {
        return Err(invalid());
    }
    Ok(offset)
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

    #[test]
    fn rejects_renamed_executables_before_integration() {
        let temp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(temp.path(), [0; 128]).unwrap();
        assert!(payload_offset(temp.path()).is_err());
    }

    #[test]
    fn reads_desktop_values() {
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
            pick_icon(&files).as_deref(),
            Some("usr/share/icons/hicolor/256x256/apps/app.png")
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
        let metadata = extract_metadata(&image, "org.example.Editor", tmp.path()).unwrap();
        assert_eq!(metadata.name, "Example editor");
        assert_eq!(metadata.categories, vec!["Graphics"]);
    }
}
