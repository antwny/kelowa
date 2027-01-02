use super::*;

pub(super) fn installed(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let spanish = app.settings.language == "es";
    let sort_label = if crate::ui::is_pt_br() {
        match app.installed_sort {
            crate::app::ListSort::Recent => "Mais recentes",
            crate::app::ListSort::Name => "Nome",
            crate::app::ListSort::Source => "Origem / status",
        }
    } else {
        app.installed_sort.label(spanish)
    };
    let system = app
        .system_packages
        .iter()
        .filter(|item| item.backend.needs_privilege())
        .count();
    let categories = [
        (
            "all",
            if spanish || crate::ui::is_pt_br() {
                "Todas"
            } else {
                "All"
            },
            app.installed.len(),
            None,
        ),
        (
            "flatpak",
            "Flatpak",
            app.installed
                .iter()
                .filter(|i| i.backend == Backend::Flatpak)
                .count(),
            Some(Backend::Flatpak),
        ),
        (
            "appimage",
            "AppImage",
            app.installed
                .iter()
                .filter(|i| i.backend == Backend::AppImage)
                .count(),
            Some(Backend::AppImage),
        ),
        (
            "native",
            if spanish || crate::ui::is_pt_br() {
                "Sistema"
            } else {
                "System"
            },
            system,
            None,
        ),
        (
            "desktop",
            ".desktop",
            app.installed
                .iter()
                .filter(|i| i.backend == Backend::Desktop)
                .count(),
            Some(Backend::Desktop),
        ),
    ];
    let mut page = div().v_flex().gap(px(16.)).w_full().min_w(px(0.));

    let mut filters = div().h_flex().flex_wrap().gap_2().w_full();
    for (id, label, count, backend) in categories {
        let selected = app.installed_filter == id;
        let label = format!("{}  {}", count, label);
        filters = filters.child(
            ui::button(
                format!("installed-filter-{id}"),
                label,
                if selected {
                    ButtonTone::Secondary
                } else {
                    ButtonTone::Ghost
                },
            )
            .on_click(cx.listener(move |app, _, _, cx| {
                app.installed_filter = id.into();
                if id == "native" && !app.system_packages_loaded {
                    app.show_system_packages = true;
                    app.services.load_system_packages();
                } else if id != "native" {
                    app.show_system_packages = false;
                }
                cx.notify();
            })),
        );
        let _ = backend;
    }
    page = page.child(filters);

    let toolbar = div()
        .h_flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .w_full()
        .child(search_field(&app.installed_search))
        .child(
            ui::button(
                "installed-view-list",
                "☰",
                if !app.installed_grid {
                    ButtonTone::Secondary
                } else {
                    ButtonTone::Ghost
                },
            )
            .on_click(cx.listener(|app, _, _, cx| {
                app.installed_grid = false;
                cx.notify();
            })),
        )
        .child(
            ui::button(
                "installed-view-grid",
                "▦",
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
                format!("{}: {}", ui::tr("Sort"), sort_label),
                ButtonTone::Ghost,
            )
            .on_click(cx.listener(|app, _, _, cx| {
                app.installed_sort = app.installed_sort.next();
                cx.notify();
            })),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(color(kelowa_ui::TEXT_MUTED))
                        .child(ui::tr("All system packages")),
                )
                .child(ui::switch(
                    "toggle-system-packages",
                    app.show_system_packages,
                    cx.listener(|app, _, _, cx| {
                        app.show_system_packages = !app.show_system_packages;
                        if app.show_system_packages && !app.system_packages_loaded {
                            app.services.load_system_packages();
                        }
                        cx.notify();
                    }),
                )),
        );
    page = page.child(toolbar);

    let query = app.installed_search.read(cx).value().to_lowercase();
    let mut source: Vec<InstalledApp> =
        if app.installed_filter == "native" || app.show_system_packages {
            app.system_packages.clone()
        } else {
            app.installed.clone()
        };
    source.retain(|item| {
        let filter = match app.installed_filter.as_str() {
            "flatpak" => item.backend == Backend::Flatpak,
            "appimage" => item.backend == Backend::AppImage,
            "desktop" => item.backend == Backend::Desktop,
            "native" => item.backend.needs_privilege(),
            _ => true,
        };
        filter
            && (query.is_empty()
                || item.name.to_lowercase().contains(&query)
                || item.app_id.to_lowercase().contains(&query)
                || item.backend.label().to_lowercase().contains(&query))
    });
    source.sort_by_cached_key(|item| match app.installed_sort {
        ListSort::Recent => (
            String::new(),
            std::cmp::Reverse(item.installed_at.unwrap_or(0)),
            item.name.to_lowercase(),
        ),
        ListSort::Name => (
            item.name.to_lowercase(),
            std::cmp::Reverse(0),
            String::new(),
        ),
        ListSort::Source => (
            item.backend.label().to_lowercase(),
            std::cmp::Reverse(0),
            item.name.to_lowercase(),
        ),
    });
    if source.is_empty() {
        return page
            .child(
                if app.installed_filter == "native" && !app.system_packages_loaded {
                    ui::loading("Reading package databases").into_any_element()
                } else if query.is_empty() {
                    kelowa_ui::empty_state(
                        IconName::Package,
                        ui::tr("Nothing installed yet"),
                        ui::tr("Applications installed on this system appear here."),
                    )
                    .into_any_element()
                } else {
                    kelowa_ui::empty_state_plain(
                        ui::tr("No applications found"),
                        ui::tr("Try another name or identifier."),
                    )
                    .into_any_element()
                },
            )
            .into_any_element();
    }
    let mut rows = div().v_flex().gap(px(5.)).w_full();
    let mut cards = div().h_flex().flex_wrap().gap(px(10.)).w_full();
    for item in source.iter().take(app.installed_limit) {
        let detail = app.catalog_entry_for_installed(item);
        let icon = app.icon_for(&item.key, &item.icon);
        let open_item = item.clone();
        let remove_item = item.clone();
        let can_remove = matches!(
            item.backend,
            Backend::Flatpak
                | Backend::AppImage
                | Backend::Apt
                | Backend::Pacman
                | Backend::Dnf
                | Backend::Zypper
        );
        let actions = div()
            .h_flex()
            .gap_2()
            .child(
                ui::button(
                    format!("open-{}", item.key),
                    ui::tr("Open"),
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(move |app, _, _, cx| {
                    cx.stop_propagation();
                    app.launch_installed(&open_item, cx);
                })),
            )
            .when(can_remove, |bar| {
                bar.child(
                    ui::button(
                        format!("remove-{}", item.key),
                        ui::tr("Remove"),
                        ButtonTone::Danger,
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        cx.stop_propagation();
                        app.confirm_remove(remove_item.clone(), cx);
                    })),
                )
            });
        let element = if app.installed_grid {
            ui::installed_card(format!("installed-card-{}", item.key), item, icon, actions)
        } else {
            ui::app_row(format!("installed-{}", item.key), item, icon, actions)
        };
        let element = element.when_some(detail, |element, entry| {
            element
                .cursor_pointer()
                .on_click(cx.listener(move |app, _, _, cx| app.select(entry.clone(), cx)))
        });
        if app.installed_grid {
            cards = cards.child(element);
        } else {
            rows = rows.child(element);
        }
    }
    page = page.child(if app.installed_grid { cards } else { rows });
    if source.len() > app.installed_limit {
        page = page.child(
            ui::button("installed-more", ui::tr("Show more"), ButtonTone::Secondary).on_click(
                cx.listener(|app, _, _, cx| {
                    app.installed_limit += 100;
                    cx.notify();
                }),
            ),
        );
    }
    page.into_any_element()
}
