//! The nine pages of the store.
//!
//! Every page renders from state that came from a real backend. Loading and
//! empty states are explicit; no placeholder catalog is ever shown.

mod downloads_view;
mod installed;
mod updates;
use installed::installed;
use updates::updates;

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::color_picker::ColorSelect;
use gpui_kit::component::input::Input;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::text::TextView;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use kelowa_core::config::{Density, ThemeChoice};
use kelowa_core::model::{AppEntry, Backend, InstalledApp};
use kelowa_core::util::{human_bytes, truncate_chars};

use crate::app::{
    CatalogSourceFilter, CategorySort, ConfirmAction, DiscoverCarousel, KelowaApp, ListSort, Page,
    density_padding, format_count,
};
use crate::ui::{self, ButtonTone};
use kelowa_ui::{alpha, color};

pub fn render_page(
    app: &mut KelowaApp,
    window: &Window,
    cx: &mut Context<KelowaApp>,
) -> AnyElement {
    let padding = if app.page == Page::Details {
        match app.settings.density {
            Density::Comfortable => 28.,
            Density::Compact => 20.,
        }
    } else {
        density_padding(&app.settings)
    };
    let content = match app.page {
        Page::Discover => discover(app, cx),
        Page::Explore => explore(app, cx),
        Page::Categories => categories(app, cx),
        Page::Installed => installed(app, cx),
        Page::Updates => updates(app, cx),
        Page::Github => github(app, cx),
        Page::Sources => sources(app, cx),
        Page::Downloads => downloads_view::downloads(app, window, cx),
        Page::Settings => settings(app, cx),
        Page::About => about(app, cx),
        Page::Details => app.detail_page(cx),
    };
    let page = div()
        .v_flex()
        .w_full()
        .min_w(px(0.))
        .max_w(px(1500.))
        .gap(px(if app.page == Page::Discover { 12. } else { 22. }))
        .p(px(padding))
        .child(content);
    if app.settings.animations {
        page.with_animation(
            format!("page-enter-{}", app.page.id()),
            Animation::new(Duration::from_millis(if app.page == Page::Details {
                220
            } else {
                180
            })),
            |page, progress| page.opacity(progress).mt(px((1. - progress) * 7.)),
        )
        .into_any_element()
    } else {
        page.into_any_element()
    }
}

fn grid() -> Div {
    div().h_flex().flex_wrap().gap_3().w_full()
}

/// Keep only the rows near the page viewport in GPUI's element tree. Card
/// heights are fixed, so spacers preserve the document's scroll geometry.
fn category_result_grid(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> Div {
    let list = app.settings.category_list_view;
    let viewport = app.page_scroll.bounds().size;
    let available_width = (f32::from(viewport.width) - 64.).max(330.);
    let columns = if list {
        1
    } else {
        ((available_width + 12.) / 342.).floor().max(1.) as usize
    };
    let row_height = if list { 104. } else { 128. };
    let row_count = app.category_view_entries.len().div_ceil(columns);
    let top = (-f32::from(app.page_scroll.offset().y)).max(0.);
    let viewport_height = f32::from(viewport.height).max(600.);
    // The toolbar and subcategory strip precede the grid. Overestimating
    // their height gives a generous overscan without any blank rows.
    let first_row = (((top - 600.).max(0.) / row_height) as usize).saturating_sub(8);
    let last_row = (((top + viewport_height + 600.) / row_height) as usize + 8).min(row_count);
    let first = (first_row * columns).min(app.category_view_entries.len());
    let last = (last_row * columns).min(app.category_view_entries.len());
    let pending: Vec<_> = app.category_view_entries[first..last]
        .iter()
        .filter(|entry| app.category_icons_requested.insert(entry.key.clone()))
        .cloned()
        .collect();
    if !pending.is_empty() {
        app.services.fetch_icons(pending);
    }
    div()
        .v_flex()
        .w_full()
        .when(first_row > 0, |column| {
            column.child(div().h(px(first_row as f32 * row_height)))
        })
        .child(card_grid(
            app,
            &app.category_view_entries[first..last],
            None,
            true,
            cx,
        ))
        .when(last_row < row_count, |column| {
            column.child(div().h(px((row_count - last_row) as f32 * row_height)))
        })
}

fn card_grid(
    app: &KelowaApp,
    entries: &[AppEntry],
    carousel: Option<DiscoverCarousel>,
    compact: bool,
    cx: &mut Context<KelowaApp>,
) -> Div {
    let mut grid = if carousel.is_some() {
        div().h_flex().gap_3().w_full().min_w(px(0.)).pb(px(8.))
    } else if compact && app.settings.category_list_view {
        div().v_flex().gap_2().w_full().min_w(px(0.))
    } else {
        grid()
    };
    for entry in entries {
        let selected = app
            .selected
            .as_ref()
            .map(|selected| selected.key == entry.key)
            .unwrap_or(false);
        let icon = app.icon_for(&entry.key, &entry.icon);
        let entry_for_click = entry.clone();
        let operation_key = crate::services::install_operation_key(entry);
        let installing = app
            .operation
            .as_ref()
            .filter(|operation| !operation.finished && operation.key == operation_key);
        let queued = app
            .operation_queue
            .iter()
            .position(|operation| operation.key == operation_key)
            .map(|index| (index, &app.operation_queue[index]));
        let action = if let Some(operation) = installing {
            let progress = div()
                .v_flex()
                .gap_1()
                .w_full()
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(kelowa_ui::ACCENT))
                        .child(if app.settings.language == "es" {
                            operation
                                .fraction
                                .map(|value| format!("Instalando · {:.0}%", value * 100.))
                                .unwrap_or_else(|| "Preparando instalación…".into())
                        } else {
                            operation
                                .fraction
                                .map(|value| format!("Installing · {:.0}%", value * 100.))
                                .unwrap_or_else(|| "Preparing installation…".into())
                        }),
                )
                .child(kelowa_ui::progress_track(operation.fraction));
            Some(if app.settings.animations {
                progress
                    .with_animation(
                        format!("install-progress-{}", entry.key),
                        Animation::new(Duration::from_millis(200)),
                        |progress, value| progress.opacity(value),
                    )
                    .into_any_element()
            } else {
                progress.into_any_element()
            })
        } else if let Some((position, operation)) = queued {
            let id = operation.id;
            let label = if app.settings.language == "es" {
                format!("En cola · #{}", position + 1)
            } else {
                format!("Queued · #{}", position + 1)
            };
            Some(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .w_full()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(kelowa_ui::ACCENT))
                            .child(ui::icon(IconName::Clock, 12., color(kelowa_ui::ACCENT)))
                            .child(label),
                    )
                    .child(
                        ui::icon_button(
                            format!("remove-queued-install-{}", entry.key),
                            IconName::X,
                        )
                        .aria_label(ui::tr("Cancel queued installation"))
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.services.cancel_operation_by_id(id);
                            cx.notify();
                        })),
                    )
                    .into_any_element(),
            )
        } else if let Some(update) = app
            .updates
            .iter()
            .find(|update| {
                update.backend == entry.backend
                    && (update.app_id == entry.app_id
                        || (!entry.package.is_empty() && update.package == entry.package))
            })
            .cloned()
        {
            Some(
                ui::button(
                    format!("update-{}", entry.key),
                    "Update",
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(move |app, _, _, cx| {
                    cx.stop_propagation();
                    app.services.update_item(update.clone());
                    cx.notify();
                }))
                .into_any_element(),
            )
        } else if let Some(installed) = app.installed_for_entry(entry).cloned() {
            Some(
                ui::button(format!("open-{}", entry.key), "Open", ButtonTone::Secondary)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        cx.stop_propagation();
                        app.launch_installed(&installed, cx);
                    }))
                    .into_any_element(),
            )
        } else if entry.backend == Backend::Flatpak
            && app.system.is_some()
            && !app.flatpak_remote_ready(entry.origin.as_deref())
        {
            Some(
                ui::button(
                    format!("setup-flatpak-{}", entry.key),
                    "Set up Flathub",
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.services.setup_flatpak();
                    cx.notify();
                }))
                .into_any_element(),
            )
        } else if app.settings.source_enabled(entry.backend)
            && app
                .system
                .as_ref()
                .and_then(|s| s.backend(entry.backend))
                .is_some_and(|b| b.available)
        {
            let item = entry.clone();
            Some(
                ui::button(
                    format!("install-{}", entry.key),
                    "Install",
                    if compact {
                        ButtonTone::Secondary
                    } else {
                        ButtonTone::Primary
                    },
                )
                .on_click(cx.listener(move |app, _, _, cx| {
                    cx.stop_propagation();
                    app.services.install_app(item.clone());
                }))
                .into_any_element(),
            )
        } else {
            None
        };
        grid = grid.child(if compact {
            ui::app_card_compact(
                entry,
                icon,
                selected,
                app.hovered_card.as_deref() == Some(entry.key.as_str()),
                app.settings.category_list_view,
                action,
                cx.listener(move |app, _, _, cx| app.select(entry_for_click.clone(), cx)),
                cx.listener({
                    let key = entry.key.clone();
                    move |app, hovered: &bool, _, cx| {
                        app.hovered_card = hovered.then(|| key.clone());
                        cx.notify();
                    }
                }),
            )
        } else {
            ui::app_card(
                entry,
                icon,
                selected,
                app.hovered_card.as_deref() == Some(entry.key.as_str()),
                action,
                cx.listener(move |app, _, _, cx| app.select(entry_for_click.clone(), cx)),
                cx.listener({
                    let key = entry.key.clone();
                    move |app, hovered: &bool, _, cx| {
                        app.hovered_card = hovered.then(|| key.clone());
                        cx.notify();
                    }
                }),
            )
        });
    }
    if let Some(key) = carousel {
        div().w_full().min_w(px(0.)).child(
            grid.id(format!("discover-carousel-{key:?}"))
                .track_scroll(app.discover_carousel_scroll(key))
                .overflow_x_scroll()
                .restrict_scroll_to_axis()
                .on_hover(cx.listener(move |app, hovered: &bool, _, cx| {
                    app.set_discover_carousel_hovered(key, *hovered, cx);
                })),
        )
    } else {
        grid
    }
}

fn carousel_controls(key: DiscoverCarousel, title: &str, cx: &mut Context<KelowaApp>) -> Div {
    let previous_label = format!("{}: {}", ui::tr("Previous"), title);
    let next_label = format!("{}: {}", ui::tr("Next"), title);
    let previous_key = key;
    let next_key = key;
    div()
        .h_flex()
        .gap_1()
        .items_center()
        .child(
            ui::icon_button(format!("carousel-{key:?}-previous"), IconName::ChevronLeft)
                .aria_label(previous_label)
                .tab_index(0)
                .on_click(cx.listener(move |app, _, _, cx| {
                    cx.stop_propagation();
                    app.scroll_discover_carousel(previous_key, false, cx);
                }))
                .on_key_down(cx.listener(move |app, event: &KeyDownEvent, _, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        app.scroll_discover_carousel(previous_key, false, cx);
                    }
                })),
        )
        .child(
            ui::icon_button(format!("carousel-{key:?}-next"), IconName::ChevronRight)
                .aria_label(next_label)
                .tab_index(0)
                .on_click(cx.listener(move |app, _, _, cx| {
                    cx.stop_propagation();
                    app.scroll_discover_carousel(next_key, true, cx);
                }))
                .on_key_down(cx.listener(move |app, event: &KeyDownEvent, _, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        app.scroll_discover_carousel(next_key, true, cx);
                    }
                })),
        )
}

fn carousel_section(
    app: &KelowaApp,
    title: &str,
    key: DiscoverCarousel,
    cx: &mut Context<KelowaApp>,
) -> Div {
    let controls = (app.discover_carousel_count(key) > 1)
        .then(|| carousel_controls(key, &ui::tr(title), cx).into_any_element());
    ui::section(title, None, controls)
}

fn catalog_status(app: &KelowaApp) -> Option<Div> {
    if let Some(message) = &app.catalog_error {
        return Some(kelowa_ui::notice(
            format!("The Flathub catalog could not be refreshed: {message}"),
            kelowa_ui::Tone::Danger,
        ));
    }
    if let Some(message) = &app.catalog_loading {
        return Some(
            div()
                .v_flex()
                .gap_2()
                .w_full()
                .child(ui::loading(message.clone()))
                .child(kelowa_ui::skeleton(320., 10., app.settings.animations)),
        );
    }
    None
}

fn github_trending_cards(
    app: &KelowaApp,
    repositories: &[kelowa_backends::github::TrendingRepo],
    carousel: DiscoverCarousel,
    period: &'static str,
    cx: &mut Context<KelowaApp>,
) -> Div {
    let mut row = div().h_flex().gap_3().w_full().min_w(px(0.)).pb(px(8.));
    for trending in repositories {
        let repo = trending.repo.full_name.clone();
        let mut entry = AppEntry::new(
            Backend::GitHub,
            repo.clone(),
            format!("github.{}", repo.replace('/', ".")),
            trending.repo.name.clone(),
        );
        entry.key = format!("github-{period}:{repo}");
        entry.summary = if trending.repo.description.is_empty() {
            if app.settings.language == "es" {
                "Proyecto de código abierto en GitHub".into()
            } else {
                "Open source project on GitHub".into()
            }
        } else {
            trending.repo.description.clone()
        };
        if !trending.repo.language.is_empty() {
            entry.categories.push(trending.repo.language.clone());
        }
        let stars = format_count(trending.stars_in_period);
        entry.version = if app.settings.language == "es" {
            let period_label = if period == "month" { "mes" } else { "semana" };
            let article = if period == "month" { "este" } else { "esta" };
            format!("★ +{stars} {article} {period_label}")
        } else {
            format!("★ +{stars} this {period}")
        };
        entry.homepage = Some(trending.repo.html_url.clone());
        let icon_path = app.github_icons.get(&repo).cloned();
        let repo_for_click = repo.clone();
        row = row.child(ui::app_card(
            &entry,
            icon_path,
            false,
            app.hovered_card.as_deref() == Some(entry.key.as_str()),
            None,
            cx.listener(move |app, _, _, cx| app.open_release(repo_for_click.clone(), cx)),
            cx.listener({
                let key = entry.key.clone();
                move |app, hovered: &bool, _, cx| {
                    app.hovered_card = hovered.then(|| key.clone());
                    cx.notify();
                }
            }),
        ));
    }
    div().w_full().min_w(px(0.)).child(
        row.id(format!("discover-github-{period}-carousel"))
            .track_scroll(app.discover_carousel_scroll(carousel))
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .on_hover(cx.listener(move |app, hovered: &bool, _, cx| {
                app.set_discover_carousel_hovered(carousel, *hovered, cx);
            })),
    )
}

/// Command that repairs a package database left mid-transaction.
fn repair_command(app: &KelowaApp) -> Option<&'static str> {
    match app.system.as_ref()?.native_backend()? {
        Backend::Pacman => Some("sudo pacman -Syu"),
        Backend::Apt => Some("sudo dpkg --configure -a"),
        Backend::Dnf => Some("sudo dnf distro-sync"),
        Backend::Zypper => Some("sudo zypper dup"),
        _ => None,
    }
}

