//! Scanning XDG desktop entries to know which applications are installed.

use std::collections::HashMap;
use std::path::PathBuf;

use kelowa_core::model::{Backend, IconRef, InstalledApp};

#[derive(Debug, Clone, Default)]
pub struct DesktopEntry {
    pub desktop_id: String,
    pub path: PathBuf,
    pub name: String,
    pub comment: String,
    pub icon: String,
    pub exec: String,
    pub version: String,
    pub categories: Vec<String>,
    pub no_display: bool,
    pub hidden: bool,
    pub flatpak_id: Option<String>,
    pub managed_by_kelowa: bool,
}

impl DesktopEntry {
    pub fn is_visible(&self) -> bool {
        !self.no_display && !self.hidden && !self.name.is_empty()
    }

    pub fn backend(&self) -> Backend {
        if self.flatpak_id.is_some() {
            Backend::Flatpak
        } else if self.managed_by_kelowa {
            Backend::AppImage
        } else {
            Backend::Desktop
        }
    }

    pub fn to_installed(&self) -> InstalledApp {
        InstalledApp {
            key: format!("{}:{}", self.backend().id(), self.app_id()),
            app_id: self.app_id(),
            name: self.name.clone(),
            version: self.version.clone(),
            backend: self.backend(),
            scope: None,
            package: self.app_id(),
            size: None,
            icon: IconRef::Local(self.icon.clone()),
            summary: self.comment.clone(),
            installed_at: self
                .path
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs()),
        }
    }

    pub fn app_id(&self) -> String {
        if let Some(id) = &self.flatpak_id {
            return id.clone();
        }
        self.desktop_id
            .strip_suffix(".desktop")
            .unwrap_or(&self.desktop_id)
            .to_string()
    }
}

/// Reads every application entry visible to the current user. Entries with
/// the same desktop id are de-duplicated, preferring the user's copy.
pub fn scan_desktop_entries() -> Vec<DesktopEntry> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME") {
        dirs.push(PathBuf::from(data_home).join("applications"));
    } else if let Some(home) = &home {
        dirs.push(home.join(".local/share/applications"));
    }
    let data_dirs = std::env::var_os("XDG_DATA_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(application_dirs(&data_dirs));
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    if let Some(home) = &home {
        dirs.push(home.join(".local/share/flatpak/exports/share/applications"));
    }

    let mut seen: HashMap<String, DesktopEntry> = HashMap::new();
    // Iterate from highest to lowest priority and keep the first occurrence.
    for dir in dirs {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for item in read.flatten() {
            let path = item.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(entry) = parse_desktop_file(&path) else {
                continue;
            };
            seen.entry(entry.desktop_id.clone()).or_insert(entry);
        }
    }
    let mut out: Vec<DesktopEntry> = seen.into_values().collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

fn application_dirs(value: &std::ffi::OsStr) -> impl Iterator<Item = PathBuf> + '_ {
    std::env::split_paths(value)
        .filter(|path| path.is_absolute())
        .map(|path| path.join("applications"))
}

fn parse_desktop_file(path: &std::path::Path) -> Option<DesktopEntry> {
    let content = std::fs::read_to_string(path).ok()?;
    let desktop_id = path.file_name()?.to_str()?.to_string();
    let mut entry = DesktopEntry {
        desktop_id: desktop_id.clone(),
        path: path.to_path_buf(),
        ..Default::default()
    };
    let mut in_main = false;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "Name" => entry.name = value.to_string(),
            "Comment" => entry.comment = value.to_string(),
            "Icon" => entry.icon = value.to_string(),
            "Exec" => entry.exec = value.to_string(),
            "Categories" => {
                entry.categories = value
                    .split(';')
                    .filter(|c| !c.is_empty())
                    .map(|c| c.to_string())
                    .collect();
            }
            "NoDisplay" => entry.no_display = value.eq_ignore_ascii_case("true"),
            "Hidden" => entry.hidden = value.eq_ignore_ascii_case("true"),
            "X-Flatpak" => entry.flatpak_id = Some(value.to_string()),
            "X-Kelowa-Managed" => {
                entry.managed_by_kelowa = value.eq_ignore_ascii_case("true");
            }
            "X-Kelowa-Version" => entry.version = value.to_string(),
            "Type" if value != "Application" => {
                return None;
            }
            _ => {}
        }
    }
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_prefix_order_and_ignores_relative_data_dirs() {
        let dirs = application_dirs("/brew/share::relative:/usr/share".as_ref());
        assert_eq!(
            dirs.collect::<Vec<_>>(),
            [
                PathBuf::from("/brew/share/applications"),
                PathBuf::from("/usr/share/applications"),
            ]
        );
    }

    #[test]
    fn parses_minimal_entry() {
        let dir = std::env::temp_dir().join(format!("kelowa-desktop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("example.desktop");
        std::fs::write(
            &path,
            "[Desktop Entry]\nType=Application\nName=Example\nExec=example %U\nIcon=example\nCategories=Utility;Network;\n",
        )
        .unwrap();
        let entry = parse_desktop_file(&path).unwrap();
        assert_eq!(entry.name, "Example");
        assert_eq!(entry.categories, vec!["Utility", "Network"]);
        assert_eq!(entry.app_id(), "example");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn flatpak_entries_report_flatpak_backend() {
        let dir = std::env::temp_dir().join(format!("kelowa-flatpak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("org.example.App.desktop");
        std::fs::write(
            &path,
            "[Desktop Entry]\nType=Application\nName=App\nX-Flatpak=org.example.App\n",
        )
        .unwrap();
        let entry = parse_desktop_file(&path).unwrap();
        assert_eq!(entry.backend(), Backend::Flatpak);
        assert_eq!(entry.app_id(), "org.example.App");
        let _ = std::fs::remove_dir_all(dir);
    }
}
