use super::*;
use kelowa_core::model::IconRef;
use kelowa_database::{DownloadRow, OperationRow};

fn history_icon_sources(app: &KelowaApp) -> std::collections::HashMap<String, (&str, &IconRef)> {
    let mut sources = std::collections::HashMap::new();
    for item in app
        .catalog_recent
        .iter()
        .chain(app.category_entries.iter())
        .chain(app.appimage_catalog.iter())
    {
        sources
            .entry(item.name.to_lowercase())
            .or_insert((item.key.as_str(), &item.icon));
    }
    for item in &app.installed {
        sources.insert(item.name.to_lowercase(), (item.key.as_str(), &item.icon));
    }
    sources
}

fn history_group(timestamp: i64, spanish: bool) -> Option<String> {
    use chrono::{DateTime, Local, Utc};
    let date = DateTime::<Utc>::from_timestamp(timestamp, 0)?
        .with_timezone(&Local)
        .date_naive();
    let today = Local::now().date_naive();
    if date == today {
        Some(label(spanish, "Hoy", "Today", "Hoje").into())
    } else if date == today.pred_opt()? {
        Some(label(spanish, "Ayer", "Yesterday", "Ontem").into())
    } else if (today - date).num_days() < 7 && date <= today {
        Some(label(spanish, "Esta semana", "This week", "Esta semana").into())
    } else {
        Some(date.to_string())
    }
}

fn file_format(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".appimage") {
        Some("AppImage")
    } else if lower.ends_with(".flatpak") || lower.ends_with(".flatpakref") {
        Some("Flatpak")
    } else if lower.ends_with(".deb") {
        Some("DEB")
    } else if lower.ends_with(".rpm") {
        Some("RPM")
    } else {
        None
    }
}

fn label<'a>(spanish: bool, es: &'a str, en: &'a str, pt: &'a str) -> &'a str {
    if crate::ui::is_pt_br() {
        pt
    } else if spanish {
        es
    } else {
        en
    }
}

fn status_name(status: &str, spanish: bool) -> String {
    match status {
        "completed" | "installed" => label(spanish, "Completada", "Completed", "Concluída"),
        "verified" => label(
            spanish,
            "Descargada · hash comprobado",
            "Downloaded · hash checked",
            "Baixado · hash verificado",
        ),
        "downloaded" => label(spanish, "Descargada", "Downloaded", "Baixado"),
        "failed" => label(spanish, "Fallida", "Failed", "Falhou"),
        "cancelled" => label(spanish, "Cancelada", "Cancelled", "Cancelada"),
        "interrupted" => label(spanish, "Interrumpida", "Interrupted", "Interrompida"),
        "queued" => label(spanish, "Pendiente", "Queued", "Na fila"),
        "downloading" => label(spanish, "Descargando", "Downloading", "Baixando"),
        "installing" => label(spanish, "Instalando", "Installing", "Instalando"),
        "running" => label(spanish, "En curso", "In progress", "Em andamento"),
        other => other,
    }
    .to_owned()
}

fn matches_filter(status: &str, filter: &str) -> bool {
    match filter {
        "running" => matches!(status, "running" | "downloading" | "installing"),
        "queued" => status == "queued",
        "completed" => matches!(
            status,
            "completed" | "installed" | "verified" | "downloaded"
        ),
        "failed" => matches!(status, "failed" | "interrupted"),
        "cancelled" => status == "cancelled",
        _ => true,
    }
}

fn friendly_error(error: &str, spanish: bool) -> String {
    let lower = error.to_lowercase();
    if lower.contains("404") {
        label(
            spanish,
            "El archivo ya no está disponible en el servidor.",
            "The file is no longer available on the server.",
            "O arquivo não está mais disponível no servidor.",
        )
        .into()
    } else if lower.contains("no space") || lower.contains("disk full") {
        label(
            spanish,
            "No hay espacio suficiente para completar la operación.",
            "There is not enough disk space to complete the operation.",
            "Não há espaço suficiente em disco para concluir a operação.",
        )
        .into()
    } else if lower.contains("checksum")
        || lower.contains("hash mismatch")
        || lower.contains("integrity")
    {
        label(
            spanish,
            "No se pudo verificar la integridad del archivo.",
            "The file integrity check failed.",
            "Não foi possível verificar a integridade do arquivo.",
        )
        .into()
    } else if lower.contains("connection")
        || lower.contains("network")
        || lower.contains("timed out")
    {
        label(
            spanish,
            "No se pudo conectar con el servidor.",
            "Could not connect to the server.",
            "Não foi possível conectar ao servidor.",
        )
        .into()
    } else {
        label(
            spanish,
            "La operación no pudo completarse. Consulta los detalles.",
            "The operation could not be completed. See details.",
            "Não foi possível concluir a operação. Veja os detalhes.",
        )
        .into()
    }
}