fn discover(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let mut page = div().v_flex().gap(px(22.)).w_full().min_w(px(0.));

    let flatpak_unavailable = app.system.as_ref().is_some_and(|system| {
        system
            .backend(Backend::Flatpak)
            .is_none_or(|backend| !backend.available)
    });
    let flathub_remote_missing = app.remotes_loaded && !app.flatpak_remote_ready(Some("flathub"));
    if app.settings.source_enabled(Backend::Flatpak)
        && app.system.is_some()
        && (flatpak_unavailable || flathub_remote_missing)
    {
        let spanish = app.settings.language == "es";
        let busy = app.operation.as_ref().is_some_and(|operation| {
            !operation.finished && operation.label == "Setting up Flathub"
        });
        let interrupted_setup = app.interrupted_setup;
        let repair = repair_command(app);
        page = page.child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap_4()
                .w_full()
                .p(px(15.))
                .rounded(px(11.))
                .bg(kelowa_ui::theme::card_surface())
                .border_1()
                .border_color(kelowa_ui::theme::outline())
                .child(
                    div()
                        .v_flex()
                        .flex_1()
                        .min_w(px(220.))
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(kelowa_ui::TEXT))
                                .child(if spanish { "Prepara Flathub para instalar estas apps" } else { "Set up Flathub to install these apps" }),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .line_height(px(17.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(if flatpak_unavailable {
                                    if spanish {
                                        "Kelowa instalará Flatpak con el gestor de paquetes del sistema y añadirá Flathub para tu usuario. El sistema solicitará autenticación si hace falta."
                                    } else {
                                        "Kelowa will install Flatpak with your system package manager and add Flathub for your user. Your system will ask for authentication if needed."
                                    }
                                } else if spanish {
                                    "Flatpak ya está instalado. Kelowa añadirá Flathub para tu usuario; este paso no necesita permisos de administrador."
                                } else {
                                    "Flatpak is already installed. Kelowa will add Flathub for your user; this step does not need administrator access."
                                }),
                        )
                        .when(interrupted_setup.is_some(), |column| {
                            let in_transaction = interrupted_setup == Some(true);
                            column.child(
                                div()
                                    .text_size(px(11.5))
                                    .line_height(px(17.))
                                    .text_color(color(kelowa_ui::WARNING))
                                    .child(match (spanish, in_transaction, repair) {
                                        (true, true, Some(command)) => format!(
                                            "La preparación anterior se interrumpió mientras el gestor de paquetes trabajaba. Si algo falla, ejecuta `{command}` antes de reintentar."
                                        ),
                                        (false, true, Some(command)) => format!(
                                            "The previous setup stopped while the package manager was working. If something is broken, run `{command}` before retrying."
                                        ),
                                        (true, true, None) => "La preparación anterior se interrumpió mientras el gestor de paquetes trabajaba. Revisa el estado del sistema antes de reintentar.".to_string(),
                                        (false, true, None) => "The previous setup stopped while the package manager was working. Check your system state before retrying.".to_string(),
                                        (true, false, _) => "La preparación anterior no llegó a terminar. Puedes reintentarla.".to_string(),
                                        (false, false, _) => "The previous setup did not finish. You can retry it.".to_string(),
                                    }),
                            )
                        }),
                )
                .child(ui::button(
                    "discover-setup-flathub",
                    if busy { if spanish { "Preparando…" } else { "Setting up…" } } else if spanish { "Configurar Flathub" } else { "Set up Flathub" },
                    ButtonTone::Primary,
                ).on_click(cx.listener(|app, _, _, cx| {
                    app.services.setup_flatpak();
                    cx.notify();
                }))),
        );
    }

    if let Some(status) = catalog_status(app) {
        page = page.child(status);
    }

    if !app.featured_apps.is_empty() {
        page = page.child(featured_showcase(app, cx));
    } else if app.flathub_trending_loading && app.settings.source_enabled(Backend::Flatpak) {
        page = page.child(ui::loading(if app.settings.language == "es" {
            "Preparando destacadas"
        } else {
            "Preparing featured apps"
        }));
        page = page.child(ui::loading_cards(app.settings.animations));
    }

    if app.settings.source_enabled(Backend::Flatpak) && !app.flathub_popular.is_empty() {
        page = page.child(carousel_section(
            app,
            if app.settings.language == "es" {
                "Apps esenciales"
            } else {
                "Essential apps"
            },
            DiscoverCarousel::Essential,
            cx,
        ));
        let entries: Vec<_> = app
            .flathub_popular
            .iter()
            .map(|item| item.entry.clone())
            .collect();
        page = page.child(card_grid(
            app,
            &entries,
            Some(DiscoverCarousel::Essential),
            false,
            cx,
        ));
    }

    if app.settings.source_enabled(Backend::Flatpak)
        && (app.flathub_trending_loading
            || app.flathub_trending_error.is_some()
            || app.discover_carousel_count(DiscoverCarousel::Trending) > 0)
    {
        page = page.child(carousel_section(
            app,
            if app.settings.language == "es" {
                "Más tendencias en Flathub"
            } else {
                "More trending on Flathub"
            },
            DiscoverCarousel::Trending,
            cx,
        ));
        if app.flathub_trending_loading {
            page = page.child(ui::loading(if app.settings.language == "es" {
                "Consultando tendencias de Flathub"
            } else {
                "Loading Flathub trends"
            }));
        } else if !app.flathub_trending.is_empty() {
            let featured_ids: std::collections::HashSet<_> = app
                .featured_apps
                .iter()
                .map(|entry| entry.app_id.as_str())
                .collect();
            let entries: Vec<_> = app
                .flathub_trending
                .iter()
                .filter(|item| !featured_ids.contains(item.entry.app_id.as_str()))
                .map(|item| item.entry.clone())
                .collect();
            page = page.child(card_grid(
                app,
                &entries,
                Some(DiscoverCarousel::Trending),
                false,
                cx,
            ));
        } else if let Some(error) = &app.flathub_trending_error {
            page = page.child(kelowa_ui::notice(error.clone(), kelowa_ui::Tone::Warning));
        }
    }

    page = page.child(carousel_section(
        app,
        &ui::tr("Recently updated"),
        DiscoverCarousel::RecentlyUpdated,
        cx,
    ));

    if app.catalog_recent.is_empty() && app.catalog_loading.is_none() {
        page = page.child(kelowa_ui::empty_state(
            IconName::Sparkles,
            ui::tr("The catalog is empty"),
            ui::tr("Select a Flatpak remote in Sources, then refresh the catalog in Settings."),
        ));
    } else {
        let entries = app.catalog_recent.clone();
        page = page.child(card_grid(
            app,
            &entries,
            Some(DiscoverCarousel::RecentlyUpdated),
            false,
            cx,
        ));
    }

    if app.settings.source_enabled(Backend::AppImage) {
        let listed_on_flathub = |entry: &AppEntry| {
            entry.canonical_app_id.as_deref().is_some_and(|id| {
                app.catalog_recent
                    .iter()
                    .any(|flatpak| flatpak.app_id == id)
                    || app
                        .flathub_trending
                        .iter()
                        .any(|item| item.entry.app_id == id)
                    || app
                        .flathub_popular
                        .iter()
                        .any(|item| item.entry.app_id == id)
            })
        };
        let mut popular_refs: Vec<&AppEntry> = app
            .appimage_catalog
            .iter()
            .filter(|entry| !listed_on_flathub(entry))
            .collect();
        popular_refs.sort_by_cached_key(|entry| std::cmp::Reverse(entry.stars.unwrap_or_default()));
        let popular: Vec<AppEntry> = popular_refs.into_iter().take(24).cloned().collect();
        let popular_keys: std::collections::HashSet<&str> =
            popular.iter().map(|entry| entry.key.as_str()).collect();
        let mut recent_refs: Vec<&AppEntry> = app
            .appimage_catalog
            .iter()
            .filter(|entry| !listed_on_flathub(entry))
            .collect();
        recent_refs
            .sort_by_cached_key(|entry| std::cmp::Reverse(entry.updated_at.unwrap_or_default()));
        let recent: Vec<AppEntry> = recent_refs
            .into_iter()
            .filter(|entry| !popular_keys.contains(entry.key.as_str()))
            .take(24)
            .cloned()
            .collect();

        page = page.child(carousel_section(
            app,
            if app.settings.language == "es" {
                "Populares en AppImage"
            } else {
                "Popular AppImages"
            },
            DiscoverCarousel::AppImagePopular,
            cx,
        ));
        if app.appimage_catalog_loading {
            page = page.child(ui::loading(if app.settings.language == "es" {
                "Cargando catálogo AppImage"
            } else {
                "Loading AppImage catalog"
            }));
        } else if !popular.is_empty() {
            page = page.child(card_grid(
                app,
                &popular,
                Some(DiscoverCarousel::AppImagePopular),
                false,
                cx,
            ));
        } else if let Some(error) = &app.appimage_catalog_error {
            page = page.child(kelowa_ui::notice(
                if app.settings.language == "es" {
                    format!("Catálogo AppImage no disponible: {error}")
                } else {
                    format!("AppImage catalog unavailable: {error}")
                },
                kelowa_ui::Tone::Warning,
            ));
        }

        if !recent.is_empty() {
            page = page.child(carousel_section(
                app,
                if app.settings.language == "es" {
                    "AppImages actualizadas recientemente"
                } else {
                    "Recently updated AppImages"
                },
                DiscoverCarousel::AppImageRecent,
                cx,
            ));
            page = page.child(card_grid(
                app,
                &recent,
                Some(DiscoverCarousel::AppImageRecent),
                false,
                cx,
            ));
        }
    }

    if app.settings.source_enabled(Backend::GitHub) {
        page = page.child(carousel_section(
            app,
            if app.settings.language == "es" {
                "En tendencia en GitHub este mes"
            } else {
                "Trending on GitHub this month"
            },
            DiscoverCarousel::GitHubMonthly,
            cx,
        ));
        if app.github_monthly_trending_loading {
            page = page.child(ui::loading(if app.settings.language == "es" {
                "Consultando tendencias mensuales de GitHub"
            } else {
                "Loading monthly GitHub trends"
            }));
        } else if app.github_monthly_trending.is_empty()
            && let Some(error) = &app.github_monthly_trending_error
        {
            page = page.child(kelowa_ui::notice(error.clone(), kelowa_ui::Tone::Warning));
        }
        if !app.github_monthly_trending.is_empty() {
            page = page.child(github_trending_cards(
                app,
                &app.github_monthly_trending,
                DiscoverCarousel::GitHubMonthly,
                "month",
                cx,
            ));
        }

        page = page.child(carousel_section(
            app,
            if app.settings.language == "es" {
                "En tendencia en GitHub esta semana"
            } else {
                "Trending on GitHub this week"
            },
            DiscoverCarousel::GitHub,
            cx,
        ));
        if app.github_trending_loading {
            page = page.child(ui::loading(if app.settings.language == "es" {
                "Consultando tendencias de GitHub"
            } else {
                "Loading GitHub trends"
            }));
        } else if app.github_trending.is_empty()
            && let Some(error) = &app.github_trending_error
        {
            page = page.child(kelowa_ui::notice(error.clone(), kelowa_ui::Tone::Warning));
        }
        if !app.github_trending.is_empty() {
            page = page.child(github_trending_cards(
                app,
                &app.github_trending,
                DiscoverCarousel::GitHub,
                "week",
                cx,
            ));
        }
    }

    if !app.catalog_categories.is_empty() {
        page = page.child(ui::section(
            ui::tr("Browse by category"),
            None,
            Some(
                ui::button(
                    "discover-all-categories",
                    ui::tr("Explore all categories"),
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, window, cx| {
                    app.navigate(Page::Categories, window, cx);
                }))
                .into_any_element(),
            ),
        ));
    }

    page.into_any_element()
}

fn featured_showcase(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let entries = app.featured_apps.clone();
    for entry in &entries {
        let screenshots = app.screenshots.get(&entry.key);
        if screenshots.is_none()
            && !entry.screenshots.is_empty()
            && app.featured_screenshots_requested.insert(entry.key.clone())
        {
            app.services.fetch_screenshots(entry.clone());
        }
        if let Some(paths) = screenshots
            && !paths.is_empty()
            && !app.featured_screenshot_validation_done.contains(&entry.key)
            && app
                .featured_screenshot_validation_pending
                .insert(entry.key.clone())
        {
            app.services
                .resolve_featured_screenshot(entry.key.clone(), paths.clone());
        }
        let screenshot_path = app
            .featured_screenshot_paths
            .get(&entry.key)
            .and_then(|path| path.clone());
        let icon_path = app.icon_for(&entry.key, &entry.icon);
        let palette_path = icon_path.or_else(|| {
            matches!(&entry.icon, kelowa_core::model::IconRef::None)
                .then_some(screenshot_path)
                .flatten()
        });
        if !app.featured_palette_done.contains(&entry.key)
            && app.featured_palette_pending.insert(entry.key.clone())
            && let Some(path) = palette_path
        {
            app.services.featured_palette(entry.key.clone(), path);
        }
    }

    let active_key = app
        .featured_active_key
        .as_deref()
        .filter(|key| entries.iter().any(|entry| entry.key == *key))
        .unwrap_or_else(|| entries[0].key.as_str())
        .to_string();
    let entry = entries
        .iter()
        .find(|entry| entry.key == active_key)
        .unwrap_or(&entries[0])
        .clone();
    let image = app
        .featured_screenshot_paths
        .get(&entry.key)
        .and_then(|path| path.clone());
    let has_screenshot = image.is_some();
    let icon = app.icon_for(&entry.key, &entry.icon);
    let color_seed = entry.app_id.bytes().fold(0u64, |seed, byte| {
        seed.wrapping_mul(31).wrapping_add(byte as u64)
    });
    let layout = (color_seed % 3) as u8;
    let accent = kelowa_ui::theme::accent(&app.settings.accent);
    let palette =
        app.featured_palettes
            .get(&entry.key)
            .copied()
            .unwrap_or(crate::featured::Palette {
                primary: accent,
                secondary: None,
            });
    let surface_tint = crate::featured::palette_surface(palette, kelowa_ui::theme::is_dark(cx));
    let visual_ratio = match layout {
        0 => 0.58,
        1 => 0.52,
        _ => 0.64,
    };
    let installed = app
        .installed
        .iter()
        .any(|item| item.backend == Backend::Flatpak && item.app_id == entry.app_id);
    let spanish = app.settings.language == "es";
    let name = entry.name.clone();
    let summary = if entry.summary.trim().is_empty() {
        if spanish {
            "Una selección de Flathub para descubrir.".to_string()
        } else {
            "A Flathub pick worth discovering.".to_string()
        }
    } else {
        truncate_chars(&entry.summary, 180)
    };
    let category = localize_featured_category(entry.primary_category(), spanish);
    let selected = entry.clone();

    let art_height = 248.;
    let selected_for_keyboard = selected.clone();
    let fallback = {
        let icon = icon.clone();
        let name = name.clone();
        move || featured_generated_art(icon.clone(), &name, palette, surface_tint, accent, layout)
    };
    let mut artwork = div()
        .id(format!("featured-art-{}", entry.key))
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .flex_1()
        .flex_basis(relative(visual_ratio))
        .min_w(px(0.))
        .h(px(art_height))
        .overflow_hidden()
        .bg(alpha(surface_tint, 0.18))
        .child(fallback());
    if let Some(path) = image {
        let loading = {
            let icon = icon.clone();
            let name = name.clone();
            move || {
                featured_generated_art(icon.clone(), &name, palette, surface_tint, accent, layout)
            }
        };
        let failed = {
            let icon = icon.clone();
            let name = name.clone();
            move || {
                featured_generated_art(icon.clone(), &name, palette, surface_tint, accent, layout)
            }
        };
        artwork = artwork.child(
            img(path)
                .size_full()
                .object_fit(ObjectFit::Cover)
                .with_loading(loading)
                .with_fallback(failed),
        );
    }

    let copy = div()
        .v_flex()
        .justify_between()
        .gap_4()
        .flex_1()
        .flex_basis(relative(1. - visual_ratio))
        .min_w(px(0.))
        .h(px(art_height))
        .p(px(22.))
        .bg(alpha(surface_tint, 0.18))
        .child(
            div()
                .v_flex()
                .gap_3()
                .child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(ui::tag(
                            category.clone(),
                            color(kelowa_ui::TEXT),
                            alpha(surface_tint, 0.52),
                        ))
                        .when(installed, |row| {
                            row.child(ui::tag(
                                if spanish { "Instalada" } else { "Installed" },
                                color(kelowa_ui::SUCCESS),
                                alpha(kelowa_ui::SUCCESS, 0.10),
                            ))
                        }),
                )
                .child({
                    let title = div()
                        .text_size(px(if layout == 1 { 30. } else { 34. }))
                        .line_height(px(39.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(kelowa_ui::TEXT))
                        .child(name.clone());
                    if has_screenshot {
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .child(kelowa_ui::app_icon(icon.clone(), &name, 30.))
                            .child(title)
                    } else {
                        title
                    }
                })
                .child(
                    div()
                        .line_clamp(3)
                        .text_size(px(13.))
                        .line_height(px(19.))
                        .text_color(color(kelowa_ui::TEXT_MUTED))
                        .child(summary),
                ),
        )
        .child(
            div().h_flex().items_start().child(
                div()
                    .id("featured-open-app")
                    .tab_index(0)
                    .aria_label(if spanish {
                        "Ver aplicación"
                    } else {
                        "View app"
                    })
                    .h(px(34.))
                    .px(px(14.))
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .rounded(px(8.))
                    .bg(color(accent))
                    .text_color(color(crate::featured::contrast_text(accent)))
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .hover(|style| style.bg(kelowa_ui::theme::mix(accent, 0xFFFFFF, 0.10)))
                    .focus(|style| style.border_1().border_color(color(kelowa_ui::TEXT)))
                    .on_click(cx.listener(move |app, _, _, cx| app.select(selected.clone(), cx)))
                    .on_key_down(cx.listener(move |app, event: &KeyDownEvent, _, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            app.select(selected_for_keyboard.clone(), cx);
                        }
                    }))
                    .child(if spanish {
                        "Ver aplicación"
                    } else {
                        "View app"
                    })
                    .child(ui::icon(
                        IconName::ArrowRight,
                        14.,
                        color(crate::featured::contrast_text(accent)),
                    )),
            ),
        );

    let hero = div()
        .id("discover-flathub-featured-hero")
        .h_flex()
        .w_full()
        .min_w(px(0.))
        .overflow_hidden()
        .rounded(px(20.))
        .border_1()
        .border_color(kelowa_ui::theme::outline())
        .bg(kelowa_ui::theme::card_surface());
    let hero = if layout == 0 || layout == 2 {
        hero.child(artwork).child(copy)
    } else {
        hero.child(copy).child(artwork)
    };

    let secondary =
        entries
            .iter()
            .take(5)
            .fold(div().h_flex().flex_wrap().gap_2().w_full(), |row, item| {
                let key = item.key.clone();
                let icon = app.icon_for(&item.key, &item.icon);
                let category = localize_featured_category(item.primary_category(), spanish);
                let installed = app.installed.iter().any(|installed| {
                    installed.backend == Backend::Flatpak && installed.app_id == item.app_id
                });
                let status = if installed {
                    format!(
                        "{} · {}",
                        category,
                        if spanish { "Instalada" } else { "Installed" }
                    )
                } else {
                    category
                };
                let choice_label = format!("{} · {}", item.name, status);
                let keyboard_key = key.clone();
                row.child(
                    div()
                        .id(format!("featured-choice-{}", item.key))
                        .tab_index(0)
                        .aria_label(choice_label)
                        .h_flex()
                        .gap_2()
                        .items_center()
                        .flex_1()
                        .min_w(px(150.))
                        .max_w(px(300.))
                        .p(px(10.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(if item.key == active_key {
                            color(accent)
                        } else {
                            kelowa_ui::theme::outline()
                        })
                        .focus(|style| style.border_color(color(accent)))
                        .bg(kelowa_ui::theme::card_surface())
                        .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                        .cursor_pointer()
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.featured_active_key = Some(key.clone());
                            cx.notify();
                        }))
                        .on_key_down(cx.listener(move |app, event: &KeyDownEvent, _, cx| {
                            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                app.featured_active_key = Some(keyboard_key.clone());
                                cx.notify();
                            }
                        }))
                        .child(kelowa_ui::app_icon(icon, &item.name, 42.))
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
                                        .text_color(color(kelowa_ui::TEXT))
                                        .child(item.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(color(if installed {
                                            kelowa_ui::SUCCESS
                                        } else {
                                            kelowa_ui::TEXT_MUTED
                                        }))
                                        .child(status),
                                ),
                        ),
                )
            });

    div()
        .v_flex()
        .gap_3()
        .w_full()
        .min_w(px(0.))
        .child(if app.settings.animations {
            hero.with_animation(
                format!("featured-banner-{active_key}"),
                Animation::new(Duration::from_millis(350)),
                |banner, progress| banner.opacity(progress),
            )
            .into_any_element()
        } else {
            hero.into_any_element()
        })
        .child(secondary)
        .into_any_element()
}

