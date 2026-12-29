//! Local conversion only: never install the package or run its contents.
mod libs;
mod stage;

use crate::{CancelToken, CommandSpec};
use kelowa_core::{Error, Result, util::safe_file_name};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn brew_prefix() -> PathBuf {
    std::env::var_os("HOMEBREW_PREFIX")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| "/home/linuxbrew/.linuxbrew".into())
}

const RUNTIME_MAX_SIZE: u64 = 16 * 1024 * 1024;
const RUNTIME_RELEASE: &str = "20251108";

fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

// Desktop launchers often do not inherit the shell's Homebrew PATH.
// Resolve tools before entering staging directories, ignoring relative PATH entries.
fn tool(name: &str, formula: &str) -> Result<String> {
    let prefix = brew_prefix();
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .chain([
            prefix.join("bin"),
            prefix.join("opt").join(formula).join("bin"),
        ])
        .map(|dir| dir.join(name))
        .filter(|path| is_executable_file(path))
        .filter_map(|p| p.into_os_string().into_string().ok())
        .next()
        .ok_or_else(|| Error::CommandMissing(format!("{name} (brew install {formula})")))
}

/// Pinned standalone type-2 runtime published by AppImage/type2-runtime.
/// The SHA-256 is verified before the runtime is cached or used.
fn runtime_download() -> Result<(&'static str, &'static str)> {
    match std::env::consts::ARCH {
        "x86_64" => Ok((
            "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64",
            "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d",
        )),
        "aarch64" => Ok((
            "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-aarch64",
            "00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444",
        )),
        arch => Err(Error::Unsupported(format!(
            "No pinned AppImage runtime for architecture {arch}"
        ))),
    }
}

fn bundled_runtime_path() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()?
        .parent()
        .map(|usr| usr.join("lib/kelowa/runtime"))
        .filter(|path| path.is_absolute() && path.is_file())
}

fn cached_runtime_path() -> PathBuf {
    kelowa_core::Paths::resolve()
        .app_cache_dir()
        .join("runtime")
        .join(format!(
            "type2-runtime-{RUNTIME_RELEASE}-{}",
            std::env::consts::ARCH
        ))
}

async fn read_runtime(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::metadata(path).map_err(|e| Error::io(path, e))?;
    if !meta.is_file() || meta.len() > RUNTIME_MAX_SIZE {
        return Err(Error::Verification(
            "Expected a trusted native AppImage type 2 runtime (max 16 MiB)".into(),
        ));
    }
    let bytes = fs::read(path).map_err(|e| Error::io(path, e))?;
    validate_runtime(&bytes)?;
    Ok(bytes)
}

async fn verified_runtime(path: &Path, expected: &str) -> Result<Vec<u8>> {
    use sha2::{Digest, Sha256};
    let bytes = read_runtime(path).await?;
    if format!("{:x}", Sha256::digest(&bytes)) != expected {
        return Err(Error::Verification(
            "AppImage runtime SHA-256 mismatch".into(),
        ));
    }
    Ok(bytes)
}

async fn runtime_bytes(cancel: &CancelToken) -> Result<Vec<u8>> {
    if let Some(value) = std::env::var_os("KELOWA_APPIMAGE_RUNTIME") {
        let path = PathBuf::from(value);
        if !path.is_absolute() {
            return Err(Error::UnsafePath(path.display().to_string()));
        }
        return read_runtime(&path).await;
    }
    if let Some(path) = bundled_runtime_path() {
        return read_runtime(&path).await;
    }
    let (url, expected) = runtime_download()?;
    let cached = cached_runtime_path();
    if cached.is_file() {
        if let Ok(bytes) = verified_runtime(&cached, expected).await {
            return Ok(bytes);
        }
        let _ = fs::remove_file(&cached);
    }
    let request = crate::download::DownloadRequest {
        url: url.into(),
        destination: cached.clone(),
        expected_sha256: Some(expected.into()),
        max_size: RUNTIME_MAX_SIZE,
    };
    crate::download::download(request, cancel.clone(), |_, _| {}).await?;
    verified_runtime(&cached, expected).await
}

