use super::*;
use kelowa_backends::detect::BackendStatus;
use kelowa_backends::flatpak::FlatpakRemote;

/// Resolve a local icon using the distribution identity from os-release.
/// Icon themes own their artwork and licensing; no network request is needed.
fn distro_logo(distro_id: &str) -> Option<PathBuf> {
    let candidates: &[&str] = match distro_id {
        "arch" => &["/usr/share/pixmaps/archlinux-logo.svg"],
        "cachyos" => &["/usr/share/icons/hicolor/scalable/apps/org.cachyos.hello.svg"],
        "endeavouros" => &["/usr/share/pixmaps/endeavouros-logo.png"],
        "manjaro" => &["/usr/share/pixmaps/manjaro.png"],
        "ubuntu" => &["/usr/share/pixmaps/ubuntu-logo.png"],
        "debian" => &["/usr/share/pixmaps/debian-logo.png"],
        "pop" => &["/usr/share/pixmaps/pop-os-logo.png"],
        "linuxmint" => &["/usr/share/pixmaps/linuxmint-logo.png"],
        "fedora" => &["/usr/share/pixmaps/fedora-logo.png"],
        "opensuse-tumbleweed" | "opensuse-leap" => &["/usr/share/pixmaps/distribution-logo.png"],
        _ => &[],
    };
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|path| path.exists())
}

fn group() -> Div {
    div()
        .v_flex()
        .w_full()
        .rounded(px(12.))
        .border_1()
        .border_color(kelowa_ui::theme::outline())
        .bg(kelowa_ui::theme::card_surface())
        .overflow_hidden()
}

fn heading(title: &str, detail: Option<String>) -> Div {
    div()
        .h_flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .w_full()
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(kelowa_ui::TEXT))
                .child(ui::tr(title)),
        )
        .when_some(detail, |row, value| {
            row.child(
                div()
                    .text_size(px(11.))
                    .text_color(color(kelowa_ui::TEXT_MUTED))
                    .child(value),
            )
        })
}

fn scope(remote: &FlatpakRemote) -> &'static str {
    if remote.options.split(',').any(|option| option == "user") {
        "User installation"
    } else if remote.options.split(',').any(|option| option == "system") {
        "System installation"
    } else {
        "Other installation"
    }
}

fn backend_icon(backend: Backend) -> IconName {
    match backend {
        Backend::Flatpak => IconName::Box,
        Backend::Pacman | Backend::Apt | Backend::Dnf | Backend::Zypper => IconName::Package,
        Backend::Aur => IconName::Code,
        Backend::AppImage => IconName::AppWindow,
        Backend::GitHub => IconName::Github,
        Backend::Desktop => IconName::Monitor,
    }
}

fn backend_note(backend: Backend) -> &'static str {
    match backend {
        Backend::Flatpak => "Flatpak repositories and installed applications",
        Backend::Pacman => "Official distribution repositories",
        Backend::Apt => "Debian and Ubuntu packages",
        Backend::Dnf => "Fedora and RHEL packages",
        Backend::Zypper => "openSUSE packages",
        Backend::Aur => "Community packages · search and PKGBUILD inspection",
        Backend::AppImage => "Portable applications and the PkgForge catalog",
        Backend::GitHub => "Project search and release files on demand",
        Backend::Desktop => "Desktop applications",
    }
}