fn featured_generated_art(
    icon: Option<PathBuf>,
    name: &str,
    palette: crate::featured::Palette,
    surface: u32,
    accent: u32,
    motif: u8,
) -> AnyElement {
    let secondary = palette.secondary.unwrap_or(accent);
    let geometry = match motif {
        0 => div()
            .absolute()
            .size(px(310.))
            .rounded_full()
            .border_1()
            .border_color(alpha(secondary, 0.45))
            .child(
                div()
                    .absolute()
                    .top(px(68.))
                    .left(px(68.))
                    .size(px(170.))
                    .rounded_full()
                    .border_1()
                    .border_color(alpha(palette.primary, 0.48)),
            ),
        1 => div()
            .absolute()
            .w(px(380.))
            .h(px(116.))
            .rounded(px(32.))
            .border_1()
            .border_color(alpha(secondary, 0.55))
            .child(
                div()
                    .absolute()
                    .left(px(22.))
                    .top(px(18.))
                    .w(px(74.))
                    .h(px(10.))
                    .rounded_full()
                    .bg(alpha(accent, 0.7)),
            ),
        _ => div()
            .absolute()
            .size(px(286.))
            .rounded(px(66.))
            .border_1()
            .border_color(alpha(secondary, 0.5))
            .child(
                div()
                    .absolute()
                    .bottom(px(-10.))
                    .right(px(30.))
                    .w(px(96.))
                    .h(px(96.))
                    .rounded(px(28.))
                    .bg(alpha(accent, 0.15)),
            ),
    };
    div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size_full()
        .overflow_hidden()
        .bg(alpha(surface, 0.24))
        .child(geometry)
        .child(kelowa_ui::app_icon(icon, name, 142.))
        .into_any_element()
}

fn localize_featured_category(category: &str, spanish: bool) -> String {
    if !spanish {
        return category.to_string();
    }
    match category {
        "Office" => "Oficina",
        "Network" => "Internet",
        "Utility" => "Utilidades",
        "Game" => "Juegos",
        "AudioVideo" => "Audio y vídeo",
        "InstantMessaging" => "Mensajería",
        "Graphics" => "Gráficos",
        "Development" => "Desarrollo",
        "Education" => "Educación",
        "Science" => "Ciencia",
        "System" => "Sistema",
        "Accessories" => "Accesorios",
        "Settings" => "Configuración",
        "News" => "Noticias",
        "Finance" => "Finanzas",
        "Security" => "Seguridad",
        _ => category,
    }
    .to_string()
}

fn explore(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let query = app.search_query.trim().to_string();
    let mut page = div().v_flex().gap(px(20.)).w_full().min_w(px(0.));

    if query.is_empty() {
        page = page.child(
            div()
                .v_flex()
                .items_center()
                .gap_3()
                .py(px(48.))
                .w_full()
                .child(
                    div()
                        .size(px(54.))
                        .rounded(px(16.))
                        .bg(alpha(kelowa_ui::ACCENT, 0.10))
                        .border_1()
                        .border_color(alpha(kelowa_ui::ACCENT, 0.22))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(ui::icon(
                            IconName::Search,
                            24.,
                            color(kelowa_ui::ACCENT),
                        )),
                )
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(kelowa_ui::TEXT))
                        .child(ui::tr("Search the whole store")),
                )
                .child(
                    div()
                        .max_w(px(460.))
                        .text_center()
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .text_color(color(kelowa_ui::TEXT_MUTED))
                        .child(ui::tr("Type at least two characters above to search Flatpak, GitHub and your enabled system repositories.")),
                ),
        );

        return page.into_any_element();
    }

    page = page.child(ui::section(
        format!("Flatpak · {query}"),
        Some(format!("{} applications", app.search_results.len())),
        None,
    ));
    if let Some(error) = &app.search_local_error {
        page = page.child(kelowa_ui::notice(error.clone(), kelowa_ui::Tone::Danger));
    } else if app.search_local_loading {
        page = page.child(ui::loading("Searching Flatpak applications"));
    } else if app.search_results.is_empty() {
        page = page.child(
            div()
                .text_size(px(12.))
                .text_color(color(kelowa_ui::TEXT_MUTED))
                .child(ui::tr(
                    "No Flatpak match. Check GitHub and system packages below.",
                )),
        );
    } else {
        let entries = app.search_results.clone();
        page = page.child(card_grid(app, &entries, None, false, cx));
    }

    if app.settings.source_enabled(Backend::AppImage) {
        let needle = query.to_lowercase();
        let entries: Vec<AppEntry> = app
            .appimage_catalog
            .iter()
            .filter(|entry| {
                entry.name.to_lowercase().contains(&needle)
                    || entry.summary.to_lowercase().contains(&needle)
                    || entry.package.to_lowercase().contains(&needle)
            })
            .filter(|entry| {
                !app.search_results.iter().any(|flatpak| {
                    entry.canonical_app_id.as_deref() == Some(flatpak.app_id.as_str())
                })
            })
            .take(80)
            .cloned()
            .collect();
        page = page.child(ui::section(
            "AppImage · AppImage Vault / PkgForge",
            Some(format!("{} applications", entries.len())),
            None,
        ));
        if app.appimage_catalog_loading {
            page = page.child(ui::loading("Loading AppImage catalog"));
        } else if !entries.is_empty() {
            page = page.child(card_grid(app, &entries, None, false, cx));
        }
    }

    if app.settings.source_enabled(Backend::GitHub) {
        page = page.child(ui::section(
            "GitHub projects",
            Some(format!("{} repositories", app.search_github_results.len())),
            None,
        ));
        if let Some(error) = &app.search_github_error {
            page = page.child(kelowa_ui::notice(error.clone(), kelowa_ui::Tone::Danger));
        }
        if app.search_github_loading {
            page = page.child(ui::loading("Searching GitHub projects"));
        }
        let mut repos = div().v_flex().gap_2().w_full();
        for repo in app.search_github_results.clone() {
            let full_name = repo.full_name.clone();
            repos = repos.child(
                div()
                    .id(format!("explore-github-{}", repo.full_name))
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .p(px(13.))
                    .rounded(px(11.))
                    .bg(kelowa_ui::theme::card_surface())
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .cursor_pointer()
                    .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.open_release(full_name.clone(), cx);
                    }))
                    .child(kelowa_ui::app_icon(
                        app.github_icons.get(&repo.full_name).cloned(),
                        &repo.name,
                        36.,
                    ))
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(repo.full_name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.))
                                    .text_color(color(kelowa_ui::TEXT_MUTED))
                                    .child(repo.description.clone()),
                            ),
                    )
                    .child(ui::icon(
                        IconName::ChevronRight,
                        16.,
                        color(kelowa_ui::TEXT_MUTED),
                    )),
            );
        }
        page = page.child(repos);
    }

    if !app.apt_results.is_empty() {
        page = page.child(ui::section(
            "System packages",
            Some("From the repositories on this computer".into()),
            None,
        ));
        let mut rows = div().v_flex().gap_2().w_full();
        for entry in app.apt_results.clone() {
            let installed = app.installed_for_entry(&entry).cloned();
            let entry_for_install = entry.clone();
            let action = if installed.is_some() {
                div()
                    .text_size(px(10.5))
                    .text_color(color(kelowa_ui::SUCCESS))
                    .child(ui::tr("Installed"))
                    .into_any_element()
            } else {
                ui::button(
                    format!("install-{}", entry.key),
                    "Install",
                    ButtonTone::Primary,
                )
                .on_click(cx.listener(move |app, _, _, cx| {
                    let item = entry_for_install.clone();
                    let detail = if item.backend == Backend::Pacman {
                        "Pacman will perform a full system upgrade as part of installation."
                    } else {
                        "The package manager may install dependencies."
                    };
                    app.ask_confirmation(
                        format!("Install {}?", item.name),
                        format!("{} · {}. {detail}", item.backend, item.package),
                        "Install",
                        ConfirmAction::Install(Box::new(item)),
                        cx,
                    );
                }))
                .into_any_element()
            };
            rows = rows.child(
                div()
                    .h_flex()
                    .gap_3()
                    .w_full()
                    .px(px(14.))
                    .py(px(10.))
                    .rounded(px(11.))
                    .bg(kelowa_ui::theme::card_surface())
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .child(
                        div()
                            .size(px(34.))
                            .flex_shrink_0()
                            .rounded(px(9.))
                            .bg(alpha(0xFFFFFF, 0.05))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon(
                                IconName::Package,
                                16.,
                                color(kelowa_ui::TEXT_MUTED),
                            )),
                    )
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(color(kelowa_ui::TEXT))
                                    .child(entry.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.))
                                    .text_color(color(kelowa_ui::TEXT_MUTED))
                                    .child(entry.summary.clone()),
                            ),
                    )
                    .child(ui::backend_tag(entry.backend))
                    .child(action),
            );
        }
        page = page.child(rows);
    }

    page = page
        .child(ui::section(ui::tr("Arch User Repository"), None, None))
        .child(
            ui::button("aur-search", "Search AUR", ButtonTone::Secondary).on_click(cx.listener(
                |app, _, _, cx| {
                    app.aur_status = Some("Searching AUR…".into());
                    app.services
                        .aur_search(app.search_query.clone(), app.search_generation);
                    cx.notify();
                },
            )),
        );
    if let Some(status) = &app.aur_status {
        page = page.child(div().child(status.clone()));
    }
    for package in &app.aur_results {
        let base = package.package_base.clone();
        if base != kelowa_core::util::safe_file_name(&base) {
            continue;
        }
        page = page.child(
            ui::panel()
                .p(px(12.))
                .gap_1()
                .child(format!("{} · {}", package.name, package.version))
                .child(package.description.clone())
                .child(ui::meta_row(
                    "Maintainer",
                    package
                        .maintainer
                        .clone()
                        .unwrap_or_else(|| "Orphaned".into()),
                ))
                .child(
                    ui::button(
                        format!("review-{}", package.name),
                        "Review build files",
                        ButtonTone::Secondary,
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if let Err(error) = app.services.open_url(format!(
                            "https://aur.archlinux.org/cgit/aur.git/tree/?h={base}"
                        )) {
                            app.push_toast(error.user_message(), false, cx);
                        }
                    })),
                ),
        );
    }
    page.into_any_element()
}

fn category_group(id: &str) -> &'static str {
    kelowa_core::category::parent(id).unwrap_or("Other")
}