fn validate_runtime(bytes: &[u8]) -> Result<()> {
    let invalid =
        || Error::Verification("Expected a standalone native AppImage type 2 runtime".into());
    if bytes.len() < 64 || !bytes.starts_with(b"\x7fELF\x02\x01") || &bytes[8..11] != b"AI\x02" {
        return Err(invalid());
    }
    let machine = u16::from_le_bytes([bytes[18], bytes[19]]);
    let sections = u64::from_le_bytes(bytes[40..48].try_into().unwrap());
    let size = u16::from_le_bytes([bytes[58], bytes[59]]);
    let count = u16::from_le_bytes([bytes[60], bytes[61]]);
    if !matches!(
        (std::env::consts::ARCH, machine),
        ("x86_64", 62) | ("aarch64", 183)
    ) || size != 64
        || count == 0
        || sections < 64
        || sections.checked_add(64 * u64::from(count)) != Some(bytes.len() as u64)
    {
        return Err(invalid());
    }
    Ok(())
}

fn launcher(root: &Path, executable: &Path) -> Result<()> {
    let relative = executable
        .strip_prefix(root)
        .ok()
        .and_then(Path::to_str)
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or_else(|| Error::UnsafePath(executable.display().to_string()))?;
    let target = relative.replace('\'', "'\\''");
    let path = root.join("AppRun");
    let mut file = fs::File::create_new(&path).map_err(|e| Error::io(&path, e))?;
    write!(file, r#"#!/bin/sh
set -eu
APPDIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
export APPDIR
export PATH="$APPDIR/usr/bin:$PATH"
export XDG_DATA_DIRS="$APPDIR/usr/share:${{XDG_DATA_DIRS:-/usr/local/share:/usr/share}}"
export LD_LIBRARY_PATH="$APPDIR/usr/lib/kelowa-bundle:$APPDIR/usr/lib:$APPDIR/usr/lib64:$APPDIR/usr/lib/{}-linux-gnu:$APPDIR/lib:$APPDIR/lib64${{LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}}"
exec "$APPDIR"/'{target}' "$@"
"#, std::env::consts::ARCH).map_err(|e| Error::io(&path, e))?;
    file.set_permissions(fs::Permissions::from_mode(0o755))
        .map_err(|e| Error::io(path, e))
}

fn normalize_permissions(root: &Path) -> Result<()> {
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let dir_meta = fs::symlink_metadata(&dir).map_err(|e| Error::io(&dir, e))?;
        fs::set_permissions(
            &dir,
            fs::Permissions::from_mode(dir_meta.permissions().mode() | 0o555),
        )
        .map_err(|e| Error::io(&dir, e))?;
        for entry in fs::read_dir(&dir).map_err(|e| Error::io(&dir, e))? {
            let path = entry.map_err(|e| Error::io(&dir, e))?.path();
            let meta = fs::symlink_metadata(&path).map_err(|e| Error::io(&path, e))?;
            if meta.is_dir() {
                pending.push(path);
            } else if meta.is_file() {
                let mode = meta.permissions().mode();
                let readable = if mode & 0o111 != 0 { 0o555 } else { 0o444 };
                fs::set_permissions(&path, fs::Permissions::from_mode(mode | readable))
                    .map_err(|e| Error::io(&path, e))?;
            }
        }
    }
    Ok(())
}

