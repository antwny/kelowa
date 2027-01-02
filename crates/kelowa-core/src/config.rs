use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use crate::paths::Paths;

pub const CURRENT_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    Light,
    Dark,
    #[default]
    System,
}

impl ThemeChoice {
    pub fn id(self) -> &'static str {
        match self {
            ThemeChoice::Light => "light",
            ThemeChoice::Dark => "dark",
            ThemeChoice::System => "system",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

/// Persisted user preferences. Every field has a default so an older or
/// partially written file can never prevent the application from starting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub theme: ThemeChoice,
    /// Accent color as `#RRGGBB`.
    pub accent: String,
    pub density: Density,
    pub animations: bool,
    pub sidebar_collapsed: bool,
    /// User-adjusted width of the expanded navigation sidebar in pixels.
    pub sidebar_width: f32,
    /// Compositor opacity of the whole window, 0..=100 percent.
    pub window_opacity: u8,
    pub blur: bool,
    /// Interface language: `en`, `es` or `pt-BR`.
    pub language: String,
    pub translate_catalog: bool,
    /// Per-source enablement. A missing key means "enabled by default".
    pub sources: BTreeMap<String, bool>,
    pub flathub_remote: String,
    pub catalog_refresh_hours: u64,
    pub show_prereleases: bool,
    /// Layout used by category browsing.
    pub category_list_view: bool,
    pub last_page: String,
    pub window_width: f32,
    pub window_height: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            theme: ThemeChoice::Dark,
            accent: "#FF4D24".into(),
            density: Density::Comfortable,
            animations: true,
            sidebar_collapsed: false,
            sidebar_width: 244.0,
            window_opacity: 100,
            blur: false,
            language: "en".into(),
            translate_catalog: false,
            sources: BTreeMap::new(),
            flathub_remote: "flathub".into(),
            catalog_refresh_hours: 24,
            show_prereleases: false,
            category_list_view: false,
            last_page: "discover".into(),
            window_width: 1280.0,
            window_height: 840.0,
        }
    }
}

impl Settings {
    /// Defaults for a first launch, using the desktop locale when it maps to a
    /// language Kelowa currently supports. Saved user preferences stay intact.
    fn first_launch_defaults() -> Self {
        Self {
            language: system_language(),
            ..Self::default()
        }
    }

    pub fn source_enabled(&self, backend: crate::model::Backend) -> bool {
        self.sources.get(backend.id()).copied().unwrap_or(true)
    }

    pub fn set_source_enabled(&mut self, backend: crate::model::Backend, enabled: bool) {
        self.sources.insert(backend.id().to_string(), enabled);
    }

    /// Loads settings, falling back to defaults when the file is missing or
    /// unreadable. A corrupt file is preserved as `settings.json.bak` so the
    /// user can inspect it instead of losing it silently.
    pub fn load(paths: &Paths) -> Self {
        let path = paths.config_file();
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::first_launch_defaults();
        };
        match serde_json::from_str::<Self>(&text) {
            Ok(mut settings) => {
                // Automatic catalog translation used to be enabled by default.
                // Move existing default-on preferences to the new opt-in state.
                if settings.version < 2 {
                    settings.translate_catalog = false;
                }
                settings.sanitize();
                settings
            }
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "invalid settings file; using defaults");
                let backup = path.with_extension("json.bak");
                let _ = std::fs::copy(&path, &backup);
                Self::first_launch_defaults()
            }
        }
    }

    /// Writes settings atomically (temp file + rename) with user-only
    /// permissions.
    pub fn save(&self, paths: &Paths) -> std::io::Result<()> {
        let path = paths.config_file();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_vec_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let mut tmp = tempfile::NamedTempFile::new_in(paths.app_config_dir())?;
        tmp.write_all(&text)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }

    pub fn restore_appearance(&mut self) {
        let defaults = Self::default();
        self.theme = defaults.theme;
        self.accent = defaults.accent;
        self.density = defaults.density;
        self.animations = defaults.animations;
        self.sidebar_collapsed = defaults.sidebar_collapsed;
        self.window_opacity = defaults.window_opacity;
        self.blur = defaults.blur;
    }

    pub fn sanitize(&mut self) {
        self.version = CURRENT_VERSION;
        if !is_hex_color(&self.accent) {
            self.accent = "#FF4D24".into();
        }
        self.window_opacity = self.window_opacity.min(100);
        self.language = interface_language(&self.language).into();
        if !(144.0..=380.0).contains(&self.sidebar_width) {
            self.sidebar_width = 244.0;
        }
        if self.flathub_remote.trim().is_empty() {
            self.flathub_remote = "flathub".into();
        }
        self.catalog_refresh_hours = self.catalog_refresh_hours.clamp(1, 24 * 30);
        if !(720.0..=8000.0).contains(&self.window_width) {
            self.window_width = 1280.0;
        }
        if !(560.0..=8000.0).contains(&self.window_height) {
            self.window_height = 840.0;
        }
    }

    pub fn write_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)
    }
}