fn category_group_label(group: &str, es: bool) -> &'static str {
    match (group, es) {
        ("Utility", true) => "Utilidades",
        ("Utility", false) => "Utilities",
        ("Game", true) => "Juegos",
        ("Game", false) => "Games",
        ("Network", true) => "Internet",
        ("Network", false) => "Internet",
        ("AudioVideo", true) => "Audio y video",
        ("AudioVideo", false) => "Audio & video",
        ("Music", true) => "Música",
        ("Music", false) => "Music",
        ("Player", true) => "Reproductores",
        ("Player", false) => "Players",
        ("Recorder", true) => "Grabación",
        ("Recorder", false) => "Recording",
        ("Video", true) => "Video",
        ("Video", false) => "Video",
        ("Midi", true) => "MIDI",
        ("Midi", false) => "MIDI",
        ("Audio", true) => "Audio",
        ("Audio", false) => "Audio",
        ("Math", true) => "Matemáticas",
        ("Math", false) => "Mathematics",
        ("Astronomy", true) => "Astronomía",
        ("Astronomy", false) => "Astronomy",
        ("Physics", true) => "Física",
        ("Physics", false) => "Physics",
        ("Database", true) => "Bases de datos",
        ("Database", false) => "Databases",
        ("Debugger", true) => "Depuración",
        ("Debugger", false) => "Debugging",
        ("RevisionControl", true) => "Control de versiones",
        ("RevisionControl", false) => "Version control",
        ("Building", true) => "Compilación",
        ("Building", false) => "Build tools",
        ("WordProcessor", true) => "Procesadores de texto",
        ("WordProcessor", false) => "Word processors",
        ("Spreadsheet", true) => "Hojas de cálculo",
        ("Spreadsheet", false) => "Spreadsheets",
        ("Presentation", true) => "Presentaciones",
        ("Presentation", false) => "Presentations",
        ("ProjectManagement", true) => "Gestión de proyectos",
        ("ProjectManagement", false) => "Project management",
        ("Publishing", true) => "Publicación",
        ("Publishing", false) => "Publishing",
        ("Office", true) => "Ofimática",
        ("Office", false) => "Office",
        ("Development", true) => "Desarrollo",
        ("Development", false) => "Development",
        ("Graphics", true) => "Gráficos",
        ("Graphics", false) => "Graphics",
        ("Education", true) => "Educación",
        ("Education", false) => "Education",
        ("Science", true) => "Ciencia",
        ("Science", false) => "Science",
        ("System", true) => "Sistema",
        ("System", false) => "System",
        ("Other", true) => "Otras",
        ("Other", false) => "Other",
        (_, true) => "Otros",
        (_, false) => "Other",
    }
}

fn category_display(id: &str, es: bool) -> String {
    known_category_translation(id, es)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let mut out = String::new();
            for (index, ch) in id.chars().enumerate() {
                if index > 0
                    && ch.is_uppercase()
                    && !id.chars().nth(index - 1).unwrap_or(' ').is_uppercase()
                {
                    out.push(' ');
                }
                out.push(ch);
            }
            out.replace("2 D", "2D").replace("I R C", "IRC")
        })
}

fn known_category_translation(id: &str, es: bool) -> Option<&'static str> {
    Some(match (id, es) {
        ("Utility", true) => "Utilidades",
        ("Utility", false) => "Utilities",
        ("ActionGame", true) => "Acción",
        ("ActionGame", false) => "Action",
        ("ArcadeGame", true) => "Arcade",
        ("ArcadeGame", false) => "Arcade",
        ("StrategyGame", true) => "Estrategia",
        ("StrategyGame", false) => "Strategy",
        ("Game", true) => "Juegos",
        ("Game", false) => "Games",
        ("AudioVideo", true) => "Audio y video",
        ("AudioVideo", false) => "Audio & video",
        ("Calculator", true) => "Calculadoras",
        ("Calculator", false) => "Calculators",
        ("Archiving", true) => "Compresión y archivos",
        ("Archiving", false) => "File archiving",
        ("Compression", true) => "Compresión",
        ("Compression", false) => "Compression",
        ("TextEditor", true) => "Editores de texto",
        ("TextEditor", false) => "Text editors",
        ("IDE", true) => "Entornos de desarrollo",
        ("IDE", false) => "Development environments",
        ("InstantMessaging", true) => "Mensajería instantánea",
        ("InstantMessaging", false) => "Instant messaging",
        ("Emulator", true) => "Emuladores",
        ("Emulator", false) => "Emulators",
        ("LogicGame", true) => "Puzles",
        ("LogicGame", false) => "Puzzle games",
        ("Simulation", true) => "Simulación",
        ("Simulation", false) => "Simulation",
        ("BoardGame", true) => "Juegos de mesa",
        ("BoardGame", false) => "Board games",
        ("AdventureGame", true) => "Aventura",
        ("AdventureGame", false) => "Adventure",
        ("RolePlaying", true) => "Juegos de rol",
        ("RolePlaying", false) => "Role playing",
        ("CardGame", true) => "Juegos de cartas",
        ("CardGame", false) => "Card games",
        ("WebBrowser", true) => "Navegadores",
        ("WebBrowser", false) => "Web browsers",
        ("Email", true) => "Correo electrónico",
        ("Email", false) => "Email",
        ("News", true) => "Noticias",
        ("News", false) => "News",
        ("Telephony", true) => "Telefonía",
        ("Telephony", false) => "Telephony",
        ("IRCClient", true) => "Clientes IRC",
        ("IRCClient", false) => "IRC clients",
        ("AudioVideoEditing", true) => "Edición de audio y video",
        ("AudioVideoEditing", false) => "Audio & video editing",
        _ => return None,
    })
}

fn category_icon(group: &str) -> IconName {
    match group {
        "Game" => IconName::Gamepad2,
        "Network" => IconName::Globe,
        "AudioVideo" => IconName::AudioLines,
        "Office" => IconName::FileText,
        "Development" => IconName::Code,
        "Graphics" => IconName::Palette,
        "Education" => IconName::GraduationCap,
        "Science" => IconName::FlaskConical,
        "System" => IconName::Settings,
        "Other" => IconName::Shapes,
        _ => IconName::Wrench,
    }
}

fn category_search_field(
    app: &KelowaApp,
    input: &Entity<InputState>,
    id: &'static str,
    cx: &mut Context<KelowaApp>,
) -> Div {
    let value = input.read(cx).value().to_string();
    let mut field = div()
        .h_flex()
        .h(px(38.))
        .min_w(px(250.))
        .flex_1()
        .gap(px(8.))
        .px(px(10.))
        .rounded(px(8.))
        .bg(kelowa_ui::theme::card_surface())
        .border_1()
        .border_color(kelowa_ui::theme::outline())
        .focus(|style| style.border_color(color(kelowa_ui::theme::accent(&app.settings.accent))))
        .child(ui::icon(
            IconName::Search,
            15.,
            color(kelowa_ui::TEXT_MUTED),
        ))
        .child(div().flex_1().min_w(px(0.)).child(Input::new(input)));
    if !value.is_empty() {
        let clear_input = input.clone();
        field = field.child(
            ui::icon_button(format!("{id}-clear"), IconName::X)
                .size(px(24.))
                .aria_label(ui::tr("Clear search"))
                .on_click(cx.listener(move |_, _, window, cx| {
                    clear_input.update(cx, |state, cx| state.set_value("", window, cx));
                })),
        );
    }
    field
}

fn entry_identity(entry: &AppEntry) -> String {
    entry
        .canonical_app_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .unwrap_or(&entry.app_id)
        .trim()
        .to_lowercase()
}

