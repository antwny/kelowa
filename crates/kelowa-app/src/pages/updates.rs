use super::*;
use kelowa_core::model::Update;

fn tr<'a>(spanish: bool, es: &'a str, en: &'a str, pt: &'a str) -> &'a str {
    if crate::ui::is_pt_br() {
        pt
    } else if spanish {
        es
    } else {
        en
    }
}

fn is_direct(update: &Update) -> bool {
    update.backend == Backend::Flatpak
        || (update.backend == Backend::GitHub
            && update
                .github_release
                .as_ref()
                .zip(update.github_asset_name.as_ref())
                .is_some_and(|(release, name)| {
                    release.repo == update.package
                        && release.tag == update.new_version
                        && release.assets.iter().any(|asset| {
                            &asset.name == name
                                && asset.kind() == kelowa_core::model::AssetKind::AppImage
                                && asset.explicitly_matches_architecture(std::env::consts::ARCH)
                        })
                }))
}

fn is_native(update: &Update) -> bool {
    update.backend.needs_privilege()
}

fn source_name(update: &Update, spanish: bool) -> &'static str {
    match update.backend {
        Backend::Flatpak => "Flatpak",
        Backend::GitHub => "AppImage · GitHub Releases",
        Backend::AppImage => "AppImage",
        source if source.needs_privilege() => {
            if spanish || crate::ui::is_pt_br() {
                "Sistema"
            } else {
                "System"
            }
        }
        _ if crate::ui::is_pt_br() => "Outro",
        _ => "Other",
    }
}

fn format_name(update: &Update, spanish: bool) -> &'static str {
    match update.backend {
        Backend::Flatpak => "Flatpak",
        Backend::GitHub | Backend::AppImage => "AppImage",
        source if source.needs_privilege() => tr(
            spanish,
            "Paquete del sistema",
            "System package",
            "Pacote do sistema",
        ),
        _ => tr(spanish, "Otro", "Other", "Outro"),
    }
}

fn display_name(update: &Update) -> String {
    let version = update.current_version.trim().trim_start_matches('v');
    if !version.is_empty() {
        for suffix in [format!(" v{version}"), format!(" {version}")] {
            if let Some(name) = update.name.strip_suffix(&suffix)
                && !name.trim().is_empty()
            {
                return name.to_owned();
            }
        }
    }
    update.name.clone()
}

fn detail_field(title: &str, value: String) -> Div {
    div()
        .v_flex()
        .min_w(px(160.))
        .flex_1()
        .gap(px(3.))
        .child(
            div()
                .text_size(px(10.))
                .text_color(color(kelowa_ui::TEXT_MUTED))
                .child(title.to_owned()),
        )
        .child(
            div()
                .truncate()
                .text_size(px(11.))
                .text_color(color(kelowa_ui::TEXT))
                .child(value),
        )
}

fn op_key(update: &Update) -> String {
    if let Some(asset) = &update.github_asset_name {
        return format!(
            "release:{}:{}:{}",
            update.package, update.new_version, asset
        );
    }
    format!(
        "update:{}:{}:{}",
        update.backend.id(),
        update.scope.as_deref().unwrap_or(""),
        update.package
    )
}

fn bulk_candidates<'a>(
    updates: &'a [Update],
    selected: &std::collections::HashSet<String>,
    busy: &std::collections::HashSet<String>,
) -> Vec<&'a Update> {
    updates
        .iter()
        .filter(|u| {
            is_direct(u)
                && (selected.is_empty() || selected.contains(&u.key))
                && !busy.contains(&op_key(u))
        })
        .collect()
}