fn operation_identity(text: &str, spanish: bool) -> (String, String) {
    for (prefix, es, en, pt) in [
        ("Installing ", "Instalación", "Installation", "Instalação"),
        ("Updating ", "Actualización", "Update", "Atualização"),
        ("Removing ", "Desinstalación", "Removal", "Remoção"),
        ("Downloading ", "Descarga", "Download", "Download"),
    ] {
        if let Some(name) = text.strip_prefix(prefix) {
            return (name.to_owned(), label(spanish, es, en, pt).to_owned());
        }
    }
    (ui::tr(text), String::new())
}

fn operation_title(text: &str, spanish: bool) -> String {
    operation_identity(text, spanish).0
}

fn safe_url_display(url: &str) -> String {
    let without_query = url.split(['?', '#']).next().unwrap_or_default();
    let Some((scheme, rest)) = without_query.split_once("://") else {
        return String::new();
    };
    if !matches!(scheme, "https" | "http") {
        return String::new();
    }
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = authority.rsplit('@').next().unwrap_or_default();
    format!("{scheme}://{host}/{}", path)
}

fn safe_diagnostic(text: &str, spanish: bool) -> String {
    let lower = text.to_lowercase();
    if [
        "authorization",
        "bearer ",
        "token=",
        "access_token",
        "password=",
        "api_key=",
        "signature=",
        "x-amz-",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
        || (lower.contains("http") && lower.contains('?'))
    {
        label(
            spanish,
            "Mensaje oculto por contener credenciales.",
            "Message hidden because it contains credentials.",
            "Mensagem ocultada por conter credenciais.",
        )
        .into()
    } else {
        text.to_owned()
    }
}

fn stat(
    id: &'static str,
    icon: IconName,
    count: usize,
    title: &str,
    selected: bool,
    cx: &mut Context<KelowaApp>,
) -> AnyElement {
    div()
        .id(format!("downloads-stat-{id}"))
        .h_flex()
        .items_center()
        .gap(px(9.))
        .h(px(70.))
        .w_full()
        .min_w(px(140.))
        .px(px(15.))
        .rounded(px(9.))
        .border_1()
        .border_color(if selected {
            color(kelowa_ui::ACCENT)
        } else {
            kelowa_ui::theme::outline()
        })
        .bg(kelowa_ui::theme::card_surface())
        .when(true, |card| {
            card.hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                .cursor_pointer()
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.downloads_filter = id;
                    cx.notify();
                }))
        })
        .child(ui::icon(icon, 21., color(kelowa_ui::TEXT_MUTED)))
        .child(
            div()
                .v_flex()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(kelowa_ui::TEXT))
                        .child(count.to_string()),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(color(kelowa_ui::TEXT_MUTED))
                        .child(title.to_owned()),
                ),
        )
        .into_any_element()
}