fn categories(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let spanish = app.settings.language == "es";
    let mut page = div().v_flex().gap(px(12.)).w_full().min_w(px(0.));
    if let Some(category) = app.category.clone() {
        let query = app.category_app_search.read(cx).value().to_lowercase();
        let label = category_group_label(&category, spanish);
        let view_key = format!(
            "{category:?}|{:?}|{:?}|{:?}|{}|{}|{}|{}|{}|{query}",
            app.category_source,
            app.category_subcategory,
            app.category_sort,
            app.category_generation,
            app.appimage_catalog_revision,
            app.settings.source_enabled(Backend::Flatpak),
            app.settings.source_enabled(Backend::AppImage),
            app.category_loading,
        );
        if app.category_view_key.as_deref() != Some(&view_key) {
            let mut entries = app.category_entries.clone();
            if app.category_source != CatalogSourceFilter::Flatpak {
                entries.extend(
                    app.appimage_catalog
                        .iter()
                        .filter(|entry| {
                            kelowa_core::category::groups(
                                entry.categories.iter().map(String::as_str),
                            )
                            .contains(&category.as_str())
                        })
                        .cloned(),
                );
            }
            let source_matches = |entry: &AppEntry| {
                (match app.category_source {
                    CatalogSourceFilter::All => true,
                    CatalogSourceFilter::Flatpak => entry.backend == Backend::Flatpak,
                    CatalogSourceFilter::AppImage => entry.backend == Backend::AppImage,
                }) && app.settings.source_enabled(entry.backend)
            };
            let mut subcategories: Vec<String> = entries
                .iter()
                .filter(|entry| source_matches(entry))
                .flat_map(|entry| entry.categories.iter())
                .filter(|id| {
                    kelowa_core::category::parent(id) == Some(category.as_str()) && *id != &category
                })
                .cloned()
                .collect();
            subcategories.sort();
            subcategories.dedup();
            let mut total_seen = std::collections::HashSet::new();
            let mut filtered_seen = std::collections::HashSet::new();
            entries.retain(|entry| {
                if !source_matches(entry) {
                    return false;
                }
                let identity = entry_identity(entry);
                total_seen.insert(identity.clone());
                let category_ok = app
                    .category_subcategory
                    .as_ref()
                    .is_none_or(|sub| entry.categories.iter().any(|id| id == sub));
                let query_ok = query.is_empty()
                    || entry.name.to_lowercase().contains(&query)
                    || entry.app_id.to_lowercase().contains(&query)
                    || entry.summary.to_lowercase().contains(&query)
                    || entry.description.to_lowercase().contains(&query);
                category_ok && query_ok && filtered_seen.insert(identity)
            });
            match app.category_sort {
                CategorySort::Name => entries.sort_by_cached_key(|entry| entry.name.to_lowercase()),
                CategorySort::RecentlyUpdated => entries
                    .sort_by_key(|entry| std::cmp::Reverse(entry.updated_at.unwrap_or_default())),
            }
            app.category_view_total = total_seen.len();
            app.category_view_subcategories = subcategories;
            app.category_view_entries = entries;
            app.category_view_key = Some(view_key);
        }
        let visible_count = app.category_view_entries.len();
        let category_total = app.category_view_total;
        let category_count_caption = if app.category_source == CatalogSourceFilter::AppImage
            && app.appimage_catalog_loading
            && app.appimage_catalog.is_empty()
        {
            ui::tr("Loading AppImage catalog")
        } else if app.category_subcategory.is_some() || !query.is_empty() {
            if spanish {
                format!("{visible_count} de {category_total} aplicaciones")
            } else {
                format!("{visible_count} of {category_total} applications")
            }
        } else if spanish {
            format!("{category_total} aplicaciones")
        } else {
            format!("{category_total} applications")
        };
        let subcategories = app.category_view_subcategories.clone();

        page = page.child(
            div()
                .h_flex()
                .items_center()
                .gap(px(12.))
                .child(ui::icon(
                    category_icon(&category),
                    26.,
                    color(kelowa_ui::TEXT_MUTED),
                ))
                .child(
                    div()
                        .v_flex()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(21.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(kelowa_ui::TEXT))
                                .child(label),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(category_count_caption),
                        ),
                ),
        );
        page = page.child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(category_search_field(
                    app,
                    &app.category_app_search,
                    "category-app-search",
                    cx,
                ))
                .child(
                    ui::button(
                        "category-source-all",
                        ui::tr("All sources"),
                        if app.category_source == CatalogSourceFilter::All {
                            ButtonTone::Secondary
                        } else {
                            ButtonTone::Ghost
                        },
                    )
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.category_source = CatalogSourceFilter::All;
                        cx.notify();
                    })),
                )
                .when(app.settings.source_enabled(Backend::Flatpak), |row| {
                    row.child(
                        ui::button(
                            "category-source-flatpak",
                            "Flathub",
                            if app.category_source == CatalogSourceFilter::Flatpak {
                                ButtonTone::Secondary
                            } else {
                                ButtonTone::Ghost
                            },
                        )
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.category_source = CatalogSourceFilter::Flatpak;
                            cx.notify();
                        })),
                    )
                })
                .when(app.settings.source_enabled(Backend::AppImage), |row| {
                    row.child(
                        ui::button(
                            "category-source-appimage",
                            "AppImage",
                            if app.category_source == CatalogSourceFilter::AppImage {
                                ButtonTone::Secondary
                            } else {
                                ButtonTone::Ghost
                            },
                        )
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.category_source = CatalogSourceFilter::AppImage;
                            cx.notify();
                        })),
                    )
                })
                .when(app.settings.source_enabled(Backend::GitHub), |row| {
                    row.child(
                        ui::button(
                            "category-source-github",
                            ui::tr("GitHub search"),
                            ButtonTone::Ghost,
                        )
                        .on_click(cx.listener(|app, _, window, cx| {
                            let query = app.category_app_search.read(cx).value().to_string();
                            app.github_query
                                .update(cx, |state, cx| state.set_value(query, window, cx));
                            app.navigate(Page::Github, window, cx);
                            app.run_github_search(cx);
                        })),
                    )
                })
                .child(
                    ui::button(
                        "category-sort",
                        format!("{}: {}", ui::tr("Sort"), app.category_sort.label(spanish)),
                        ButtonTone::Secondary,
                    )
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.category_sort = app.category_sort.next();
                        cx.notify();
                    })),
                )
                .child(
                    div()
                        .h_flex()
                        .gap(px(2.))
                        .p(px(2.))
                        .rounded(px(8.))
                        .bg(kelowa_ui::theme::card_surface())
                        .child(
                            div()
                                .rounded(px(6.))
                                .when(!app.settings.category_list_view, |tab| {
                                    tab.bg(alpha(
                                        kelowa_ui::theme::accent(&app.settings.accent),
                                        0.12,
                                    ))
                                })
                                .child(
                                    ui::icon_button("category-grid-view", IconName::LayoutGrid)
                                        .aria_label(ui::tr("Grid view"))
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.settings.category_list_view = false;
                                            app.persist(window, cx);
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .rounded(px(6.))
                                .when(app.settings.category_list_view, |tab| {
                                    tab.bg(alpha(
                                        kelowa_ui::theme::accent(&app.settings.accent),
                                        0.12,
                                    ))
                                })
                                .child(
                                    ui::icon_button("category-list-view", IconName::List)
                                        .aria_label(ui::tr("List view"))
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.settings.category_list_view = true;
                                            app.persist(window, cx);
                                            cx.notify();
                                        })),
                                ),
                        ),
                ),
        );
        if !subcategories.is_empty() {
            let mut filters = div().h_flex().flex_wrap().gap(px(6.));
            filters = filters.child(
                ui::button(
                    "category-sub-all",
                    ui::tr("All"),
                    if app.category_subcategory.is_none() {
                        ButtonTone::Secondary
                    } else {
                        ButtonTone::Ghost
                    },
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.category_subcategory = None;
                    cx.notify();
                })),
            );
            for sub in subcategories {
                let active = app.category_subcategory.as_deref() == Some(sub.as_str());
                let caption = category_display(&sub, spanish);
                filters = filters.child(
                    ui::button(
                        format!("category-sub-{sub}"),
                        caption,
                        if active {
                            ButtonTone::Secondary
                        } else {
                            ButtonTone::Ghost
                        },
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.category_subcategory = Some(sub.clone());
                        cx.notify();
                    })),
                );
            }
            page = page.child(filters);
        }
        if app.category_loading {
            page = page.child(ui::loading("Loading applications in this category"));
        } else if app.category_source == CatalogSourceFilter::AppImage
            && app.appimage_catalog_loading
            && app.appimage_catalog.is_empty()
        {
            page = page.child(ui::loading("Loading AppImage catalog"));
        } else if app.category_source == CatalogSourceFilter::AppImage
            && app.appimage_catalog_error.is_some()
            && app.appimage_catalog.is_empty()
        {
            page = page.child(kelowa_ui::empty_state(
                IconName::Image,
                ui::tr("AppImage catalog unavailable"),
                app.appimage_catalog_error.clone().unwrap_or_default(),
            ));
        } else if app.category_view_entries.is_empty() {
            page = page.child(kelowa_ui::empty_state(
                IconName::Search,
                ui::tr("No applications in this category"),
                if app.category_source == CatalogSourceFilter::AppImage {
                    ui::tr("No indexed AppImage entries have matching category metadata.")
                } else {
                    ui::tr("Try clearing the search or selecting another source.")
                },
            ));
        } else {
            page = page.child(category_result_grid(app, cx));
        }
        if let Some(error) = &app.category_error {
            page = page.child(kelowa_ui::notice(error.clone(), kelowa_ui::Tone::Danger));
        }
        return page.into_any_element();
    }

    let has_flatpak_categories = app.settings.source_enabled(Backend::Flatpak)
        && app.category_source != CatalogSourceFilter::AppImage
        && !app.catalog_categories.is_empty();
    let has_appimage_categories = app.settings.source_enabled(Backend::AppImage)
        && app.category_source != CatalogSourceFilter::Flatpak
        && !app.appimage_catalog.is_empty();
    if !has_flatpak_categories && !has_appimage_categories {
        if (app.category_source != CatalogSourceFilter::AppImage && app.catalog_loading.is_some())
            || (app.category_source != CatalogSourceFilter::Flatpak && app.appimage_catalog_loading)
        {
            return page
                .child(ui::loading("Loading application catalogs"))
                .into_any_element();
        }
        if app.category_source == CatalogSourceFilter::AppImage
            && let Some(error) = &app.appimage_catalog_error
        {
            return page
                .child(kelowa_ui::empty_state(
                    IconName::Image,
                    ui::tr("AppImage catalog unavailable"),
                    error.clone(),
                ))
                .child(
                    ui::button(
                        "retry-appimage-category-catalog",
                        ui::tr("Retry"),
                        ButtonTone::Secondary,
                    )
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.appimage_catalog_loading = true;
                        app.appimage_catalog_error = None;
                        app.services.load_appimage_catalog();
                        cx.notify();
                    })),
                )
                .into_any_element();
        }
        if app.category_source == CatalogSourceFilter::Flatpak
            && let Some(error) = &app.catalog_error
        {
            return page
                .child(kelowa_ui::notice(error.clone(), kelowa_ui::Tone::Danger))
                .into_any_element();
        }
        return page.child(kelowa_ui::empty_state(IconName::LayoutGrid, ui::tr("No categories yet"), ui::tr("Categories are derived from the Flathub AppStream catalog. They appear once the catalog has been downloaded."))).into_any_element();
    }
    let mut total_identities = if app.category_source == CatalogSourceFilter::AppImage {
        std::collections::HashSet::new()
    } else if app.settings.source_enabled(Backend::Flatpak) {
        app.catalog_identities.clone()
    } else {
        std::collections::HashSet::new()
    };
    if app.category_source != CatalogSourceFilter::Flatpak
        && app.settings.source_enabled(Backend::AppImage)
    {
        total_identities.extend(
            app.appimage_catalog
                .iter()
                .map(entry_identity)
                .filter(|identity| !identity.is_empty()),
        );
    }
    let category_catalog_count = total_identities.len();
    let category_count_caption =
        if app.category_source != CatalogSourceFilter::Flatpak && app.appimage_catalog_loading {
            if spanish {
                "Cargando catálogo AppImage…".to_owned()
            } else {
                "Loading AppImage catalog…".to_owned()
            }
        } else if app.category_source == CatalogSourceFilter::All
            && app.appimage_catalog_error.is_some()
        {
            if spanish {
                format!("{category_catalog_count} aplicaciones · AppImage no disponible")
            } else {
                format!("{category_catalog_count} apps · AppImage unavailable")
            }
        } else if app.category_source == CatalogSourceFilter::All
            && !app.appimage_catalog.is_empty()
            && app.settings.source_enabled(Backend::AppImage)
        {
            if spanish {
                format!("{category_catalog_count} aplicaciones disponibles")
            } else {
                format!("{category_catalog_count} applications available")
            }
        } else {
            format!(
                "{} {}",
                category_catalog_count,
                if spanish {
                    "aplicaciones disponibles"
                } else {
                    "applications available"
                }
            )
        };
    page = page.child(
        div()
            .h_flex()
            .flex_wrap()
            .items_center()
            .gap(px(9.))
            .child(category_search_field(
                app,
                &app.category_search,
                "category-search",
                cx,
            ))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(color(kelowa_ui::TEXT_MUTED))
                    .child(category_count_caption),
            )
            .child(
                ui::button(
                    "category-source-all",
                    ui::tr("All sources"),
                    if app.category_source == CatalogSourceFilter::All {
                        ButtonTone::Secondary
                    } else {
                        ButtonTone::Ghost
                    },
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.category_source = CatalogSourceFilter::All;
                    cx.notify();
                })),
            )
            .when(app.settings.source_enabled(Backend::Flatpak), |row| {
                row.child(
                    ui::button(
                        "category-source-flatpak",
                        "Flathub",
                        if app.category_source == CatalogSourceFilter::Flatpak {
                            ButtonTone::Secondary
                        } else {
                            ButtonTone::Ghost
                        },
                    )
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.category_source = CatalogSourceFilter::Flatpak;
                        cx.notify();
                    })),
                )
            })
            .when(app.settings.source_enabled(Backend::AppImage), |row| {
                row.child(
                    ui::button(
                        "category-source-appimage",
                        "AppImage",
                        if app.category_source == CatalogSourceFilter::AppImage {
                            ButtonTone::Secondary
                        } else {
                            ButtonTone::Ghost
                        },
                    )
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.category_source = CatalogSourceFilter::AppImage;
                        cx.notify();
                    })),
                )
            })
            .when(app.settings.source_enabled(Backend::GitHub), |row| {
                row.child(
                    ui::button(
                        "categories-github-search",
                        ui::tr("GitHub search"),
                        ButtonTone::Ghost,
                    )
                    .on_click(cx.listener(|app, _, window, cx| {
                        let query = app.category_search.read(cx).value().to_string();
                        app.github_query
                            .update(cx, |state, cx| state.set_value(query, window, cx));
                        app.navigate(Page::Github, window, cx);
                        app.run_github_search(cx);
                    })),
                )
            }),
    );
    let mut tiles = grid().gap(px(12.));
    let mut category_data: Vec<(String, String, usize)> = app
        .catalog_categories
        .iter()
        .filter(|(_id, _)| {
            app.settings.source_enabled(Backend::Flatpak)
                && app.category_source != CatalogSourceFilter::AppImage
        })
        .filter(|(id, _)| kelowa_core::category::parent(id).is_none_or(|parent| parent != id))
        .map(|(id, count)| (id.clone(), category_group(id).to_owned(), *count))
        .collect();

    let mut group_identities =
        std::collections::HashMap::<String, std::collections::HashSet<String>>::new();
    if app.settings.source_enabled(Backend::Flatpak)
        && app.category_source != CatalogSourceFilter::AppImage
    {
        for (group, identities) in &app.catalog_category_identities {
            group_identities
                .entry(group.clone())
                .or_default()
                .extend(identities.iter().cloned());
        }
    }
    let mut image_categories =
        std::collections::HashMap::<String, std::collections::HashSet<String>>::new();
    if app.settings.source_enabled(Backend::AppImage)
        && app.category_source != CatalogSourceFilter::Flatpak
    {
        for entry in &app.appimage_catalog {
            let identity = entry_identity(entry);
            if identity.is_empty() {
                continue;
            }
            for group in kelowa_core::category::groups(entry.categories.iter().map(String::as_str))
            {
                group_identities
                    .entry(group.to_owned())
                    .or_default()
                    .insert(identity.clone());
            }
            for id in &entry.categories {
                if kelowa_core::category::parent(id).is_some_and(|parent| parent != id) {
                    image_categories
                        .entry(id.clone())
                        .or_default()
                        .insert(identity.clone());
                }
            }
        }
    }
    for (id, identities) in image_categories {
        if let Some((_, _, count)) = category_data
            .iter_mut()
            .find(|(existing, _, _)| existing == &id)
        {
            *count = count.saturating_add(identities.len());
        } else {
            category_data.push((id.clone(), category_group(&id).to_owned(), identities.len()));
        }
    }
    for (group, identities) in &group_identities {
        category_data.push((group.clone(), group.clone(), identities.len()));
    }

    let mains = [
        "Utility",
        "Game",
        "Network",
        "AudioVideo",
        "Office",
        "Development",
        "Graphics",
        "Education",
        "Science",
        "System",
        "Other",
    ];
    let focus_accent = color(kelowa_ui::theme::accent(&app.settings.accent));
    for main in mains {
        let members: Vec<_> = category_data
            .iter()
            .filter(|(_, group, count)| *group == main && *count > 0)
            .collect();
        if members.is_empty() {
            continue;
        }
        let label = category_group_label(main, spanish);
        let query = app.category_search.read(cx).value().to_lowercase();
        if !query.is_empty()
            && !label.to_lowercase().contains(&query)
            && !members.iter().any(|(id, _, _)| {
                category_display(id, spanish)
                    .to_lowercase()
                    .contains(&query)
            })
        {
            continue;
        }
        let count: usize = members
            .iter()
            .find(|(id, _, _)| id == main)
            .map(|(_, _, count)| *count)
            .unwrap_or_else(|| members.iter().map(|(_, _, count)| count).sum());
        let category = main.to_owned();
        tiles = tiles.child(
            div()
                .id(format!("category-{main}"))
                .role(Role::Button)
                .tab_index(0)
                .h_flex()
                .items_center()
                .gap(px(12.))
                .w(px(248.))
                .h(px(86.))
                .flex_shrink_0()
                .p(px(16.))
                .rounded(px(11.))
                .bg(kelowa_ui::theme::card_surface())
                .border_1()
                .border_color(kelowa_ui::theme::outline())
                .cursor_pointer()
                .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                .active(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                .focus(|style| style.border_1().border_color(focus_accent))
                .on_click(cx.listener(move |app, _, window, cx| {
                    app.remember_navigation();
                    app.category = Some(category.clone());
                    app.category_entries.clear();
                    app.category_subcategory = None;
                    app.category_app_search
                        .update(cx, |state, cx| state.set_value("", window, cx));
                    app.category_loading = true;
                    app.category_error = None;
                    app.category_generation = app.services.next_generation();
                    app.services
                        .load_category(category.clone(), app.category_generation);
                    cx.notify();
                }))
                .child(
                    div()
                        .size(px(40.))
                        .flex_shrink_0()
                        .rounded(px(8.))
                        .bg(kelowa_ui::theme::card_hover_surface())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(ui::icon(
                            category_icon(main),
                            26.,
                            color(kelowa_ui::TEXT_MUTED),
                        )),
                )
                .child(
                    div()
                        .v_flex()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(5.))
                        .child(
                            div()
                                .w_full()
                                .truncate()
                                .text_size(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color(kelowa_ui::TEXT))
                                .child(label),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(format!(
                                    "{count} {}",
                                    if spanish {
                                        "aplicaciones"
                                    } else {
                                        "applications"
                                    }
                                )),
                        ),
                )
                .child(ui::icon(
                    IconName::ChevronRight,
                    15.,
                    color(kelowa_ui::TEXT_MUTED),
                )),
        );
    }
    page.child(tiles).into_any_element()
}

fn github(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    if !app.settings.source_enabled(Backend::GitHub) {
        return kelowa_ui::empty_state(
            IconName::Github,
            ui::tr("GitHub Releases is disabled"),
            ui::tr("Enable GitHub Releases in Sources to browse repositories."),
        )
        .into_any_element();
    }
    let mut page = div()
        .v_flex()
        .gap(px(18.))
        .w_full()
        .min_w(px(0.))
        .max_w(px(1080.));

    if let Some(error) = &app.github_error {
        page = page.child(kelowa_ui::notice(error.clone(), kelowa_ui::Tone::Danger));
    }

    if app.github_loading {
        page = page.child(ui::loading("Talking to the GitHub API"));
    }

    if let Some(release) = app.github_release.clone() {
        page = page.child(github_project_header(app, &release, cx));
        if let Some(repo) = app.github_repo.as_deref()
            && let Some(images) = app.github_screenshots.get(repo).cloned()
            && !images.is_empty()
        {
            page = page.child(app.screenshot_gallery("github-project-screenshots", &images, cx));
        } else if app
            .github_repo
            .as_ref()
            .is_some_and(|repo| app.github_screenshots_pending.contains(repo))
        {
            page = page.child(ui::loading("Loading project screenshots"));
        }
        page = page.child(
            div()
                .v_flex()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(ui::tr("Release version")),
                        )
                        .child(
                            ui::button(
                                "release-version-picker",
                                release.tag.clone(),
                                ButtonTone::Secondary,
                            )
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.release_versions_open = !app.release_versions_open;
                                cx.notify();
                            })),
                        ),
                )
                .when(app.release_versions_open, |menu| {
                    let choices = app.release_history.iter().map(|item| {
                        let selected = item.clone();
                        ui::button(
                            format!("release-{}", item.tag),
                            item.tag.clone(),
                            if item.tag == release.tag {
                                ButtonTone::Primary
                            } else {
                                ButtonTone::Ghost
                            },
                        )
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.github_release = Some(selected.clone());
                            app.github_release_expanded = false;
                            app.github_assets_expanded = false;
                            app.release_versions_open = false;
                            cx.notify();
                        }))
                    });
                    menu.child(
                        div()
                            .v_flex()
                            .gap_1()
                            .w_full()
                            .max_h(px(210.))
                            .overflow_y_scrollbar()
                            .p(px(8.))
                            .rounded(px(10.))
                            .border_1()
                            .border_color(kelowa_ui::theme::outline())
                            .children(choices),
                    )
                }),
        );
        page = page.child(release_card(app, release, cx));
        if let Some(markdown) = app
            .readmes
            .get(app.github_repo.as_deref().unwrap_or(""))
            .cloned()
            .filter(|markdown| !markdown.trim().is_empty())
        {
            page = page.child(github_readme_section(app, markdown, cx));
        } else if app
            .github_repo
            .as_ref()
            .is_some_and(|repo| app.readme_pending.contains(repo))
        {
            page = page.child(ui::loading("Loading project README"));
        }
    } else if let Some(repo) = app.github_repo.clone()
        && !app.github_loading
    {
        let placeholder = kelowa_core::model::Release {
            repo: repo.clone(),
            tag: String::new(),
            name: String::new(),
            body: String::new(),
            published_at: String::new(),
            html_url: format!("https://github.com/{repo}"),
            prerelease: false,
            assets: Vec::new(),
        };
        page = page.child(github_project_header(app, &placeholder, cx));
        if app.github_error.is_none() {
            page = page.child(div().text_size(px(12.)).text_color(color(kelowa_ui::TEXT_MUTED))
                .child(ui::tr("This project has no published release. You can still read its README and view screenshots.")));
        }
        if let Some(images) = app.github_screenshots.get(&repo).cloned()
            && !images.is_empty()
        {
            page = page.child(app.screenshot_gallery("github-project-screenshots", &images, cx));
        }
        if let Some(markdown) = app
            .readmes
            .get(&repo)
            .cloned()
            .filter(|markdown| !markdown.trim().is_empty())
        {
            page = page.child(github_readme_section(app, markdown, cx));
        }
    }

    if app.github_repo.is_none()
        && app.github_results.is_empty()
        && app.github_release.is_none()
        && !app.github_loading
    {
        page =
            page.child(ui::section(ui::tr("Project releases"), None, None))
                .child(
                    div().h_flex().gap_2().children(
                        [
                            ("FreeCAD", "FreeCAD/FreeCAD"),
                            ("KeePassXC", "keepassxreboot/keepassxc"),
                            ("PrusaSlicer", "prusa3d/PrusaSlicer"),
                        ]
                        .map(|(name, repo)| {
                            ui::button(repo, name, ButtonTone::Secondary).on_click(cx.listener(
                                move |app, _, _, cx| app.open_release(repo.to_string(), cx),
                            ))
                        }),
                    ),
                );
    } else if app.github_repo.is_none() && !app.github_results.is_empty() {
        page = page.child(ui::section(
            "Projects",
            Some(format!("{} results", app.github_results.len())),
            None,
        ));
        let mut rows = div().v_flex().gap_2().w_full();
        for repo in app.github_results.clone() {
            let full_name = repo.full_name.clone();
            rows = rows.child(
                div()
                    .id(format!("repo-{}", repo.full_name))
                    .h_flex()
                    .flex_wrap()
                    .gap_3()
                    .w_full()
                    .px(px(14.))
                    .py(px(11.))
                    .rounded(px(12.))
                    .bg(kelowa_ui::theme::card_surface())
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                    .child(
                        div()
                            .size(px(36.))
                            .flex_shrink_0()
                            .rounded(px(9.))
                            .bg(alpha(0xFFFFFF, 0.05))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon(IconName::Github, 17., color(kelowa_ui::TEXT))),
                    )
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(2.))
                            .child(
                                div()
                                    .h_flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(color(kelowa_ui::TEXT))
                                            .child(repo.full_name.clone()),
                                    )
                                    .when(repo.archived, |this| {
                                        this.child(ui::tag(
                                            "Archived",
                                            color(kelowa_ui::WARNING),
                                            alpha(kelowa_ui::WARNING, 0.12),
                                        ))
                                    }),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.))
                                    .text_color(color(kelowa_ui::TEXT_MUTED))
                                    .child(if repo.description.is_empty() {
                                        ui::tr("No description")
                                    } else {
                                        repo.description.clone()
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_3()
                            .flex_shrink_0()
                            .child(
                                div()
                                    .h_flex()
                                    .gap_1()
                                    .child(ui::icon(IconName::Star, 12., color(kelowa_ui::WARNING)))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(color(kelowa_ui::TEXT_MUTED))
                                            .child(repo.stars.to_string()),
                                    ),
                            )
                            .when(!repo.language.is_empty(), |this| {
                                this.child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(color(kelowa_ui::TEXT_MUTED))
                                        .child(repo.language.clone()),
                                )
                            })
                            .child(
                                ui::button(
                                    format!("release-{}", repo.full_name),
                                    "Releases",
                                    ButtonTone::Secondary,
                                )
                                .on_click(cx.listener(
                                    move |app, _, _, cx| app.open_release(full_name.clone(), cx),
                                )),
                            ),
                    ),
            );
        }
        page = page.child(rows);
    }
    page.into_any_element()
}