/// Save beside other downloads, without replacing a previous conversion.
pub async fn package(source: &Path, output_dir: &Path, cancel: &CancelToken) -> Result<PathBuf> {
    if rustix::process::geteuid().is_root() {
        return Err(Error::Unsupported(
            "Run conversion as a desktop user, not root".into(),
        ));
    }
    let source = source.canonicalize().map_err(|e| Error::io(source, e))?;
    let name = source
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let meta = fs::metadata(&source).map_err(|e| Error::io(&source, e))?;
    if !meta.is_file()
        || !(1..=crate::download::DEFAULT_MAX_SIZE).contains(&meta.len())
        || !name.to_ascii_lowercase().ends_with(".deb")
            && !name.to_ascii_lowercase().ends_with(".rpm")
    {
        return Err(Error::Unsupported(
            "Select a local .deb or .rpm file (max 4 GiB)".into(),
        ));
    }
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    tool("bsdtar", "libarchive")?;
    tool("readelf", "binutils")?;
    let squashfs = tool("mksquashfs", "squashfs")?;
    let bytes = runtime_bytes(cancel).await?;
    fs::create_dir_all(output_dir).map_err(|e| Error::io(output_dir, e))?;
    let format = name[name.len() - 3..].to_ascii_lowercase();
    let output = output_dir.join(format!(
        "{}-{}-{}.AppImage",
        safe_file_name(&name[..name.len() - 4]),
        format,
        std::env::consts::ARCH
    ));
    if output.try_exists().map_err(|e| Error::io(&output, e))? {
        return Err(Error::Other(format!(
            "Already exists: {}",
            output.display()
        )));
    }
    let temp = tempfile::tempdir_in(output_dir).map_err(|e| Error::io(output_dir, e))?;
    let root = temp.path().join("AppDir");
    fs::create_dir(&root).map_err(|e| Error::io(&root, e))?;
    let executable = stage::prepare(&source, &root, cancel).await?;
    libs::bundle(&root, &executable, cancel).await?;
    launcher(&root, &executable)?;
    normalize_permissions(&root)?;
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    CommandSpec::new(squashfs)
        .cwd(temp.path())
        .args([
            "AppDir",
            "payload",
            "-noappend",
            "-all-root",
            "-no-xattrs",
            "-no-progress",
            "-processors",
            "2",
            "-comp",
            "gzip",
        ])
        .timeout(Duration::from_secs(600))
        .stream(cancel, |_| {})
        .await?
        .require_success("mksquashfs")?;
    let image =
        tempfile::NamedTempFile::new_in(output_dir).map_err(|e| Error::io(output_dir, e))?;
    let payload = temp.path().join("payload");
    let mut data = tokio::fs::File::open(&payload)
        .await
        .map_err(|e| Error::io(&payload, e))?;
    let (file, image) = image.into_parts();
    let mut writer = tokio::fs::File::from_std(file);
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    writer
        .write_all(&bytes)
        .await
        .map_err(|e| Error::io(&output, e))?;
    let mut buf = vec![0; 128 * 1024];
    loop {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let n = data
            .read(&mut buf)
            .await
            .map_err(|e| Error::io(&payload, e))?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .await
            .map_err(|e| Error::io(&output, e))?;
    }
    writer
        .set_permissions(fs::Permissions::from_mode(0o700))
        .await
        .map_err(|e| Error::io(&output, e))?;
    writer.sync_all().await.map_err(|e| Error::io(&output, e))?;
    drop(writer);
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    image
        .persist_noclobber(&output)
        .map_err(|e| Error::io(&output, e.error))?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_runtime_and_full_images() {
        assert!(validate_runtime(&[]).is_err());
        let mut header = vec![0; 128];
        header[..11].copy_from_slice(b"\x7fELF\x02\x01\x01\0AI\x02");
        header[18] = if cfg!(target_arch = "aarch64") {
            183
        } else {
            62
        };
        header[40] = 64;
        header[58] = 64;
        header[60] = 1;
        validate_runtime(&header).unwrap();
        header.extend(b"hsqs");
        assert!(validate_runtime(&header).is_err());
    }

    #[test]
    fn launcher_does_not_replace_package_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("AppRun");
        fs::write(&path, "existing").unwrap();
        assert!(launcher(dir.path(), &dir.path().join("usr/bin/example")).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "existing");
    }

    #[test]
    fn normalizes_staged_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("opt/app");
        fs::create_dir_all(&nested).unwrap();
        let data = nested.join("data.txt");
        let executable = nested.join("app");
        fs::write(&data, b"data").unwrap();
        fs::write(&executable, b"binary").unwrap();
        fs::set_permissions(&data, fs::Permissions::from_mode(0o600)).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(&nested, fs::Permissions::from_mode(0o700)).unwrap();
        normalize_permissions(dir.path()).unwrap();
        assert_eq!(
            fs::metadata(&data).unwrap().permissions().mode() & 0o777,
            0o644
        );
        assert_eq!(
            fs::metadata(&executable).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert_eq!(
            fs::metadata(&nested).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }
}
