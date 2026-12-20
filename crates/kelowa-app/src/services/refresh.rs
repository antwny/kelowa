//! Installed application and update refresh by source.

use super::*;

fn unique_compatible_appimage_asset<'a>(
    release: &'a kelowa_core::model::Release,
    host: &str,
) -> Option<&'a kelowa_core::model::Asset> {
    let mut matches = release.assets.iter().filter(|asset| {
        asset.kind() == kelowa_core::model::AssetKind::AppImage
            && asset.explicitly_matches_architecture(host)
    });
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

impl Services {
    /// Rebuilds the installed and updates lists from every available source.
    pub async fn refresh_state(self: &Arc<Self>) {
        let _refresh_guard = self.refresh_gate.lock().await;
        let installed = self.collect_installed().await;
        if let Err(error) = self.db.replace_installed(&installed) {
            tracing::warn!(%error, "cannot persist installed applications");
            let _ = self
                .tx
                .send(AppEvent::Toast {
                    ok: false,
                    message: error.user_message(),
                })
                .await;
        }
        let _ = self.tx.send(AppEvent::Installed(installed.clone())).await;
        let preferred_native = self
            .system
            .lock()
            .ok()
            .and_then(|system| system.as_ref().and_then(SystemInfo::native_backend));
        if let Some(backend) = preferred_native
            && let Some(adapter) = native::adapter(backend)
            && adapter.available()
        {
            match adapter.installed().await {
                Ok(packages) => {
                    let _ = self.tx.send(AppEvent::SystemPackages(packages)).await;
                }
                Err(error) => tracing::warn!(%error, "cannot refresh installed system packages"),
            }
        }
        let (updates, stale) = self.collect_updates(&installed).await;
        if let Err(error) = self.db.replace_updates(&updates) {
            tracing::warn!(%error, "cannot persist available updates");
            let _ = self
                .tx
                .send(AppEvent::Toast {
                    ok: false,
                    message: error.user_message(),
                })
                .await;
        }
        let _ = self.tx.send(AppEvent::Updates(updates, stale)).await;
    }

    async fn collect_installed(&self) -> Vec<InstalledApp> {
        let mut map: HashMap<String, InstalledApp> = HashMap::new();
        let mut flatpak_launchers: HashMap<String, InstalledApp> = HashMap::new();
        for entry in kelowa_desktop::scan_desktop_entries()
            .into_iter()
            .filter(|entry| entry.is_visible())
        {
            let mut app = entry.to_installed();
            app.icon = icon_for_desktop_entry(&entry);
            app.summary = entry.comment.clone();
            if app.backend == Backend::AppImage
                && managed_appimage_changed_since_install(&entry, &self.paths)
            {
                // The launcher stores only the version Kelowa installed. An
                // in-app updater may replace the binary without rewriting it.
                // Do not advertise a downgrade based on that stale version.
                app.version.clear();
            }
            if app.backend == Backend::Flatpak {
                flatpak_launchers.insert(app.app_id.clone(), app);
            } else {
                map.insert(app.key.clone(), app);
            }
        }

        let flatpak = FlatpakBackend::new(self.remote_name());
        if FlatpakBackend::available() {
            match flatpak.installed().await {
                Ok(apps) => {
                    for mut app in apps {
                        if let Some(launcher) = flatpak_launchers.get(&app.app_id) {
                            app.summary = launcher.summary.clone();
                            app.icon = launcher.icon.clone();
                        } else {
                            app.icon = kelowa_catalog::icons::system_icon(&app.app_id)
                                .map(|p| IconRef::Local(p.to_string_lossy().into_owned()))
                                .unwrap_or(IconRef::None);
                        }
                        map.insert(app.key.clone(), app);
                    }
                    flatpak_launchers.retain(|app_id, _| {
                        !map.values()
                            .any(|app| app.backend == Backend::Flatpak && app.app_id == *app_id)
                    });
                }
                Err(error) => {
                    tracing::warn!(%error, "cannot list installed Flatpaks");
                    if let Ok(previous) = self.db.installed() {
                        for app in previous
                            .into_iter()
                            .filter(|app| app.backend == Backend::Flatpak)
                        {
                            map.insert(app.key.clone(), app);
                        }
                    }
                    let _ = self
                        .tx
                        .send(AppEvent::Toast {
                            ok: false,
                            message: error.user_message(),
                        })
                        .await;
                }
            }
        }
        for launcher in flatpak_launchers.into_values() {
            map.insert(launcher.key.clone(), launcher);
        }

        let mut out: Vec<InstalledApp> = map.into_values().collect();
        out.sort_by_key(|a| a.name.to_lowercase());
        out
    }