pub(crate) fn github_readme_section(
    app: &KelowaApp,
    markdown: String,
    cx: &mut Context<KelowaApp>,
) -> Div {
    let expandable = markdown.chars().count() > 900;
    let expanded = app.github_readme_expanded;
    let mut content = div()
        .w_full()
        .max_w(px(900.))
        .child(TextView::markdown("github-readme", markdown));
    if expandable && !expanded {
        content = content.max_h(px(420.)).overflow_hidden();
    }

    let mut section = ui::section("About this project", Some("README".into()), None).child(content);
    if expandable {
        section = section.child(
            ui::button(
                "github-readme-toggle",
                ui::tr(if expanded { "Show less" } else { "Read more" }),
                ButtonTone::Ghost,
            )
            .on_click(cx.listener(|app, _, _, cx| {
                app.github_readme_expanded = !app.github_readme_expanded;
                cx.notify();
            })),
        );
    }
    section
}

fn github_project_header(
    app: &mut KelowaApp,
    release: &kelowa_core::model::Release,
    cx: &mut Context<KelowaApp>,
) -> Div {
    let repo = app.github_selected_repo.clone();
    let name = repo.as_ref().map(|r| r.name.clone()).unwrap_or_else(|| {
        release
            .repo
            .rsplit('/')
            .next()
            .unwrap_or(&release.repo)
            .to_string()
    });
    let owner = release.repo.split('/').next().unwrap_or("").to_string();
    let description = repo
        .as_ref()
        .map(|r| r.description.clone())
        .unwrap_or_default();
    let stars = repo.as_ref().map(|r| r.stars);
    let license = repo.as_ref().map(|r| r.license.as_str()).unwrap_or("");
    let icon_tile = div()
        .size(px(86.))
        .flex_shrink_0()
        .rounded(px(14.))
        .overflow_hidden()
        .bg(kelowa_ui::theme::card_surface())
        .flex()
        .items_center()
        .justify_center();
    let icon_tile = if let Some(path) = app.github_icons.get(&release.repo).cloned() {
        icon_tile.child(img(path).size_full().object_fit(ObjectFit::Contain))
    } else {
        icon_tile.child(ui::icon(IconName::Github, 32., color(kelowa_ui::TEXT)))
    };
    let url = repo
        .as_ref()
        .map(|r| r.html_url.clone())
        .unwrap_or_else(|| format!("https://github.com/{}", release.repo));
    let mut actions = div().h_flex().flex_wrap().gap_2();
    let mut secondary = div().v_flex().gap_1().min_w(px(170.)).child(
        ui::button("github-project-page", "Project page", ButtonTone::Ghost).on_click(cx.listener(
            move |app, _, _, cx| {
                app.detail_menu_open = false;
                if let Err(error) = app.services.open_url(url.clone()) {
                    app.push_toast(error.user_message(), false, cx);
                }
            },
        )),
    );
    let repo_id = release.repo.clone();
    secondary = secondary.child(
        ui::button("github-copy-id", "Copy identifier", ButtonTone::Ghost).on_click(cx.listener(
            move |app, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(repo_id.clone()));
                app.detail_menu_open = false;
                cx.notify();
            },
        )),
    );
    let installed_status = app
        .installed_for_repo(
            &release.repo,
            app.github_selected_repo
                .as_ref()
                .map(|repo| repo.name.as_str())
                .or(Some(release.name.as_str())),
        )
        .cloned();
    let update_status = installed_status
        .as_ref()
        .and_then(|installed| {
            app.updates.iter().find(|update| {
                update.backend == installed.backend
                    && update.package == installed.package
                    && update.scope == installed.scope
            })
        })
        .cloned();
    if let Some(installed) = installed_status.clone() {
        let release_operation =
            app.operation
                .iter()
                .chain(app.operation_queue.iter())
                .find(|operation| {
                    !operation.finished
                        && operation
                            .key
                            .starts_with(&format!("release:{}:{}:", release.repo, release.tag))
                });
        let available_update = app
            .updates
            .iter()
            .find(|update| {
                update.backend == installed.backend
                    && update.package == installed.package
                    && update.scope == installed.scope
                    && matches!(
                        update.backend,
                        Backend::Flatpak | Backend::Apt | Backend::Dnf | Backend::Zypper
                    )
            })
            .cloned();
        let has_update = available_update.is_some();
        if let Some(operation) = release_operation {
            actions = actions.child(
                div()
                    .v_flex()
                    .gap_1()
                    .w(px(210.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(color(kelowa_ui::ACCENT))
                            .child(ui::tr("Updating")),
                    )
                    .child(kelowa_ui::progress_track(operation.fraction)),
            );
        } else if let Some(update) = available_update {
            actions = actions.child(
                ui::button("github-update-installed", "Update", ButtonTone::Primary).on_click(
                    cx.listener(move |app, _, _, cx| {
                        app.services.update_item(update.clone());
                        cx.notify();
                    }),
                ),
            );
        } else if release_operation.is_none()
            && installed.backend == Backend::AppImage
            && crate::services::github_version_is_newer(&release.tag, &installed.version)
            && let Some(asset) = preferred_install_asset(app, release)
        {
            let repo = release.repo.clone();
            let selected_release = release.clone();
            let asset_name = asset.name;
            let current_version = installed.version.clone();
            actions = actions.child(
                ui::button("github-update-installed", "Update", ButtonTone::Primary).on_click(
                    cx.listener(move |app, _, _, cx| {
                        app.ask_confirmation(
                            format!("Update {}?", repo.rsplit('/').next().unwrap_or(&repo)),
                            format!("GitHub: {repo}\nVersion: {current_version} → {}\nPackage: {asset_name}", selected_release.tag),
                            "Update",
                            ConfirmAction::ReleaseAsset {
                                repo: repo.clone(),
                                release: Box::new(selected_release.clone()),
                                name: asset_name.clone(),
                            },
                            cx,
                        );
                    }),
                ),
            );
        }
        let for_launch = installed.clone();
        if release_operation.is_none() {
            actions = actions.child(
                ui::button(
                    "github-open-installed",
                    "Open",
                    if has_update {
                        ButtonTone::Secondary
                    } else {
                        ButtonTone::Primary
                    },
                )
                .on_click(cx.listener(move |app, _, _, cx| app.launch_installed(&for_launch, cx))),
            );
        }
        if matches!(installed.backend, Backend::Flatpak | Backend::AppImage)
            || kelowa_backends::native::adapter(installed.backend).is_some()
        {
            secondary = secondary.child(
                ui::button("github-remove-installed", "Remove", ButtonTone::Danger).on_click(
                    cx.listener(move |app, _, _, cx| {
                        app.detail_menu_open = false;
                        app.confirm_remove(installed.clone(), cx)
                    }),
                ),
            );
        }
    } else if let Some(operation) =
        app.operation
            .iter()
            .chain(app.operation_queue.iter())
            .find(|operation| {
                !operation.finished
                    && operation
                        .key
                        .strip_prefix("release:")
                        .is_some_and(|key| key.starts_with(&format!("{}:", release.repo)))
            })
    {
        actions = actions.child(
            div()
                .v_flex()
                .gap_1()
                .w(px(210.))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(color(kelowa_ui::ACCENT))
                        .child(operation.message.clone()),
                )
                .child(kelowa_ui::progress_track(operation.fraction)),
        );
    } else if let Some(asset) = preferred_install_asset(app, release) {
        let repo = release.repo.clone();
        let selected_release = release.clone();
        let name = asset.name.clone();
        actions = actions.child(
            ui::button("github-auto-install", "Install", ButtonTone::Primary).on_click(
                cx.listener(move |app, _, _, cx| {
                    app.ask_confirmation(
                        format!("Install {name}?"),
                        format!(
                            "GitHub: {}\nVersion: {}\nPackage: {}",
                            repo, selected_release.tag, name
                        ),
                        "Install",
                        ConfirmAction::ReleaseAsset {
                            repo: repo.clone(),
                            release: Box::new(selected_release.clone()),
                            name: name.clone(),
                        },
                        cx,
                    );
                }),
            ),
        );
    }
    actions = actions.child(
        div()
            .v_flex()
            .items_end()
            .gap_1()
            .child(
                ui::icon_button_sized("github-more-actions", IconName::Ellipsis, 22.)
                    .aria_label(ui::tr("More actions"))
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.detail_menu_open = !app.detail_menu_open;
                        cx.notify();
                    })),
            )
            .when(app.detail_menu_open, |menu| {
                menu.child(
                    secondary
                        .p(px(6.))
                        .rounded(px(9.))
                        .bg(kelowa_ui::theme::overlay_surface())
                        .border_1()
                        .border_color(kelowa_ui::theme::outline()),
                )
            }),
    );
    let mut metrics = div()
        .h_flex()
        .flex_wrap()
        .gap_4()
        .py(px(18.))
        .border_b_1()
        .border_color(kelowa_ui::theme::outline())
        .child(ui::detail_metric("GitHub Releases".into(), "Source"));
    if let Some(asset) = preferred_install_asset(app, release).filter(|asset| asset.size > 0) {
        metrics = metrics.child(ui::detail_metric(human_bytes(asset.size), "Download size"));
    }
    if !license.trim().is_empty() {
        metrics = metrics.child(ui::detail_metric(license.to_string(), "License"));
    }
    if !release.tag.trim().is_empty() {
        metrics = metrics.child(ui::detail_metric(release.tag.clone(), "Version"));
    }
    if let Some(stars) = stars {
        metrics = metrics.child(ui::detail_metric(format_count(stars), "GitHub stars"));
    }
    let downloads: u64 = app
        .release_history
        .iter()
        .flat_map(|item| &item.assets)
        .map(|asset| asset.download_count)
        .sum();
    if downloads > 0 {
        metrics = metrics.child(ui::detail_metric(
            format_count(downloads),
            "Release downloads",
        ));
    }
    div()
        .v_flex()
        .w_full()
        .min_w(px(0.))
        .gap_3()
        .child(ui::detail_header(
            icon_tile.into_any_element(),
            name,
            owner,
            description,
            div()
                .h_flex()
                .gap_2()
                .child(ui::backend_tag(Backend::GitHub))
                .when_some(installed_status, |row, installed| {
                    row.child(ui::installed_tag()).child(ui::tag(
                        ui::installed_version(&installed.version),
                        color(kelowa_ui::TEXT_MUTED),
                        kelowa_ui::theme::card_surface(),
                    ))
                })
                .when_some(update_status, |row, update| {
                    row.child(ui::tag(
                        format!("{} · {}", ui::tr("Update available"), update.new_version),
                        color(kelowa_ui::ACCENT),
                        alpha(kelowa_ui::ACCENT, 0.12),
                    ))
                }),
            actions,
        ))
        .child(metrics)
}

fn preferred_install_asset(
    app: &KelowaApp,
    release: &kelowa_core::model::Release,
) -> Option<kelowa_core::model::Asset> {
    let mut assets: Vec<_> = release
        .assets
        .iter()
        .filter(|asset| !asset.incompatible_architecture(std::env::consts::ARCH))
        .filter(|asset| app.services.can_install_asset(asset.kind()))
        .cloned()
        .collect();
    assets.sort_by_key(|asset| match asset.kind() {
        kelowa_core::model::AssetKind::Deb => 0,
        kelowa_core::model::AssetKind::Rpm => 0,
        kelowa_core::model::AssetKind::AppImage => 1,
        _ => 2,
    });
    assets.into_iter().next()
}