fn row(app: &KelowaApp, update: &Update, spanish: bool, cx: &mut Context<KelowaApp>) -> AnyElement {
    let expanded = app.updates_expanded.as_deref() == Some(update.key.as_str());
    let operation_key = if is_native(update) {
        format!("update-all:{}", update.backend.id())
    } else {
        op_key(update)
    };
    let running = app
        .operation
        .as_ref()
        .filter(|op| !op.finished && op.key == operation_key);
    let queued = app.operation_queue.iter().any(|op| op.key == operation_key);
    let selected = app.updates_selected.contains(&update.key);
    let key = update.key.clone();
    let icon = app.icon_for(&update.key, &update.icon);
    let display_name = display_name(update);
    let mut card = div()
        .v_flex()
        .w_full()
        .gap(px(8.))
        .px(px(13.))
        .py(px(10.))
        .rounded(px(10.))
        .bg(kelowa_ui::theme::card_surface())
        .border_1()
        .border_color(kelowa_ui::theme::outline())
        .child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap(px(11.))
                .when(is_direct(update) && running.is_none() && !queued, |line| {
                    let key = key.clone();
                    line.child(
                        ui::icon_button_sized(
                            format!("select-update-{}", update.key),
                            if selected {
                                IconName::SquareCheck
                            } else {
                                IconName::Square
                            },
                            17.,
                        )
                        .size(px(26.))
                        .aria_label(tr(
                            spanish,
                            "Seleccionar actualización",
                            "Select update",
                            "Selecionar atualização",
                        ))
                        .on_click(cx.listener(move |app, _, _, cx| {
                            if !app.updates_selected.remove(&key) {
                                app.updates_selected.insert(key.clone());
                            }
                            cx.notify();
                        })),
                    )
                })
                .child(kelowa_ui::app_icon(icon, &display_name, 44.))
                .child(
                    div()
                        .v_flex()
                        .flex_1()
                        .min_w(px(130.))
                        .gap(px(4.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color(kelowa_ui::TEXT))
                                .child(display_name),
                        )
                        .child(
                            div()
                                .h_flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(5.))
                                .text_size(px(11.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .when(!update.current_version.trim().is_empty(), |line| {
                                    line.child(update.current_version.clone())
                                })
                                .when(
                                    !update.current_version.trim().is_empty()
                                        && !update.new_version.trim().is_empty(),
                                    |line| {
                                        line.child(ui::icon(
                                            IconName::ArrowRight,
                                            12.,
                                            color(kelowa_ui::TEXT_MUTED),
                                        ))
                                    },
                                )
                                .when(!update.new_version.trim().is_empty(), |line| {
                                    line.child(
                                        div()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(color(kelowa_ui::TEXT))
                                            .child(update.new_version.clone()),
                                    )
                                }),
                        )
                        .when(
                            app.updates_sort == "size" && update.size.is_some(),
                            |column| {
                                column.child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(color(kelowa_ui::TEXT_MUTED))
                                        .child(format!(
                                            "{} · {}",
                                            source_name(update, spanish),
                                            human_bytes(update.size.unwrap_or_default())
                                        )),
                                )
                            },
                        ),
                )
                .child(
                    div()
                        .min_w(px(125.))
                        .text_size(px(10.5))
                        .text_color(color(kelowa_ui::TEXT_MUTED))
                        .child(source_name(update, spanish)),
                )
                .when_some(running, |line, op| {
                    line.child(
                        div()
                            .v_flex()
                            .gap(px(4.))
                            .w(px(130.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(color(kelowa_ui::TEXT_MUTED))
                                    .child(tr(
                                        spanish,
                                        "Actualizando…",
                                        "Updating…",
                                        "Atualizando…",
                                    )),
                            )
                            .child(kelowa_ui::progress_track(op.fraction)),
                    )
                })
                .when(queued, |line| {
                    line.child(
                        div()
                            .text_size(px(11.))
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child(tr(spanish, "Pendiente", "Queued", "Na fila")),
                    )
                })
                .when(running.is_some() || queued, |line| {
                    line.child(
                        ui::button(
                            format!("view-update-progress-{}", update.key),
                            tr(spanish, "Ver progreso", "View progress", "Ver progresso"),
                            ButtonTone::Ghost,
                        )
                        .on_click(cx.listener(|app, _, _, cx| app.set_page(Page::Downloads, cx))),
                    )
                })
                .when(running.is_none() && !queued && is_direct(update), |line| {
                    let update = update.clone();
                    line.child(
                        ui::button(
                            format!("update-{}", update.key),
                            tr(spanish, "Actualizar", "Update", "Atualizar"),
                            ButtonTone::Secondary,
                        )
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.services.update_item(update.clone());
                            cx.notify();
                        })),
                    )
                })
                .when(
                    update.backend == Backend::GitHub && !is_direct(update),
                    |line| {
                        let repo = update.package.clone();
                        line.child(
                            ui::button(
                                format!("review-update-{}", update.key),
                                tr(
                                    spanish,
                                    "Revisar publicación",
                                    "Review release",
                                    "Revisar lançamento",
                                ),
                                ButtonTone::Secondary,
                            )
                            .on_click(
                                cx.listener(move |app, _, _, cx| {
                                    app.open_release(repo.clone(), cx)
                                }),
                            ),
                        )
                    },
                )
                .child(
                    ui::icon_button(
                        format!("update-details-{}", update.key),
                        if expanded {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        },
                    )
                    .aria_label(tr(spanish, "Detalles", "Details", "Detalhes"))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.updates_expanded = if app.updates_expanded.as_deref() == Some(&key) {
                            None
                        } else {
                            Some(key.clone())
                        };
                        cx.notify();
                    })),
                ),
        );
    if expanded {
        let mut details = div()
            .h_flex()
            .flex_wrap()
            .gap(px(10.))
            .pt(px(9.))
            .border_t_1()
            .border_color(kelowa_ui::theme::outline());
        if let Some(size) = update.size {
            details = details.child(detail_field(
                tr(
                    spanish,
                    "Tamaño de descarga",
                    "Download size",
                    "Tamanho do download",
                ),
                human_bytes(size),
            ));
        }
        if let Some(scope) = &update.scope {
            let scope = match scope.as_str() {
                "user" => tr(
                    spanish,
                    "Instalación de usuario",
                    "User installation",
                    "Instalação para o usuário",
                )
                .to_owned(),
                "system" => tr(
                    spanish,
                    "Instalación del sistema",
                    "System installation",
                    "Instalação para todo o sistema",
                )
                .to_owned(),
                other => other.to_owned(),
            };
            details = details.child(detail_field(
                tr(spanish, "Alcance", "Scope", "Escopo"),
                scope,
            ));
        }
        details = details.child(detail_field(
            tr(spanish, "Formato", "Format", "Formato"),
            format_name(update, spanish).to_owned(),
        ));
        details = details.child(detail_field(
            tr(spanish, "Identificador", "Identifier", "Identificador"),
            update.app_id.clone(),
        ));
        if update.backend == Backend::GitHub {
            details = details.child(detail_field(
                tr(spanish, "Fuente", "Source", "Fonte"),
                "GitHub Releases".into(),
            ));
            details = details.child(detail_field(
                tr(spanish, "Repositorio", "Repository", "Repositório"),
                update.package.clone(),
            ));
            if let Some(release) = &update.github_release {
                if !release.published_at.is_empty() {
                    details = details.child(detail_field(
                        tr(spanish, "Publicación", "Published", "Publicação"),
                        release.published_at.clone(),
                    ));
                }
                if !release.body.trim().is_empty() {
                    let notes: String = release.body.chars().take(500).collect();
                    details = details.child(detail_field(
                        tr(
                            spanish,
                            "Notas de versión",
                            "Release notes",
                            "Notas da versão",
                        ),
                        notes,
                    ));
                }
            }
        }
        card = card.child(details);
    }
    card.into_any_element()
}

