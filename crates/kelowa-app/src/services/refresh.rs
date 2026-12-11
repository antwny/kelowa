//! Installed application and update refresh by source.

use super::*;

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
        while let Some(result) = jobs.join_next().await {
            match result {
                Ok((source, Ok(Ok(mut list)))) => {
                    if source == Backend::Flatpak {
                        for update in &mut list {
                            if let Some(app) = installed.iter().find(|app| {
                                app.backend == Backend::Flatpak
                                    && app.app_id == update.app_id
                                    && app.scope == update.scope
                            }) {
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
            let mut feeds = tokio::task::JoinSet::new();
            for app in installed
                .iter()
                .filter(|app| app.backend == Backend::AppImage)
            {
                let Some(repo) = crate::services::repo_from_github_app_id(&app.app_id) else {
                    continue;
                };
                let app = app.clone();
                let show_prereleases = settings.show_prereleases;
                feeds.spawn_blocking(move || {
                    let tag = github_feed_latest(&repo, show_prereleases)?;
                    github_version_is_newer(&tag, &app.version).then_some((app, repo, tag))
                });
            }
            while let Some(result) = feeds.join_next().await {
                let Ok(Some((app, repo, tag))) = result else {
                    continue;
                };
                updates.push(Update {
                    key: format!("github:{}", app.app_id),
                    app_id: app.app_id.clone(),
                    name: app.name.clone(),
                    backend: Backend::GitHub,
                    scope: None,
                    package: repo,
                    current_version: app.version,
                    new_version: tag,
                    size: None,
                    icon: app.icon.clone(),
                });
            }
        }
        updates.sort_by_key(|a| a.name.to_lowercase());
        (updates, stale)
    }
}

fn github_feed_latest(repo: &str, show_prereleases: bool) -> Option<String> {
    let url = format!("https://github.com/{repo}/releases.atom");
    let response = ureq::get(&url)
        .header("User-Agent", "Kelowa/0.1")
        .config()
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .call()
        .ok()?;
    let mut reader = response.into_body().into_reader().take(256 * 1024);
    let mut xml = String::new();
    use std::io::Read;
    reader.read_to_string(&mut xml).ok()?;
    let mut parser = quick_xml::Reader::from_str(&xml);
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
                        if let Some(tag) = href.split("/releases/tag/").nth(1) {
                            if show_prereleases || !tag.contains('-') {
                                return Some(tag.to_string());
                            }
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

fn github_version_is_newer(latest: &str, current: &str) -> bool {
    let numbers = |version: &str| {
        version
            .trim_start_matches(['v', 'V'])
            .split(|ch: char| !ch.is_ascii_digit())
            .take(3)
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    let latest_numbers = numbers(latest);
    let current_numbers = numbers(current);
    !latest_numbers.is_empty() && !current_numbers.is_empty() && latest_numbers > current_numbers
}