fn release_card(
    app: &mut KelowaApp,
    release: kelowa_core::model::Release,
    cx: &mut Context<KelowaApp>,
) -> Div {
    let repo = release.repo.clone();
    let tag = release.tag.clone();
    let name = if release.name.is_empty() {
        release.tag.clone()
    } else {
        release.name.clone()
    };
    let published = if release.published_at.is_empty() {
        String::new()
    } else {
        release.published_at.chars().take(10).collect()
    };
    let body = release.body.clone();
    let body_expandable = body.chars().count() > 600;
    let body_expanded = app.github_release_expanded;
    let html_url = release.html_url.clone();
    let preferred_asset_name = preferred_install_asset(app, &release).map(|asset| asset.name);
    let mut card =
        div().v_flex().w_full().gap_3().child(
            div()
                .h_flex()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .v_flex()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(kelowa_ui::TEXT))
                                .child(name),
                        )
                        .child(
                            div()
                                .h_flex()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(color(kelowa_ui::TEXT_MUTED))
                                        .child(repo.clone()),
                                )
                                .child(ui::tag(
                                    tag.clone(),
                                    color(kelowa_ui::TEXT),
                                    kelowa_ui::theme::card_surface(),
                                ))
                                .when(release.prerelease, |this| {
                                    this.child(ui::tag(
                                        "Pre-release",
                                        color(kelowa_ui::WARNING),
                                        alpha(kelowa_ui::WARNING, 0.12),
                                    ))
                                })
                                .when(!published.is_empty(), |this| {
                                    this.child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(color(kelowa_ui::TEXT_MUTED))
                                            .child(published.clone()),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .gap_2()
                        .child(
                            ui::button("release-page", "Release page", ButtonTone::Secondary)
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    if let Err(error) = app.services.open_url(html_url.clone()) {
                                        app.push_toast(error.user_message(), false, cx);
                                    }
                                })),
                        )
                        .child(ui::icon_button("close-release", IconName::X).on_click(
                            cx.listener(|app, _, _, cx| {
                                app.github_release = None;
                                cx.notify();
                            }),
                        )),
                ),
        );

    if !body.is_empty() {
        let mut notes = div()
            .id(format!("release-notes-{tag}"))
            .w_full()
            .child(TextView::markdown(format!("release-notes-{tag}"), body));
        if body_expandable && !body_expanded {
            notes = notes.max_h(px(180.)).overflow_hidden();
        }
        card = card.child(notes);
        if body_expandable {
            card = card.child(
                ui::button(
                    "github-release-notes-toggle",
                    ui::tr(if body_expanded {
                        "Show less"
                    } else {
                        "Read more"
                    }),
                    ButtonTone::Ghost,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.github_release_expanded = !app.github_release_expanded;
                    cx.notify();
                })),
            );
        }
    }

    if release.assets.is_empty() {
        return card;
    }
    card = card.child(
        div()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(ui::tr("Files")),
    );
    let mut sorted_assets = release.assets.clone();
    sorted_assets.sort_by_key(|asset| {
        let compatible = !asset.incompatible_architecture(std::env::consts::ARCH);
        let installable = app.services.can_install_asset(asset.kind());
        if preferred_asset_name.as_deref() == Some(asset.name.as_str()) {
            0
        } else if compatible && installable {
            1
        } else if compatible {
            2
        } else {
            3
        }
    });
    let asset_count = sorted_assets.len();
    let visible_assets = if app.github_assets_expanded {
        asset_count
    } else {
        8
    };
    let mut assets = div().v_flex().gap_2().w_full();
    for asset in sorted_assets.into_iter().take(visible_assets) {
        let kind = asset.kind();
        let installable = app.services.can_install_asset(kind)
            && !asset.incompatible_architecture(std::env::consts::ARCH);
        let recommended = preferred_asset_name.as_deref() == Some(asset.name.as_str());
        let provenance = format!(
            "GitHub: {}\nVersion: {}\nSHA-256: {}",
            repo,
            release.tag,
            asset.sha256.as_deref().unwrap_or("Not published")
        );
        let asset_name = asset.name.clone();
        let repo_for_install = repo.clone();
        let release_for_install = release.clone();
        let hash_published = asset.sha256.is_some();
        let other_architecture = asset.incompatible_architecture(std::env::consts::ARCH);
        let asset_record = app.downloads.iter().find(|record| record.url == asset.url);
        let installed_for_asset = asset_record
            .and_then(|record| {
                app.installed
                    .iter()
                    .find(|item| item.app_id == record.app_id)
                    .or_else(|| {
                        app.system_packages
                            .iter()
                            .find(|item| item.package == record.app_id)
                    })
            })
            .cloned();
        let asset_installed = installable
            && asset_record.is_some_and(|record| record.status == "installed")
            && installed_for_asset.is_some();
        let asset_downloaded = !installable
            && asset_record.is_some_and(|record| {
                record.status == "downloaded" && std::path::Path::new(&record.path).is_file()
            });
        let asset_row = div()
            .h_flex()
            .gap_3()
            .w_full()
            .px(px(12.))
            .py(px(9.))
            .rounded(px(10.))
            .border_b_1()
            .border_color(kelowa_ui::theme::outline())
            .child(ui::icon(
                IconName::FileText,
                15.,
                color(kelowa_ui::TEXT_MUTED),
            ))
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(1.))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color(kelowa_ui::TEXT))
                            .child(asset.name.clone()),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(color(kelowa_ui::TEXT_MUTED))
                                    .child(human_bytes(asset.size)),
                            )
                            .child(ui::tag(
                                kind.label(),
                                color(kelowa_ui::TEXT_MUTED),
                                kelowa_ui::theme::card_surface(),
                            ))
                            .when(hash_published, |this| {
                                this.child(ui::tag(
                                    ui::tr("SHA-256 published"),
                                    color(kelowa_ui::TEXT_MUTED),
                                    kelowa_ui::theme::card_surface(),
                                ))
                            })
                            .when(other_architecture, |this| {
                                this.child(ui::tag(
                                    ui::tr("Other architecture"),
                                    color(kelowa_ui::WARNING),
                                    alpha(kelowa_ui::WARNING, 0.12),
                                ))
                            }),
                    ),
            );
        let asset_row = asset_row
            .when(recommended, |row| {
                row.child(ui::tag(
                    ui::tr("Recommended"),
                    color(kelowa_ui::ACCENT),
                    alpha(kelowa_ui::ACCENT, 0.12),
                ))
            })
            .child(
                ui::button(
                    format!("asset-{}", asset.name),
                    if asset_installed {
                        "Open"
                    } else if asset_downloaded {
                        "Downloaded"
                    } else if installable {
                        "Install"
                    } else {
                        "Download"
                    },
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(move |app, _, _, cx| {
                    if asset_installed {
                        if let Some(installed) = &installed_for_asset {
                            app.launch_installed(installed, cx);
                        }
                        return;
                    }
                    if asset_downloaded {
                        return;
                    }
                    let repo = repo_for_install.clone();
                    let release = release_for_install.clone();
                    let name = asset_name.clone();
                    let action = if installable { "Install" } else { "Download" };
                    app.ask_confirmation(
                        format!("{action} {name}?"),
                        provenance.clone(),
                        action,
                        ConfirmAction::ReleaseAsset {
                            repo,
                            release: Box::new(release),
                            name,
                        },
                        cx,
                    );
                })),
            );
        assets = assets.child(asset_row);
    }
    card.child(assets).when(asset_count > 8, |section| {
        section.child(
            ui::button(
                "github-assets-toggle",
                if app.github_assets_expanded {
                    "Show less"
                } else {
                    "View all files"
                },
                ButtonTone::Ghost,
            )
            .on_click(cx.listener(|app, _, _, cx| {
                app.github_assets_expanded = !app.github_assets_expanded;
                cx.notify();
            })),
        )
    })
}

fn sources(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let mut page = div().v_flex().gap(px(18.)).w_full().min_w(px(0.));

    if let Some(system) = app.system.clone() {
        let system_name = if !system.pretty_name.is_empty() {
            system.pretty_name.clone()
        } else if !system.distro_name.is_empty() {
            system.distro_name.clone()
        } else {
            ui::tr("Linux system")
        };
        page = page.child(
            div()
                .v_flex()
                .gap_3()
                .p(px(16.))
                .rounded(px(14.))
                .bg(kelowa_ui::theme::card_surface())
                .border_1()
                .border_color(kelowa_ui::theme::outline())
                .child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(kelowa_ui::TEXT))
                                .child(system_name),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .gap_6()
                        .flex_wrap()
                        .when(!system.kernel.is_empty(), |row| {
                            row.child(ui::meta_row(ui::tr("Kernel"), system.kernel.clone()))
                        })
                        .when(!system.session.is_empty() && system.session != "unknown", |row| {
                            row.child(ui::meta_row(ui::tr("Session"), system.session.clone()))
                        })
                        .when(!system.version_id.is_empty(), |row| row.child(ui::meta_row(ui::tr("Distribution version"), system.version_id.clone())))
                        .child(ui::meta_row(ui::tr("Architecture"), system.architecture.clone()))
                        .when(!system.desktop.is_empty() && system.desktop != "unknown", |row| {
                            row.child(ui::meta_row(ui::tr("Desktop"), system.desktop.clone()))
                        })
                        .child(ui::meta_row(
                            ui::tr("Authorization"),
                            ui::tr(if system.polkit_agent { "Polkit agent detected" } else { "No Polkit agent detected" }),
                        )),
                )
                .when(!system.polkit_agent, |this| {
                    this.child(kelowa_ui::notice(
                        ui::tr("No Polkit authentication agent was found in this session. Installing system packages needs an agent such as polkit-gnome or a desktop that provides one."),
                        kelowa_ui::Tone::Warning,
                    ))
                }),
        );
    } else {
        page = page.child(ui::loading(ui::tr(
            "Detecting this system and its package sources",
        )));
    }

    let mut available_cards = div().v_flex().gap_2().w_full();
    let mut unavailable_cards = div().v_flex().gap_2().w_full();
    let mut unavailable_count = 0usize;
    let backends = app
        .system
        .as_ref()
        .map(|system| system.backends.clone())
        .unwrap_or_default();
    for status in backends {
        let backend = status.backend;
        let enabled = app.settings.source_enabled(backend);
        let managed = matches!(
            backend,
            Backend::Flatpak
                | Backend::Apt
                | Backend::Pacman
                | Backend::Dnf
                | Backend::Zypper
                | Backend::AppImage
                | Backend::GitHub
        );
        let card = div()
            .h_flex()
            .flex_wrap()
            .gap_3()
            .w_full()
            .p(px(14.))
            .rounded(px(12.))
            .bg(kelowa_ui::theme::card_surface())
            .border_1()
            .border_color(kelowa_ui::theme::outline())
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(2.))
                    .child(
                        div()
                            .h_flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(color(kelowa_ui::TEXT))
                                    .child(backend.label()),
                            )
                            .when(!managed, |this| {
                                this.child(ui::tag(
                                    if backend == Backend::Aur {
                                        "Search only"
                                    } else {
                                        "Detection only"
                                    },
                                    color(kelowa_ui::TEXT_MUTED),
                                    alpha(0xFFFFFF, 0.05),
                                ))
                            }),
                    )
                    .when_some(status.version.clone(), |info, version| {
                        info.child(
                            div()
                                .truncate()
                                .text_size(px(11.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(version),
                        )
                    })
                    .when(!status.available, |info| {
                        info.child(
                            div()
                                .truncate()
                                .text_size(px(11.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(ui::tr(&status.detail)),
                        )
                    })
                    .child(
                        div()
                            .truncate()
                            .text_size(px(10.5))
                            .text_color(alpha(kelowa_ui::TEXT_MUTED, 0.7))
                            .child(backend.description()),
                    ),
            )
            .child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .gap_2()
                    .when(!managed && status.available, |this| {
                        this.child(
                            div()
                                .text_size(px(10.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(ui::tr(if backend == Backend::Aur {
                                    "Search and inspect PKGBUILDs from global search."
                                } else {
                                    "Detection is available; package management is not implemented."
                                })),
                        )
                    })
                    .when(managed && status.available, |row| {
                        row.child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(color(kelowa_ui::TEXT_MUTED))
                                        .child(ui::tr(if enabled {
                                            "Enabled"
                                        } else {
                                            "Disabled"
                                        })),
                                )
                                .child(ui::switch(
                                    format!("source-{}", backend.id()),
                                    enabled && status.available,
                                    cx.listener(move |app, _, window, cx| {
                                        let current = app.settings.source_enabled(backend);
                                        app.settings.set_source_enabled(backend, !current);
                                        app.persist(window, cx);
                                        if !current {
                                            match backend {
                                                Backend::Flatpak => {
                                                    app.flathub_trending_loading = true;
                                                    app.flathub_trending_error = None;
                                                    app.catalog_loading = Some(ui::tr(
                                                        "Loading application metadata",
                                                    ));
                                                    app.catalog_error = None;
                                                    app.services.refresh_catalog();
                                                }
                                                Backend::GitHub => {
                                                    app.github_monthly_trending_loading = true;
                                                    app.github_monthly_trending_error = None;
                                                    app.github_trending_loading = true;
                                                    app.github_trending_error = None;
                                                }
                                                Backend::AppImage => {
                                                    app.appimage_catalog_loading = true;
                                                    app.appimage_catalog_error = None;
                                                }
                                                _ => {}
                                            }
                                            app.services.load_discover_trending();
                                        }
                                        app.services.refresh_state_now();
                                    }),
                                )),
                        )
                    }),
            );
        if status.available {
            available_cards = available_cards.child(card);
        } else {
            unavailable_count += 1;
            unavailable_cards = unavailable_cards.child(card);
        }
    }
    page = page.child(ui::section(
        "Package sources",
        Some(ui::tr("Detected on this computer")),
        Some(
            ui::button(
                "refresh-sources",
                "Refresh detection and metadata",
                ButtonTone::Secondary,
            )
            .on_click(cx.listener(|app, _, _, cx| {
                app.services.refresh_sources();
                cx.notify();
            }))
            .into_any_element(),
        ),
    ));
    if app.system.is_some() {
        page = page
            .child(ui::section(
                ui::tr("Available on this system"),
                Some(ui::tr("Detected from installed tools")),
                None,
            ))
            .child(available_cards);
        if unavailable_count > 0 {
            page = page
                .child(ui::section(
                    ui::tr("Other supported sources"),
                    Some(ui::tr(
                        "Install the listed requirements, then refresh detection.",
                    )),
                    None,
                ))
                .child(unavailable_cards);
        }
    }

    if !app.remotes.is_empty() {
        page = page.child(ui::section(
            "Flatpak remotes",
            Some(format!("{} configured", app.remotes.len())),
            None,
        ));
        let mut rows = div().v_flex().gap_2().w_full();
        for remote in app.remotes.clone() {
            rows = rows.child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .gap_3()
                    .w_full()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(alpha(0xFFFFFF, 0.03))
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .child(ui::icon(
                        IconName::Network,
                        15.,
                        color(kelowa_ui::TEXT_MUTED),
                    ))
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .text_size(px(12.))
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
                                    .truncate()
                                    .text_size(px(10.5))
                                    .text_color(color(kelowa_ui::TEXT_MUTED))
                                    .child(remote.url.clone()),
                            ),
                    )
                    .child(ui::segment(
                        format!("choose-{}", remote.name),
                        "Use catalog",
                        app.settings.flathub_remote == remote.name,
                        cx.listener({
                            let name = remote.name.clone();
                            move |app, _, window, cx| {
                                app.settings.flathub_remote = name.clone();
                                app.persist(window, cx);
                                app.services.refresh_catalog();
                            }
                        }),
                    ))
                    .child(ui::tag(
                        remote.options.clone(),
                        color(kelowa_ui::TEXT_MUTED),
                        alpha(0xFFFFFF, 0.05),
                    )),
            );
        }
        page = page.child(rows);
    }

    page.into_any_element()
}