    async fn collect_updates(&self, installed: &[InstalledApp]) -> (Vec<Update>, bool) {
        let previous = self.db.updates().unwrap_or_default();
        let preferred_native = self
            .system
            .lock()
            .ok()
            .and_then(|system| system.as_ref().and_then(SystemInfo::native_backend));
        let mut jobs = tokio::task::JoinSet::new();
        let settings = self.settings();
        if settings.source_enabled(Backend::Flatpak) && FlatpakBackend::available() {
            let backend = FlatpakBackend::new(self.remote_name());
            jobs.spawn(async move {
                (
                    Backend::Flatpak,
                    tokio::time::timeout(Duration::from_secs(65), backend.updates()).await,
                )
            });
        }
        for adapter in native::ADAPTERS.into_iter().filter(|adapter| {
            Some(adapter.source()) == preferred_native
                && settings.source_enabled(adapter.source())
                && adapter.available()
        }) {
            jobs.spawn(async move {
                (
                    adapter.source(),
                    tokio::time::timeout(Duration::from_secs(65), adapter.updates()).await,
                )
            });
        }
        let mut updates = Vec::new();
        let mut stale = false;
        let flatpak_installed: HashMap<(&str, Option<&str>), &InstalledApp> = installed
            .iter()
            .filter(|app| app.backend == Backend::Flatpak)
            .map(|app| ((app.app_id.as_str(), app.scope.as_deref()), app))
            .collect();
        while let Some(result) = jobs.join_next().await {
            match result {
                Ok((source, Ok(Ok(mut list)))) => {
                    if source == Backend::Flatpak {
                        for update in &mut list {
                            if let Some(app) = flatpak_installed
                                .get(&(update.app_id.as_str(), update.scope.as_deref()))
                            {
                                update.name = app.name.clone();
                                update.icon = app.icon.clone();
                            }
                        }
                    }
                    updates.extend(list);
                }
                result => {
                    stale = true;
                    if let Ok((source, _)) = &result {
                        updates.extend(
                            previous
                                .iter()
                                .filter(|update| update.backend == *source)
                                .cloned(),
                        );
                    }
                    let message = match result {
                        Ok((source, Ok(Err(error)))) => {
                            format!("{source}: {}", error.user_message())
                        }
                        Ok((source, Err(_))) => format!("{source}: update check timed out"),
                        Err(error) => format!("Update check task failed: {error}"),
                        _ => unreachable!(),
                    };
                    tracing::warn!(%message, "cannot collect updates");
                    let _ = self.tx.send(AppEvent::Toast { ok: false, message }).await;
                }
            }
        }
        if settings.source_enabled(Backend::GitHub) {
            let installed_downloads = self.db.download_history(2000).unwrap_or_default();
            let mut feeds = tokio::task::JoinSet::new();
            // Keep requests bounded when many managed AppImages are present.
            const MAX_GITHUB_FEEDS: usize = 6;
            let mut pending = installed
                .iter()
                .filter(|app| app.backend == Backend::AppImage)
                .filter_map(|app| {
                    crate::services::repo_from_github_app_id(&app.app_id)
                        .map(|repo| (app.clone(), repo))
                });
            loop {
                while feeds.len() < MAX_GITHUB_FEEDS {
                    let Some((app, repo)) = pending.next() else {
                        break;
                    };
                    let show_prereleases = settings.show_prereleases;
                    let github = self.github.clone();
                    feeds.spawn(async move {
                        let tag = github
                            .release_feed(&repo)
                            .await
                            .ok()
                            .and_then(|xml| parse_github_feed_latest(&xml, show_prereleases));
                        (app, repo, tag)
                    });
                }
                let Some(result) = feeds.join_next().await else {
                    break;
                };
                let Ok((app, repo, maybe_tag)) = result else {
                    stale = true;
                    continue;
                };
                let Some(tag) = maybe_tag else {
                    stale = true;
                    updates.extend(
                        previous
                            .iter()
                            .filter(|u| u.backend == Backend::GitHub && u.app_id == app.app_id)
                            .cloned(),
                    );
                    continue;
                };
                if !github_version_is_newer(&tag, &app.version) {
                    continue;
                }
                let previous_asset = installed_downloads.iter().find(|row| {
                    row.app_id == app.app_id
                        && row.status == "installed"
                        && row.name.to_ascii_lowercase().ends_with(".appimage")
                });
                let release = if previous_asset.is_some() {
                    match self.github.releases(&repo, 10).await {
                        Ok(releases) => releases.into_iter().find(|release| {
                            release.tag == tag && (settings.show_prereleases || !release.prerelease)
                        }),
                        Err(error) => {
                            stale = true;
                            tracing::warn!(%repo, %error, "cannot inspect GitHub release assets");
                            previous
                                .iter()
                                .find(|update| {
                                    update.backend == Backend::GitHub
                                        && update.app_id == app.app_id
                                        && update.new_version == tag
                                })
                                .and_then(|update| update.github_release.clone())
                        }
                    }
                } else {
                    None
                };
                let asset_name = release.as_ref().and_then(|release| {
                    unique_compatible_appimage_asset(release, std::env::consts::ARCH)
                        .map(|asset| asset.name.clone())
                });
                updates.push(Update {
                    key: format!("github:{}", app.app_id),
                    app_id: app.app_id.clone(),
                    name: app.name.clone(),
                    backend: Backend::GitHub,
                    scope: None,
                    package: repo,
                    current_version: app.version,
                    new_version: tag,
                    size: asset_name.as_ref().and_then(|name| {
                        release
                            .as_ref()?
                            .assets
                            .iter()
                            .find(|a| &a.name == name)
                            .map(|a| a.size)
                    }),
                    icon: app.icon.clone(),
                    github_release: if asset_name.is_some() { release } else { None },
                    github_asset_name: asset_name,
                });
            }
        }
        updates.sort_by_key(|a| a.name.to_lowercase());
        (updates, stale)
    }
}