pub(super) fn downloads(
    app: &mut KelowaApp,
    window: &Window,
    cx: &mut Context<KelowaApp>,
) -> AnyElement {
    let spanish = app.settings.language == "es";
    let sort_label = if crate::ui::is_pt_br() {
        match app.downloads_sort {
            crate::app::ListSort::Recent => "Mais recentes",
            crate::app::ListSort::Name => "Nome",
            crate::app::ListSort::Source => "Origem / status",
        }
    } else {
        app.downloads_sort.label(spanish)
    };
    let search = if app.downloads_tab == "files" {
        &app.downloads_files_search
    } else {
        &app.downloads_search
    };
    let query = search.read(cx).value().trim().to_lowercase();
    let running = app.operation.as_ref().filter(|op| !op.finished);
    let active_ids: std::collections::HashSet<i64> = running
        .into_iter()
        .map(|op| op.id as i64)
        .chain(app.operation_queue.iter().map(|op| op.id as i64))
        .collect();
    let history: Vec<&OperationRow> = app
        .operation_history
        .iter()
        .filter(|op| !active_ids.contains(&op.id))
        .collect();
    let completed = app
        .operation_status_counts
        .get("completed")
        .copied()
        .unwrap_or(0);
    let failed = app
        .operation_status_counts
        .get("failed")
        .copied()
        .unwrap_or(0)
        + app
            .operation_status_counts
            .get("interrupted")
            .copied()
            .unwrap_or(0);
    let cancelled = app
        .operation_status_counts
        .get("cancelled")
        .copied()
        .unwrap_or(0);
    let all_count: usize = app.operation_status_counts.values().sum();
    let available_width = app.content_area_width(f32::from(window.viewport_size().width));
    let stat_columns = (((available_width + 8.) / 148.).floor() as u16).clamp(1, 6);
    let can_delete_files = running.is_none() && app.operation_queue.is_empty();
    let mut page = div().v_flex().gap(px(14.)).w_full().min_w(px(0.));

    // The general page header already names this view.
    page = page.child(
        div()
            .h_flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                ui::button(
                    "choose-local-package",
                    label(
                        spanish,
                        "Instalar archivo local",
                        "Install local file",
                        "Instalar arquivo local",
                    ),
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| app.open_local_file_picker(false, cx))),
            )
            .child(
                ui::button(
                    "convert-package",
                    "Convert DEB/RPM to AppImage",
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| app.open_local_file_picker(true, cx))),
            )
            .child(
                ui::button(
                    "open-downloads",
                    label(spanish, "Abrir carpeta", "Open folder", "Abrir pasta"),
                    ButtonTone::Ghost,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    if let Err(error) = app.services.open_downloads_directory() {
                        app.push_toast(error.user_message(), false, cx);
                    }
                })),
            )
            .child(
                ui::icon_button("downloads-options", IconName::Ellipsis)
                    .aria_label(label(
                        spanish,
                        "Opciones de descargas",
                        "Download options",
                        "Opções de download",
                    ))
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.downloads_options_open = !app.downloads_options_open;
                        cx.notify();
                    })),
            ),
    );
    if app.downloads_options_open {
        page = page.child(div().h_flex().flex_wrap().items_center().gap_2()
            .child(div().text_size(px(11.)).text_color(color(kelowa_ui::TEXT_MUTED)).child(app.services.paths.downloads_dir().display().to_string()))
            .child(ui::button("clear-download-records", label(spanish, "Limpiar registros de descargas", "Clear download records", "Limpar registros de downloads"), ButtonTone::Ghost)
                .on_click(cx.listener(|app, _, _, cx| {
                    app.ask_confirmation(
                        label(app.settings.language == "es", "¿Limpiar registros?", "Clear records?", "Limpar registros?"),
                        label(app.settings.language == "es", "Los archivos permanecerán en disco. Las operaciones activas se conservarán.", "Files will remain on disk. Active downloads will be kept.", "Os arquivos permanecerão no disco e as operações em andamento serão mantidas."),
                        label(app.settings.language == "es", "Limpiar", "Clear", "Limpar"),
                        ConfirmAction::ClearDownloadHistory, cx);
                })))
            .child(ui::button("clear-operation-history", label(spanish, "Limpiar actividad finalizada", "Clear finished activity", "Limpar atividades encerradas"), ButtonTone::Ghost)
                .on_click(cx.listener(|app, _, _, cx| {
                    app.ask_confirmation(
                        label(app.settings.language == "es", "¿Limpiar actividad finalizada?", "Clear finished activity?", "Limpar atividades encerradas?"),
                        label(app.settings.language == "es", "Se quitarán los registros de operaciones completadas, fallidas y canceladas. Las aplicaciones y los archivos permanecerán.", "Finished, failed and cancelled operation records will be removed. Applications and files will remain.", "Os registros de operações concluídas, canceladas ou com falha serão removidos. Os aplicativos e arquivos serão mantidos."),
                        label(app.settings.language == "es", "Limpiar", "Clear", "Limpar"),
                        ConfirmAction::ClearOperationHistory, cx);
                })))
            .when(can_delete_files, |row| row.child(ui::button("delete-managed-downloads", label(spanish, "Eliminar archivos descargados", "Delete downloaded files", "Excluir arquivos baixados"), ButtonTone::Danger)
                .on_click(cx.listener(|app, _, _, cx| app.confirm_delete_downloads(cx))))));
    }

    if app.downloads_tab == "activity" {
        page = page.child(
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color(kelowa_ui::TEXT_MUTED))
                .child(label(
                    spanish,
                    "Resumen de operaciones",
                    "Operation summary",
                    "Resumo das operações",
                )),
        );
        page = page.child(
            div()
                .grid()
                .w_full()
                .grid_cols(stat_columns)
                .gap(px(8.))
                .child(stat(
                    "all",
                    IconName::Package,
                    all_count,
                    label(spanish, "Todas", "All", "Todas"),
                    app.downloads_filter == "all",
                    cx,
                ))
                .child(stat(
                    "running",
                    IconName::Download,
                    usize::from(running.is_some()),
                    label(spanish, "En curso", "In progress", "Em andamento"),
                    app.downloads_filter == "running",
                    cx,
                ))
                .child(stat(
                    "queued",
                    IconName::Clock,
                    app.operation_queue.len(),
                    label(spanish, "Pendientes", "Queued", "Na fila"),
                    app.downloads_filter == "queued",
                    cx,
                ))
                .child(stat(
                    "completed",
                    IconName::Check,
                    completed,
                    label(spanish, "Completadas", "Completed", "Concluídas"),
                    app.downloads_filter == "completed",
                    cx,
                ))
                .child(stat(
                    "failed",
                    IconName::CircleAlert,
                    failed,
                    label(spanish, "Fallidas", "Failed", "Com falha"),
                    app.downloads_filter == "failed",
                    cx,
                ))
                .child(stat(
                    "cancelled",
                    IconName::CircleX,
                    cancelled,
                    label(spanish, "Canceladas", "Cancelled", "Canceladas"),
                    app.downloads_filter == "cancelled",
                    cx,
                )),
        );
    }

    if running.is_some() || !app.operation_queue.is_empty() {
        page = page.child(ui::section(
            label(spanish, "Operaciones", "Operations", "Operações"),
            None,
            None,
        ));
        if let Some(op) = running {
            let id = op.id;
            let icon_path = app
                .installed
                .iter()
                .find(|item| op.label.contains(&item.name))
                .and_then(|item| app.icon_for(&item.key, &item.icon));
            page = page.child(
                div()
                    .v_flex()
                    .gap(px(8.))
                    .p(px(14.))
                    .rounded(px(10.))
                    .bg(kelowa_ui::theme::card_surface())
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap(px(10.))
                            .child(kelowa_ui::app_icon(icon_path, &op.label, 40.))
                            .child(
                                div()
                                    .v_flex()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(operation_title(&op.label, spanish)),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(11.))
                                            .text_color(color(kelowa_ui::TEXT_MUTED))
                                            .child(ui::tr(&op.message)),
                                    ),
                            )
                            .when_some(op.fraction, |row, value| {
                                row.child(
                                    div()
                                        .text_size(px(11.))
                                        .child(format!("{:.0}%", value * 100.)),
                                )
                            })
                            .when(!op.critical, |row| {
                                row.child(
                                    ui::button(
                                        format!("cancel-op-{id}"),
                                        label(spanish, "Cancelar", "Cancel", "Cancelar"),
                                        ButtonTone::Ghost,
                                    )
                                    .on_click(cx.listener(
                                        move |app, _, _, cx| {
                                            app.services.cancel_operation_by_id(id);
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    )
                    .child(kelowa_ui::progress_track(op.fraction))
                    .when(op.fraction.is_none(), |card| {
                        card.child(
                            div()
                                .text_size(px(10.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(label(
                                    spanish,
                                    "Progreso indeterminado",
                                    "Progress unavailable",
                                    "Progresso indeterminado",
                                )),
                        )
                    }),
            );
        }
        for op in &app.operation_queue {
            let id = op.id;
            page = page.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(54.))
                    .px(px(12.))
                    .rounded(px(9.))
                    .bg(kelowa_ui::theme::card_surface())
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .child(ui::icon(IconName::Clock, 17., color(kelowa_ui::TEXT_MUTED)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .text_size(px(12.))
                            .child(operation_title(&op.label, spanish)),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child(status_name("queued", spanish)),
                    )
                    .child(
                        ui::button(
                            format!("remove-queue-{id}"),
                            label(spanish, "Quitar", "Remove", "Remover"),
                            ButtonTone::Ghost,
                        )
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.services.cancel_operation_by_id(id);
                            cx.notify();
                        })),
                    ),
            );
        }
    }

    page = page.child(
        div()
            .h_flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                ui::button(
                    "downloads-tab-activity",
                    label(spanish, "Actividad", "Activity", "Atividade"),
                    if app.downloads_tab == "activity" {
                        ButtonTone::Secondary
                    } else {
                        ButtonTone::Ghost
                    },
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.downloads_tab = "activity";
                    cx.notify();
                })),
            )
            .child(
                ui::button(
                    "downloads-tab-files",
                    label(spanish, "Archivos", "Files", "Arquivos"),
                    if app.downloads_tab == "files" {
                        ButtonTone::Secondary
                    } else {
                        ButtonTone::Ghost
                    },
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.downloads_tab = "files";
                    cx.notify();
                })),
            )
            .child(search_field(search))
            .child(
                ui::button(
                    "downloads-sort",
                    format!(
                        "{}: {}",
                        label(spanish, "Ordenar", "Sort", "Ordenar"),
                        sort_label
                    ),
                    ButtonTone::Ghost,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.downloads_sort = app.downloads_sort.next();
                    cx.notify();
                })),
            ),
    );

    if app.downloads_tab == "activity" {
        let mut rows: Vec<_> = history
            .into_iter()
            .filter(|op| matches_filter(&op.status, app.downloads_filter))
            .filter(|op| {
                query.is_empty()
                    || op.label.to_lowercase().contains(&query)
                    || op.message.to_lowercase().contains(&query)
                    || op
                        .error
                        .as_ref()
                        .is_some_and(|e| e.to_lowercase().contains(&query))
            })
            .collect();
        match app.downloads_sort {
            ListSort::Recent => rows.sort_by_key(|op| std::cmp::Reverse((op.created_at, op.id))),
            ListSort::Name => rows.sort_by_cached_key(|op| op.label.to_lowercase()),
            ListSort::Source => {
                rows.sort_by_key(|op| (&op.status, std::cmp::Reverse(op.created_at)))
            }
        }
        if rows.is_empty()
            && !((app.downloads_filter == "running" && running.is_some())
                || (app.downloads_filter == "queued" && !app.operation_queue.is_empty()))
        {
            page = page.child(kelowa_ui::empty_state_plain(
                label(spanish, "Sin actividad", "No activity", "Nenhuma atividade"),
                label(
                    spanish,
                    "No hay operaciones que coincidan con los filtros.",
                    "No operations match the filters.",
                    "Nenhuma operação corresponde aos filtros.",
                ),
            ));
        } else {
            let mut previous_group: Option<String> = None;
            let icon_sources = history_icon_sources(app);
            for op in rows.into_iter().take(app.downloads_limit) {
                let expanded = app.downloads_details == Some(-op.id);
                let menu = app.downloads_menu == Some(-op.id);
                let id = op.id;
                let error = op.error.clone();
                let (name, kind) = operation_identity(&op.label, spanish);
                let icon = icon_sources
                    .get(&name.to_lowercase())
                    .and_then(|(key, source)| app.icon_for(key, source));
                if app.downloads_sort == ListSort::Recent
                    && let Some(group) = history_group(op.created_at, spanish)
                    && previous_group.as_deref() != Some(&group)
                {
                    page = page.child(
                        div()
                            .pt(px(4.))
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child(group.clone()),
                    );
                    previous_group = Some(group);
                }
                let mut card = div()
                    .v_flex()
                    .gap(px(5.))
                    .px(px(12.))
                    .py(px(9.))
                    .rounded(px(9.))
                    .bg(kelowa_ui::theme::card_surface())
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap(px(10.))
                            .child(kelowa_ui::app_icon(icon, &name, 38.))
                            .child(
                                div()
                                    .v_flex()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(name.clone()),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(10.5))
                                            .text_color(color(kelowa_ui::TEXT_MUTED))
                                            .child(match error.as_ref() {
                                                Some(e) => format!(
                                                    "{kind} · {}",
                                                    friendly_error(e, spanish)
                                                ),
                                                None => kind,
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .text_size(px(10.5))
                                    .text_color(color(kelowa_ui::TEXT_MUTED))
                                    .child(ui::icon(
                                        match op.status.as_str() {
                                            "completed" => IconName::Check,
                                            "failed" | "interrupted" => IconName::CircleAlert,
                                            "cancelled" => IconName::CircleX,
                                            _ => IconName::Clock,
                                        },
                                        14.,
                                        color(kelowa_ui::TEXT_MUTED),
                                    ))
                                    .child(status_name(&op.status, spanish)),
                            )
                            .child(
                                ui::icon_button(
                                    format!("operation-details-{id}"),
                                    if expanded {
                                        IconName::ChevronUp
                                    } else {
                                        IconName::ChevronDown
                                    },
                                )
                                .aria_label(label(spanish, "Detalles", "Details", "Detalhes"))
                                .on_click(cx.listener(
                                    move |app, _, _, cx| {
                                        app.downloads_details =
                                            if app.downloads_details == Some(-id) {
                                                None
                                            } else {
                                                Some(-id)
                                            };
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                ui::icon_button(format!("operation-menu-{id}"), IconName::Ellipsis)
                                    .aria_label(label(
                                        spanish,
                                        "Opciones de operación",
                                        "Operation options",
                                        "Opções da operação",
                                    ))
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        app.downloads_menu = if app.downloads_menu == Some(-id) {
                                            None
                                        } else {
                                            Some(-id)
                                        };
                                        cx.notify();
                                    })),
                            ),
                    );
                if menu {
                    let copied_name = name.clone();
                    let mut actions = div()
                        .h_flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .pl(px(48.))
                        .child(
                            ui::button(
                                format!("operation-view-details-{id}"),
                                label(spanish, "Ver detalles", "View details", "Ver detalhes"),
                                ButtonTone::Ghost,
                            )
                            .on_click(cx.listener(
                                move |app, _, _, cx| {
                                    app.downloads_details = Some(-id);
                                    app.downloads_menu = None;
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            ui::button(
                                format!("operation-copy-name-{id}"),
                                label(spanish, "Copiar nombre", "Copy name", "Copiar nome"),
                                ButtonTone::Ghost,
                            )
                            .on_click(cx.listener(
                                move |_, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        copied_name.clone(),
                                    ))
                                },
                            )),
                        );
                    if let Some(error) = error.as_ref() {
                        let copy = safe_diagnostic(error, spanish);
                        actions = actions.child(
                            ui::button(
                                format!("operation-menu-copy-error-{id}"),
                                label(spanish, "Copiar error", "Copy error", "Copiar erro"),
                                ButtonTone::Ghost,
                            )
                            .on_click(cx.listener(
                                move |_, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                                },
                            )),
                        );
                    }
                    card = card.child(actions);
                }
                if expanded {
                    card = card.child(
                        div()
                            .text_size(px(10.))
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child(safe_diagnostic(&op.message, spanish)),
                    );
                    card = card.child(
                        div()
                            .text_size(px(10.))
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child(format!("ID {id} · {}", op.created_at)),
                    );
                    if let Some(error) = error {
                        let copy = safe_diagnostic(&error, spanish);
                        card = card.child(
                            div()
                                .text_size(px(11.))
                                .text_color(color(kelowa_ui::ERROR))
                                .child(copy),
                        );
                    }
                    if matches!(op.status.as_str(), "failed" | "interrupted")
                        && op.label == "Setting up Flathub"
                    {
                        card = card.child(
                            ui::button(
                                format!("retry-setup-{id}"),
                                label(spanish, "Reintentar", "Retry", "Tentar novamente"),
                                ButtonTone::Secondary,
                            )
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.services.setup_flatpak();
                                cx.notify();
                            })),
                        );
                    }
                }
                page = page.child(card);
            }
        }
        if app.operation_history.len() >= app.downloads_limit {
            page = page.child(more_button(app, cx));
        }
    } else {
        page = files(app, &query, spanish, page, cx);
    }
    page.into_any_element()
}