fn settings(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let mut page = div().v_flex().gap(px(18.)).w_full().min_w(px(0.));
    page = page.child(
        ui::panel()
            .p(px(10.))
            .h_flex()
            .gap_2()
            .child(ui::segment(
                "settings-general",
                ui::tr("General"),
                !app.settings_appearance,
                cx.listener(|app, _, _, cx| {
                    app.settings_appearance = false;
                    cx.notify();
                }),
            ))
            .child(ui::segment(
                "settings-appearance",
                ui::tr("Appearance"),
                app.settings_appearance,
                cx.listener(|app, _, _, cx| {
                    app.settings_appearance = true;
                    cx.notify();
                }),
            )),
    );

    if app.settings_appearance {
        // Appearance -------------------------------------------------------
        let mut appearance = ui::panel().p(px(16.)).gap(px(2.));
        appearance = appearance.child(div().h_flex().flex_wrap().gap_3().pb(px(18.)).children(
            [ThemeChoice::System, ThemeChoice::Dark, ThemeChoice::Light].map(|choice| {
                let light = choice == ThemeChoice::Light;
                let selected = app.settings.theme == choice;
                let background = if light { 0xF7F7F9 } else { 0x101114 };
                let surface = if light { 0xE4E5EA } else { 0x24262C };
                let label = match choice {
                    ThemeChoice::System => "System",
                    ThemeChoice::Dark => "Dark",
                    ThemeChoice::Light => "Light",
                };
                div()
                    .id(format!("theme-{}", choice.id()))
                    .v_flex()
                    .w(px(180.))
                    .gap_2()
                    .cursor_pointer()
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.settings.theme = choice;
                        app.persist(window, cx);
                    }))
                    .child(
                        div()
                            .h_flex()
                            .h(px(110.))
                            .w_full()
                            .overflow_hidden()
                            .rounded(px(10.))
                            .border_2()
                            .border_color(if selected {
                                color(kelowa_ui::ACCENT)
                            } else {
                                alpha(0xFFFFFF, 0.12)
                            })
                            .bg(rgb(background))
                            .child(
                                div()
                                    .v_flex()
                                    .w(px(42.))
                                    .h_full()
                                    .p(px(7.))
                                    .gap_2()
                                    .bg(rgb(surface))
                                    .children((0..4).map(|i| {
                                        div().w_full().h(px(5.)).rounded_full().bg(if i == 0 {
                                            color(kelowa_ui::ACCENT)
                                        } else {
                                            rgb(if light { 0xB8BBC4 } else { 0x525660 }).into()
                                        })
                                    })),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .flex_1()
                                    .p(px(10.))
                                    .gap_2()
                                    .when(choice == ThemeChoice::System, |v| v.bg(rgb(0xF0F1F4)))
                                    .child(
                                        div().w(px(54.)).h(px(6.)).rounded_full().bg(rgb(0x92959F)),
                                    )
                                    .child(div().h_flex().gap_1().children((0..3).map(|i| {
                                        div().size(px(30.)).rounded(px(5.)).bg(if i == 0 {
                                            color(kelowa_ui::ACCENT)
                                        } else {
                                            rgb(surface).into()
                                        })
                                    })))
                                    .child(
                                        div().w_full().h(px(13.)).rounded(px(4.)).bg(rgb(surface)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .justify_between()
                            .text_size(px(13.))
                            .child(label)
                            .when(selected, |v| {
                                v.child(ui::icon(IconName::Check, 14., color(kelowa_ui::ACCENT)))
                            }),
                    )
            }),
        ));
        appearance = appearance.child(ui::divider());
        let accents: [(&str, u32); 6] = [
            ("Ember", 0xFF4D24),
            ("Violet", 0x8B5CF6),
            ("Ocean", 0x3B82F6),
            ("Mint", 0x10B981),
            ("Amber", 0xF59E0B),
            ("Rose", 0xF43F5E),
        ];
        let current_accent = kelowa_ui::theme::accent(&app.settings.accent);
        appearance = appearance.child(ui::setting_row(
            "Accent color",
            "Used for actions, selection and progress.",
            div().h_flex().gap_2().children(accents.map(|(name, hex)| {
                let selected = current_accent == hex;
                div()
                    .id(format!("accent-{hex}"))
                    .size(px(24.))
                    .rounded_full()
                    .bg(rgb(hex))
                    .cursor_pointer()
                    .when(selected, |this| {
                        this.border_2().border_color(color(kelowa_ui::TEXT))
                    })
                    .when(!selected, |this| {
                        this.border_1().border_color(kelowa_ui::theme::outline())
                    })
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.settings.accent = format!("#{hex:06X}");
                        let _ = name;
                        app.accent_picker.update(cx, |state, cx| {
                            state.set_value(rgb(hex), window, cx);
                        });
                        app.persist(window, cx);
                    }))
            })),
        ));
        appearance = appearance.child(ui::divider()).child(ui::setting_row(
            "Custom accent color",
            "Pick any color. It is saved as a hex value.",
            ColorSelect::new(&app.accent_picker)
                .w(px(176.))
                .accessibility_label("Custom accent color"),
        ));
        appearance = appearance.child(ui::divider());
        appearance = appearance.child(ui::setting_row(
            "Density",
            "Comfortable gives cards and pages more room.",
            div()
                .h_flex()
                .gap_1()
                .child(ui::segment(
                    "density-comfortable",
                    "Comfortable",
                    app.settings.density == Density::Comfortable,
                    cx.listener(|app, _, window, cx| {
                        app.settings.density = Density::Comfortable;
                        app.persist(window, cx);
                    }),
                ))
                .child(ui::segment(
                    "density-compact",
                    "Compact",
                    app.settings.density == Density::Compact,
                    cx.listener(|app, _, window, cx| {
                        app.settings.density = Density::Compact;
                        app.persist(window, cx);
                    }),
                )),
        ));
        appearance = appearance.child(ui::divider());
        appearance = appearance.child(ui::setting_row(
            "Animations",
            "Spring transitions for the sidebar and short fades for panels.",
            ui::switch(
                "toggle-animations",
                app.settings.animations,
                cx.listener(|app, _, window, cx| {
                    app.settings.animations = !app.settings.animations;
                    app.persist(window, cx);
                }),
            ),
        ));
        appearance = appearance.child(ui::divider());
        appearance = appearance.child(ui::setting_row(
            "Frosted glass",
            if app.capabilities.blur {
                "Compositor blur is visible when background opacity is below 100%."
            } else {
                "Unavailable: this desktop does not expose a supported background blur protocol."
            },
            if app.capabilities.blur {
                ui::switch(
                    "toggle-blur",
                    app.settings.blur,
                    cx.listener(|app, _, window, cx| {
                        app.settings.blur = !app.settings.blur;
                        app.persist(window, cx);
                    }),
                )
                .into_any_element()
            } else {
                ui::tag(
                    "Unavailable",
                    color(kelowa_ui::TEXT_MUTED),
                    color(kelowa_ui::SURFACE),
                )
                .into_any_element()
            },
        ));
        let opacity = app.settings.window_opacity;
        let slider = div().h_flex().gap_2().child(format!("{opacity}%")).child(
            gpui_kit::component::slider::Slider::new(&app.opacity_slider)
                .w(px(104.))
                .accessibility_label("Window opacity"),
        );
        appearance = appearance.child(ui::divider()).child(ui::setting_row(
            "Window opacity",
            "Adjust the window background from 0% to 100%. Text and controls stay readable.",
            slider,
        ));
        appearance = appearance.child(ui::divider()).child(ui::setting_row(
            "Restore default appearance",
            "Reset colors, density, sidebar and window effects.",
            ui::button(
                "reset-appearance",
                "Restore defaults",
                ButtonTone::Secondary,
            )
            .on_click(cx.listener(|app, _, window, cx| {
                app.settings.restore_appearance();
                app.sidebar_collapsed = app.settings.sidebar_collapsed;
                app.opacity_slider
                    .update(cx, |slider, cx| slider.set_value(100., window, cx));
                let accent = kelowa_ui::theme::accent(&app.settings.accent);
                app.accent_picker.update(cx, |state, cx| {
                    state.set_value(rgb(accent), window, cx);
                });
                app.persist(window, cx);
            })),
        ));
        page = page.child(appearance);
        return page.into_any_element();
    }

    page = page.child(ui::section("General", None, None));
    page = page.child(
        ui::panel().p(px(16.)).child(ui::setting_row(
            "Language",
            "Change the interface language immediately.",
            div()
                .h_flex()
                .gap_1()
                .child(ui::segment(
                    "language-en",
                    "English",
                    app.settings.language == "en",
                    cx.listener(|app, _, window, cx| {
                        app.settings.language = "en".into();
                        app.persist(window, cx);
                        app.search_input.update(cx, |input, cx| {
                            input.set_placeholder("Search apps, packages and GitHub", window, cx)
                        });
                        app.category_search.update(cx, |input, cx| {
                            input.set_placeholder("Search categories...", window, cx)
                        });
                        app.category_app_search.update(cx, |input, cx| {
                            input.set_placeholder("Search applications...", window, cx)
                        });
                    }),
                ))
                .child(ui::segment(
                    "language-es",
                    "Español",
                    app.settings.language == "es",
                    cx.listener(|app, _, window, cx| {
                        app.settings.language = "es".into();
                        app.persist(window, cx);
                        app.search_input.update(cx, |input, cx| {
                            input.set_placeholder("Buscar apps, paquetes y GitHub", window, cx)
                        });
                        app.category_search.update(cx, |input, cx| {
                            input.set_placeholder("Buscar categorías...", window, cx)
                        });
                        app.category_app_search.update(cx, |input, cx| {
                            input.set_placeholder("Buscar aplicaciones...", window, cx)
                        });
                    }),
                )),
        )),
    );

    // Behavior ---------------------------------------------------------
    page = page.child(ui::section("Behavior", None, None));
    let mut behavior = ui::panel().p(px(16.)).gap(px(2.));
    behavior = behavior.child(ui::setting_row(
        "Collapse the sidebar",
        "Keep every icon and show its label on hover.",
        ui::switch(
            "toggle-sidebar",
            app.sidebar_collapsed,
            cx.listener(|app, _, window, cx| {
                app.sidebar_collapsed = !app.sidebar_collapsed;
                app.settings.sidebar_collapsed = app.sidebar_collapsed;
                app.persist(window, cx);
            }),
        ),
    ));
    behavior = behavior.child(ui::divider());
    behavior = behavior.child(ui::setting_row(
        "Show pre-releases",
        "Include GitHub releases marked as pre-release when matching updates.",
        ui::switch(
            "toggle-prereleases",
            app.settings.show_prereleases,
            cx.listener(|app, _, window, cx| {
                app.settings.show_prereleases = !app.settings.show_prereleases;
                app.persist(window, cx);
            }),
        ),
    ));
    behavior = behavior.child(ui::divider());
    behavior = behavior.child(ui::setting_row(
        "Catalog refresh",
        "How often the Flathub AppStream metadata is checked.",
        div()
            .h_flex()
            .gap_1()
            .children([6u64, 12, 24, 72].map(|hours| {
                ui::segment(
                    format!("refresh-{hours}"),
                    format!("{hours} h"),
                    app.settings.catalog_refresh_hours == hours,
                    cx.listener(move |app, _, window, cx| {
                        app.settings.catalog_refresh_hours = hours;
                        app.persist(window, cx);
                    }),
                )
            })),
    ));
    page = page.child(behavior);

    // Data -------------------------------------------------------------
    page = page.child(ui::section("Data", None, None));
    let data = ui::panel().p(px(16.)).gap_2().child(
        div()
            .h_flex()
            .gap_2()
            .pt(px(6.))
            .child(
                ui::button("refresh-catalog", "Refresh catalog", ButtonTone::Secondary).on_click(
                    cx.listener(|app, _, _, cx| {
                        app.services.refresh_catalog();
                        app.push_toast("Catalog refresh started", true, cx);
                    }),
                ),
            )
            .when(!app.downloads.is_empty(), |row| {
                row.child(
                    ui::button("clear-history", "Delete all downloads", ButtonTone::Ghost)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.confirm_delete_downloads(cx);
                        })),
                )
            }),
    );
    page = page.child(data);

    page.into_any_element()
}

fn about(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let spanish = app.settings.language == "es";
    let repo = "https://github.com/antwny/kelowa".to_string();
    let youtube = "https://www.youtube.com/@antwny".to_string();
    let paypal = "https://www.paypal.com/donate/?business=antwnyab@gmail.com&no_recurring=0&currency_code=USD".to_string();
    let mut page = div()
        .v_flex()
        .items_center()
        .gap(px(20.))
        .w_full()
        .min_w(px(0.))
        .max_w(px(620.));
    page = page.child(
        svg()
            .data(include_bytes!("../../../docs/kelowa.svg"))
            .text_color(color(kelowa_ui::ACCENT))
            .size(px(96.)),
    );
    page = page.child(
        div()
            .v_flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(px(30.))
                    .font_weight(FontWeight::BOLD)
                    .child("Kelowa"),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(color(kelowa_ui::TEXT_MUTED))
                    .child(ui::tr(
                        "Discover, install and manage Linux apps in one place.",
                    )),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(color(kelowa_ui::TEXT_MUTED))
                    .child(format!(
                        "{} {}",
                        if spanish { "Versión" } else { "Version" },
                        env!("CARGO_PKG_VERSION")
                    )),
            ),
    );
    page = page.child(
        ui::panel()
            .w_full()
            .p(px(18.))
            .gap_3()
            .child(ui::meta_row(
                if spanish {
                    "Desarrollador"
                } else {
                    "Developer"
                },
                "Antwny",
            ))
            .child(ui::meta_row(
                if spanish { "Licencia" } else { "License" },
                "GNU GPL v3.0 o posterior",
            )),
    );
    page = page.child(
        ui::panel()
            .w_full()
            .p(px(18.))
            .gap_3()
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if spanish {
                        "Actualizaciones"
                    } else {
                        "Software updates"
                    }),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(color(kelowa_ui::TEXT_MUTED))
                    .child(if spanish {
                        "Descarga la última versión estable de GitHub y verifica su SHA-256 antes de reemplazar Kelowa."
                    } else {
                        "Download the latest stable GitHub release and verify its SHA-256 before replacing Kelowa."
                    }),
            )
            .child(div().h_flex().flex_wrap().items_center().gap_3().child(
                ui::button(
                    "about-update-kelowa",
                    if spanish {
                        "Buscar actualizaciones"
                    } else {
                        "Check for updates"
                    },
                    ButtonTone::Primary,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.about_update_status = Some((
                        if app.settings.language == "es" {
                            "Buscando la última versión estable…".into()
                        } else {
                            "Checking for the latest stable version…".into()
                        },
                        true,
                    ));
                    app.services.check_kelowa_updates();
                    cx.notify();
                })),
            )
            .when_some(app.self_update_available.as_ref(), |panel, version| panel.child(
                ui::button(
                    "about-install-kelowa-update",
                    if spanish { format!("Instalar v{version}") } else { format!("Install v{version}") },
                    ButtonTone::Primary,
                ).on_click(cx.listener(|app, _, _, cx| {
                    app.self_update_dismissed = true;
                    app.services.update_kelowa();
                    cx.notify();
                })),
            ))
            .when_some(app.about_update_status.as_ref(), |panel, (message, ok)| {
                panel.child(
                    div()
                        .h_flex()
                        .gap_2()
                        .items_center()
                        .p(px(7.))
                        .rounded(px(9.))
                        .bg(kelowa_ui::theme::card_surface())
                        .border_1()
                        .border_color(kelowa_ui::theme::outline())
                        .child(ui::icon(
                            if *ok { IconName::Check } else { IconName::Info },
                            15.,
                            color(kelowa_ui::TEXT_MUTED),
                        ))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(message.clone()),
                        ),
                )
            }))
            .when(app.restart_update_ready, |panel| panel.child(ui::button(
                "restart-kelowa-update",
                if spanish { "Reiniciar Kelowa" } else { "Restart Kelowa" },
                ButtonTone::Primary,
            ).on_click(cx.listener(|_, _, _, cx| {
                #[cfg(unix)]
                if let Ok(executable) = std::env::current_exe() {
                    let pid = std::process::id().to_string();
                    let executable = executable.to_string_lossy().into_owned();
                    let _ = std::process::Command::new("sh")
                        .args(["-c", "while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; exec \"$2\"", "kelowa-restart", &pid, &executable])
                        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
                        .spawn();
                    cx.quit();
                }
            })))),
    );
    let open_github = repo.clone();
    let open_youtube = youtube.clone();
    let open_paypal = paypal.clone();
    page = page.child(
        div()
            .h_flex()
            .flex_wrap()
            .justify_center()
            .gap_2()
            .child(
                ui::button("about-repository", "GitHub", ButtonTone::Secondary).on_click(
                    cx.listener(move |app, _, _, cx| {
                        if let Err(error) = app.services.open_url(open_github.clone()) {
                            app.push_toast(error.user_message(), false, cx);
                        }
                    }),
                ),
            )
            .child(
                ui::button("about-youtube", "YouTube", ButtonTone::Secondary).on_click(
                    cx.listener(move |app, _, _, cx| {
                        if let Err(error) = app.services.open_url(open_youtube.clone()) {
                            app.push_toast(error.user_message(), false, cx);
                        }
                    }),
                ),
            )
            .child(
                ui::button(
                    "about-paypal",
                    if spanish {
                        "Donar con PayPal"
                    } else {
                        "Donate with PayPal"
                    },
                    ButtonTone::Primary,
                )
                .on_click(cx.listener(move |app, _, _, cx| {
                    if let Err(error) = app.services.open_url(open_paypal.clone()) {
                        app.push_toast(error.user_message(), false, cx);
                    }
                })),
            ),
    );
    div()
        .w_full()
        .flex()
        .justify_center()
        .child(page)
        .into_any_element()
}

#[cfg(test)]
mod featured_category_tests {
    use super::localize_featured_category;

    #[test]
    fn appstream_categories_have_spanish_labels() {
        assert_eq!(localize_featured_category("Office", true), "Oficina");
        assert_eq!(localize_featured_category("Network", true), "Internet");
        assert_eq!(
            localize_featured_category("AudioVideo", true),
            "Audio y vídeo"
        );
        assert_eq!(
            localize_featured_category("InstantMessaging", true),
            "Mensajería"
        );
        assert_eq!(localize_featured_category("Office", false), "Office");
    }
}
