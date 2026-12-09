//! The nine pages of the store.
//!
//! Every page renders from state that came from a real backend. Loading and
//! empty states are explicit; no placeholder catalog is ever shown.

use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::color_picker::ColorSelect;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::text::TextView;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use kelowa_core::config::{Density, ThemeChoice};
use kelowa_core::model::{AppEntry, Backend, InstalledApp};
use kelowa_core::util::{human_bytes, truncate_chars};

use crate::app::{
    CategorySort, ConfirmAction, DiscoverCarousel, KelowaApp, ListSort, Page, density_padding,
    format_count,
};
use crate::ui::{self, ButtonTone, Tone};
use kelowa_ui::{alpha, color};

pub fn render_page(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let padding = if app.page == Page::Details {
        16.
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
        Page::Downloads => downloads(app, cx),
        Page::Settings => settings(app, cx),
        Page::About => about(app, cx),
        Page::Details => app.detail_page(cx),
    };
    div()
        .v_flex()
        .w_full()
        .min_w(px(0.))
        .max_w(px(1500.))
        .gap(px(22.))
        .p(px(padding))
        .child(content)
        .into_any_element()
}

fn grid() -> Div {
    div().h_flex().flex_wrap().gap_3().w_full()
}

fn card_grid(
    app: &KelowaApp,
    entries: &[AppEntry],
    carousel: Option<DiscoverCarousel>,
    cx: &mut Context<KelowaApp>,
) -> Div {
    let mut grid = if carousel.is_some() {
        div().h_flex().gap_3().w_full().min_w(px(0.)).pb(px(8.))
    } else {
        grid()
    };
    for entry in entries {
        let installed = app.installed_for_entry(entry).is_some();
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
            Some(
                div()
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
                    .child(kelowa_ui::progress_track(operation.fraction))
                    .into_any_element(),
            )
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
                    ButtonTone::Primary,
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
        grid = grid.child(ui::app_card(
            entry,
            icon,
            installed,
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
        ));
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
                .child(kelowa_ui::skeleton(320., 10.)),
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
            cx,
        ));
    }

    if app.settings.source_enabled(Backend::AppImage) {
        let mut popular_refs: Vec<&AppEntry> = app.appimage_catalog.iter().collect();
        popular_refs.sort_by_cached_key(|entry| std::cmp::Reverse(entry.stars.unwrap_or_default()));
        let popular: Vec<AppEntry> = popular_refs.into_iter().take(24).cloned().collect();
        let popular_keys: std::collections::HashSet<&str> =
            popular.iter().map(|entry| entry.key.as_str()).collect();
        let mut recent_refs: Vec<&AppEntry> = app.appimage_catalog.iter().collect();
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

    let art_height = 324.;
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
                .object_fit(ObjectFit::Contain)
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
        .rounded(px(14.))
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
        .child(hero)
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
        page = page.child(card_grid(app, &entries, None, cx));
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

fn categories(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let mut page = div().v_flex().gap(px(20.)).w_full().min_w(px(0.));
    if let Some(category) = app.category.clone() {
        let label = kelowa_catalog::flathub::category_label(&category);
        page = page.child(
            div()
                .h_flex()
                .flex_wrap()
                .justify_between()
                .gap_3()
                .items_center()
                .child(
                    ui::button("category-back", "All categories", ButtonTone::Ghost).on_click(
                        cx.listener(|app, _, _, cx| {
                            app.remember_navigation();
                            app.category = None;
                            app.category_entries.clear();
                            app.category_loading = false;
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(format!("{} applications", app.category_entries.len())),
                        )
                        .child(
                            ui::button(
                                "category-sort",
                                format!(
                                    "{}: {}",
                                    ui::tr("Sort"),
                                    app.category_sort.label(app.settings.language == "es")
                                ),
                                ButtonTone::Secondary,
                            )
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.category_sort = app.category_sort.next();
                                cx.notify();
                            })),
                        ),
                ),
        );
        page = page.child(ui::section(label, None, None));
        if let Some(error) = &app.category_error {
            page = page.child(kelowa_ui::notice(error.clone(), kelowa_ui::Tone::Danger));
        } else if app.category_loading {
            page = page.child(ui::loading("Loading applications in this category"));
        } else if app.category_entries.is_empty() {
            page = page.child(kelowa_ui::empty_state(
                IconName::LayoutGrid,
                ui::tr("No applications in this category"),
                ui::tr("Try another Flathub category or use global search."),
            ));
        } else {
            let mut entries: Vec<&AppEntry> = app.category_entries.iter().collect();
            match app.category_sort {
                CategorySort::Name => entries.sort_by_cached_key(|entry| entry.name.to_lowercase()),
                CategorySort::RecentlyUpdated => entries.sort_by_cached_key(|entry| {
                    std::cmp::Reverse(entry.updated_at.unwrap_or_default())
                }),
            }
            let entries: Vec<AppEntry> = entries.into_iter().cloned().collect();
            page = page.child(card_grid(app, &entries, None, cx));
        }
        return page.into_any_element();
    }

    if app.catalog_categories.is_empty() {
        return page
            .child(kelowa_ui::empty_state(
                IconName::LayoutGrid,
                ui::tr("No categories yet"),
                ui::tr("Categories are derived from the Flathub AppStream catalog. They appear once the catalog has been downloaded."),
            ))
            .into_any_element();
    }

    page = page.child(
        div()
            .text_size(px(11.5))
            .text_color(color(kelowa_ui::TEXT_MUTED))
            .child(format!(
                "{} groups across {} Flathub applications",
                app.catalog_categories.len(),
                app.catalog_count
            )),
    );
    let mut tiles = grid();
    for (id, count) in app.catalog_categories.clone() {
        let label = kelowa_catalog::flathub::category_label(&id);
        let id_for_click = id.clone();
        tiles = tiles.child(
            div()
                .id(format!("category-{id}"))
                .v_flex()
                .w(px(204.))
                .h(px(104.))
                .gap_2()
                .p(px(14.))
                .rounded(px(13.))
                .bg(kelowa_ui::theme::card_surface())
                .border_1()
                .border_color(kelowa_ui::theme::outline())
                .cursor_pointer()
                .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.remember_navigation();
                    app.category = Some(id_for_click.clone());
                    app.category_entries.clear();
                    app.category_loading = true;
                    app.category_error = None;
                    app.category_generation = app.services.next_generation();
                    app.services
                        .load_category(id_for_click.clone(), app.category_generation);
                    cx.notify();
                }))
                .child(
                    div()
                        .h_flex()
                        .justify_between()
                        .child(ui::icon(IconName::Layers, 16., color(kelowa_ui::ACCENT)))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(format!("{count}")),
                        ),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(kelowa_ui::TEXT))
                        .child(label),
                ),
        );
    }
    page.child(tiles).into_any_element()
}

