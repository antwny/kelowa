//! The nine pages of the store.
//!
//! Every page renders from state that came from a real backend. Loading and
//! empty states are explicit; no placeholder catalog is ever shown.

mod downloads_view;
mod installed;
mod sources_view;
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
use kelowa_core::util::human_bytes;

use crate::app::{
    CatalogSourceFilter, CategorySort, ConfirmAction, DiscoverCarousel, DiscoverCollection,
    KelowaApp, ListSort, Page, density_padding, format_count,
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
    if app.page == Page::Discover {
        app.discover_content_width =
            (app.content_area_width(f32::from(window.viewport_size().width)) - 20.)
                .min(1500. - padding * 2.)
                .max(300.);
    }
    let content = match app.page {
        Page::Discover => discover(app, cx),
        Page::Explore => explore(app, cx),
        Page::Categories => categories(app, cx),
        Page::Installed => installed(app, cx),
        Page::Updates => updates(app, cx),
        Page::Github => github(app, cx),
        Page::Sources => sources_view::sources(app, cx),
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
    let content_width = if carousel.is_some() {
        app.discover_content_width
    } else {
        (f32::from(app.page_scroll.bounds().size.width).min(1500.)
            - density_padding(&app.settings) * 2.)
            .max(300.)
    };
    let columns = if content_width >= 960. {
        4.
    } else if content_width >= 850. {
        3.
    } else if content_width >= 560. {
        2.
    } else {
        1.
    };
    let card_width = ((content_width - 12. * (columns - 1.)) / columns).max(228.);
    let vertical_columns = if content_width >= 960. {
        5.
    } else if content_width >= 820. {
        4.
    } else if content_width >= 600. {
        3.
    } else if content_width >= 400. {
        2.
    } else {
        1.
    };
    let vertical_width = (content_width - 12. * (vertical_columns - 1.)) / vertical_columns;
    let mut grid = if carousel.is_some() {
        div()
            .h_flex()
            .gap(px(12.))
            .w_full()
            .min_w(px(0.))
            .pb(px(4.))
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
                        .child(
                            operation
                                .fraction
                                .map(|value| {
                                    format!(
                                        "{} · {:.0}%",
                                        localized(
                                            app.settings.language == "es",
                                            "Installing",
                                            "Instalando",
                                            "Instalando"
                                        ),
                                        value * 100.
                                    )
                                })
                                .unwrap_or_else(|| {
                                    localized(
                                        app.settings.language == "es",
                                        "Preparing installation…",
                                        "Preparando instalación…",
                                        "Preparando instalação…",
                                    )
                                    .to_owned()
                                }),
                        ),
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
            let label = if ui::is_pt_br() {
                format!("Na fila · #{}", position + 1)
            } else if app.settings.language == "es" {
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
                    ButtonTone::Secondary,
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
                carousel.is_none() && app.settings.category_list_view,
                card_width,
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
                if carousel.is_some() {
                    vertical_width
                } else {
                    ui::CARD_WIDTH
                },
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
                .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
                .on_hover(cx.listener(move |app, hovered: &bool, _, cx| {
                    app.set_discover_carousel_hovered(key, *hovered, cx);
                })),
        )
    } else {
        grid
    }
}

fn carousel_controls(
    app: &KelowaApp,
    key: DiscoverCarousel,
    title: &str,
    cx: &mut Context<KelowaApp>,
) -> Div {
    let previous_label = format!("{}: {}", ui::tr("Previous"), title);
    let next_label = format!("{}: {}", ui::tr("Next"), title);
    let scroll = app.discover_carousel_scroll(key);
    let has_previous = scroll.offset().x < px(-1.);
    let has_next = scroll.offset().x > -scroll.max_offset().x + px(1.);
    let previous_key = key;
    let next_key = key;
    div()
        .h_flex()
        .gap_1()
        .items_center()
        .when(has_previous, |row| {
            row.child(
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
        })
        .when(has_next, |row| {
            row.child(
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
        })
}

fn carousel_section(
    app: &KelowaApp,
    title: &str,
    key: DiscoverCarousel,
    cx: &mut Context<KelowaApp>,
) -> Div {
    let visible_cards = if app.discover_content_width >= 960. {
        4
    } else if app.discover_content_width >= 850. {
        3
    } else if app.discover_content_width >= 560. {
        2
    } else {
        1
    };
    let show_all = app.discover_carousel_count(key) > visible_cards;
    let section_title = ui::tr(title);
    let mut controls = div().h_flex().items_center().gap_2();
    if show_all {
        let collection_title = section_title.clone();
        controls = controls.child(
            ui::button(
                format!("discover-all-{key:?}"),
                "View all",
                ButtonTone::Ghost,
            )
            .on_click(cx.listener(move |app, _, window, cx| {
                let entries = discover_collection_entries(app, key);
                app.set_page(Page::Explore, cx);
                app.discover_collection = Some(DiscoverCollection {
                    title: collection_title.clone(),
                    entries: std::sync::Arc::new(entries),
                    sort: None,
                    visible: 48,
                });
                app.discover_collection_search
                    .update(cx, |input, cx| input.set_value("", window, cx));
                cx.notify();
            })),
        );
    }
    if app.discover_carousel_count(key) > 1 {
        controls = controls.child(carousel_controls(app, key, &section_title, cx));
    }
    ui::discover_section(section_title, None, Some(controls.into_any_element())).mt(px(6.))
}

fn discover_collection_entries(app: &KelowaApp, key: DiscoverCarousel) -> Vec<AppEntry> {
    let featured: std::collections::HashSet<_> = app
        .featured_apps
        .iter()
        .map(|entry| entry.app_id.as_str())
        .collect();
    let flathub_ids: std::collections::HashSet<&str> = app
        .catalog_recent
        .iter()
        .map(|entry| entry.app_id.as_str())
        .chain(
            app.flathub_trending
                .iter()
                .map(|item| item.entry.app_id.as_str()),
        )
        .chain(
            app.flathub_popular
                .iter()
                .map(|item| item.entry.app_id.as_str()),
        )
        .collect();
    let listed_on_flathub = |entry: &AppEntry| {
        entry
            .canonical_app_id
            .as_deref()
            .is_some_and(|id| flathub_ids.contains(id))
    };
    match key {
        DiscoverCarousel::Essential => app
            .flathub_popular
            .iter()
            .filter(|item| !featured.contains(item.entry.app_id.as_str()))
            .map(|item| item.entry.clone())
            .collect(),
        DiscoverCarousel::Trending => app
            .flathub_trending
            .iter()
            .filter(|item| !featured.contains(item.entry.app_id.as_str()))
            .map(|item| item.entry.clone())
            .collect(),
        DiscoverCarousel::RecentlyUpdated => app.catalog_recent.clone(),
        DiscoverCarousel::AppImagePopular => {
            let mut entries: Vec<_> = app
                .appimage_catalog
                .iter()
                .filter(|entry| !listed_on_flathub(entry))
                .cloned()
                .collect();
            entries.sort_by_cached_key(|entry| std::cmp::Reverse(entry.stars.unwrap_or_default()));
            entries
        }
        DiscoverCarousel::AppImageRecent => {
            let mut popular: Vec<_> = app
                .appimage_catalog
                .iter()
                .filter(|entry| !listed_on_flathub(entry))
                .collect();
            popular.sort_by_cached_key(|entry| std::cmp::Reverse(entry.stars.unwrap_or_default()));
            let popular_keys: std::collections::HashSet<_> = popular
                .into_iter()
                .take(24)
                .map(|entry| entry.key.as_str())
                .collect();
            let mut entries: Vec<_> = app
                .appimage_catalog
                .iter()
                .filter(|entry| {
                    entry.updated_at.is_some()
                        && !listed_on_flathub(entry)
                        && !popular_keys.contains(entry.key.as_str())
                })
                .cloned()
                .collect();
            entries.sort_by_key(|entry| std::cmp::Reverse(entry.updated_at.unwrap_or_default()));
            entries
        }
        _ => Vec::new(),
    }
}

fn catalog_status(app: &KelowaApp) -> Option<Div> {
    if !app.settings.source_enabled(Backend::Flatpak) {
        return None;
    }
    if let Some(message) = &app.catalog_error {
        return Some(kelowa_ui::notice(
            if ui::is_pt_br() {
                format!("Não foi possível atualizar o catálogo do Flathub: {message}")
            } else if app.settings.language == "es" {
                format!("No se pudo actualizar el catálogo de Flathub: {message}")
            } else {
                format!("The Flathub catalog could not be refreshed: {message}")
            },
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
    let content_width = app.discover_content_width;
    let columns = if content_width >= 960. {
        4.
    } else if content_width >= 850. {
        3.
    } else if content_width >= 560. {
        2.
    } else {
        1.
    };
    let card_width = ((content_width - 12. * (columns - 1.)) / columns).max(228.);
    let mut row = div()
        .h_flex()
        .gap(px(12.))
        .w_full()
        .min_w(px(0.))
        .pb(px(4.));
    for trending in repositories {
        let repo = trending.repo.full_name.clone();
        let repo_for_click = repo.clone();
        let stars = format!(
            "★ +{} / {}",
            format_count(trending.stars_in_period),
            ui::tr(period)
        );
        let stars_label = if period == "week" {
            ui::tr("Stars gained this week")
        } else {
            ui::tr("Stars gained this month")
        };
        let owner = repo
            .split_once('/')
            .map(|(owner, _)| owner)
            .unwrap_or(&repo);
        row = row.child(
            div()
                .id(format!("discover-project-{period}-{repo}"))
                .role(Role::Button)
                .tab_index(0)
                .v_flex()
                .justify_between()
                .gap_2()
                .w(px(card_width))
                .h(px(140.))
                .flex_shrink_0()
                .p(px(13.))
                .rounded(px(10.))
                .border_1()
                .border_color(kelowa_ui::theme::outline())
                .bg(kelowa_ui::theme::card_surface())
                .cursor_pointer()
                .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                .focus(|style| style.border_color(color(kelowa_ui::ACCENT)))
                .on_click(
                    cx.listener(move |app, _, _, cx| app.open_release(repo_for_click.clone(), cx)),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .min_w(px(0.))
                        .child(if let Some(icon) = app.github_icons.get(&repo).cloned() {
                            kelowa_ui::app_icon(Some(icon), &trending.repo.name, 38.)
                        } else {
                            div()
                                .size(px(38.))
                                .flex_shrink_0()
                                .rounded(px(8.))
                                .bg(kelowa_ui::theme::card_hover_surface())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(ui::icon(
                                    IconName::Github,
                                    21.,
                                    color(kelowa_ui::TEXT_MUTED),
                                ))
                                .into_any_element()
                        })
                        .child(
                            div()
                                .v_flex()
                                .min_w(px(0.))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(color(kelowa_ui::TEXT))
                                        .child(trending.repo.name.clone()),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(10.))
                                        .text_color(color(kelowa_ui::TEXT_MUTED))
                                        .child(owner.to_string()),
                                ),
                        ),
                )
                .when(!trending.repo.description.is_empty(), |card| {
                    card.child(
                        div()
                            .line_clamp(2)
                            .text_size(px(10.5))
                            .line_height(px(16.))
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child(trending.repo.description.clone()),
                    )
                })
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .min_w(px(0.))
                                .truncate()
                                .text_size(px(10.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(trending.repo.language.clone()),
                        )
                        .child(
                            div()
                                .id(format!("discover-stars-{period}-{repo}"))
                                .aria_label(stars_label)
                                .text_size(px(10.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(stars),
                        ),
                ),
        );
    }
    div().w_full().min_w(px(0.)).child(
        row.id(format!("discover-github-{period}-carousel"))
            .track_scroll(app.discover_carousel_scroll(carousel))
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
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
    let mut page = div()
        .v_flex()
        .gap(px(12.))
        .w(px(app.discover_content_width))
        .min_w(px(0.));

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
                                .child(localized(spanish, "Set up Flathub to install these apps", "Prepara Flathub para instalar estas apps", "Configure o Flathub para instalar estes aplicativos")),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .line_height(px(17.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(if flatpak_unavailable {
                                    localized(spanish, "Kelowa will install Flatpak with your system package manager and add Flathub for your user. Your system will ask for authentication if needed.", "Kelowa instalará Flatpak con el gestor de paquetes del sistema y añadirá Flathub para tu usuario. El sistema solicitará autenticación si hace falta.", "O Kelowa instalará o Flatpak com o gerenciador de pacotes do sistema e adicionará o Flathub para seu usuário. O sistema solicitará autenticação se necessário.")
                                } else { localized(spanish, "Flatpak is already installed. Kelowa will add Flathub for your user; this step does not need administrator access.", "Flatpak ya está instalado. Kelowa añadirá Flathub para tu usuario; este paso no necesita permisos de administrador.", "O Flatpak já está instalado. O Kelowa adicionará o Flathub para seu usuário. Esta etapa dispensa permissões de administrador.") }),
                        )
                        .when(interrupted_setup.is_some(), |column| {
                            let in_transaction = interrupted_setup == Some(true);
                            column.child(
                                div()
                                    .text_size(px(11.5))
                                    .line_height(px(17.))
                                    .text_color(color(kelowa_ui::WARNING))
                                    .child(match (spanish, in_transaction, repair) {
                                        (_, true, Some(command)) if ui::is_pt_br() => format!("A configuração anterior foi interrompida enquanto o gerenciador de pacotes estava em execução. Se algo falhar, execute `{command}` antes de tentar novamente."),
                                        (_, true, None) if ui::is_pt_br() => "A configuração anterior foi interrompida enquanto o gerenciador de pacotes estava em execução. Verifique o estado do sistema antes de tentar novamente.".to_string(),
                                        (_, false, _) if ui::is_pt_br() => "A configuração anterior não foi concluída. Você pode tentar novamente.".to_string(),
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
                    if busy { localized(spanish, "Setting up…", "Preparando…", "Configurando…") } else { localized(spanish, "Set up Flathub", "Configurar Flathub", "Configurar Flathub") },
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

    if app.settings.source_enabled(Backend::Flatpak) && !app.featured_apps.is_empty() {
        page = page.child(featured_showcase(app, cx));
    } else if app.flathub_trending_loading && app.settings.source_enabled(Backend::Flatpak) {
        page = page.child(ui::loading(localized(
            app.settings.language == "es",
            "Preparing featured apps",
            "Preparando destacadas",
            "Preparando aplicativos em destaque",
        )));

        page = page.child(ui::loading_cards(app.settings.animations));
    }

    if (app.settings.source_enabled(Backend::Flatpak) && !app.catalog_categories.is_empty())
        || (app.settings.source_enabled(Backend::AppImage) && !app.appimage_catalog.is_empty())
    {
        page = page.child(discover_categories(app, cx));
    }

    if app.settings.source_enabled(Backend::Flatpak) && !app.flathub_popular.is_empty() {
        let featured_ids: std::collections::HashSet<_> = app
            .featured_apps
            .iter()
            .map(|entry| entry.app_id.as_str())
            .collect();
        let entries: Vec<_> = app
            .flathub_popular
            .iter()
            .filter(|item| !featured_ids.contains(item.entry.app_id.as_str()))
            .map(|item| item.entry.clone())
            .collect();
        if !entries.is_empty() {
            page = page.child(carousel_section(
                app,
                &ui::tr("Popular on Flathub"),
                DiscoverCarousel::Essential,
                cx,
            ));
            page = page.child(card_grid(
                app,
                &entries,
                Some(DiscoverCarousel::Essential),
                false,
                cx,
            ));
        }
    }

    if app.settings.source_enabled(Backend::Flatpak)
        && (app.flathub_trending_loading
            || app.flathub_trending_error.is_some()
            || app.discover_carousel_count(DiscoverCarousel::Trending) > 0)
    {
        page = page.child(carousel_section(
            app,
            localized(
                app.settings.language == "es",
                "Trending on Flathub",
                "Tendencias en Flathub",
                "Em alta no Flathub",
            ),
            DiscoverCarousel::Trending,
            cx,
        ));
        if app.flathub_trending_loading && app.flathub_trending.is_empty() {
            page = page.child(ui::loading(localized(
                app.settings.language == "es",
                "Loading Flathub trends",
                "Consultando tendencias de Flathub",
                "Carregando tendências do Flathub",
            )));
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
                true,
                cx,
            ));
        } else if let Some(error) = &app.flathub_trending_error {
            page = page.child(kelowa_ui::notice(error.clone(), kelowa_ui::Tone::Warning));
        }
    }

    if app.settings.source_enabled(Backend::Flatpak) && !app.catalog_recent.is_empty() {
        page = page.child(carousel_section(
            app,
            &ui::tr("Recently updated"),
            DiscoverCarousel::RecentlyUpdated,
            cx,
        ));
        let entries = app.catalog_recent.clone();
        page = page.child(card_grid(
            app,
            &entries,
            Some(DiscoverCarousel::RecentlyUpdated),
            true,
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
            .filter(|entry| entry.updated_at.is_some() && !listed_on_flathub(entry))
            .collect();
        recent_refs
            .sort_by_cached_key(|entry| std::cmp::Reverse(entry.updated_at.unwrap_or_default()));
        let recent: Vec<AppEntry> = recent_refs
            .into_iter()
            .filter(|entry| !popular_keys.contains(entry.key.as_str()))
            .take(24)
            .cloned()
            .collect();

        if app.appimage_catalog_partial {
            page = page.child(kelowa_ui::notice(
                localized(app.settings.language == "es", "The AppImage catalog includes cached or partial results. Refresh the source to retry.", "El catálogo AppImage incluye resultados almacenados o parciales. Actualiza la fuente para reintentar.", "O catálogo AppImage inclui resultados em cache ou parciais. Atualize a fonte para tentar novamente."),

                kelowa_ui::Tone::Neutral,
            ));
        }

        if app.appimage_catalog_loading && popular.is_empty() {
            page = page.child(ui::loading(localized(
                app.settings.language == "es",
                "Loading AppImage catalog",
                "Cargando catálogo AppImage",
                "Carregando catálogo AppImage",
            )));
        } else if !popular.is_empty() {
            page = page.child(carousel_section(
                app,
                &ui::tr("Explore AppImage"),
                DiscoverCarousel::AppImagePopular,
                cx,
            ));
            page = page.child(card_grid(
                app,
                &popular,
                Some(DiscoverCarousel::AppImagePopular),
                true,
                cx,
            ));
        } else if let Some(error) = &app.appimage_catalog_error {
            page = page.child(kelowa_ui::notice(
                if ui::is_pt_br() {
                    format!("Catálogo AppImage indisponível: {error}")
                } else if app.settings.language == "es" {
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
                localized(
                    app.settings.language == "es",
                    "Recently updated AppImages",
                    "AppImages actualizadas recientemente",
                    "AppImages atualizados recentemente",
                ),
                DiscoverCarousel::AppImageRecent,
                cx,
            ));
            page = page.child(card_grid(
                app,
                &recent,
                Some(DiscoverCarousel::AppImageRecent),
                true,
                cx,
            ));
        }
    }

    if app.settings.source_enabled(Backend::GitHub) {
        let monthly = app.discover_github_monthly;
        let carousel = if monthly {
            DiscoverCarousel::GitHubMonthly
        } else {
            DiscoverCarousel::GitHub
        };
        let (repositories, loading, error, period) = if monthly {
            (
                &app.github_monthly_trending,
                app.github_monthly_trending_loading,
                &app.github_monthly_trending_error,
                "month",
            )
        } else {
            (
                &app.github_trending,
                app.github_trending_loading,
                &app.github_trending_error,
                "week",
            )
        };
        let controls = div()
            .h_flex()
            .items_center()
            .gap_2()
            .child(ui::segment(
                "github-week",
                "This week",
                !monthly,
                cx.listener(|app, _, _, cx| {
                    app.discover_github_monthly = false;
                    cx.notify();
                }),
            ))
            .child(ui::segment(
                "github-month",
                "This month",
                monthly,
                cx.listener(|app, _, _, cx| {
                    app.discover_github_monthly = true;
                    cx.notify();
                }),
            ))
            .when(repositories.len() > 1, |row| {
                row.child(carousel_controls(app, carousel, "GitHub", cx))
            });
        page = page.child(
            ui::discover_section(
                ui::tr("Trending on GitHub"),
                None,
                Some(controls.into_any_element()),
            )
            .mt(px(8.)),
        );
        if loading && repositories.is_empty() {
            page = page.child(ui::loading(ui::tr("Loading GitHub trends")));
        } else if !repositories.is_empty() {
            page = page.child(github_trending_cards(
                app,
                repositories,
                carousel,
                period,
                cx,
            ));
        } else if let Some(error) = error {
            page = page.child(kelowa_ui::notice(error.clone(), kelowa_ui::Tone::Warning));
        }
    }

    page.into_any_element()
}

fn discover_categories(app: &KelowaApp, cx: &mut Context<KelowaApp>) -> Div {
    let spanish = app.settings.language == "es";
    let content_width = app.discover_content_width;
    let available: Vec<_> = [
        "Utility",
        "Game",
        "Development",
        "Network",
        "Graphics",
        "AudioVideo",
        "Office",
        "System",
    ]
    .into_iter()
    .filter(|group| {
        let flatpak_has_group = app.settings.source_enabled(Backend::Flatpak)
            && app
                .catalog_categories
                .iter()
                .any(|(id, count)| *count > 0 && category_group(id) == *group);
        let appimage_has_group = app.settings.source_enabled(Backend::AppImage)
            && app.appimage_catalog.iter().any(|entry| {
                kelowa_core::category::groups(entry.categories.iter().map(String::as_str))
                    .contains(group)
            });
        flatpak_has_group || appimage_has_group
    })
    .collect();
    let max_columns = if content_width >= 900. {
        8
    } else if content_width >= 700. {
        6
    } else if content_width >= 520. {
        4
    } else {
        2
    };
    let columns = available.len().min(max_columns).max(1) as f32;
    let category_width = (content_width - 8. * (columns - 1.)) / columns;
    let mut row = div().h_flex().flex_wrap().gap_2().w_full();
    for group in available {
        let id = group.to_string();
        let keyboard_id = id.clone();
        row = row.child(
            div()
                .id(format!("discover-category-{group}"))
                .role(Role::Button)
                .tab_index(0)
                .h_flex()
                .items_center()
                .gap_2()
                .w(px(category_width))
                .min_w(px(0.))
                .h(px(40.))
                .px(px(8.))
                .rounded(px(9.))
                .border_1()
                .border_color(kelowa_ui::theme::outline())
                .bg(kelowa_ui::theme::card_surface())
                .cursor_pointer()
                .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                .focus(|style| style.border_color(color(kelowa_ui::ACCENT)))
                .on_click(cx.listener(move |app, _, window, cx| {
                    open_discover_category(app, &id, window, cx);
                }))
                .on_key_down(cx.listener(move |app, event: &KeyDownEvent, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        open_discover_category(app, &keyboard_id, window, cx);
                    }
                }))
                .child(ui::icon(
                    category_icon(group),
                    16.,
                    color(kelowa_ui::TEXT_MUTED),
                ))
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(kelowa_ui::TEXT))
                        .child(category_group_label(group, spanish)),
                ),
        );
    }
    div()
        .v_flex()
        .gap_2()
        .w_full()
        .child(ui::discover_section(
            ui::tr("Browse by category"),
            None,
            Some(
                ui::button(
                    "discover-all-categories",
                    "Explore all categories",
                    ButtonTone::Ghost,
                )
                .on_click(cx.listener(|app, _, window, cx| {
                    app.category = None;
                    app.navigate(Page::Categories, window, cx);
                }))
                .into_any_element(),
            ),
        ))
        .child(row)
}

fn open_discover_category(
    app: &mut KelowaApp,
    id: &str,
    window: &mut Window,
    cx: &mut Context<KelowaApp>,
) {
    app.navigate(Page::Categories, window, cx);
    app.category = Some(id.to_string());
    app.category_entries.clear();
    app.category_subcategory = None;
    app.category_loading = true;
    app.category_error = None;
    app.category_generation = app.services.next_generation();
    app.services
        .load_category(id.to_string(), app.category_generation);
    cx.notify();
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
    let screenshot = app
        .featured_screenshot_paths
        .get(&entry.key)
        .and_then(|visual| visual.clone());
    let icon = app.icon_for(&entry.key, &entry.icon);
    let spanish = app.settings.language == "es";
    let content_width = app.discover_content_width;
    let narrow = content_width < 720.;
    let has_screenshot = screenshot.is_some();
    let screenshot_ratio = screenshot
        .as_ref()
        .map(|visual| visual.width as f32 / visual.height as f32);
    let wide_screenshot = screenshot_ratio.is_some_and(|ratio| ratio >= 1.3);
    let visual_width = if wide_screenshot {
        content_width * 0.62
    } else {
        (264. * screenshot_ratio.unwrap_or(1.)).clamp(170., (content_width * 0.38).max(170.))
    };
    let copy_width = if has_screenshot && !narrow {
        if wide_screenshot {
            content_width - visual_width
        } else {
            content_width * 0.42
        }
    } else {
        content_width
    };
    let category = localize_featured_category(entry.primary_category(), spanish);
    let installed = app.installed_for_entry(&entry).cloned();
    let update = app
        .updates
        .iter()
        .find(|update| update.backend == entry.backend && update.app_id == entry.app_id)
        .cloned();
    let operation_key = crate::services::install_operation_key(&entry);
    let busy = app
        .operation
        .as_ref()
        .is_some_and(|operation| !operation.finished && operation.key == operation_key);
    let queued = app
        .operation_queue
        .iter()
        .any(|operation| operation.key == operation_key);
    let can_install = app.settings.source_enabled(entry.backend)
        && app
            .system
            .as_ref()
            .and_then(|system| system.backend(entry.backend))
            .is_some_and(|backend| backend.available)
        && (entry.backend != Backend::Flatpak || app.flatpak_remote_ready(entry.origin.as_deref()));
    let action = if busy || queued {
        ui::button(
            format!("featured-busy-{}", entry.key),
            if busy { "Installing" } else { "Queued" },
            ButtonTone::Secondary,
        )
        .into_any_element()
    } else if let Some(update) = update {
        ui::button(
            format!("featured-update-{}", entry.key),
            "Update",
            ButtonTone::Primary,
        )
        .on_click(cx.listener(move |app, _, _, cx| {
            app.services.update_item(update.clone());
            cx.notify();
        }))
        .into_any_element()
    } else if let Some(installed) = installed {
        ui::button(
            format!("featured-open-{}", entry.key),
            "Open",
            ButtonTone::Primary,
        )
        .on_click(cx.listener(move |app, _, _, cx| app.launch_installed(&installed, cx)))
        .into_any_element()
    } else if can_install {
        let install = entry.clone();
        ui::button(
            format!("featured-install-{}", entry.key),
            "Install",
            ButtonTone::Primary,
        )
        .on_click(cx.listener(move |app, _, _, cx| {
            app.services.install_app(install.clone());
            cx.notify();
        }))
        .into_any_element()
    } else {
        let selected = entry.clone();
        ui::button(
            format!("featured-view-{}", entry.key),
            "View app",
            ButtonTone::Primary,
        )
        .on_click(cx.listener(move |app, _, _, cx| app.select(selected.clone(), cx)))
        .into_any_element()
    };
    let details = entry.clone();
    let summary = entry.summary.trim();
    let copy = div()
        .v_flex()
        .justify_center()
        .when(!wide_screenshot, |copy| copy.items_center())
        .gap(px(14.))
        .w(px(copy_width))
        .min_w(px(0.))
        .min_h(px(if has_screenshot && !narrow {
            264.
        } else {
            160.
        }))
        .p(px(if narrow { 16. } else { 20. }))
        .child(
            div()
                .v_flex()
                .gap_3()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_3()
                        .child(kelowa_ui::app_icon(
                            icon,
                            &entry.name,
                            if narrow { 48. } else { 56. },
                        ))
                        .child(
                            div()
                                .v_flex()
                                .gap_1()
                                .min_w(px(0.))
                                .child(
                                    div()
                                        .text_size(px(if narrow { 21. } else { 24. }))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(color(kelowa_ui::TEXT))
                                        .child(entry.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(color(kelowa_ui::TEXT_MUTED))
                                        .child(format!("{} · {}", category, entry.backend.label())),
                                ),
                        ),
                )
                .when(!summary.is_empty(), |column| {
                    column.child(
                        div()
                            .line_clamp(3)
                            .text_size(px(12.5))
                            .line_height(px(19.))
                            .when(!wide_screenshot, |summary| summary.text_center())
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child(summary.to_string()),
                    )
                }),
        )
        .child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(action)
                .child(
                    ui::button(
                        format!("featured-details-{}", entry.key),
                        "View details",
                        ButtonTone::Ghost,
                    )
                    .on_click(cx.listener(move |app, _, _, cx| app.select(details.clone(), cx))),
                ),
        );
    let mut hero = div()
        .h_flex()
        .when(narrow, |hero| hero.flex_wrap())
        .when(has_screenshot && !wide_screenshot && !narrow, |hero| {
            hero.justify_center().gap(px(24.))
        })
        .w_full()
        .min_w(px(0.))
        .rounded(px(14.))
        .border_1()
        .border_color(kelowa_ui::theme::outline())
        .bg(kelowa_ui::theme::card_surface())
        .overflow_hidden()
        .child(copy);
    if let Some(visual) = screenshot {
        hero = hero.child(
            div()
                .w(px(if narrow {
                    content_width
                } else {
                    visual_width - 2.
                }))
                .min_w(px(0.))
                .h(px(if narrow { 205. } else { 264. }))
                .flex()
                .items_center()
                .justify_center()
                .p(px(2.))
                .bg(kelowa_ui::theme::card_hover_surface())
                .child(img(visual.path).size_full().object_fit(ObjectFit::Contain)),
        );
    }
    let choice_count = entries.len().clamp(1, 5) as f32;
    let choice_columns = if content_width < 600. {
        2.
    } else {
        choice_count
    };
    let choice_width = ((content_width - 8. * (choice_columns - 1.)) / choice_columns).max(120.);
    let mut choices = div().h_flex().flex_wrap().gap_2().w_full();
    for (index, item) in entries.iter().take(5).enumerate() {
        let key = item.key.clone();
        let keyboard_key = key.clone();
        choices = choices.child(
            div()
                .id(format!("featured-choice-{}", item.key))
                .role(Role::Button)
                .tab_index(0)
                .h_flex()
                .items_center()
                .gap_2()
                .w(px(if content_width < 600. && index == 4 {
                    content_width
                } else {
                    choice_width
                }))
                .min_w(px(0.))
                .h(px(49.))
                .px(px(9.))
                .rounded(px(9.))
                .border_1()
                .border_color(if item.key == active_key {
                    color(kelowa_ui::ACCENT)
                } else {
                    kelowa_ui::theme::outline()
                })
                .bg(kelowa_ui::theme::card_surface())
                .cursor_pointer()
                .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                .focus(|style| style.border_color(color(kelowa_ui::ACCENT)))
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
                .child(kelowa_ui::app_icon(
                    app.icon_for(&item.key, &item.icon),
                    &item.name,
                    32.,
                ))
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(kelowa_ui::TEXT))
                        .child(item.name.clone()),
                ),
        );
    }
    div()
        .v_flex()
        .gap_2()
        .w_full()
        .child(hero)
        .child(choices)
        .into_any_element()
}

fn localized(spanish: bool, en: &'static str, es: &'static str, pt: &'static str) -> &'static str {
    if ui::is_pt_br() {
        pt
    } else if spanish {
        es
    } else {
        en
    }
}

fn portuguese_category(id: &str) -> Option<&'static str> {
    Some(match id {
        "Utility" => "Utilitários",
        "Game" => "Jogos",
        "Network" => "Internet",
        "AudioVideo" => "Áudio e vídeo",
        "Music" => "Música",
        "Player" => "Reprodutores",
        "Recorder" => "Gravação",
        "Video" => "Vídeo",
        "Midi" => "MIDI",
        "Audio" => "Áudio",
        "Math" => "Matemática",
        "Astronomy" => "Astronomia",
        "Physics" => "Física",
        "Database" => "Bancos de dados",
        "Debugger" => "Depuração",
        "RevisionControl" => "Controle de versão",
        "Building" => "Ferramentas de compilação",
        "WordProcessor" => "Processadores de texto",
        "Spreadsheet" => "Planilhas",
        "Presentation" => "Apresentações",
        "ProjectManagement" => "Gerenciamento de projetos",
        "Publishing" => "Publicação",
        "Office" => "Escritório",
        "Development" => "Desenvolvimento",
        "Graphics" => "Gráficos",
        "Education" => "Educação",
        "Science" => "Ciência",
        "System" => "Sistema",
        "Other" => "Outros",
        "ActionGame" => "Ação",
        "ArcadeGame" => "Arcade",
        "StrategyGame" => "Estratégia",
        "Calculator" => "Calculadoras",
        "Archiving" => "Compactação e arquivos",
        "Compression" => "Compactação",
        "TextEditor" => "Editores de texto",
        "IDE" => "Ambientes de desenvolvimento",
        "InstantMessaging" => "Mensagens instantâneas",
        "Emulator" => "Emuladores",
        "LogicGame" => "Quebra-cabeças",
        "Simulation" => "Simulação",
        "BoardGame" => "Jogos de tabuleiro",
        "AdventureGame" => "Aventura",
        "RolePlaying" => "RPG",
        "CardGame" => "Jogos de cartas",
        "WebBrowser" => "Navegadores",
        "Email" => "E-mail",
        "News" => "Notícias",
        "Telephony" => "Telefonia",
        "IRCClient" => "Clientes IRC",
        "AudioVideoEditing" => "Edição de áudio e vídeo",
        "Accessories" => "Acessórios",
        "Settings" => "Configurações",
        "Finance" => "Finanças",
        "Security" => "Segurança",
        _ => return None,
    })
}

fn localize_featured_category(category: &str, spanish: bool) -> String {
    if ui::is_pt_br() {
        return portuguese_category(category).unwrap_or(category).to_owned();
    }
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

fn discover_collection_view(
    app: &mut KelowaApp,
    collection: DiscoverCollection,
    cx: &mut Context<KelowaApp>,
) -> AnyElement {
    let query = app
        .discover_collection_search
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    let mut entries: Vec<AppEntry> = collection
        .entries
        .iter()
        .filter(|entry| {
            query.is_empty()
                || entry.name.to_lowercase().contains(&query)
                || entry.summary.to_lowercase().contains(&query)
                || entry.app_id.to_lowercase().contains(&query)
        })
        .cloned()
        .collect();
    match collection.sort {
        Some(CategorySort::Name) => entries.sort_by_cached_key(|entry| entry.name.to_lowercase()),
        Some(CategorySort::RecentlyUpdated) => {
            entries.sort_by_key(|entry| std::cmp::Reverse(entry.updated_at.unwrap_or_default()))
        }
        None => {}
    }
    let total = entries.len();
    let visible: Vec<_> = entries.into_iter().take(collection.visible).collect();
    let pending: Vec<_> = visible
        .iter()
        .filter(|entry| app.category_icons_requested.insert(entry.key.clone()))
        .cloned()
        .collect();
    if !pending.is_empty() {
        app.services.fetch_icons(pending);
    }
    let sort_label = match collection.sort {
        None => ui::tr("Collection order"),
        Some(sort) => sort.label(app.settings.language == "es").to_string(),
    };
    div()
        .v_flex()
        .gap(px(14.))
        .w_full()
        .min_w(px(0.))
        .child(ui::section(
            collection.title,
            Some(if ui::is_pt_br() {
                format!("{total} aplicativos")
            } else if app.settings.language == "es" {
                format!("{total} aplicaciones")
            } else {
                format!("{total} applications")
            }),
            None,
        ))
        .child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(search_field(&app.discover_collection_search))
                .child(
                    ui::button(
                        "discover-collection-sort",
                        format!("{}: {sort_label}", ui::tr("Sort")),
                        ButtonTone::Secondary,
                    )
                    .on_click(cx.listener(|app, _, _, cx| {
                        if let Some(collection) = app.discover_collection.as_mut() {
                            collection.sort = match collection.sort {
                                None => Some(CategorySort::Name),
                                Some(CategorySort::Name) => Some(CategorySort::RecentlyUpdated),
                                Some(CategorySort::RecentlyUpdated) => None,
                            };
                        }
                        cx.notify();
                    })),
                ),
        )
        .when(total > 0, |page| {
            page.child(card_grid(app, &visible, None, true, cx))
        })
        .when(total > collection.visible, |page| {
            page.child(
                ui::button(
                    "discover-collection-more",
                    "Load more",
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    if let Some(collection) = app.discover_collection.as_mut() {
                        collection.visible += 48;
                    }
                    cx.notify();
                })),
            )
        })
        .into_any_element()
}

fn explore(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    if let Some(collection) = app.discover_collection.clone() {
        return discover_collection_view(app, collection, cx);
    }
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
        Some(if ui::is_pt_br() {
            format!("{} aplicativos", app.search_results.len())
        } else {
            format!("{} applications", app.search_results.len())
        }),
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
            Some(if ui::is_pt_br() {
                format!("{} aplicativos", entries.len())
            } else {
                format!("{} applications", entries.len())
            }),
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
            Some(if ui::is_pt_br() {
                format!("{} repositórios", app.search_github_results.len())
            } else {
                format!("{} repositories", app.search_github_results.len())
            }),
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
                        if ui::is_pt_br() {
                            "O Pacman atualizará todo o sistema durante a instalação."
                        } else {
                            "Pacman will perform a full system upgrade as part of installation."
                        }
                    } else {
                        if ui::is_pt_br() {
                            "O gerenciador de pacotes poderá instalar dependências."
                        } else {
                            "The package manager may install dependencies."
                        }
                    };
                    app.ask_confirmation(
                        if ui::is_pt_br() {
                            format!("Instalar {}?", item.name)
                        } else {
                            format!("Install {}?", item.name)
                        },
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
                            .bg(alpha(kelowa_ui::ELEVATED, 0.18))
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
                    app.aur_status = Some(
                        (if ui::is_pt_br() {
                            "Buscando no AUR…"
                        } else {
                            "Searching AUR…"
                        })
                        .into(),
                    );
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
                    if ui::is_pt_br() {
                        "Mantenedor"
                    } else {
                        "Maintainer"
                    },
                    package.maintainer.clone().unwrap_or_else(|| {
                        (if ui::is_pt_br() {
                            "Sem mantenedor"
                        } else {
                            "Orphaned"
                        })
                        .into()
                    }),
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
    if ui::is_pt_br() {
        return portuguese_category(group).unwrap_or("Outros");
    }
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
    if ui::is_pt_br() {
        return portuguese_category(id);
    }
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

fn search_field(input: &Entity<InputState>) -> Div {
    div().flex_1().min_w(px(250.)).child(
        Input::new(input)
            .prefix(ui::icon(
                IconName::Search,
                15.,
                color(kelowa_ui::TEXT_MUTED),
            ))
            .cleanable(true),
    )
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
            if ui::is_pt_br() {
                format!("{visible_count} de {category_total} aplicativos")
            } else if spanish {
                format!("{visible_count} de {category_total} aplicaciones")
            } else {
                format!("{visible_count} of {category_total} applications")
            }
        } else if ui::is_pt_br() {
            format!("{category_total} aplicativos")
        } else if spanish {
            format!("{category_total} aplicaciones")
        } else {
            format!("{category_total} applications")
        };
        let subcategories = app.category_view_subcategories.clone();

        page = page.child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.))
                .child(
                    ui::icon_button("categories-back", IconName::ChevronLeft)
                        .aria_label(ui::tr("All categories"))
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.category = None;
                            app.category_subcategory = None;
                            app.category_app_search
                                .update(cx, |state, cx| state.set_value("", window, cx));
                            cx.notify();
                        })),
                )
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
                .child(search_field(&app.category_app_search))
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
            if ui::is_pt_br() {
                "Carregando catálogo AppImage…".to_owned()
            } else if spanish {
                "Cargando catálogo AppImage…".to_owned()
            } else {
                "Loading AppImage catalog…".to_owned()
            }
        } else if app.category_source == CatalogSourceFilter::All
            && app.appimage_catalog_error.is_some()
        {
            if ui::is_pt_br() {
                format!("{category_catalog_count} aplicativos · AppImage indisponível")
            } else if spanish {
                format!("{category_catalog_count} aplicaciones · AppImage no disponible")
            } else {
                format!("{category_catalog_count} apps · AppImage unavailable")
            }
        } else {
            if ui::is_pt_br() {
                format!("{category_catalog_count} aplicativos disponíveis")
            } else if spanish {
                format!("{category_catalog_count} aplicaciones disponibles")
            } else {
                format!("{category_catalog_count} applications available")
            }
        };
    page = page.child(
        div()
            .h_flex()
            .flex_wrap()
            .items_center()
            .gap(px(9.))
            .child(search_field(&app.category_search))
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
                                    localized(
                                        spanish,
                                        "applications",
                                        "aplicaciones",
                                        "aplicativos"
                                    )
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
            Some(if ui::is_pt_br() {
                format!("{} resultados", app.github_results.len())
            } else {
                format!("{} results", app.github_results.len())
            }),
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
                            .bg(alpha(kelowa_ui::ELEVATED, 0.18))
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
    let translation_name = name.clone();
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
                        let version_label = if ui::is_pt_br() { "Versão" } else { "Version" };
                        let package_label = if ui::is_pt_br() { "Pacote" } else { "Package" };
                        app.ask_confirmation(
                            if ui::is_pt_br() { format!("Atualizar {}?", repo.rsplit('/').next().unwrap_or(&repo)) } else { format!("Update {}?", repo.rsplit('/').next().unwrap_or(&repo)) },
                            format!("GitHub: {repo}\n{version_label}: {current_version} → {}\n{package_label}: {asset_name}", selected_release.tag),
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
                    let version_label = if ui::is_pt_br() { "Versão" } else { "Version" };
                    let package_label = if ui::is_pt_br() { "Pacote" } else { "Package" };
                    app.ask_confirmation(
                        if ui::is_pt_br() {
                            format!("Instalar {name}?")
                        } else {
                            format!("Install {name}?")
                        },
                        format!(
                            "GitHub: {}\n{version_label}: {}\n{package_label}: {}",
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
            description.clone(),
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
        .when(
            crate::translation::target_language(ui::language()).is_some()
                && !description.trim().is_empty(),
            |page| page.child(app.translation_panel(description, translation_name, cx)),
        )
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
        let version_label = if ui::is_pt_br() { "Versão" } else { "Version" };
        let provenance = format!(
            "GitHub: {}\n{version_label}: {}\nSHA-256: {}",
            repo,
            release.tag,
            asset.sha256.as_deref().unwrap_or(if ui::is_pt_br() {
                "Não publicado"
            } else {
                "Not published"
            })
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
                        format!("{} {name}?", ui::tr(action)),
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
                    ThemeChoice::System => ui::tr("System"),
                    ThemeChoice::Dark => ui::tr("Dark"),
                    ThemeChoice::Light => ui::tr("Light"),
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
                                kelowa_ui::theme::outline()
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
                .accessibility_label(if ui::is_pt_br() {
                    "Cor de destaque personalizada"
                } else {
                    "Custom accent color"
                }),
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
                .accessibility_label(if ui::is_pt_br() {
                    "Opacidade da janela"
                } else {
                    "Window opacity"
                }),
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
            div().h_flex().flex_wrap().gap_1().children(
                [
                    (
                        "en",
                        "English",
                        [
                            "Search apps, packages and GitHub",
                            "Search categories...",
                            "Search applications...",
                            "Search GitHub projects, e.g. zed-industries/zed",
                            "Search installed apps",
                            "Search activity…",
                            "Search files…",
                            "Search updates…",
                            "Search this collection...",
                        ],
                    ),
                    (
                        "es",
                        "Español",
                        [
                            "Buscar apps, paquetes y GitHub",
                            "Buscar categorías...",
                            "Buscar aplicaciones...",
                            "Buscar proyectos en GitHub, p. ej. zed-industries/zed",
                            "Buscar aplicaciones instaladas",
                            "Buscar actividad…",
                            "Buscar archivos…",
                            "Buscar actualizaciones…",
                            "Buscar en la colección...",
                        ],
                    ),
                    (
                        "pt-BR",
                        "Português (Brasil)",
                        [
                            "Buscar apps, pacotes e projetos no GitHub",
                            "Buscar categorias...",
                            "Buscar aplicativos...",
                            "Buscar projetos no GitHub, ex.: zed-industries/zed",
                            "Buscar aplicativos instalados",
                            "Buscar atividades…",
                            "Buscar arquivos…",
                            "Buscar atualizações…",
                            "Buscar nesta coleção...",
                        ],
                    ),
                ]
                .into_iter()
                .map(|(language, label, placeholders)| {
                    ui::segment(
                        format!("language-{language}"),
                        label,
                        app.settings.language == language,
                        cx.listener(move |app, _, window, cx| {
                            app.settings.language = language.into();
                            app.persist(window, cx);
                            for (field, placeholder) in [
                                &app.search_input,
                                &app.category_search,
                                &app.category_app_search,
                                &app.github_query,
                                &app.installed_search,
                                &app.downloads_search,
                                &app.downloads_files_search,
                                &app.updates_search,
                                &app.discover_collection_search,
                            ]
                            .into_iter()
                            .zip(placeholders)
                            {
                                field.update(cx, |input, cx| {
                                    input.set_placeholder(placeholder, window, cx)
                                });
                            }
                        }),
                    )
                }),
            ),
        )),
    );

    // Behavior ---------------------------------------------------------
    page = page.child(ui::section("Behavior", None, None));
    let mut behavior = ui::panel().p(px(16.)).gap(px(2.));
    if crate::translation::target_language(ui::language()).is_some() {
        behavior = behavior
            .child(ui::setting_row(
                ui::tr("Translate descriptions automatically"),
                ui::tr("When enabled, automatically sends public descriptions to MyMemory. Manual translation remains available on details pages."),
                ui::switch(
                    "translate-catalog-auto",
                    app.settings.translate_catalog,
                    cx.listener(|app, _, window, cx| {
                        app.settings.translate_catalog = !app.settings.translate_catalog;
                        app.persist(window, cx);
                    }),
                ),
            ))
            .child(ui::divider());
    }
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
                        localized(spanish, "Version", "Versión", "Versão"),
                        env!("CARGO_PKG_VERSION")
                    )),
            ),
    );
    page = page.child(contributors_section(app, cx));
    page = page.child(ui::panel().w_full().p(px(18.)).gap_3().child(ui::meta_row(
        localized(spanish, "License", "Licencia", "Licença"),
        localized(
            spanish,
            "GNU GPL v3.0 or later",
            "GNU GPL v3.0 o posterior",
            "GNU GPL v3.0 ou posterior",
        ),
    )));
    page = page.child(
        ui::panel()
            .w_full()
            .p(px(18.))
            .gap_3()
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(localized(spanish, "Software updates", "Actualizaciones", "Atualizações")),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(color(kelowa_ui::TEXT_MUTED))
                    .child(localized(spanish, "Download the latest stable GitHub release and verify its SHA-256 before replacing Kelowa.", "Descarga la última versión estable de GitHub y verifica su SHA-256 antes de reemplazar Kelowa.", "Baixe a versão estável mais recente do GitHub e verifique o SHA-256 antes de substituir o Kelowa.")),
            )
            .child(div().h_flex().flex_wrap().items_center().gap_3().child(
                ui::button(
                    "about-update-kelowa",
                    localized(spanish, "Check for updates", "Buscar actualizaciones", "Buscar atualizações"),

                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.about_update_status = Some((
                        if ui::is_pt_br() { "Buscando a versão estável mais recente…".into() } else if app.settings.language == "es" {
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
                    if spanish || ui::is_pt_br() { format!("Instalar v{version}") } else { format!("Install v{version}") },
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
                localized(spanish, "Restart Kelowa", "Reiniciar Kelowa", "Reiniciar Kelowa"),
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
                    localized(
                        spanish,
                        "Donate with PayPal",
                        "Donar con PayPal",
                        "Doar pelo PayPal",
                    ),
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

fn contributors_section(app: &KelowaApp, cx: &mut Context<KelowaApp>) -> Div {
    let heading = div()
        .h_flex()
        .justify_center()
        .text_size(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(localized(
            app.settings.language == "es",
            "Made with ",
            "Hecho con ",
            "Feito com ",
        ))
        .child(div().text_color(color(kelowa_ui::ACCENT)).child("♥"))
        .child(localized(
            app.settings.language == "es",
            " by",
            " por",
            " por",
        ));

    let mut section = ui::panel().w_full().p(px(18.)).gap(px(14.)).child(heading);
    if app.contributors_loading {
        return section.child(
            div()
                .w_full()
                .h_flex()
                .justify_center()
                .py(px(10.))
                .text_size(px(12.))
                .text_color(color(kelowa_ui::TEXT_MUTED))
                .child(localized(
                    app.settings.language == "es",
                    "Loading GitHub contributors…",
                    "Cargando colaboradores de GitHub…",
                    "Carregando colaboradores do GitHub…",
                )),
        );
    }

    if app.contributors.is_empty() {
        let message = if app.contributors_error.is_some() {
            localized(
                app.settings.language == "es",
                "GitHub contributors are unavailable right now.",
                "Los colaboradores de GitHub no están disponibles ahora.",
                "Os colaboradores do GitHub não estão disponíveis agora.",
            )
        } else {
            localized(
                app.settings.language == "es",
                "No contributors were returned by GitHub.",
                "GitHub no devolvió colaboradores.",
                "O GitHub não retornou colaboradores.",
            )
        };
        let contributors_url = "https://github.com/antwny/kelowa/graphs/contributors".to_string();
        return section.child(
            div()
                .v_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(color(kelowa_ui::TEXT_MUTED))
                        .child(message),
                )
                .child(
                    ui::button(
                        "about-contributors-fallback",
                        "GitHub contributors",
                        ButtonTone::Ghost,
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        if let Err(error) = app.services.open_url(contributors_url.clone()) {
                            app.push_toast(error.user_message(), false, cx);
                        }
                    })),
                ),
        );
    }

    let mut primary = div()
        .h_flex()
        .flex_wrap()
        .justify_center()
        .items_start()
        .gap(px(14.));
    for contributor in app.contributors.iter().take(5) {
        primary = primary.child(contributor_card(contributor, 48., cx));
    }
    section = section.child(primary);

    let extra = app.contributors.iter().skip(5).take(6).collect::<Vec<_>>();
    if !extra.is_empty() {
        let mut stack = div().h_flex().items_center().justify_center().gap_0();
        for (index, contributor) in extra.iter().enumerate() {
            let mut avatar = contributor_avatar(contributor, 34.);
            if index > 0 {
                avatar = avatar.ml(px(-9.));
            }
            let url = contributor.html_url.clone();
            let avatar = avatar
                .id(format!("about-contributor-avatar-{}", contributor.login))
                .role(Role::Button)
                .tab_index(0)
                .cursor_pointer()
                .on_click(cx.listener(move |app, _, _, cx| {
                    if let Err(error) = app.services.open_url(url.clone()) {
                        app.push_toast(error.user_message(), false, cx);
                    }
                }));
            stack = stack.child(avatar);
        }
        section = section.child(stack);
    }

    let remaining = app.contributors.len().saturating_sub(11);
    if remaining > 0 {
        let contributors_url = "https://github.com/antwny/kelowa/graphs/contributors".to_string();
        section = section.child(
            div()
                .id("about-more-contributors")
                .role(Role::Button)
                .tab_index(0)
                .w_full()
                .h_flex()
                .justify_center()
                .text_size(px(12.))
                .text_color(color(kelowa_ui::TEXT_MUTED))
                .child(format!(
                    "{} {remaining} {}",
                    localized(app.settings.language == "es", "and", "y", "e"),
                    localized(
                        app.settings.language == "es",
                        "more contributors",
                        "colaboradores más",
                        "mais colaboradores"
                    )
                ))
                .cursor_pointer()
                .on_click(cx.listener(move |app, _, _, cx| {
                    if let Err(error) = app.services.open_url(contributors_url.clone()) {
                        app.push_toast(error.user_message(), false, cx);
                    }
                })),
        );
    }
    section
}

fn contributor_card(
    contributor: &crate::services::Contributor,
    diameter: f32,
    cx: &mut Context<KelowaApp>,
) -> impl IntoElement {
    let url = contributor.html_url.clone();
    div()
        .id(format!("about-contributor-{}", contributor.login))
        .role(Role::Button)
        .tab_index(0)
        .v_flex()
        .items_center()
        .gap(px(6.))
        .w(px(82.))
        .min_w(px(0.))
        .cursor_pointer()
        .on_click(cx.listener(move |app, _, _, cx| {
            if let Err(error) = app.services.open_url(url.clone()) {
                app.push_toast(error.user_message(), false, cx);
            }
        }))
        .child(contributor_avatar(contributor, diameter))
        .child(
            div()
                .w_full()
                .text_size(px(11.))
                .text_color(color(kelowa_ui::TEXT))
                .text_center()
                .text_ellipsis()
                .child(contributor.login.clone()),
        )
}

fn contributor_avatar(contributor: &crate::services::Contributor, diameter: f32) -> Div {
    let base = div()
        .size(px(diameter))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .border_1()
        .border_color(kelowa_ui::theme::outline())
        .bg(kelowa_ui::theme::card_surface());
    if let Some(path) = contributor.avatar_path.clone() {
        base.child(
            img(path)
                .size_full()
                .rounded_full()
                .object_fit(ObjectFit::Cover),
        )
    } else {
        let initials = contributor
            .login
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        base.flex().items_center().justify_center().child(
            div()
                .text_size(px(diameter * 0.43))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(kelowa_ui::TEXT_MUTED))
                .child(initials),
        )
    }
}

#[cfg(test)]
mod featured_category_tests {
    use super::{localize_featured_category, portuguese_category};

    #[test]
    fn brazilian_portuguese_category_labels() {
        assert_eq!(portuguese_category("Settings"), Some("Configurações"));
        assert_eq!(portuguese_category("AudioVideo"), Some("Áudio e vídeo"));
        assert_eq!(portuguese_category("UnknownCategory"), None);
    }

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
