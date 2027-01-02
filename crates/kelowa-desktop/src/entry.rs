//! Writing and removing XDG desktop entries owned by Kelowa.

use std::path::{Path, PathBuf};

use kelowa_core::util::safe_file_name;
use kelowa_core::{Error, Result};

/// Do not let package metadata register arbitrary system or browser handlers.
#[derive(Debug, Clone, Copy)]
pub enum LoginHandler {
    Claude,
    Lumo,
}

impl LoginHandler {
    pub fn declared(name: &str, mime: &str) -> Option<Self> {
        let handler = match name {
            "Claude" => Self::Claude,
            "Lumo" => Self::Lumo,
            _ => return None,
        };
        mime.split(';')
            .any(|s| s.trim() == handler.mime())
            .then_some(handler)
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Claude => "x-scheme-handler/claude",
            Self::Lumo => "x-scheme-handler/proton-lumo",
        }
    }
}

/// A desktop entry created for an application installed by Kelowa.
#[derive(Debug, Clone)]
pub struct DesktopEntrySpec {
    pub app_id: String,
    pub name: String,
    pub comment: String,
    pub exec: PathBuf,
    pub icon: Option<PathBuf>,
    pub categories: Vec<String>,
    pub terminal: bool,
    pub login: Option<LoginHandler>,
    pub version: String,
}

impl DesktopEntrySpec {
    /// The file name is derived from the application id so a reinstall
    /// overwrites its own entry instead of creating duplicates.
    pub fn desktop_id(&self) -> String {
        format!("{}.desktop", safe_file_name(&self.app_id))
    }
}

fn applications_dir() -> PathBuf {
    kelowa_core::Paths::resolve().applications_dir()
}

fn icons_dir() -> PathBuf {
    kelowa_core::Paths::resolve().app_data_dir().join("icons")
}

/// Installs an icon into the store-owned icon directory and returns its new path.
pub fn install_icon(app_id: &str, source: &Path) -> Result<Option<PathBuf>> {
    if !source.is_file() {
        return Ok(None);
    }
    let dir = icons_dir();
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let dest = icon_install_target(app_id, source);
    let extension = dest
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("png");
    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| Error::io(&dir, e))?;
    if extension == "svg"
        || source
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        let mut file = std::fs::File::open(source).map_err(|e| Error::io(source, e))?;
        std::io::copy(&mut file, &mut tmp).map_err(|e| Error::io(&dest, e))?;
    } else {
        let image = image::ImageReader::open(source)
            .map_err(|e| Error::io(source, e))?
            .with_guessed_format()
            .map_err(|e| Error::io(source, e))?
            .decode()
            .map_err(|e| Error::Verification(format!("Invalid application icon: {e}")))?;
        let image = image.thumbnail(512, 512);
        image
            .write_to(tmp.as_file_mut(), image::ImageFormat::Png)
            .map_err(|e| Error::Verification(format!("Could not convert application icon: {e}")))?;
    }
    tmp.persist(&dest).map_err(|e| Error::io(&dest, e.error))?;
    Ok(Some(dest))
}

/// Destination used by `install_icon`, exposed so a caller can back up an
/// existing icon before publishing a related desktop entry.
pub fn icon_install_target(app_id: &str, source: &Path) -> PathBuf {
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    let extension = if extension == "svg" { "svg" } else { "png" };
    icons_dir().join(format!("{}.{extension}", safe_file_name(app_id)))
}

/// Writes the entry atomically and refreshes the desktop database.
pub fn write_desktop_entry(spec: &DesktopEntrySpec) -> Result<PathBuf> {
    let dir = applications_dir();
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    if !spec.exec.is_absolute()
        || spec
            .exec
            .to_str()
            .is_none_or(|s| s.chars().any(char::is_control))
        || spec.app_id != safe_file_name(&spec.app_id)
    {
        return Err(Error::UnsafePath(spec.exec.display().to_string()));
    }
    let path = dir.join(spec.desktop_id());
    if path.exists() {
        let existing = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
        if !existing.lines().any(|line| line == "X-Kelowa-Managed=true")
            || !existing
                .lines()
                .any(|line| line == format!("X-Kelowa-AppId={}", spec.app_id))
        {
            return Err(Error::UnsafePath(path.display().to_string()));
        }
    }
    let mut text = String::new();
    text.push_str("[Desktop Entry]\n");
    text.push_str("Type=Application\n");
    text.push_str(&format!("Name={}\n", escape_value(&spec.name)));
    if !spec.comment.is_empty() {
        text.push_str(&format!("Comment={}\n", escape_value(&spec.comment)));
    }
    if spec
        .exec
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("AppImage"))
    {
        text.push_str(&format!(
            "Exec=env APPIMAGE_EXTRACT_AND_RUN=1 {}{}\n",
            escape_exec(&spec.exec),
            if spec.login.is_some() { " %u" } else { "" }
        ));
        if let Some(handler) = spec.login {
            text.push_str(&format!("MimeType={};\n", handler.mime()));
        }
    } else {
        text.push_str(&format!("Exec={}\n", escape_exec(&spec.exec)));
    }
    if let Some(icon) = &spec.icon {
        text.push_str(&format!("Icon={}\n", escape_value(&icon.to_string_lossy())));
    } else {
        text.push_str("Icon=application-x-executable\n");
    }
    let categories = if spec.categories.is_empty() {
        "Utility;".to_string()
    } else {
        let mut joined = spec.categories.join(";");
        joined.push(';');
        joined
    };
    text.push_str(&format!("Categories={categories}\n"));
    text.push_str(&format!(
        "Terminal={}\n",
        if spec.terminal { "true" } else { "false" }
    ));
    text.push_str(&format!(
        "X-Kelowa-Version={}\n",
        escape_value(&spec.version)
    ));
    text.push_str("StartupNotify=true\n");
    text.push_str("X-Kelowa-Managed=true\n");
    text.push_str(&format!("X-Kelowa-AppId={}\n", spec.app_id));

    use std::io::Write;
    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| Error::io(&dir, e))?;
    tmp.write_all(text.as_bytes())
        .map_err(|e| Error::io(&path, e))?;
    tmp.persist(&path).map_err(|e| Error::io(&path, e.error))?;
    refresh_caches();
    Ok(path)
}

