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
        .filter_map(|p| p.into_os_string().into_string().ok())
        .find(|path| crate::command_exists(path))
        .ok_or_else(|| Error::CommandMissing(format!("{name} (brew install {formula})")))
}

/// Only use a runtime supplied by the builder or explicitly selected by the user.
fn runtime_path() -> Result<PathBuf> {
    std::env::var_os("KELOWA_APPIMAGE_RUNTIME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()?
                .parent()?
                .parent()
                .map(|usr| usr.join("lib/kelowa/runtime"))
        })
        .filter(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| {
            Error::Unsupported(
                "Set KELOWA_APPIMAGE_RUNTIME to a trusted native AppImage type 2 runtime".into(),
            )
        })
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
    let runtime = runtime_path()?;
    if fs::metadata(&runtime)
        .map_err(|e| Error::io(&runtime, e))?
        .len()
        > 16 * 1024 * 1024
    {
        return Err(Error::Verification("Oversized runtime".into()));
    }
    let bytes = fs::read(&runtime).map_err(|e| Error::io(&runtime, e))?;
    validate_runtime(&bytes)?;
    fs::create_dir_all(output_dir).map_err(|e| Error::io(output_dir, e))?;
    let output = output_dir.join(format!(
        "{}-{}.AppImage",
        safe_file_name(&name[..name.len() - 4]),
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
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    CommandSpec::new(tool("mksquashfs", "squashfs")?)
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
}