fn system_language() -> String {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"]
        .into_iter()
        .filter_map(|key| std::env::var(key).ok())
        .find(|value| !value.trim().is_empty())
        .unwrap_or_default();
    interface_language(&locale).into()
}

fn interface_language(locale: &str) -> &'static str {
    let locale = locale.split([':', '.', '@']).next().unwrap_or("").trim();
    let mut parts = locale.split(['_', '-']);
    match parts.next().unwrap_or("").to_ascii_lowercase().as_str() {
        "es" => "es",
        "pt" => "pt-BR",
        _ => "en",
    }
}

pub fn is_hex_color(value: &str) -> bool {
    let Some(rest) = value.strip_prefix('#') else {
        return false;
    };
    rest.len() == 6 && rest.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brazilian_portuguese_locale_and_saved_preference() {
        for locale in [
            "pt_BR.UTF-8",
            "pt-BR",
            "pt_br:en",
            "pt",
            "pt_PT.UTF-8",
            "pt-AO",
        ] {
            assert_eq!(interface_language(locale), "pt-BR");
        }
        assert_eq!(interface_language("es_MX.UTF-8"), "es");
        assert_eq!(interface_language("C.UTF-8"), "en");
        let mut settings = Settings {
            language: "pt-BR".into(),
            ..Settings::default()
        };
        settings.sanitize();
        assert_eq!(settings.language, "pt-BR");
    }

    #[test]
    fn first_launch_detects_portuguese_but_keeps_explicit_choices() {
        if std::env::var_os("KELOWA_TEST_LOCALE_CHILD").is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "config::tests::first_launch_detects_portuguese_but_keeps_explicit_choices",
                ])
                .env("KELOWA_TEST_LOCALE_CHILD", "1")
                .env_remove("LC_ALL")
                .env_remove("LC_MESSAGES")
                .env_remove("LANGUAGE")
                .env("LANG", "pt_BR.UTF-8")
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let paths = Paths {
            config_home: temp.path().into(),
            data_home: temp.path().join("data"),
            cache_home: temp.path().join("cache"),
        };
        let mut settings = Settings::load(&paths);
        assert_eq!(settings.language, "pt-BR");
        for language in ["en", "es", "pt-BR"] {
            settings.language = language.into();
            settings.save(&paths).unwrap();
            assert_eq!(Settings::load(&paths).language, language);
        }
    }

    #[test]
    fn appearance_survives_restart_and_reset_preserves_sources() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths {
            config_home: dir.path().to_owned(),
            data_home: dir.path().join("data"),
            cache_home: dir.path().join("cache"),
        };
        let mut settings = Settings {
            window_opacity: 78,
            sidebar_collapsed: true,
            theme: ThemeChoice::Light,
            ..Settings::default()
        };
        settings.set_source_enabled(crate::model::Backend::GitHub, false);
        settings.save(&paths).unwrap();
        let mut restored = Settings::load(&paths);
        assert_eq!(restored, settings);
        restored.restore_appearance();
        assert_eq!(restored.window_opacity, 100);
        assert!(!restored.sidebar_collapsed);
        assert!(!restored.source_enabled(crate::model::Backend::GitHub));
    }

    #[test]
    fn invalid_settings_fall_back_to_defaults() {
        let dir = std::env::temp_dir().join(format!("kelowa-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let paths = Paths {
            config_home: dir.clone(),
            data_home: dir.clone(),
            cache_home: dir.clone(),
        };
        paths.ensure().unwrap();
        std::fs::write(paths.config_file(), b"{ not json").unwrap();
        let settings = Settings::load(&paths);
        assert!(paths.config_file().with_extension("json.bak").exists());
        assert_eq!(settings.accent, "#FF4D24");
        assert!(!settings.blur);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sanitize_clamps_opacity() {
        let mut settings = Settings {
            window_opacity: 10,
            ..Settings::default()
        };
        settings.sanitize();
        assert_eq!(settings.window_opacity, 10);
    }
}
