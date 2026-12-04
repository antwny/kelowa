//! Launching applications and opening links through the desktop's own tools.

use std::process::{Command, Stdio};

use kelowa_core::{Error, Result};

/// Launches a desktop entry by id (`org.example.App` or `app.desktop`).
///
/// `gtk-launch` resolves the entry exactly as the shell would, including
/// Flatpak wrappers, without Kelowa parsing or executing the `Exec` line.
pub fn launch_desktop(desktop_id: &str) -> Result<()> {
    let id = desktop_id.trim_end_matches(".desktop");
    if id.is_empty() || id.starts_with('-') {
        return Err(Error::InvalidId(desktop_id.to_string()));
    }
    let status = Command::new("gtk-launch")
        .arg(id)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::Other(format!("could not run gtk-launch: {e}")))?;
    // The launcher detaches; we do not wait for the application itself.
    let _ = status;
    Ok(())
}

pub fn launch_flatpak(app_id: &str, scope: &str) -> Result<()> {
    if !kelowa_core::util::is_safe_token(app_id) || app_id.contains('/') {
        return Err(Error::InvalidId(app_id.into()));
    }
    let scope = match scope {
        "user" => "--user".to_string(),
        "system" => "--system".to_string(),
        name if !name.is_empty()
            && name.len() <= 100
            && name
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_')) =>
        {
            format!("--installation={name}")
        }
        _ => return Err(Error::InvalidId(scope.into())),
    };
    Command::new("flatpak")
        .args(["run", &scope, app_id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| Error::Other(format!("could not run Flatpak: {error}")))?;
    Ok(())
}

/// Runs an AppImage from Kelowa's managed directory when a desktop launcher
/// utility is absent. The application is launched only on the user's request.
pub fn launch_managed_appimage(app_id: &str, path: &std::path::Path) -> Result<()> {
    let root = kelowa_core::Paths::resolve().local_bin_dir();
    let expected = root.join(format!(
        "{}.AppImage",
        kelowa_core::util::safe_file_name(app_id)
    ));
    if app_id != kelowa_core::util::safe_file_name(app_id)
        || path != expected
        || !path.is_file()
        || path.is_symlink()
    {
        return Err(Error::UnsafePath(path.display().to_string()));
    }
    Command::new(path)
        .env("APPIMAGE_EXTRACT_AND_RUN", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::Other(format!("could not launch AppImage: {e}")))?;
    Ok(())
}

/// Opens an HTTPS URL with the user's browser.
pub fn open_url(url: &str) -> Result<()> {
    if !kelowa_core::util::is_safe_https_url(url) {
        return Err(Error::UnsafePath(url.to_string()));
    }
    Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::Other(format!("could not run xdg-open: {e}")))?;
    Ok(())
}

/// Opens a local directory in the desktop's file manager.
pub fn open_directory(path: &std::path::Path) -> Result<()> {
    if !path.is_absolute() || !path.is_dir() {
        return Err(Error::UnsafePath(path.display().to_string()));
    }
    Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::Other(format!("could not open directory: {e}")))?;
    Ok(())
}
