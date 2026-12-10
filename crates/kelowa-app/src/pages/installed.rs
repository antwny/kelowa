use super::*;

pub(super) fn installed(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let mut page = div()
        .v_flex()
        .gap(px(24.))
        .w_full()
        .min_w(px(0.))
        .max_w(px(920.));
    let flatpak = app
        .installed
        .iter()
        .filter(|app| app.backend == Backend::Flatpak)
        .count();
    let system_packages = app
        .installed
        .iter()
        .filter(|app| app.backend.needs_privilege())
        .count();
    let appimages = app
        .installed
        .iter()
        .filter(|app| app.backend == Backend::AppImage)
        .count();

    page = page.child(
        div()
            .h_flex()
            .flex_wrap()
            .gap_3()
            .w_full()
            .child(ui::stat(
                ui::tr("Managed applications"),
                app.installed.len().to_string(),
                Tone::Success,
            ))
            .child(ui::stat("Flatpak", flatpak.to_string(), Tone::Accent))
            .child(ui::stat(
                "System packages",
                system_packages.to_string(),
                Tone::Warning,
            ))
            .child(ui::stat("AppImage", appimages.to_string(), Tone::Neutral)),
    );

    page = page.child(
        div()
            .h_flex()
            .justify_between()
            .gap_4()
            .p(px(13.))
            .rounded(px(11.))
            .bg(alpha(0xFFFFFF, 0.03))
            .border_1()
            .border_color(kelowa_ui::theme::outline())
            .child(
                div()
                    .v_flex()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color(kelowa_ui::TEXT))
                            .child(ui::tr("Show every system package")),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child(ui::tr("Include libraries and command-line tools reported by installed package managers.")),
                    ),
            )
            .child(ui::switch(
                "toggle-system-packages",
                app.show_system_packages,
                cx.listener(|app, _, _, cx| {
                    app.show_system_packages = !app.show_system_packages;
                    app.installed_limit = 100;
                    if app.show_system_packages && !app.system_packages_loaded {
                        app.services.load_system_packages();
                    }
                    cx.notify();
                }),
            )),
    );

    page = page.child(
        div()
            .h_flex()
            .justify_end()
            .gap_2()
            .child(
                ui::button(
                    "installed-list-view",
                    if app.settings.language == "es" {
                        "Filas"
                    } else {
                        "Rows"
                    },
                    if app.installed_grid {
                        ButtonTone::Ghost
                    } else {
                        ButtonTone::Secondary
                    },
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.installed_grid = false;
                    cx.notify();
                })),
            )
            .child(
                ui::button(
                    "installed-grid-view",
                    if app.settings.language == "es" {
                        "Cuadrícula"
                    } else {
                        "Grid"
                    },
                    if app.installed_grid {
                        ButtonTone::Secondary
                    } else {
                        ButtonTone::Ghost
                    },
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.installed_grid = true;
                    cx.notify();
                })),
            )
            .child(
                ui::button(
                    "installed-sort",
                    format!(
                        "{}: {}",
                        if app.settings.language == "es" {
                            "Ordenar"
                        } else {
                            "Sort"
                        },
                        app.installed_sort.label(app.settings.language == "es")
                    ),
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.installed_sort = app.installed_sort.next();
                    app.installed_limit = 100;
                    cx.notify();
                })),
            ),
    );
    let mut rows = div().v_flex().gap_2().w_full();
    let mut cards = div().h_flex().flex_wrap().gap_3().w_full();
    let mut source: Vec<&InstalledApp> = if app.show_system_packages {
        app.system_packages.iter().collect()
    } else {
        app.installed.iter().collect()
    };
    match app.installed_sort {
        ListSort::Recent => source.sort_by_cached_key(|item| {
            (
                std::cmp::Reverse(item.installed_at.unwrap_or(0)),
                item.name.to_lowercase(),
            )
        }),
        ListSort::Name => source.sort_by_cached_key(|item| item.name.to_lowercase()),
        ListSort::Source => {
            source.sort_by_cached_key(|item| (item.backend.label(), item.name.to_lowercase()))
        }
    }

    if source.is_empty() {
        return page.child(if app.show_system_packages && !app.system_packages_loaded {
            ui::loading("Reading package databases").into_any_element()
        } else {
            kelowa_ui::empty_state(
                IconName::Package,
                ui::tr("Nothing installed yet"),
                ui::tr("Applications you install through Kelowa, Flatpak or your package manager appear here with their real version and size."),
            ).into_any_element()
        }).into_any_element();
    } else {
        for item in source.iter().take(app.installed_limit).copied() {
            let icon = app.icon_for(&item.key, &item.icon);
            let item_for_launch = item.clone();
            let item_for_remove = item.clone();
            let detail_entry = app.catalog_entry_for_installed(item);
            let managed = matches!(
                item.backend,
                Backend::Flatpak
                    | Backend::Apt
                    | Backend::Pacman
                    | Backend::Dnf
                    | Backend::Zypper
                    | Backend::AppImage
            );
            let actions = div()
                .h_flex()
                .gap_2()
                .when(!app.show_system_packages, |row| {
                    row.child(
                        ui::button(
                            format!("launch-{}", item.key),
                            "Open",
                            ButtonTone::Secondary,
                        )
                        .on_click(cx.listener(move |app, _, _, cx| {
                            cx.stop_propagation();
                            app.launch_installed(&item_for_launch, cx)
                        })),
                    )
                })
                .when(managed, |this| {
                    this.child(
                        ui::button(format!("remove-{}", item.key), "Remove", ButtonTone::Ghost)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                cx.stop_propagation();
                                app.confirm_remove(item_for_remove.clone(), cx);
                            })),
                    )
                });
            if app.installed_grid {
                let card =
                    ui::installed_card(format!("installed-card-{}", item.key), item, icon, actions)
                        .when_some(detail_entry, |card, entry| {
                            card.cursor_pointer().on_click(
                                cx.listener(move |app, _, _, cx| app.select(entry.clone(), cx)),
                            )
                        });
                cards = cards.child(card);
            } else {
                let row = ui::app_row(format!("installed-{}", item.key), item, icon, actions)
                    .when_some(detail_entry, |row, entry| {
                        row.cursor_pointer().on_click(
                            cx.listener(move |app, _, _, cx| app.select(entry.clone(), cx)),
                        )
                    });
                rows = rows.child(row);
            }
        }
    }
    page = page.child(if app.installed_grid { cards } else { rows });
    if source.len() > app.installed_limit {
        page = page.child(
            ui::button(
                "installed-more",
                if app.settings.language == "es" {
                    "Mostrar más"
                } else {
                    "Show more"
                },
                ButtonTone::Secondary,
            )
            .on_click(cx.listener(|app, _, _, cx| {
                app.installed_limit += 100;
                cx.notify();
            })),
        );
    }
    page.into_any_element()
}
