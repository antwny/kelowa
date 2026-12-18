use super::*;

pub(super) fn updates(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let mut page = div().v_flex().gap(px(18.)).w_full().min_w(px(0.));
    if app.updates_stale {
        page = page.child(kelowa_ui::notice(
            if app.settings.language == "es" {
                "Estas actualizaciones provienen de la caché; la comprobación reciente no terminó."
            } else {
                "These updates are cached; the latest check did not complete."
            },
            kelowa_ui::Tone::Warning,
        ));
    }
    page = page.child(
        div().text_size(px(11.5)).text_color(color(kelowa_ui::TEXT_MUTED))
            .child(if app.settings.language == "es" {
                "Kelowa busca actualizaciones de Flatpak, paquetes del sistema y AppImages de GitHub. Kelowa se actualiza desde Acerca de."
            } else {
                "Kelowa checks Flatpak, enabled system packages, and GitHub AppImages. Update Kelowa from About."
            }),
    );
    let flatpak = app
        .updates
        .iter()
        .filter(|update| update.backend == Backend::Flatpak)
        .count();
    let system_count = app.updates.len() - flatpak;
    let native_sources = app
        .updates
        .iter()
        .map(|u| u.backend)
        .filter(|b| b.needs_privilege())
        .collect::<std::collections::BTreeSet<_>>();
    page = page.child(
        div()
            .h_flex()
            .flex_wrap()
            .justify_between()
            .gap_4()
            .p(px(16.))
            .rounded(px(14.))
            .bg(kelowa_ui::theme::card_surface())
            .border_1()
            .border_color(kelowa_ui::theme::outline())
            .child(
                div()
                    .v_flex()
                    .min_w(px(0.))
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(kelowa_ui::TEXT))
                            .child(ui::tr(if app.updates.is_empty() {
                                "Update center"
                            } else {
                                "Updates are ready"
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child(if app.settings.language == "es" {
                                format!("{flatpak} actualizaciones de Flatpak · {system_count} de paquetes del sistema")
                            } else {
                                format!("{flatpak} Flatpak · {system_count} system package updates")
                            }),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .gap_2()
                    .when(flatpak > 0, |this| {
                        this.child(
                            ui::button(
                                "update-all-flatpak",
                                if app.settings.language == "es" {
                                    format!("Actualizar {flatpak} Flatpak")
                                } else {
                                    format!("Update {flatpak} Flatpak")
                                },
                                ButtonTone::Primary,
                            )
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.services.update_all(Backend::Flatpak);
                                cx.notify();
                            })),
                        )
                    })
                    .children(native_sources.into_iter().map(|backend| {
                        ui::button(
                            format!("update-all-{}", backend.id()),
                            if app.settings.language == "es" {
                                format!("Actualizar sistema ({})", backend.label())
                            } else {
                                format!("Upgrade system ({})", backend.label())
                            },
                            ButtonTone::Secondary,
                        )
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.ask_confirmation(
                                ui::tr("Upgrade the entire system?"),
                                backend.label(),
                                "Upgrade",
                                ConfirmAction::Upgrade(backend),
                                cx,
                            );
                        }))
                    }))
                    .child(
                        ui::icon_button("refresh-updates", IconName::RotateCw).on_click(
                            cx.listener(|app, _, _, cx| {
                                app.services.refresh_state_now();
                                cx.notify();
                            }),
                        ),
                    ),
            ),
    );

    if app.updates.is_empty() {
        page = page.child(kelowa_ui::empty_state_plain(
            ui::tr("No updates listed"),
            ui::tr("Refresh to check enabled package managers for available updates."),
        ));
    } else {
        let mut rows = div().v_flex().gap_2().w_full();
        for update in app.updates.clone() {
            let icon = app.icon_for(&update.key, &update.icon);
            let update_for_click = update.clone();
            let operation_key = format!(
                "update:{}:{}:{}",
                update.backend.id(),
                update.scope.as_deref().unwrap_or(""),
                update.package
            );
            let running = app
                .operation
                .as_ref()
                .filter(|op| !op.finished && op.key == operation_key);
            let queued = app
                .operation_queue
                .iter()
                .find(|op| op.key == operation_key);
            let action = if matches!(
                update.backend,
                Backend::Flatpak | Backend::Apt | Backend::Dnf | Backend::Zypper
            ) {
                if let Some(operation) = running {
                    div()
                        .v_flex()
                        .gap_1()
                        .w(px(160.))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(if app.settings.language == "es" {
                                    "Actualizando…"
                                } else {
                                    "Updating…"
                                }),
                        )
                        .child(kelowa_ui::progress_track(operation.fraction))
                        .into_any_element()
                } else if queued.is_some() {
                    ui::button(
                        format!("update-{}", update.key),
                        if app.settings.language == "es" {
                            "En cola"
                        } else {
                            "Queued"
                        },
                        ButtonTone::Secondary,
                    )
                    .into_any_element()
                } else {
                    ui::button(
                        format!("update-{}", update.key),
                        "Update",
                        ButtonTone::Primary,
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.services.update_item(update_for_click.clone());
                        cx.notify();
                    }))
                    .into_any_element()
                }
            } else if update.backend == Backend::GitHub {
                let repo = update.package.clone();
                ui::button(
                    format!("review-update-{}", update.key),
                    ui::tr("Update"),
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(move |app, _, _, cx| app.open_release(repo.clone(), cx)))
                .into_any_element()
            } else {
                div().child(ui::tr("System upgrade")).into_any_element()
            };
            rows = rows.child(ui::update_row(
                format!("update-row-{}", update.key),
                &update,
                icon,
                action,
            ));
        }
        page = page.child(rows);
    }

    let mut manual_projects: Vec<_> = app
        .installed
        .iter()
        .filter(|installed| {
            !app.updates.iter().any(|update| {
                update.backend == Backend::GitHub && update.app_id == installed.app_id
            })
        })
        .filter_map(|installed| {
            crate::services::repo_from_github_app_id(&installed.app_id)
                .map(|repo| (installed.clone(), repo))
        })
        .collect();
    manual_projects.sort_by_key(|(installed, repo)| (repo.clone(), installed.name.to_lowercase()));
    manual_projects.dedup_by(|left, right| left.1 == right.1);
    if !manual_projects.is_empty() {
        page = page.child(ui::section(
            ui::tr("Review project releases"),
            Some(ui::tr(
                "GitHub releases are not updated automatically by this center.",
            )),
            None,
        ));
        let mut rows = div().v_flex().gap_2().w_full();
        for (installed, repo) in manual_projects {
            let repo_for_review = repo.clone();
            let project_name = installed.name.clone();
            rows = rows.child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .px(px(14.))
                    .py(px(11.))
                    .rounded(px(11.))
                    .bg(kelowa_ui::theme::card_surface())
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .child(ui::icon(
                        IconName::Github,
                        16.,
                        color(kelowa_ui::TEXT_MUTED),
                    ))
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(installed.name),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(10.5))
                                    .text_color(color(kelowa_ui::TEXT_MUTED))
                                    .child(format!(
                                        "{repo} · {}",
                                        if installed.version.is_empty() {
                                            ui::tr("Unknown")
                                        } else {
                                            installed.version
                                        }
                                    )),
                            ),
                    )
                    .child(
                        ui::button(
                            format!(
                                "review-github-release-{}",
                                crate::services::github_app_id(&repo)
                            ),
                            ui::tr("Update"),
                            ButtonTone::Secondary,
                        )
                        .on_click(cx.listener(move |app, _, _, cx| {
                            // Preserve the project's display name so the release
                            // header can match the installed package by identity.
                            app.github_selected_repo = Some(kelowa_backends::github::Repo {
                                full_name: repo_for_review.clone(),
                                name: project_name.clone(),
                                description: String::new(),
                                html_url: format!("https://github.com/{repo_for_review}"),
                                stars: 0,
                                language: String::new(),
                                license: String::new(),
                                topics: Vec::new(),
                                archived: false,
                                updated_at: String::new(),
                                owner_avatar: String::new(),
                                default_branch: String::new(),
                            });
                            app.open_release(repo_for_review.clone(), cx);
                        })),
                    ),
            );
        }
        page = page.child(rows);
    }
    page.into_any_element()
}
