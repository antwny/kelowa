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
