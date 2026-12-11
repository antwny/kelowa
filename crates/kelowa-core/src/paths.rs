use std::path::PathBuf;

/// All application paths follow the XDG Base Directory specification.
///
/// `KELOWA_CONFIG_HOME`, `KELOWA_DATA_HOME` and `KELOWA_CACHE_HOME` exist so
/// tests and portable builds never touch the real user profile.
#[derive(Debug, Clone)]
pub struct Paths {
    pub config_home: PathBuf,
    pub data_home: PathBuf,
    pub cache_home: PathBuf,
}

impl Paths {
    pub fn resolve() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let config_home = env_dir("KELOWA_CONFIG_HOME")
            .or_else(|| env_dir("XDG_CONFIG_HOME"))
            .or_else(|| home.as_ref().map(|h| h.join(".config")))
            .unwrap_or_else(|| PathBuf::from(".config"));
        let data_home = env_dir("KELOWA_DATA_HOME")
            .or_else(|| env_dir("XDG_DATA_HOME"))
            .or_else(|| home.as_ref().map(|h| h.join(".local/share")))
            .unwrap_or_else(|| PathBuf::from(".local/share"));
        let cache_home = env_dir("KELOWA_CACHE_HOME")
            .or_else(|| env_dir("XDG_CACHE_HOME"))
            .or_else(|| home.as_ref().map(|h| h.join(".cache")))
            .unwrap_or_else(|| PathBuf::from(".cache"));
        Self {
            config_home,
            data_home,
            cache_home,
        }
    }

    pub fn app_config_dir(&self) -> PathBuf {
        self.config_home.join("kelowa-store")
    }

    pub fn app_data_dir(&self) -> PathBuf {
        self.data_home.join("kelowa-store")
    }

    pub fn app_cache_dir(&self) -> PathBuf {
        self.cache_home.join("kelowa-store")
    }

    pub fn config_file(&self) -> PathBuf {
        self.app_config_dir().join("settings.json")
    }

    pub fn database_file(&self) -> PathBuf {
        self.app_data_dir().join("catalog.db")
    }

    pub fn icon_cache_dir(&self) -> PathBuf {
        self.app_cache_dir().join("icons")
    }

    pub fn downloads_dir(&self) -> PathBuf {
        self.app_data_dir().join("downloads")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.app_data_dir().join("logs")
    }

    pub fn applications_dir(&self) -> PathBuf {
        self.data_home.join("applications")
    }

    pub fn local_bin_dir(&self) -> PathBuf {
        self.data_home.join("kelowa-store/bin")
    }

    /// Creates every directory the application owns. Missing directories are
    /// not an error state: the first launch always creates them.
    pub fn ensure(&self) -> std::io::Result<()> {
        for dir in [
            self.app_config_dir(),
            self.app_data_dir(),
            self.app_cache_dir(),
            self.icon_cache_dir(),
            self.downloads_dir(),
            self.logs_dir(),
            self.applications_dir(),
            self.local_bin_dir(),
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

fn env_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

impl Default for Paths {
    fn default() -> Self {
        Self::resolve()
    }
}