fn source_row(app: &mut KelowaApp, status: &BackendStatus, cx: &mut Context<KelowaApp>) -> Div {
    let backend = status.backend;
    let managed = backend != Backend::Aur && backend != Backend::Desktop;
    let enabled = app.settings.source_enabled(backend);
    let expanded = app.sources_expanded.contains(backend.id());
    let detail = if status.available {
        status
            .version
            .as_ref()
            .map(|version| format!("{} · {}", version, ui::tr(backend_note(backend))))
            .unwrap_or_else(|| ui::tr(backend_note(backend)))
    } else {
        ui::tr(&status.detail)
    };
    let state = if !status.available {
        ui::tr("Not detected")
    } else if backend == Backend::Aur {
        ui::tr("Search only")
    } else if enabled {
        ui::tr("Enabled in Kelowa")
    } else {
        ui::tr("Disabled in Kelowa")
    };
    let mut row = div()
        .v_flex()
        .w_full()
        .border_b_1()
        .border_color(kelowa_ui::theme::outline())
        .child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .min_h(px(68.))
                .p(px(12.))
                .child(
                    div()
                        .w(px(38.))
                        .h(px(38.))
                        .h_flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(9.))
                        .bg(kelowa_ui::theme::card_hover_surface())
                        .child(ui::icon(backend_icon(backend), 20., color(kelowa_ui::TEXT))),
                )
                .child(
                    div()
                        .v_flex()
                        .flex_1()
                        .min_w(px(180.))
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(kelowa_ui::TEXT))
                                .child(backend.label()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(10.5))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(detail),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(state),
                        )
                        .when(managed && status.available, |controls| {
                            controls.child(ui::switch(
                                format!("source-{}", backend.id()),
                                enabled,
                                cx.listener(move |app, _, window, cx| {
                                    let next = !app.settings.source_enabled(backend);
                                    app.settings.set_source_enabled(backend, next);
                                    app.persist(window, cx);
                                    if next {
                                        match backend {
                                            Backend::Flatpak => app.services.refresh_catalog(),
                                            Backend::AppImage | Backend::GitHub => {
                                                app.services.load_discover_trending();
                                            }
                                            _ => {}
                                        }
                                    }
                                    app.services.refresh_state_now();
                                    cx.notify();
                                }),
                            ))
                        })
                        .child(
                            ui::icon_button(
                                format!("details-{}", backend.id()),
                                if expanded {
                                    IconName::ChevronUp
                                } else {
                                    IconName::ChevronDown
                                },
                            )
                            .aria_label(ui::tr(if expanded {
                                "Hide details"
                            } else {
                                "Show details"
                            }))
                            .on_click(cx.listener(
                                move |app, _, _, cx| {
                                    if !app.sources_expanded.insert(backend.id().into()) {
                                        app.sources_expanded.remove(backend.id());
                                    }
                                    cx.notify();
                                },
                            )),
                        ),
                ),
        );
    if expanded {
        row = row.child(
            div()
                .h_flex()
                .flex_wrap()
                .gap_4()
                .px(px(15.))
                .py(px(11.))
                .border_t_1()
                .border_color(kelowa_ui::theme::outline())
                .when_some(status.version.clone(), |details, version| {
                    details.child(ui::meta_row(ui::tr("Version"), version))
                })
                .child(ui::meta_row(
                    ui::tr("Availability"),
                    ui::tr(if status.available {
                        "Detected"
                    } else {
                        "Not detected"
                    }),
                ))
                .when(!status.detail.is_empty(), |details| {
                    details.child(ui::meta_row(ui::tr("Detection"), ui::tr(&status.detail)))
                })
                .when(backend == Backend::Aur, |details| {
                    details.child(ui::meta_row(
                        ui::tr("Capabilities"),
                        ui::tr("Search and inspect PKGBUILDs"),
                    ))
                })
                .when(backend == Backend::GitHub, |details| {
                    details.child(ui::meta_row(
                        ui::tr("Catalog"),
                        ui::tr("Search on demand; no global index"),
                    ))
                })
                .when(backend == Backend::AppImage, |details| {
                    details.child(ui::meta_row(ui::tr("Catalog"), ui::tr("PkgForge AnyLinux")))
                }),
        );
    }
    row
}