/// Removes the entry and icon Kelowa created for `app_id`. Unmanaged entries
/// are never touched.
pub fn remove_desktop_entry(app_id: &str) -> Result<bool> {
    let path = applications_dir().join(format!("{}.desktop", safe_file_name(app_id)));
    let mut removed = false;
    if path.is_file() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        if content.lines().any(|line| line == "X-Kelowa-Managed=true")
            && content
                .lines()
                .any(|line| line == format!("X-Kelowa-AppId={app_id}"))
        {
            std::fs::remove_file(&path).map_err(|e| Error::io(&path, e))?;
            removed = true;
        }
    }
    if !removed {
        return Ok(false);
    }
    let icon_dir = icons_dir();
    for extension in ["png", "svg"] {
        let icon = icon_dir.join(format!("{}.{extension}", safe_file_name(app_id)));
        if icon.is_file() {
            let _ = std::fs::remove_file(icon);
            removed = true;
        }
    }
    if removed {
        refresh_caches();
    }
    Ok(removed)
}

/// Best-effort cache refresh. Failures are not fatal: the desktop picks up
/// the entry on its next scan anyway.
pub fn refresh_caches() {
    let dir = applications_dir();
    let _ = std::process::Command::new("update-desktop-database")
        .arg(&dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

fn escape_value(value: &str) -> String {
    value.replace('\\', "\\\\").replace(['\n', '\r'], " ")
}

fn escape_exec(path: &Path) -> String {
    let mut quoted = String::from("\"");
    for ch in path.to_string_lossy().chars() {
        match ch {
            '%' => quoted.push_str("%%"),
            '\\' | '"' | '$' | '`' => {
                quoted.push('\\');
                quoted.push(ch);
            }
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    escape_value(&quoted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_id_is_stable() {
        let spec = DesktopEntrySpec {
            app_id: "org.example.App".into(),
            name: "Example".into(),
            comment: String::new(),
            exec: PathBuf::from("/tmp/Example.AppImage"),
            icon: None,
            categories: vec!["Utility".into()],
            terminal: false,
            login: None,
            version: String::new(),
        };
        assert_eq!(spec.desktop_id(), "org.example.App.desktop");
    }

    #[test]
    fn exec_paths_with_spaces_are_quoted() {
        assert_eq!(
            escape_exec(Path::new("/tmp/My App.AppImage")),
            "\"/tmp/My App.AppImage\""
        );
    }
}

#[cfg(test)]
mod integration {
    use super::*;
    #[test]
    fn registers_and_removes_only_owned_entries() {
        if std::env::var_os("KELOWA_XDG_TEST_CHILD").is_none() {
            let tmp = tempfile::tempdir().unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "entry::integration::registers_and_removes_only_owned_entries",
                ])
                .env("KELOWA_XDG_TEST_CHILD", "1")
                .env("KELOWA_DATA_HOME", tmp.path())
                .env("XDG_DATA_HOME", tmp.path())
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let spec = DesktopEntrySpec {
            app_id: "org.example.Editor".into(),
            name: "Editor".into(),
            comment: String::new(),
            exec: PathBuf::from("/tmp/Example app.AppImage"),
            icon: None,
            categories: vec![],
            terminal: false,
            login: LoginHandler::declared("Claude", "x-scheme-handler/claude;"),
            version: "1.2".into(),
        };
        let path = write_desktop_entry(&spec).unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains(" %u\nMimeType=x-scheme-handler/claude;\n")
        );
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("X-Kelowa-Version=1.2")
        );
        let mut updated = spec.clone();
        updated.version = "1.3".into();
        write_desktop_entry(&updated).unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("X-Kelowa-Version=1.3")
        );
        assert!(remove_desktop_entry(&spec.app_id).unwrap());
        std::fs::write(&path, "[Desktop Entry]\nName=User entry\n").unwrap();
        assert!(write_desktop_entry(&spec).is_err());
        assert!(!remove_desktop_entry(&spec.app_id).unwrap());
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            "[Desktop Entry]\nName=User entry\n"
        );
    }
}