fn installed(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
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
        if app.show_system_packages && !app.system_packages_loaded {
            rows = rows.child(ui::loading("Reading package databases"));
        } else {
            rows = rows.child(kelowa_ui::empty_state(
                IconName::Package,
                ui::tr("Nothing installed yet"),
                ui::tr("Applications you install through Kelowa, Flatpak or your package manager appear here with their real version and size."),
            ));
        }
    } else {
        for item in source.iter().copied() {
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
            let row = ui::app_row(format!("installed-{}", item.key), item, icon, actions)
                .when_some(detail_entry, |row, entry| {
                    row.cursor_pointer()
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.select(entry.clone(), cx);
                        }))
                });
            if app.installed_grid {
                cards = cards.child(row.w(px(300.)).min_h(px(110.)));
            } else {
                rows = rows.child(row);
            }
        }
    }
    page.child(if app.installed_grid { cards } else { rows })
        .into_any_element()
}

fn updates(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let mut page = div().v_flex().gap(px(18.)).w_full().min_w(px(0.));
    page = page.child(
        div().text_size(px(11.5)).text_color(color(kelowa_ui::TEXT_MUTED))
            .child(if app.settings.language == "es" {
                "Kelowa busca actualizaciones de Flatpak y de los gestores del sistema habilitados. Los proyectos instalados desde GitHub se pueden revisar manualmente aquí; Kelowa se actualiza desde Acerca de."
            } else {
                "Kelowa checks Flatpak and enabled system package managers. Review installed GitHub projects manually here; update Kelowa from About."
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
            let action = if matches!(
                update.backend,
                Backend::Flatpak | Backend::Apt | Backend::Dnf | Backend::Zypper
            ) {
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
                                    .child(format!("{repo} · {}", installed.version)),
                            ),
                    )
                    .child(
                        ui::button(
                            "review-github-release",
                            ui::tr("Review releases"),
                            ButtonTone::Secondary,
                        )
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.open_release(repo_for_review.clone(), cx);
                        })),
                    ),
            );
        }
        page = page.child(rows);
    }
    page.into_any_element()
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
        let github_id = crate::services::github_app_id(&release.repo);
        let installed = app
            .installed_for_repo(&release.repo, Some(&release.name))
            .cloned();
        if let Some(installed) = installed {
            let version = installed.version.clone();
            let for_launch = installed.clone();
            let for_remove = installed.clone();
            let can_remove = matches!(
                installed.backend,
                Backend::Flatpak | Backend::Apt | Backend::AppImage
            );
            page = page.child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .flex_wrap()
                    .p(px(15.))
                    .rounded(px(13.))
                    .bg(alpha(kelowa_ui::SUCCESS, 0.08))
                    .border_1()
                    .border_color(alpha(kelowa_ui::SUCCESS, 0.18))
                    .child(
                        div()
                            .v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(if app.settings.language == "es" {
                                        "Instalada en este equipo"
                                    } else {
                                        "Installed on this device"
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(color(kelowa_ui::TEXT_MUTED))
                                    .child(version),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .child(
                                ui::button("github-open-installed", "Open", ButtonTone::Secondary)
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        app.launch_installed(&for_launch, cx)
                                    })),
                            )
                            .when(can_remove, |row| {
                                row.child(
                                    ui::button(
                                        "github-remove-installed",
                                        "Remove",
                                        ButtonTone::Ghost,
                                    )
                                    .on_click(cx.listener(
                                        move |app, _, _, cx| {
                                            app.confirm_remove(for_remove.clone(), cx)
                                        },
                                    )),
                                )
                            }),
                    ),
            );
        } else if app
            .downloads
            .iter()
            .any(|row| row.app_id == github_id && row.status == "installed")
        {
            page = page.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .p(px(15.))
                    .rounded(px(13.))
                    .bg(alpha(kelowa_ui::SUCCESS, 0.08))
                    .border_1()
                    .border_color(alpha(kelowa_ui::SUCCESS, 0.18))
                    .child(ui::icon(IconName::Package, 16., color(kelowa_ui::SUCCESS)))
                    .child(
                        div()
                            .text_size(px(12.))
                            .child(if app.settings.language == "es" {
                                "Instalación registrada en Descargas"
                            } else {
                                "Installation recorded in Downloads"
                            }),
                    ),
            );
        } else {
            let install_asset = preferred_install_asset(app, &release);
            if let Some(asset) = install_asset {
                let repo = release.repo.clone();
                let selected_release = release.clone();
                let name = asset.name.clone();
                page = page.child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .flex_wrap()
                        .p(px(15.))
                        .rounded(px(13.))
                        .bg(alpha(kelowa_ui::ACCENT, 0.10))
                        .border_1()
                        .border_color(alpha(kelowa_ui::ACCENT, 0.24))
                        .child(
                            div()
                                .v_flex()
                                .flex_1()
                                .min_w(px(0.))
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(ui::tr("Ready to install on this device")),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .min_w(px(0.))
                                        .line_clamp(2)
                                        .text_size(px(11.))
                                        .text_color(color(kelowa_ui::TEXT_MUTED))
                                        .child(format!(
                                            "{} · {} · {}",
                                            asset.kind().label(),
                                            asset.name,
                                            human_bytes(asset.size)
                                        )),
                                ),
                        )
                        .child(
                            ui::button("github-auto-install", "Install", ButtonTone::Primary)
                                .on_click(cx.listener(move |app, _, _, cx| {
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
                                })),
                        ),
                );
            } else {
                page = page.child(div().h_flex().items_center().gap_2()
                .p(px(13.)).rounded(px(12.)).bg(alpha(kelowa_ui::WARNING, 0.08))
                .border_1().border_color(alpha(kelowa_ui::WARNING, 0.18))
                .child(ui::icon(IconName::Info, 16., color(kelowa_ui::WARNING)))
                .child(div().text_size(px(12.)).text_color(color(kelowa_ui::TEXT_MUTED))
                    .child(ui::tr("No compatible installer is available for this device. You can still download release files."))));
            }
        }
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
        if let Some(markdown) = app.readmes.get(&repo).cloned() {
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

fn github_readme_section(app: &KelowaApp, markdown: String, cx: &mut Context<KelowaApp>) -> Div {
    let expandable = markdown.chars().count() > 900;
    let expanded = app.github_readme_expanded;
    let mut content = div()
        .w_full()
        .p(px(18.))
        .rounded(px(12.))
        .border_1()
        .border_color(kelowa_ui::theme::outline())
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
    let license = repo.as_ref().map(|r| r.license.clone()).unwrap_or_default();
    let language = repo
        .as_ref()
        .map(|r| r.language.clone())
        .unwrap_or_default();
    let download_size = preferred_install_asset(app, release)
        .filter(|asset| asset.size > 0)
        .map(|asset| human_bytes(asset.size))
        .unwrap_or_else(|| {
            if app.settings.language == "es" {
                "No disponible".into()
            } else {
                "Not available".into()
            }
        });
    let license_value = if license.trim().is_empty() {
        if app.settings.language == "es" {
            "No declarada".to_string()
        } else {
            "Not declared".to_string()
        }
    } else {
        license.clone()
    };
    let version = if release.tag.is_empty() {
        if app.settings.language == "es" {
            "Sin publicar".to_string()
        } else {
            "Not published".to_string()
        }
    } else {
        release.tag.clone()
    };
    let total_downloads: u64 = app
        .release_history
        .iter()
        .flat_map(|item| &item.assets)
        .map(|asset| asset.download_count)
        .sum();
    let icon_path = app.github_icons.get(&release.repo).cloned();
    let icon_tile = div()
        .size(px(86.))
        .flex_shrink_0()
        .rounded(px(18.))
        .overflow_hidden()
        .bg(alpha(kelowa_ui::ACCENT, 0.13))
        .flex()
        .items_center()
        .justify_center();
    let icon_tile = if let Some(path) = icon_path {
        icon_tile.child(img(path).size_full().object_fit(ObjectFit::Cover))
    } else {
        icon_tile.child(ui::icon(IconName::Github, 32., color(kelowa_ui::TEXT)))
    };
    let url = repo
        .as_ref()
        .map(|r| r.html_url.clone())
        .unwrap_or_else(|| format!("https://github.com/{}", release.repo));
    div()
        .v_flex()
        .w_full()
        .min_w(px(0.))
        .gap_3()
        .p(px(22.))
        .rounded(px(16.))
        .border_1()
        .border_color(kelowa_ui::theme::outline())
        .child(
            div()
                .h_flex()
                .gap_4()
                .flex_wrap()
                .items_center()
                .child(icon_tile)
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .flex_1()
                        .min_w(px(0.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(26.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(color(kelowa_ui::TEXT))
                                .child(name),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(owner),
                        ),
                )
                .child(
                    ui::icon_button("github-project-page", IconName::Github)
                        .aria_label(ui::tr("Project page"))
                        .flex_shrink_0()
                        .on_click(cx.listener(move |app, _, _, cx| {
                            if let Err(error) = app.services.open_url(url.clone()) {
                                app.push_toast(error.user_message(), false, cx);
                            }
                        })),
                ),
        )
        .child(
            div()
                .h_flex()
                .gap_2()
                .flex_wrap()
                .child(ui::backend_tag(Backend::GitHub))
                .when(!language.is_empty(), |row| {
                    row.child(ui::tag(
                        language,
                        color(kelowa_ui::TEXT),
                        alpha(0xFFFFFF, 0.07),
                    ))
                }),
        )
        .when(!description.is_empty(), |panel| {
            panel.child(
                div()
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .text_color(color(kelowa_ui::TEXT_MUTED))
                    .child(description),
            )
        })
        .child(
            div()
                .h_flex()
                .gap_4()
                .flex_wrap()
                .py(px(18.))
                .justify_between()
                .border_b_1()
                .border_color(kelowa_ui::theme::outline())
                .child(repo_metric(download_size, "Download size"))
                .child(repo_metric(license_value, "License"))
                .child(repo_metric(version, "Version"))
                .child(repo_metric("GitHub Releases".into(), "Source"))
                .when_some(stars, |row, count| {
                    row.child(repo_metric(format_count(count), "GitHub stars"))
                })
                .child(repo_metric(
                    format_count(total_downloads),
                    "Release downloads",
                )),
        )
}

fn repo_metric(value: String, label: &'static str) -> Div {
    div()
        .v_flex()
        .min_w(px(120.))
        .gap_1()
        .items_center()
        .child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(kelowa_ui::TEXT))
                .child(value),
        )
        .child(
            div()
                .text_size(px(10.5))
                .text_color(color(kelowa_ui::TEXT_MUTED))
                .child(ui::tr(label)),
        )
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
    let mut card = div()
        .v_flex()
        .w_full()
        .gap_3()
        .p(px(18.))
        .rounded(px(14.))
        .bg(kelowa_ui::theme::card_surface())
        .border_1()
        .border_color(kelowa_ui::theme::outline())
        .child(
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
                                    alpha(0xFFFFFF, 0.06),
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

    card = card.child(
        div()
            .text_size(px(10.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color(kelowa_ui::TEXT_MUTED))
            .child(ui::tr("ASSETS")),
    );

    if release.assets.is_empty() {
        card = card.child(
            div()
                .text_size(px(11.5))
                .text_color(color(kelowa_ui::TEXT_MUTED))
                .child(ui::tr(
                    "This release does not publish any downloadable assets.",
                )),
        );
    }

    let mut assets = div().v_flex().gap_2().w_full();
    for asset in release.assets.clone() {
        let kind = asset.kind();
        let installable = preferred_asset_name.as_deref() == Some(asset.name.as_str());
        let provenance = format!(
            "GitHub: {}\nVersion: {}\nSHA-256: {}",
            repo,
            release.tag,
            asset.sha256.as_deref().unwrap_or("Not published")
        );
        let asset_name = asset.name.clone();
        let repo_for_install = repo.clone();
        let release_for_install = release.clone();
        let verified = asset.sha256.is_some();
        let asset_row = div()
            .h_flex()
            .gap_3()
            .w_full()
            .px(px(12.))
            .py(px(9.))
            .rounded(px(10.))
            .bg(alpha(0xFFFFFF, 0.03))
            .border_1()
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
                                alpha(0xFFFFFF, 0.05),
                            ))
                            .when(verified, |this| {
                                this.child(ui::tag(
                                    "SHA-256",
                                    color(kelowa_ui::SUCCESS),
                                    alpha(kelowa_ui::SUCCESS, 0.12),
                                ))
                            })
                            .when(!verified, |this| {
                                this.child(ui::tag(
                                    "No checksum",
                                    color(kelowa_ui::WARNING),
                                    alpha(kelowa_ui::WARNING, 0.12),
                                ))
                            }),
                    ),
            );
        let asset_row = if installable {
            asset_row.child(ui::tag(
                "Selected for this device",
                color(kelowa_ui::ACCENT),
                alpha(kelowa_ui::ACCENT, 0.12),
            ))
        } else {
            asset_row.child(
                ui::button(
                    format!("asset-{}", asset.name),
                    "Download",
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(move |app, _, _, cx| {
                    let repo = repo_for_install.clone();
                    let release = release_for_install.clone();
                    let name = asset_name.clone();
                    let action = "Download";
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
            )
        };
        assets = assets.child(asset_row);
    }
    card.child(assets)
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

fn downloads(app: &mut KelowaApp, cx: &mut Context<KelowaApp>) -> AnyElement {
    let mut page = div().v_flex().gap(px(18.)).w_full().min_w(px(0.));
    let active_operation = app
        .operation
        .as_ref()
        .filter(|operation| !operation.finished);
    let in_progress = app
        .downloads
        .iter()
        .filter(|row| matches!(row.status.as_str(), "downloading" | "installing"))
        .count();
    let completed = app
        .downloads
        .iter()
        .filter(|row| matches!(row.status.as_str(), "verified" | "downloaded" | "installed"))
        .count();
    let failed = app
        .downloads
        .iter()
        .filter(|row| row.status == "failed")
        .count();
    page = page.child(
        div()
            .h_flex()
            .flex_wrap()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(color(kelowa_ui::TEXT_MUTED))
                    .child(if app.settings.language == "es" {
                        format!(
                            "{} eventos recientes · {}",
                            app.downloads.len(),
                            app.services.paths.downloads_dir().display()
                        )
                    } else {
                        format!(
                            "{} recent events · {}",
                            app.downloads.len(),
                            app.services.paths.downloads_dir().display()
                        )
                    }),
            )
            .child(
                ui::button(
                    "choose-local-package",
                    "Install local file",
                    ButtonTone::Primary,
                )
                .on_click(cx.listener(|app, _, _, cx| app.open_local_file_picker(cx))),
            )
            .child(
                ui::button(
                    "open-downloads",
                    "Open downloads folder",
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    if let Err(error) = app.services.open_downloads_directory() {
                        app.push_toast(error.user_message(), false, cx);
                    }
                })),
            )
            .when(
                app.downloads
                    .iter()
                    .any(|item| !matches!(item.status.as_str(), "downloading" | "installing")),
                |row| {
                    row.child(
                        ui::button("clear-downloads", "Delete all downloads", ButtonTone::Ghost)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.confirm_delete_downloads(cx);
                            })),
                    )
                },
            ),
    );

    if active_operation.is_some()
        || !app.operation_queue.is_empty()
        || !app.operation_history.is_empty()
    {
        let mut activity = div().v_flex().gap_2().w_full();
        if let Some(operation) = active_operation {
            let id = operation.id;
            activity = activity.child(
                div()
                    .v_flex()
                    .gap_2()
                    .w_full()
                    .p(px(12.))
                    .rounded(px(10.))
                    .bg(alpha(kelowa_ui::ACCENT, 0.08))
                    .border_1()
                    .border_color(alpha(kelowa_ui::ACCENT, 0.25))
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_3()
                            .child(ui::icon(IconName::Download, 15., color(kelowa_ui::ACCENT)))
                            .child(
                                div()
                                    .v_flex()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(operation.label.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(color(kelowa_ui::TEXT_MUTED))
                                            .child(operation.message.clone()),
                                    ),
                            )
                            .when_some(operation.fraction, |row, fraction| {
                                row.child(
                                    div()
                                        .text_size(px(11.))
                                        .child(format!("{:.0}%", fraction * 100.)),
                                )
                            })
                            .child(
                                ui::button(
                                    format!("cancel-operation-{id}"),
                                    if app.settings.language == "es" {
                                        "Cancelar"
                                    } else {
                                        "Cancel"
                                    },
                                    ButtonTone::Ghost,
                                )
                                .on_click(cx.listener(
                                    move |app, _, _, cx| {
                                        app.services.cancel_operation_by_id(id);
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .when_some(operation.fraction, |card, fraction| {
                        card.child(kelowa_ui::progress_track(Some(fraction)))
                    }),
            );
        }
        for operation in &app.operation_queue {
            let id = operation.id;
            activity = activity.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(kelowa_ui::theme::card_surface())
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .child(ui::icon(IconName::Clock, 14., color(kelowa_ui::TEXT_MUTED)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .text_size(px(11.5))
                            .child(operation.label.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child(if app.settings.language == "es" {
                                "En espera"
                            } else {
                                "Queued"
                            }),
                    )
                    .child(
                        ui::button(
                            format!("cancel-queued-operation-{id}"),
                            "Remove from queue",
                            ButtonTone::Ghost,
                        )
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.services.cancel_operation_by_id(id);
                            cx.notify();
                        })),
                    ),
            );
        }
        let mut history_count = 0usize;
        for operation in &app.operation_history {
            if history_count >= 8
                || active_operation.is_some_and(|active| active.id as i64 == operation.id)
                || app
                    .operation_queue
                    .iter()
                    .any(|queued| queued.id as i64 == operation.id)
            {
                continue;
            }
            history_count += 1;
            let (icon, tint) = match operation.status.as_str() {
                "completed" => (IconName::Package, kelowa_ui::TEXT_MUTED),
                "failed" | "interrupted" => (IconName::CircleAlert, kelowa_ui::ERROR),
                _ => (IconName::CircleX, kelowa_ui::TEXT_MUTED),
            };
            let retry_entry = operation
                .label
                .strip_prefix("Installing ")
                .and_then(|name| {
                    app.catalog_recent
                        .iter()
                        .chain(app.search_results.iter())
                        .chain(app.category_entries.iter())
                        .chain(app.appimage_catalog.iter())
                        .chain(app.flathub_trending.iter().map(|item| &item.entry))
                        .chain(app.flathub_popular.iter().map(|item| &item.entry))
                        .find(|entry| entry.name == name)
                        .cloned()
                });
            let retry_setup = operation.label == "Setting up Flathub";
            let retryable = matches!(operation.status.as_str(), "failed" | "interrupted");
            let retry_service = retry_setup.then(|| app.services.clone());
            let history_message = ui::tr(
                &operation
                    .error
                    .clone()
                    .unwrap_or_else(|| operation.message.clone()),
            );
            activity = activity.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .p(px(9.))
                    .child(ui::icon(icon, 14., color(tint)))
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.))
                                    .child(ui::tr(&operation.label)),
                            )
                            .when(retryable && !history_message.is_empty(), |row| {
                                row.child(
                                    div()
                                        .truncate()
                                        .text_size(px(10.))
                                        .text_color(color(kelowa_ui::ERROR))
                                        .child(history_message.clone()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(color(kelowa_ui::TEXT_MUTED))
                            .child(ui::tr(&operation.status)),
                    )
                    .when(retryable && (retry_entry.is_some() || retry_setup), |row| {
                        if let Some(entry) = retry_entry {
                            row.child(
                                ui::button(
                                    format!("retry-operation-{}", operation.id),
                                    "Retry",
                                    ButtonTone::Secondary,
                                )
                                .on_click(cx.listener(
                                    move |app, _, _, cx| {
                                        app.services.install_app(entry.clone());
                                        cx.notify();
                                    },
                                )),
                            )
                        } else if let Some(services) = retry_service {
                            row.child(
                                ui::button(
                                    format!("retry-operation-{}", operation.id),
                                    "Retry",
                                    ButtonTone::Secondary,
                                )
                                .on_click(cx.listener(
                                    move |_, _, _, cx| {
                                        services.setup_flatpak();
                                        cx.notify();
                                    },
                                )),
                            )
                        } else {
                            row
                        }
                    }),
            );
        }
        page = page
            .child(ui::section(
                if app.settings.language == "es" {
                    "Actividad"
                } else {
                    "Activity"
                },
                Some(
                    if app.settings.language == "es" {
                        "Instalaciones, actualizaciones y descargas"
                    } else {
                        "Installs, updates and downloads"
                    }
                    .to_string(),
                ),
                None,
            ))
            .child(activity);
    }

    if !app.downloads.is_empty() {
        page = page.child(
            div()
                .h_flex()
                .flex_wrap()
                .gap_2()
                .w_full()
                .child(ui::stat(
                    ui::tr("In progress"),
                    in_progress.to_string(),
                    Tone::Accent,
                ))
                .child(ui::stat(
                    ui::tr("Completed"),
                    completed.to_string(),
                    Tone::Success,
                ))
                .child(ui::stat(
                    ui::tr("Failed"),
                    failed.to_string(),
                    if failed > 0 {
                        Tone::Warning
                    } else {
                        Tone::Neutral
                    },
                )),
        );
    }

    if app.downloads.len() > 1 {
        page = page.child(
            div().h_flex().justify_end().child(
                ui::button(
                    "downloads-sort",
                    format!(
                        "{}: {}",
                        if app.settings.language == "es" {
                            "Ordenar"
                        } else {
                            "Sort"
                        },
                        app.downloads_sort.label(app.settings.language == "es")
                    ),
                    ButtonTone::Secondary,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.downloads_sort = app.downloads_sort.next();
                    cx.notify();
                })),
            ),
        );
    }

    if app.downloads.is_empty() {
        page = page.child(kelowa_ui::empty_state_plain(
            ui::tr("No downloads yet"),
            ui::tr("Install a local package or download a release to see it here."),
        ));
    } else {
        let mut rows = div().v_flex().gap_2().w_full();
        let mut downloads = app.downloads.clone();
        match app.downloads_sort {
            ListSort::Recent => {
                downloads.sort_by_key(|row| std::cmp::Reverse((row.created_at, row.id)))
            }
            ListSort::Name => downloads.sort_by_key(|row| row.name.to_lowercase()),
            ListSort::Source => {
                downloads.sort_by_key(|row| (row.status.clone(), std::cmp::Reverse(row.created_at)))
            }
        }
        for row in downloads {
            let pending = matches!(row.status.as_str(), "downloading" | "installing");
            let row_id = row.id;
            let row_path = PathBuf::from(&row.path);
            let can_install = !pending
                && matches!(row.status.as_str(), "downloaded" | "verified" | "failed")
                && app.services.inspect_local_file(&row_path).is_ok();
            let owns_file =
                row_path.starts_with(app.services.paths.downloads_dir()) && row_path.is_file();
            let managed_appimage = app.services.paths.local_bin_dir().join(format!(
                "{}.AppImage",
                kelowa_core::util::safe_file_name(&row.app_id)
            ));
            let can_open_app = row.status == "installed"
                && managed_appimage.is_file()
                && (row.app_id.starts_with("github.") || row.app_id.starts_with("local."));
            rows = rows.child(
                div()
                    .id(format!("download-{}", row.id))
                    .v_flex()
                    .gap_2()
                    .w_full()
                    .p(px(13.))
                    .rounded(px(11.))
                    .bg(kelowa_ui::theme::card_surface())
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .child(
                        div()
                            .h_flex()
                            .flex_wrap()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(color(kelowa_ui::TEXT))
                                    .child(row.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(color(kelowa_ui::TEXT_MUTED))
                                    .child(ui::tr(&row.status)),
                            )
                            .when_some(row.size, |this, size| {
                                this.child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(color(kelowa_ui::TEXT_MUTED))
                                        .child(human_bytes(size)),
                                )
                            })
                            .when(can_install, |this| {
                                let path = row_path.clone();
                                this.child(
                                    ui::button(
                                        format!("install-download-{row_id}"),
                                        "Install",
                                        ButtonTone::Secondary,
                                    )
                                    .on_click(cx.listener(
                                        move |app, _, _, cx| {
                                            app.enqueue_local_file(path.clone(), cx)
                                        },
                                    )),
                                )
                            })
                            .when(can_open_app, |this| {
                                let path = managed_appimage.clone();
                                let app_id = row.app_id.clone();
                                this.child(
                                    ui::button(
                                        format!("open-installed-{row_id}"),
                                        "Open",
                                        ButtonTone::Secondary,
                                    )
                                    .on_click(cx.listener(
                                        move |app, _, _, cx| {
                                            if let Err(error) =
                                                kelowa_desktop::launch::launch_managed_appimage(
                                                    &app_id, &path,
                                                )
                                            {
                                                app.push_toast(error.user_message(), false, cx);
                                            }
                                        },
                                    )),
                                )
                            })
                            .when(
                                !row.path.is_empty()
                                    && row_path.parent().is_some_and(|parent| parent.is_dir()),
                                |this| {
                                    let path = row_path.clone();
                                    this.child(
                                        ui::button(
                                            format!("show-download-{row_id}"),
                                            "Show in folder",
                                            ButtonTone::Ghost,
                                        )
                                        .on_click(
                                            cx.listener(move |app, _, _, cx| {
                                                if let Err(error) =
                                                    app.services.open_file_location(&path)
                                                {
                                                    app.push_toast(error.user_message(), false, cx);
                                                }
                                            }),
                                        ),
                                    )
                                },
                            )
                            .when(!pending, |this| {
                                this.child(
                                    ui::button(
                                        format!("delete-download-{row_id}"),
                                        if owns_file {
                                            "Delete file"
                                        } else {
                                            "Remove record"
                                        },
                                        ButtonTone::Ghost,
                                    )
                                    .on_click(cx.listener(
                                        move |app, _, _, cx| {
                                            app.services.delete_download(row_id);
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(10.5))
                            .text_color(alpha(kelowa_ui::TEXT_MUTED, 0.8))
                            .child(row.path.clone()),
                    )
                    .when_some(row.sha256.clone(), |this, sha| {
                        this.child(
                            div()
                                .truncate()
                                .text_size(px(10.))
                                .text_color(alpha(kelowa_ui::TEXT_MUTED, 0.65))
                                .child(format!("SHA-256 {sha}")),
                        )
                    })
                    .when_some(row.error.clone(), |this, error| {
                        this.child(
                            div()
                                .text_size(px(10.5))
                                .text_color(color(kelowa_ui::ERROR))
                                .child(error),
                        )
                    }),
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
            .child(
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
                        .p(px(11.))
                        .rounded(px(9.))
                        .bg(kelowa_ui::theme::card_surface())
                        .border_1()
                        .border_color(kelowa_ui::theme::outline())
                        .child(ui::icon(
                            if *ok { IconName::Check } else { IconName::Info },
                            15.,
                            color(if *ok { kelowa_ui::SUCCESS } else { kelowa_ui::WARNING }),
                        ))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(color(kelowa_ui::TEXT_MUTED))
                                .child(message.clone()),
                        ),
                )
            })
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