/// A managed launcher's version is only an installation-time snapshot. If
/// another updater replaces its AppImage, the binary's mtime moves past the
/// launcher; without a trustworthy embedded version, the current version is
/// unknown. Only inspect Kelowa's own launcher and managed binary paths.
fn managed_appimage_changed_since_install(
    entry: &kelowa_desktop::DesktopEntry,
    paths: &Paths,
) -> bool {
    if !entry.managed_by_kelowa || entry.path != paths.applications_dir().join(&entry.desktop_id) {
        return false;
    }
    let id = entry.app_id();
    if !kelowa_core::util::is_safe_token(&id) || id != kelowa_core::util::safe_file_name(&id) {
        return true;
    }
    let launcher = std::fs::symlink_metadata(&entry.path);
    let binary = std::fs::symlink_metadata(paths.local_bin_dir().join(format!("{id}.AppImage")));
    let (Ok(launcher), Ok(binary)) = (launcher, binary) else {
        return true;
    };
    if !launcher.is_file() || !binary.is_file() {
        return true;
    }
    match (launcher.modified(), binary.modified()) {
        (Ok(installed_at), Ok(binary_modified)) => binary_modified > installed_at,
        _ => true,
    }
}

fn parse_github_feed_latest(xml: &str, show_prereleases: bool) -> Option<String> {
    let mut parser = quick_xml::Reader::from_str(xml);
    let mut in_entry = false;
    loop {
        match parser.read_event().ok()? {
            quick_xml::events::Event::Start(event) if event.name().as_ref() == b"entry" => {
                in_entry = true
            }
            quick_xml::events::Event::Empty(event)
                if in_entry && event.name().as_ref() == b"link" =>
            {
                for attr in event.attributes().flatten() {
                    if attr.key.as_ref() == b"href" {
                        let href = std::str::from_utf8(attr.value.as_ref()).ok()?;
                        if let Some(tag) = href.split("/releases/tag/").nth(1)
                            && (show_prereleases || !github_tag_is_prerelease(tag))
                        {
                            return Some(tag.to_string());
                        }
                    }
                }
            }
            quick_xml::events::Event::End(event) if event.name().as_ref() == b"entry" => {
                in_entry = false
            }
            quick_xml::events::Event::Eof => return None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_feed_skips_prereleases_when_disabled() {
        let feed = r#"<feed><entry><link href="https://github.com/o/r/releases/tag/v2.0.0-rc1"/></entry><entry><link href="https://github.com/o/r/releases/tag/v1.9.0"/></entry></feed>"#;
        assert_eq!(
            parse_github_feed_latest(feed, false).as_deref(),
            Some("v1.9.0")
        );
        assert_eq!(
            parse_github_feed_latest(feed, true).as_deref(),
            Some("v2.0.0-rc1")
        );
    }

    #[test]
    fn github_asset_requires_one_compatible_appimage() {
        use kelowa_core::model::{Asset, Release};
        let asset = |name: &str| Asset {
            name: name.into(),
            url: format!("https://github.com/o/r/releases/download/v2/{name}"),
            size: 10,
            sha256: None,
            content_type: String::new(),
            download_count: 0,
        };
        let mut release = Release {
            repo: "o/r".into(),
            tag: "v2".into(),
            name: "v2".into(),
            body: String::new(),
            published_at: String::new(),
            html_url: String::new(),
            prerelease: false,
            assets: vec![asset("app-x86_64.AppImage"), asset("app-arm64.AppImage")],
        };
        assert_eq!(
            unique_compatible_appimage_asset(&release, "x86_64").map(|a| a.name.as_str()),
            Some("app-x86_64.AppImage")
        );
        release.assets.push(asset("app-amd64.AppImage"));
        assert!(unique_compatible_appimage_asset(&release, "x86_64").is_none());
        release.assets.clear();
        assert!(unique_compatible_appimage_asset(&release, "x86_64").is_none());
        release.assets.push(asset("app.AppImage"));
        assert!(unique_compatible_appimage_asset(&release, "x86_64").is_none());
    }

    #[test]
    fn self_updated_appimage_does_not_keep_the_installers_version() {
        let root = tempfile::tempdir().unwrap();
        let paths = Paths {
            data_home: root.path().to_path_buf(),
            config_home: root.path().to_path_buf(),
            cache_home: root.path().to_path_buf(),
        };
        paths.ensure().unwrap();
        let id = "github.owner.application";
        let launcher = paths.applications_dir().join(format!("{id}.desktop"));
        let binary = paths.local_bin_dir().join(format!("{id}.AppImage"));
        std::fs::write(&launcher, b"X-Kelowa-Version=v1.0").unwrap();
        std::fs::write(&binary, b"original image").unwrap();
        let installed_at = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let updated_at = installed_at + Duration::from_secs(10);
        std::fs::File::open(&launcher)
            .unwrap()
            .set_modified(installed_at)
            .unwrap();
        std::fs::File::open(&binary)
            .unwrap()
            .set_modified(installed_at)
            .unwrap();
        let entry = kelowa_desktop::DesktopEntry {
            desktop_id: format!("{id}.desktop"),
            path: launcher,
            managed_by_kelowa: true,
            ..Default::default()
        };
        assert!(!managed_appimage_changed_since_install(&entry, &paths));
        std::fs::File::open(&binary)
            .unwrap()
            .set_modified(updated_at)
            .unwrap();
        assert!(managed_appimage_changed_since_install(&entry, &paths));
        std::fs::remove_file(&binary).unwrap();
        assert!(managed_appimage_changed_since_install(&entry, &paths));
    }
}