fn more_button(app: &KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    ui::button(
        "downloads-more",
        label(
            app.settings.language == "es",
            "Cargar más",
            "Load more",
            "Carregar mais",
        ),
        ButtonTone::Secondary,
    )
    .on_click(cx.listener(|app, _, _, cx| {
        app.downloads_limit += 100;
        app.services.load_downloads_limit(app.downloads_limit);
        app.services
            .load_operation_history_limit(app.downloads_limit);
        cx.notify();
    }))
    .into_any_element()
}

fn files(
    app: &mut KelowaApp,
    query: &str,
    spanish: bool,
    mut page: Div,
    cx: &mut Context<KelowaApp>,
) -> Div {
    let catalog_icons: std::collections::HashMap<_, _> = app
        .catalog_recent
        .iter()
        .chain(app.category_entries.iter())
        .chain(app.appimage_catalog.iter())
        .map(|item| (item.app_id.as_str(), (item.key.as_str(), &item.icon)))
        .collect();
    let can_delete_files =
        app.operation.as_ref().is_none_or(|op| op.finished) && app.operation_queue.is_empty();
    let mut rows: Vec<&DownloadRow> = app
        .downloads
        .iter()
        .filter(|row| !matches!(row.status.as_str(), "downloading" | "installing"))
        .filter(|row| {
            query.is_empty()
                || row.name.to_lowercase().contains(query)
                || row.app_id.to_lowercase().contains(query)
                || row.path.to_lowercase().contains(query)
        })
        .collect();
    match app.downloads_sort {
        ListSort::Recent => rows.sort_by_key(|row| std::cmp::Reverse((row.created_at, row.id))),
        ListSort::Name => rows.sort_by_cached_key(|row| row.name.to_lowercase()),
        ListSort::Source => {
            rows.sort_by_key(|row| (&row.status, std::cmp::Reverse(row.created_at)))
        }
    }
    if rows.is_empty() {
        page = page.child(kelowa_ui::empty_state_plain(
            label(spanish, "Sin archivos", "No files", "Nenhum arquivo"),
            label(
                spanish,
                "No hay descargas que coincidan con los filtros.",
                "No downloads match the filters.",
                "Nenhum download corresponde aos filtros.",
            ),
        ));
        if app.downloads.len() >= app.downloads_limit {
            page = page.child(more_button(app, cx));
        }
        return page;
    }
    for row in rows.into_iter().take(app.downloads_limit) {
        let id = row.id;
        let path = PathBuf::from(&row.path);
        let pending = matches!(row.status.as_str(), "downloading" | "installing");
        let expanded = app.downloads_details == Some(id);
        let menu = app.downloads_menu == Some(id);
        let installed = app.installed.iter().find(|item| item.app_id == row.app_id);
        let display_name = installed
            .map(|item| item.name.as_str())
            .filter(|name| !name.is_empty())
            .unwrap_or(&row.name);
        let icon = installed.and_then(|item| app.icon_for(&item.key, &item.icon));
        let icon = icon.or_else(|| {
            catalog_icons
                .get(row.app_id.as_str())
                .and_then(|(key, icon)| app.icon_for(key, icon))
        });
        let available = !row.path.is_empty() && path.is_file();
        let secondary = [
            file_format(&row.name).map(str::to_owned),
            row.size.map(human_bytes),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let visible_status = if !available
            && matches!(row.status.as_str(), "downloaded" | "installed" | "verified")
        {
            label(
                spanish,
                "Archivo no disponible",
                "File unavailable",
                "Arquivo indisponível",
            )
            .to_owned()
        } else if row.status == "installed"
            && installed.is_some()
            && file_format(&row.name) == Some("AppImage")
        {
            label(
                spanish,
                "AppImage instalada",
                "Installed AppImage",
                "AppImage instalado",
            )
            .to_owned()
        } else {
            status_name(&row.status, spanish)
        };
        let owned_file = path.starts_with(app.services.paths.downloads_dir());
        page = page.child(div().v_flex().gap(px(6.)).px(px(12.)).py(px(9.))
            .rounded(px(9.)).bg(kelowa_ui::theme::card_surface()).border_1().border_color(kelowa_ui::theme::outline())
            .child(div().h_flex().items_center().gap(px(10.))
                .child(kelowa_ui::app_icon(icon, display_name, 36.))
                .child(div().v_flex().flex_1().min_w(px(0.))
                    .child(div().truncate().text_size(px(12.)).font_weight(FontWeight::MEDIUM).child(display_name.to_owned()))
                    .when(!secondary.is_empty(), |column| column.child(div().truncate().text_size(px(10.5)).text_color(color(kelowa_ui::TEXT_MUTED))
                        .child(secondary))))
                .child(div().text_size(px(10.5)).text_color(color(kelowa_ui::TEXT_MUTED)).child(visible_status))
                .child(ui::icon_button(format!("download-menu-{id}"), IconName::Ellipsis)
                    .aria_label(label(spanish, "Opciones de archivo", "File options", "Opções do arquivo"))
                    .on_click(cx.listener(move |app, _, _, cx| { app.downloads_menu = if app.downloads_menu == Some(id) { None } else { Some(id) }; cx.notify(); }))))
            .when(menu, |card| {
                let mut actions = div().h_flex().flex_wrap().gap_2().pl(px(46.));
                let path_for_open = path.clone();
                if available && !pending {
                    actions = actions.child(ui::button(format!("open-download-{id}"), label(spanish, "Mostrar en carpeta", "Show in folder", "Mostrar na pasta"), ButtonTone::Ghost)
                        .on_click(cx.listener(move |app, _, _, cx| { if let Err(error) = app.services.open_file_location(&path_for_open) { app.push_toast(error.user_message(), false, cx); } })));
                }
                if !pending && available && app.services.inspect_local_file(&path).is_ok() {
                    let install_path = path.clone();
                    actions = actions.child(ui::button(format!("install-download-{id}"), label(spanish, "Instalar", "Install", "Instalar"), ButtonTone::Secondary)
                        .on_click(cx.listener(move |app, _, _, cx| app.enqueue_local_file(install_path.clone(), cx))));
                }
                if let Some(repo) = crate::services::repo_from_github_app_id(&row.app_id) {
                    actions = actions.child(ui::button(format!("review-download-{id}"), label(spanish, "Ver publicación", "View release", "Ver lançamento"), ButtonTone::Ghost)
                        .on_click(cx.listener(move |app, _, _, cx| app.open_release(repo.clone(), cx))));
                }
                if !pending {
                    actions = actions.child(ui::button(format!("forget-download-{id}"), label(spanish, "Quitar registro", "Remove record", "Remover registro"), ButtonTone::Ghost)
                        .on_click(cx.listener(move |app, _, _, cx| { app.ask_confirmation(
                            label(app.settings.language == "es", "¿Quitar el registro?", "Remove record?", "Remover registro?"),
                            label(app.settings.language == "es", "El archivo permanecerá en disco.", "The file will stay on disk.", "O arquivo permanecerá no disco."),
                            label(app.settings.language == "es", "Quitar", "Remove", "Remover"),
                            ConfirmAction::RemoveDownloadRecord(id), cx); })));
                    if can_delete_files && owned_file && path.is_file() {
                        actions = actions.child(ui::button(format!("delete-download-file-{id}"), label(spanish, "Borrar archivo y registro", "Delete file and record", "Excluir arquivo e registro"), ButtonTone::Danger)
                            .on_click(cx.listener(move |app, _, _, cx| { app.ask_confirmation(
                                label(app.settings.language == "es", "¿Borrar el archivo?", "Delete file?", "Excluir arquivo?"),
                                label(app.settings.language == "es", "Se borrará el archivo descargado y su registro. Esto no desinstala aplicaciones.", "The downloaded file and its record will be removed. Installed applications remain.", "O arquivo baixado e seu registro serão excluídos. Os aplicativos continuarão instalados."),
                                label(app.settings.language == "es", "Borrar", "Delete", "Excluir"),
                                ConfirmAction::DeleteDownloadFile(id), cx); })));
                    }
                }
                card.child(actions)
            })
            .when(menu, |card| card.child(ui::button(format!("download-details-{id}"), label(spanish, "Detalles técnicos", "Technical details", "Detalhes técnicos"), ButtonTone::Ghost)
                .on_click(cx.listener(move |app, _, _, cx| { app.downloads_details = if app.downloads_details == Some(id) { None } else { Some(id) }; cx.notify(); }))))
            .when(expanded, |card| {
                let path_text = row.path.clone();
                let mut detail = div().v_flex().gap(px(5.)).pl(px(46.))
                    .child(div().text_size(px(10.)).text_color(color(kelowa_ui::TEXT_MUTED)).child(format!("{}: {}", label(spanish, "Ruta", "Path", "Caminho"), row.path)))
                    .child(div().text_size(px(10.)).text_color(color(kelowa_ui::TEXT_MUTED)).child(format!("{}: {}", label(spanish, "Origen", "Source", "Origem"), safe_url_display(&row.url))))
                    .child(ui::button(format!("copy-path-{id}"), label(spanish, "Copiar ruta", "Copy path", "Copiar caminho"), ButtonTone::Ghost)
                        .on_click(cx.listener(move |_, _, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(path_text.clone())))));
                if let Some(hash) = &row.sha256 {
                    let hash_text = hash.clone();
                    detail = detail.child(div().text_size(px(10.)).text_color(color(kelowa_ui::TEXT_MUTED)).child(format!("SHA-256: {hash}")))
                        .child(ui::button(format!("copy-sha-{id}"), label(spanish, "Copiar SHA-256", "Copy SHA-256", "Copiar SHA-256"), ButtonTone::Ghost)
                            .on_click(cx.listener(move |_, _, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(hash_text.clone())))));
                }
                if let Some(error) = &row.error {
                    let error_text = safe_diagnostic(error, spanish);
                    detail = detail.child(div().text_size(px(10.5)).text_color(color(kelowa_ui::ERROR)).child(error_text.clone()))
                        .child(ui::button(format!("copy-file-error-{id}"), label(spanish, "Copiar error", "Copy error", "Copiar erro"), ButtonTone::Ghost)
                            .on_click(cx.listener(move |_, _, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(error_text.clone())))));
                }
                card.child(detail)
            }));
    }
    if app.downloads.len() >= app.downloads_limit {
        page = page.child(more_button(app, cx));
    }
    page
}