pub(super) fn updates(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let spanish = app.settings.language == "es";
    let mut page = div().v_flex().gap(px(14.)).w_full().min_w(px(0.));
    let direct: Vec<_> = app.updates.iter().filter(|u| is_direct(u)).collect();
    let flatpaks: Vec<_> = app
        .updates
        .iter()
        .filter(|u| u.backend == Backend::Flatpak)
        .collect();
    let native: Vec<_> = app.updates.iter().filter(|u| is_native(u)).collect();
    let reviews: Vec<_> = app
        .updates
        .iter()
        .filter(|u| u.backend == Backend::GitHub && !is_direct(u))
        .collect();
    let total = direct.len() + native.len();
    let selected = app
        .updates_selected
        .iter()
        .filter(|key| direct.iter().any(|u| &u.key == *key))
        .count();
    let mut busy = std::collections::HashSet::new();
    if let Some(op) = app.operation.as_ref().filter(|op| !op.finished) {
        busy.insert(op.key.clone());
    }
    busy.extend(app.operation_queue.iter().map(|op| op.key.clone()));
    let update_count = bulk_candidates(&app.updates, &app.updates_selected, &busy).len();
    let query = app.updates_search.read(cx).value().trim().to_lowercase();
    let hidden_selected = direct
        .iter()
        .filter(|u| app.updates_selected.contains(&u.key))
        .filter(|u| {
            (app.updates_filter != "all"
                && match app.updates_filter {
                    "flatpak" => u.backend != Backend::Flatpak,
                    "github" => u.backend != Backend::GitHub,
                    _ => true,
                })
                || (!query.is_empty()
                    && !u.name.to_lowercase().contains(&query)
                    && !u.app_id.to_lowercase().contains(&query)
                    && !u.package.to_lowercase().contains(&query))
        })
        .count();

    page = page.child(
        div()
            .h_flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                ui::button(
                    "check-updates",
                    tr(
                        spanish,
                        "Buscar actualizaciones",
                        "Check updates",
                        "Buscar atualizações",
                    ),
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    if !app.updates_checking {
                        app.updates_checking = true;
                        app.services.refresh_state_now();
                        cx.notify();
                    }
                })),
            )
            .when(app.updates_checking, |line| {
                line.child(ui::loading(tr(
                    spanish,
                    "Comprobando…",
                    "Checking…",
                    "Verificando…",
                )))
            }),
    );

    if app.updates_stale {
        page = page.child(kelowa_ui::notice(
            tr(
                spanish,
                "Resultados parciales o almacenados: alguna fuente no terminó la comprobación.",
                "Partial or cached results: a source could not complete its check.",
                "Resultados parciais ou em cache: uma fonte não concluiu a verificação.",
            ),
            kelowa_ui::Tone::Neutral,
        ));
    }

    page = page.child(
        div()
            .h_flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.))
            .w_full()
            .p(px(15.))
            .rounded(px(11.))
            .bg(kelowa_ui::theme::card_surface())
            .border_1()
            .border_color(kelowa_ui::theme::outline())
            .child(ui::icon(
                IconName::RefreshCw,
                23.,
                color(kelowa_ui::TEXT_MUTED),
            ))
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_w(px(160.))
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(kelowa_ui::TEXT))
                            .child(format!(
                                "{total} {}",
                                if total == 1 {
                                    tr(
                                        spanish,
                                        "actualización disponible",
                                        "available update",
                                        "atualização disponível",
                                    )
                                } else {
                                    tr(
                                        spanish,
                                        "actualizaciones disponibles",
                                        "available updates",
                                        "atualizações disponíveis",
                                    )
                                }
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child({
                                let mut parts = Vec::new();
                                if !flatpaks.is_empty() {
                                    parts.push(format!("{} Flatpak", flatpaks.len()));
                                }
                                let github_ready = direct
                                    .iter()
                                    .filter(|u| u.backend == Backend::GitHub)
                                    .count();
                                if github_ready > 0 {
                                    parts.push(format!("{github_ready} GitHub Releases"));
                                }
                                if !native.is_empty() {
                                    parts.push(format!(
                                        "{} {}",
                                        native.len(),
                                        tr(spanish, "del sistema", "system", "do sistema")
                                    ));
                                }
                                if !reviews.is_empty() {
                                    parts.push(format!(
                                        "{} {}",
                                        reviews.len(),
                                        tr(
                                            spanish,
                                            "publicaciones por revisar",
                                            "releases to review",
                                            "lançamentos para revisar"
                                        )
                                    ));
                                }
                                if selected > 0 {
                                    parts.push(format!(
                                        "{selected} {}",
                                        if selected == 1 {
                                            tr(
                                                spanish,
                                                "aplicación seleccionada",
                                                "application selected",
                                                "aplicativo selecionado",
                                            )
                                        } else {
                                            tr(
                                                spanish,
                                                "aplicaciones seleccionadas",
                                                "applications selected",
                                                "aplicativos selecionados",
                                            )
                                        }
                                    ));
                                }
                                if hidden_selected > 0 {
                                    parts.push(format!(
                                        "{hidden_selected} {}",
                                        tr(
                                            spanish,
                                            "fuera del filtro",
                                            "outside the filter",
                                            "fora do filtro"
                                        )
                                    ));
                                }
                                if let Some(checked) = app.updates_last_checked {
                                    let minutes =
                                        checked.elapsed().map(|d| d.as_secs() / 60).unwrap_or(0);
                                    parts.push(if minutes == 0 {
                                        tr(
                                            spanish,
                                            "Comprobado ahora",
                                            "Checked just now",
                                            "Verificado agora",
                                        )
                                        .into()
                                    } else {
                                        format!(
                                            "{} {minutes} min",
                                            tr(
                                                spanish,
                                                "Comprobado hace",
                                                "Checked",
                                                "Verificado há"
                                            )
                                        )
                                    });
                                }
                                parts.join(" · ")
                            }),
                    ),
            )
            .when(update_count > 0, |box_| {
                box_.child(
                    ui::button(
                        "update-selection",
                        format!(
                            "{} {update_count} {}",
                            tr(spanish, "Actualizar", "Update", "Atualizar"),
                            if update_count == 1 {
                                tr(spanish, "aplicación", "application", "aplicativo")
                            } else {
                                tr(spanish, "aplicaciones", "applications", "aplicativos")
                            }
                        ),
                        ButtonTone::Primary,
                    )
                    .on_click(cx.listener(|app, _, _, cx| {
                        let mut busy = std::collections::HashSet::new();
                        if let Some(op) = app.operation.as_ref().filter(|op| !op.finished) {
                            busy.insert(op.key.clone());
                        }
                        busy.extend(app.operation_queue.iter().map(|op| op.key.clone()));
                        let chosen: Vec<_> =
                            bulk_candidates(&app.updates, &app.updates_selected, &busy)
                                .into_iter()
                                .cloned()
                                .collect();
                        for update in chosen {
                            app.services.update_item(update);
                        }
                        cx.notify();
                    })),
                )
            }),
    );

    if let Some(version) = &app.self_update_available {
        page = page.child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.))
                .p(px(12.))
                .rounded(px(9.))
                .bg(kelowa_ui::theme::card_surface())
                .border_1()
                .border_color(kelowa_ui::theme::outline())
                .child(div().flex_1().text_size(px(12.)).child(format!(
                    "Kelowa {version} · {}",
                    tr(spanish, "versión nueva", "new version", "nova versão")
                )))
                .child(
                    ui::button(
                        "review-kelowa-update",
                        tr(spanish, "Ver en Acerca de", "Open About", "Abrir Sobre"),
                        ButtonTone::Secondary,
                    )
                    .on_click(cx.listener(|app, _, _, cx| app.set_page(Page::About, cx))),
                ),
        );
    }

    let filters = [
        (
            "all",
            tr(spanish, "Todas", "All", "Todas"),
            app.updates.len(),
        ),
        ("flatpak", "Flatpak", flatpaks.len()),
        (
            "system",
            tr(spanish, "Sistema", "System", "Sistema"),
            native.len(),
        ),
        (
            "github",
            "GitHub Releases",
            app.updates
                .iter()
                .filter(|u| u.backend == Backend::GitHub)
                .count(),
        ),
    ];
    let mut toolbar = div()
        .h_flex()
        .flex_wrap()
        .items_center()
        .gap(px(7.))
        .child(search_field(&app.updates_search));
    for (id, title, count) in filters {
        if count == 0 && id != "all" {
            continue;
        }
        toolbar = toolbar.child(
            ui::button(
                format!("update-filter-{id}"),
                format!("{title} {count}"),
                if app.updates_filter == id {
                    ButtonTone::Secondary
                } else {
                    ButtonTone::Ghost
                },
            )
            .on_click(cx.listener(move |app, _, _, cx| {
                app.updates_filter = id;
                cx.notify();
            })),
        );
    }
    toolbar = toolbar.child(
        ui::button(
            "updates-sort",
            format!(
                "{}: {}",
                tr(spanish, "Ordenar", "Sort", "Ordenar"),
                match app.updates_sort {
                    "source" => tr(spanish, "Origen", "Source", "Origem"),
                    "size" => tr(spanish, "Tamaño", "Size", "Tamanho"),
                    _ => tr(spanish, "Nombre", "Name", "Nome"),
                }
            ),
            ButtonTone::Ghost,
        )
        .on_click(cx.listener(|app, _, _, cx| {
            app.updates_sort = match app.updates_sort {
                "name" => "source",
                "source" => "size",
                _ => "name",
            };
            cx.notify();
        })),
    );
    if direct.iter().any(|u| !busy.contains(&op_key(u))) {
        let selectable: Vec<_> = direct
            .iter()
            .filter(|u| !busy.contains(&op_key(u)))
            .collect();
        let selected_selectable = selectable
            .iter()
            .filter(|u| app.updates_selected.contains(&u.key))
            .count();
        let all_selected = !selectable.is_empty() && selected_selectable == selectable.len();
        let select_label = if all_selected {
            tr(
                spanish,
                "Deseleccionar todas",
                "Deselect all",
                "Desmarcar todas",
            )
        } else {
            tr(
                spanish,
                "Seleccionar disponibles",
                "Select available",
                "Selecionar disponíveis",
            )
        };
        toolbar = toolbar.child(
            div()
                .id("select-all-updates")
                .role(Role::Button)
                .tab_index(0)
                .h_flex()
                .items_center()
                .gap(px(5.))
                .h(px(32.))
                .px(px(7.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                .focus(|style| style.border_1().border_color(color(kelowa_ui::ACCENT)))
                .aria_label(select_label)
                .child(
                    div()
                        .size(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(3.))
                        .when(selected_selectable > 0 && !all_selected, |box_| {
                            box_.border_1().border_color(kelowa_ui::theme::outline())
                        })
                        .child(ui::icon(
                            if all_selected {
                                IconName::SquareCheck
                            } else if selected_selectable > 0 {
                                IconName::Minus
                            } else {
                                IconName::Square
                            },
                            17.,
                            color(kelowa_ui::TEXT),
                        )),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(color(kelowa_ui::TEXT_MUTED))
                        .child(select_label),
                )
                .on_click(cx.listener(move |app, _, _, cx| {
                    let mut active = std::collections::HashSet::new();
                    if let Some(op) = app.operation.as_ref().filter(|op| !op.finished) {
                        active.insert(op.key.clone());
                    }
                    active.extend(app.operation_queue.iter().map(|op| op.key.clone()));
                    let keys: Vec<_> = app
                        .updates
                        .iter()
                        .filter(|u| is_direct(u) && !active.contains(&op_key(u)))
                        .map(|u| u.key.clone())
                        .collect();
                    if all_selected {
                        for key in keys {
                            app.updates_selected.remove(&key);
                        }
                    } else {
                        app.updates_selected.extend(keys);
                    }
                    cx.notify();
                })),
        );
    }
    page = page.child(toolbar);

    let mut visible: Vec<_> = app
        .updates
        .iter()
        .filter(|u| match app.updates_filter {
            "flatpak" => u.backend == Backend::Flatpak,
            "system" => is_native(u),
            "github" => u.backend == Backend::GitHub,
            _ => true,
        })
        .filter(|u| {
            query.is_empty()
                || u.name.to_lowercase().contains(&query)
                || u.app_id.to_lowercase().contains(&query)
                || u.package.to_lowercase().contains(&query)
        })
        .collect();
    match app.updates_sort {
        "source" => visible.sort_by_key(|u| (u.backend.id(), u.name.to_lowercase())),
        "size" => visible.sort_by_key(|u| {
            (
                u.size.is_none(),
                std::cmp::Reverse(u.size),
                u.name.to_lowercase(),
            )
        }),
        _ => visible.sort_by_cached_key(|u| u.name.to_lowercase()),
    }
    if visible.is_empty() {
        let (title, detail) = if !app.updates_loaded || app.updates_checking {
            (
                tr(spanish, "Comprobando…", "Checking…", "Verificando…"),
                tr(
                    spanish,
                    "Los resultados aparecerán al terminar la comprobación.",
                    "Results will appear after the check.",
                    "Os resultados aparecerão após a verificação.",
                ),
            )
        } else if app.updates_stale {
            (
                tr(
                    spanish,
                    "Comprobación incompleta",
                    "Check incomplete",
                    "Verificação incompleta",
                ),
                tr(
                    spanish,
                    "Reintenta la comprobación para confirmar las fuentes disponibles.",
                    "Retry to confirm the available sources.",
                    "Tente verificar novamente para confirmar as fontes disponíveis.",
                ),
            )
        } else if !query.is_empty() || app.updates_filter != "all" {
            (
                tr(
                    spanish,
                    "Sin coincidencias",
                    "No matches",
                    "Nenhum resultado",
                ),
                tr(
                    spanish,
                    "Prueba otra búsqueda o filtro.",
                    "Try another search or filter.",
                    "Tente outra busca ou outro filtro.",
                ),
            )
        } else if app
            .installed
            .iter()
            .any(|item| item.backend == Backend::AppImage)
        {
            (
                tr(
                    spanish,
                    "Sin actualizaciones confirmadas",
                    "No confirmed updates",
                    "Nenhuma atualização confirmada",
                ),
                tr(
                    spanish,
                    "Algunos AppImages requieren revisar su publicación o catálogo.",
                    "Some AppImages require a release or catalog review.",
                    "Alguns AppImages exigem a revisão do lançamento ou do catálogo.",
                ),
            )
        } else {
            (
                tr(
                    spanish,
                    "Todo está actualizado",
                    "Everything is up to date",
                    "Tudo está atualizado",
                ),
                tr(
                    spanish,
                    "No hay actualizaciones confirmadas.",
                    "No confirmed updates are available.",
                    "Não há atualizações confirmadas.",
                ),
            )
        };
        page = page.child(kelowa_ui::empty_state(IconName::Check, title, detail));
    } else {
        let total_visible = visible.len();
        let mut confirmed_rows = div().v_flex().gap(px(7.)).w_full();
        let mut review_rows = div().v_flex().gap(px(7.)).w_full();
        let mut confirmed_count = 0usize;
        let mut review_count = 0usize;
        for update in visible.into_iter().take(app.updates_limit) {
            if update.backend == Backend::GitHub && !is_direct(update) {
                review_rows = review_rows.child(row(app, update, spanish, cx));
                review_count += 1;
            } else {
                confirmed_rows = confirmed_rows.child(row(app, update, spanish, cx));
                confirmed_count += 1;
            }
        }
        if confirmed_count > 0 {
            page = page
                .child(ui::section(
                    tr(
                        spanish,
                        "Actualizaciones disponibles",
                        "Available updates",
                        "Atualizações disponíveis",
                    ),
                    None,
                    None,
                ))
                .child(confirmed_rows);
        }
        if review_count > 0 {
            page = page.child(ui::section(tr(spanish, "Publicaciones por revisar", "Releases to review", "Lançamentos para revisar"), Some(tr(spanish, "La publicación es más reciente; confirma un archivo compatible antes de instalar.", "The release is newer; confirm a compatible asset before installing.", "Há uma versão mais recente. Confirme se o arquivo é compatível antes de instalar.").to_owned()), None)).child(review_rows);
        }
        if total_visible > app.updates_limit {
            page = page.child(
                ui::button(
                    "more-updates",
                    tr(spanish, "Mostrar más", "Show more", "Mostrar mais"),
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.updates_limit += 100;
                    cx.notify();
                })),
            );
        }
    }

    let native_sources: std::collections::BTreeSet<_> = native.iter().map(|u| u.backend).collect();
    if !native_sources.is_empty() && (app.updates_filter == "all" || app.updates_filter == "system")
    {
        let mut group = div()
            .h_flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .p(px(12.))
            .rounded(px(9.))
            .bg(kelowa_ui::theme::card_surface())
            .border_1()
            .border_color(kelowa_ui::theme::outline())
            .child(
                div()
                    .flex_1()
                    .text_size(px(11.))
                    .text_color(color(kelowa_ui::TEXT_MUTED))
                    .child(tr(
                        spanish,
                        "Los paquetes del sistema se actualizan juntos con su gestor.",
                        "System packages are upgraded together by their package manager.",
                        "O gerenciador de pacotes atualiza todos os pacotes do sistema em conjunto.",
                    )),
            );
        for backend in native_sources {
            if busy.contains(&format!("update-all:{}", backend.id())) {
                group = group.child(
                    div()
                        .text_size(px(11.))
                        .text_color(color(kelowa_ui::TEXT_MUTED))
                        .child(tr(
                            spanish,
                            "Actualización del sistema en curso",
                            "System upgrade in progress",
                            "Atualização do sistema em andamento",
                        )),
                );
                continue;
            }
            group = group.child(
                ui::button(
                    format!("upgrade-system-{}", backend.id()),
                    tr(
                        spanish,
                        "Actualizar sistema",
                        "Upgrade system",
                        "Atualizar sistema",
                    ),
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.ask_confirmation(
                        ui::tr("Upgrade the entire system?"),
                        backend.label(),
                        if crate::ui::is_pt_br() {
                            "Atualizar"
                        } else {
                            "Upgrade"
                        },
                        ConfirmAction::Upgrade(backend),
                        cx,
                    )
                })),
            );
        }
        page = page.child(group);
    }

    let manual: Vec<_> = app
        .installed
        .iter()
        .filter_map(|installed| {
            let repo = crate::services::repo_from_github_app_id(&installed.app_id)?;
            (!app
                .updates
                .iter()
                .any(|u| u.backend == Backend::GitHub && u.app_id == installed.app_id))
            .then_some((installed, repo))
        })
        .collect();
    if !manual.is_empty() && app.settings.source_enabled(Backend::GitHub) {
        let toggle = ui::icon_button(
            "manual-releases-toggle",
            if app.updates_show_reviews {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            },
        )
        .aria_label(tr(
            spanish,
            "Mostrar proyectos",
            "Show projects",
            "Mostrar projetos",
        ))
        .on_click(cx.listener(|app, _, _, cx| {
            app.updates_show_reviews = !app.updates_show_reviews;
            cx.notify();
        }));
        page = page.child(ui::section(
            format!(
                "{} ({})",
                tr(
                    spanish,
                    "Proyectos pendientes de comprobar",
                    "Projects to check",
                    "Projetos a verificar"
                ),
                manual.len()
            ),
            None,
            Some(toggle.into_any_element()),
        ));
        if app.updates_show_reviews {
            let mut list = div().v_flex().gap(px(6.)).w_full();
            let manual_count = manual.len();
            for (installed, repo) in manual.into_iter().take(app.updates_limit) {
                let repo_for_review = repo.clone();
                list = list.child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(9.))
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
                                .flex_1()
                                .min_w(px(120.))
                                .truncate()
                                .text_size(px(12.))
                                .child(installed.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(if installed.version.is_empty() {
                                    tr(
                                        spanish,
                                        "Versión instalada desconocida",
                                        "Installed version unknown",
                                        "Versão instalada desconhecida",
                                    )
                                    .to_owned()
                                } else {
                                    format!(
                                        "{} · {}",
                                        installed.version,
                                        tr(
                                            spanish,
                                            "publicación sin comprobar",
                                            "release not checked",
                                            "lançamento não verificado"
                                        )
                                    )
                                }),
                        )
                        .child(
                            ui::button(
                                format!("review-release-{repo}"),
                                tr(
                                    spanish,
                                    "Revisar publicación",
                                    "Review release",
                                    "Revisar lançamento",
                                ),
                                ButtonTone::Ghost,
                            )
                            .on_click(cx.listener(
                                move |app, _, _, cx| app.open_release(repo_for_review.clone(), cx),
                            )),
                        ),
                );
            }
            page = page.child(list);
            if manual_count > app.updates_limit {
                page = page.child(
                    ui::button(
                        "more-reviewed-projects",
                        tr(spanish, "Mostrar más", "Show more", "Mostrar mais"),
                        ButtonTone::Secondary,
                    )
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.updates_limit += 100;
                        cx.notify();
                    })),
                );
            }
        }
    }
    let untracked_appimages = app
        .installed
        .iter()
        .filter(|item| {
            item.backend == Backend::AppImage
                && crate::services::repo_from_github_app_id(&item.app_id).is_none()
        })
        .count();
    if untracked_appimages > 0 {
        page = page.child(div().text_size(px(11.)).text_color(color(kelowa_ui::TEXT_MUTED))
            .child(format!("{untracked_appimages} {}", tr(spanish,
                "AppImage sin origen actualizable comprobable; revisa su catálogo o proyecto.",
                "AppImages have no verifiable update source; review their catalog or project.",
                "em formato AppImage sem fonte de atualização verificável. Confira o catálogo ou o projeto."))));
    }
    page.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{bulk_candidates, display_name, is_direct, is_native, op_key};
    use kelowa_core::model::{Asset, Backend, IconRef, Release, Update};
    use std::collections::HashSet;

    fn update(key: &str, backend: Backend) -> Update {
        Update {
            key: key.into(),
            app_id: key.into(),
            name: key.into(),
            backend,
            scope: None,
            package: key.into(),
            current_version: "1".into(),
            new_version: "2".into(),
            size: None,
            icon: IconRef::None,
            github_release: None,
            github_asset_name: None,
        }
    }

    #[test]
    fn collective_update_queues_only_idle_flatpaks() {
        let entries = vec![
            update("one", Backend::Flatpak),
            update("two", Backend::Flatpak),
            update("repo", Backend::GitHub),
            update("system", Backend::Apt),
        ];
        assert!(is_direct(&entries[0]));
        assert!(is_native(&entries[3]));
        let mut selected = HashSet::new();
        selected.insert("one".into());
        assert_eq!(
            bulk_candidates(&entries, &selected, &HashSet::new()).len(),
            1
        );
        let busy = HashSet::from([op_key(&entries[0])]);
        assert!(bulk_candidates(&entries, &selected, &busy).is_empty());
        assert_eq!(
            bulk_candidates(&entries, &HashSet::new(), &HashSet::new()).len(),
            2
        );
    }

    #[test]
    fn reviewed_github_release_becomes_selectable_only_with_asset() {
        let mut github = update("github:owner/project", Backend::GitHub);
        github.package = "owner/project".into();
        github.name = "Concat v1".into();
        assert_eq!(display_name(&github), "Concat");
        assert!(!is_direct(&github));
        let asset_name = format!("concat-{}.AppImage", std::env::consts::ARCH);
        github.github_release = Some(Release {
            repo: github.package.clone(),
            tag: "2".into(),
            name: "2".into(),
            body: String::new(),
            published_at: String::new(),
            html_url: String::new(),
            prerelease: false,
            assets: vec![Asset {
                name: asset_name.clone(),
                url: String::new(),
                size: 10,
                sha256: None,
                content_type: String::new(),
                download_count: 0,
            }],
        });
        github.github_asset_name = Some(asset_name.clone());
        assert!(is_direct(&github));
        assert_eq!(
            bulk_candidates(&[github.clone()], &HashSet::new(), &HashSet::new()).len(),
            1
        );
        assert_eq!(
            op_key(&github),
            format!("release:owner/project:2:{asset_name}")
        );
    }
}
