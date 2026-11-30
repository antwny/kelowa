//! Common operations offered by distribution package managers.
use crate::{AptBackend, CancelToken, DnfBackend, PacmanBackend, Progress, ZypperBackend};
use async_trait::async_trait;
use kelowa_core::{
    Result,
    model::{AppEntry, Backend, InstalledApp, Update},
};

#[async_trait]
pub trait NativeBackend: Sync + Send {
    fn source(&self) -> Backend;
    fn available(&self) -> bool;
    async fn search(&self, query: &str, limit: usize) -> Result<Vec<AppEntry>>;
    async fn installed(&self) -> Result<Vec<InstalledApp>>;
    async fn updates(&self) -> Result<Vec<Update>>;
    async fn upgrade(&self, cancel: &CancelToken, progress: Progress) -> Result<()>;
    async fn change(
        &self,
        package: &str,
        install: bool,
        cancel: &CancelToken,
        progress: Progress,
    ) -> Result<()>;
}

// Each adapter keeps its own command grammar, parsers and validation.
macro_rules! adapter {
    ($ty:ident, $backend:ident, $upgrade:ident) => {
        #[async_trait]
        impl NativeBackend for $ty {
            fn source(&self) -> Backend {
                Backend::$backend
            }
            fn available(&self) -> bool {
                $ty::available()
            }
            async fn search(&self, query: &str, limit: usize) -> Result<Vec<AppEntry>> {
                Ok(self
                    .search(query, limit)
                    .await?
                    .into_iter()
                    .map(|item| {
                        let mut entry =
                            AppEntry::new(self.source(), &item.name, &item.name, &item.name);
                        entry.summary = item.summary;
                        entry
                    })
                    .collect())
            }
            async fn installed(&self) -> Result<Vec<InstalledApp>> {
                self.installed().await
            }
            async fn updates(&self) -> Result<Vec<Update>> {
                self.updates().await
            }
            async fn upgrade(&self, cancel: &CancelToken, progress: Progress) -> Result<()> {
                self.$upgrade(cancel, |event| progress.emit(event)).await
            }
            async fn change(
                &self,
                package: &str,
                install: bool,
                cancel: &CancelToken,
                progress: Progress,
            ) -> Result<()> {
                if install {
                    self.install(package, cancel, |event| progress.emit(event))
                        .await
                } else {
                    self.uninstall(package, cancel, |event| progress.emit(event))
                        .await
                }
            }
        }
    };
}
adapter!(AptBackend, Apt, update_all);
adapter!(PacmanBackend, Pacman, upgrade_system);
adapter!(DnfBackend, Dnf, upgrade_all);
adapter!(ZypperBackend, Zypper, update_all);

pub const ADAPTERS: [&dyn NativeBackend; 4] =
    [&AptBackend, &PacmanBackend, &DnfBackend, &ZypperBackend];

pub fn adapter(source: Backend) -> Option<&'static dyn NativeBackend> {
    ADAPTERS
        .into_iter()
        .find(|backend| backend.source() == source)
}