pub(super) fn sources(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let mut page = div().v_flex().gap(px(17.)).w_full().min_w(px(0.));
    page = page.child(
        div()
            .h_flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_2()
            .child(
                ui::button(
                    "detect-sources",
                    if app.sources_detecting {
                        "Detecting managers…"
                    } else {
                        "Detect managers"
                    },
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    if app.sources_detecting {
                        return;
                    }
                    app.sources_detecting = true;
                    app.services.refresh_sources();
                    cx.notify();
                })),
            )
            .child(
                ui::button(
                    "refresh-source-catalog",
                    "Refresh catalog metadata",
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    if app.catalog_loading.is_none() {
                        app.services.refresh_catalog();
                    }
                    cx.notify();
                })),
            ),
    );

    if let Some(system) = app.system.clone() {
        let name = if system.pretty_name.is_empty() {
            if system.distro_name.is_empty() {
                ui::tr("Linux system")
            } else {
                system.distro_name.clone()
            }
        } else {
            system.pretty_name.clone()
        };
        let details_open = app.sources_expanded.contains("system");
        page = page.child(heading("System information", None));
        page = page.child(
            group()
                .child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .p(px(16.))
                        .child(if let Some(path) = distro_logo(&system.distro_id) {
                            img(path)
                                .w(px(40.))
                                .h(px(40.))
                                .object_fit(ObjectFit::Contain)
                                .into_any_element()
                        } else {
                            ui::icon(IconName::Monitor, 30., color(kelowa_ui::TEXT))
                                .into_any_element()
                        })
                        .child(
                            div()
                                .v_flex()
                                .flex_1()
                                .min_w(px(180.))
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(17.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(color(kelowa_ui::TEXT))
                                        .child(name),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(color(kelowa_ui::TEXT_MUTED))
                                        .child(
                                            [
                                                system.desktop.as_str(),
                                                system.session.as_str(),
                                                system.architecture.as_str(),
                                            ]
                                            .into_iter()
                                            .filter(|value| {
                                                !value.is_empty() && *value != "unknown"
                                            })
                                            .collect::<Vec<_>>()
                                            .join(" · "),
                                        ),
                                ),
                        )
                        .child(
                            ui::icon_button(
                                "system-details",
                                if details_open {
                                    IconName::ChevronUp
                                } else {
                                    IconName::ChevronDown
                                },
                            )
                            .aria_label(ui::tr("Technical details"))
                            .on_click(cx.listener(|app, _, _, cx| {
                                if !app.sources_expanded.insert("system".into()) {
                                    app.sources_expanded.remove("system");
                                }
                                cx.notify();
                            })),
                        ),
                )
                .when(details_open, |card| {
                    card.child(
                        div()
                            .h_flex()
                            .flex_wrap()
                            .gap_5()
                            .px(px(16.))
                            .py(px(12.))
                            .border_t_1()
                            .border_color(kelowa_ui::theme::outline())
                            .when(!system.kernel.is_empty(), |details| {
                                details.child(ui::meta_row(ui::tr("Kernel"), system.kernel.clone()))
                            })
                            .when_some(system.native_backend(), |details, backend| {
                                details
                                    .child(ui::meta_row(ui::tr("Native manager"), backend.label()))
                            })
                            .child(ui::meta_row(
                                ui::tr("Authorization"),
                                ui::tr(if system.polkit_agent {
                                    "Polkit agent detected"
                                } else {
                                    "No Polkit agent detected"
                                }),
                            )),
                    )
                }),
        );

        let mut managers = group();
        let mut extra = group();
        let mut catalogs = group();
        let mut missing = 0;
        for status in &system.backends {
            match status.backend {
                Backend::Flatpak
                | Backend::Pacman
                | Backend::Apt
                | Backend::Dnf
                | Backend::Zypper
                    if status.available =>
                {
                    managers = managers.child(source_row(app, status, cx))
                }
                Backend::Apt
                | Backend::Dnf
                | Backend::Zypper
                | Backend::Pacman
                | Backend::Flatpak => {
                    missing += 1;
                    extra = extra.child(source_row(app, status, cx));
                }
                Backend::AppImage | Backend::GitHub | Backend::Aur => {
                    catalogs = catalogs.child(source_row(app, status, cx))
                }
                _ => {}
            }
        }
        page = page
            .child(heading("Package managers", None))
            .child(managers);
        page = page
            .child(heading("Catalogs and additional sources", None))
            .child(catalogs);
        if missing > 0 {
            page = page.child(
                div()
                    .id("other-managers")
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .p(px(12.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .bg(kelowa_ui::theme::card_surface())
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.sources_other_expanded = !app.sources_other_expanded;
                        cx.notify();
                    }))
                    .child(heading(
                        "Other compatible managers",
                        Some(format!(
                            "{} {}",
                            missing,
                            ui::tr(if missing == 1 {
                                "not detected"
                            } else {
                                "not detected (plural)"
                            })
                        )),
                    ))
                    .child(ui::icon(
                        if app.sources_other_expanded {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        },
                        16.,
                        color(kelowa_ui::TEXT_MUTED),
                    )),
            );
            if app.sources_other_expanded {
                page = page.child(extra);
            }
        }
    } else {
        page = page.child(ui::loading(ui::tr(
            "Detecting this system and its package sources",
        )));
    }

    page = page.child(heading(
        "Configured repositories",
        Some(format!(
            "{} {}",
            app.remotes.len(),
            ui::tr(if app.remotes.len() == 1 {
                "repository"
            } else {
                "repositories"
            })
        )),
    ));
    if !app.remotes.is_empty() {
        let mut remotes = group();
        for remote in app.remotes.clone() {
            let key = format!("remote:{}:{}", remote.name, scope(&remote));
            let expanded = app.sources_expanded.contains(&key);
            let selected = app.settings.flathub_remote == remote.name;
            let remote_name = remote.name.clone();
            let detail_key = key.clone();
            remotes = remotes.child(
                div()
                    .v_flex()
                    .w_full()
                    .border_b_1()
                    .border_color(kelowa_ui::theme::outline())
                    .child(
                        div()
                            .h_flex()
                            .flex_wrap()
                            .items_center()
                            .gap_3()
                            .min_h(px(66.))
                            .p(px(12.))
                            .child(ui::icon(IconName::Network, 20., color(kelowa_ui::TEXT)))
                            .child(
                                div()
                                    .v_flex()
                                    .flex_1()
                                    .min_w(px(150.))
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(color(kelowa_ui::TEXT))
                                            .child(if remote.title.is_empty() {
                                                remote.name.clone()
                                            } else {
                                                remote.title.clone()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(color(kelowa_ui::TEXT_MUTED))
                                            .child(format!(
                                                "{} · {}",
                                                ui::tr(scope(&remote)),
                                                ui::tr(if remote.options.contains("disabled") {
                                                    "Disabled in Flatpak"
                                                } else {
                                                    "Enabled in Flatpak"
                                                })
                                            )),
                                    )
                                    .child(ui::segment(
                                        format!("catalog-{}-{}", remote.name, scope(&remote)),
                                        if selected {
                                            "Catalog selected"
                                        } else {
                                            "Use as catalog"
                                        },
                                        selected,
                                        cx.listener(move |app, _, window, cx| {
                                            app.settings.flathub_remote = remote_name.clone();
                                            app.persist(window, cx);
                                            app.services.refresh_catalog();
                                        }),
                                    ))
                                    .child(
                                        ui::icon_button(
                                            format!("remote-details-{key}"),
                                            if expanded {
                                                IconName::ChevronUp
                                            } else {
                                                IconName::ChevronDown
                                            },
                                        )
                                        .aria_label(ui::tr("Repository details"))
                                        .on_click(
                                            cx.listener(move |app, _, _, cx| {
                                                if !app.sources_expanded.insert(detail_key.clone())
                                                {
                                                    app.sources_expanded.remove(&detail_key);
                                                }
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            )
                            .when(expanded, |card| {
                                card.child(
                                    div()
                                        .h_flex()
                                        .flex_wrap()
                                        .gap_4()
                                        .px(px(12.))
                                        .py(px(10.))
                                        .border_t_1()
                                        .border_color(kelowa_ui::theme::outline())
                                        .child(ui::meta_row(
                                            ui::tr("Identifier"),
                                            remote.name.clone(),
                                        ))
                                        .child(ui::meta_row(ui::tr("URL"), remote.url.clone()))
                                        .child(ui::meta_row(
                                            ui::tr("Options"),
                                            remote.options.clone(),
                                        )),
                                )
                            }),
                    ),
            );
        }
        page = page.child(remotes);
    }
    page.into_any_element()
}