#[cfg(test)]
mod tests {
    use super::{
        friendly_error, matches_filter, operation_identity, safe_diagnostic, safe_url_display,
    };

    #[test]
    fn old_operation_labels_are_presented_as_structured_history() {
        assert_eq!(
            operation_identity("Updating Google Chrome", true),
            ("Google Chrome".into(), "Actualización".into())
        );
        assert_eq!(
            operation_identity("Removing zaptide", true),
            ("zaptide".into(), "Desinstalación".into())
        );
        assert_eq!(
            operation_identity("Installing rscode", false),
            ("rscode".into(), "Installation".into())
        );
        assert!(matches_filter("failed", "failed"));
        assert!(!matches_filter("completed", "running"));
    }

    #[test]
    fn status_filters_keep_cancelled_separate_from_failures() {
        assert!(matches_filter("cancelled", "cancelled"));
        assert!(!matches_filter("cancelled", "failed"));
        assert!(matches_filter("interrupted", "failed"));
        assert!(!matches_filter("running", "completed"));
    }

    #[test]
    fn source_url_hides_credentials_and_query() {
        assert_eq!(
            safe_url_display("https://user:secret@example.org/release/file?token=abc#fragment"),
            "https://example.org/release/file"
        );
        assert_eq!(
            friendly_error("HTTP 404", true),
            "El archivo ya no está disponible en el servidor."
        );
        assert!(!safe_diagnostic("Authorization: Bearer secret", false).contains("secret"));
    }
}
