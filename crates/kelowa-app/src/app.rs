//! Root view: state, event pump, navigation, sidebar and window chrome.

use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use kelowa_desktop::effects::{Capabilities, Target};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::color_picker::{ColorPickerEvent, ColorPickerState};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{Icon, ThemeMode, TitleBar};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use kelowa_backends::detect::SystemInfo;
use kelowa_backends::flatpak::FlatpakRemote;
use kelowa_backends::github::{Repo, TrendingRepo};
use kelowa_catalog::flathub::TrendingApp;
use kelowa_core::Settings;
use kelowa_core::config::{Density, ThemeChoice};
use kelowa_core::model::{
    AppEntry, Backend, IconRef, InstalledApp, ProgressEvent, Release, Update,
};
use kelowa_database::{DownloadRow, OperationRow};
use kelowa_ui::{ACCENT, BG, ELEVATED, ERROR, SUCCESS, SURFACE, TEXT, TEXT_MUTED, alpha, color};

use crate::services::{AppEvent, Contributor, Services};
use crate::ui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Discover,
    /// Search results shown when the global search field is used; not a sidebar tab.
    Explore,
    Categories,
    Installed,
    Updates,
    Github,
    Sources,
    Downloads,
    Settings,
    About,
    /// A full application page opened from any catalogue card. It is not a
    /// sidebar destination because it always has an application context.
    Details,
}

#[derive(Clone)]
struct NavigationState {
    page: Page,
    selected: Option<AppEntry>,
    github_repo: Option<String>,
    category: Option<String>,
    search_query: String,
    collection: Option<DiscoverCollection>,
}

impl NavigationState {
    fn same_place(&self, other: &Self) -> bool {
        self.page == other.page
            && self.selected.as_ref().map(|entry| &entry.key)
                == other.selected.as_ref().map(|entry| &entry.key)
            && self.github_repo == other.github_repo
            && self.category == other.category
            && self.search_query == other.search_query
            && self.collection.as_ref().map(|collection| &collection.title)
                == other
                    .collection
                    .as_ref()
                    .map(|collection| &collection.title)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListSort {
    Recent,
    Name,
    Source,
}

impl ListSort {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Recent => Self::Name,
            Self::Name => Self::Source,
            Self::Source => Self::Recent,
        }
    }
    pub(crate) fn label(self, spanish: bool) -> &'static str {
        if ui::is_pt_br() {
            return match self {
                Self::Name => "Nome",
                Self::Recent => "Mais recentes",
                Self::Source => "Fonte / status",
            };
        }
        match (self, spanish) {
            (Self::Recent, true) => "Más recientes",
            (Self::Recent, false) => "Most recent",
            (Self::Name, true) => "Nombre",
            (Self::Name, false) => "Name",
            (Self::Source, true) => "Origen / estado",
            (Self::Source, false) => "Source / status",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CategorySort {
    Name,
    RecentlyUpdated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CatalogSourceFilter {
    All,
    Flatpak,
    AppImage,
}

impl CategorySort {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Name => Self::RecentlyUpdated,
            Self::RecentlyUpdated => Self::Name,
        }
    }

    pub(crate) fn label(self, spanish: bool) -> &'static str {
        if ui::is_pt_br() {
            return match self {
                Self::Name => "Nome",
                Self::RecentlyUpdated => "Atualizados recentemente",
            };
        }
        match (self, spanish) {
            (Self::Name, true) => "Nombre",
            (Self::Name, false) => "Name",
            (Self::RecentlyUpdated, true) => "Actualizadas recientemente",
            (Self::RecentlyUpdated, false) => "Recently updated",
        }
    }
}

impl Page {
    pub const ALL: [Page; 8] = [
        Page::Discover,
        Page::Categories,
        Page::Installed,
        Page::Updates,
        Page::Sources,
        Page::Downloads,
        Page::Settings,
        Page::About,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Page::Discover => "discover",
            Page::Explore => "search",
            Page::Categories => "categories",
            Page::Installed => "installed",
            Page::Updates => "updates",
            Page::Github => "github",
            Page::Sources => "sources",
            Page::Downloads => "downloads",
            Page::Settings => "settings",
            Page::About => "about",
            Page::Details => "details",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Page::Discover => "Discover",
            Page::Explore => "Search results",
            Page::Categories => "Categories",
            Page::Installed => "Installed",
            Page::Updates => "Updates",
            Page::Github => "GitHub Releases",
            Page::Sources => "Sources",
            Page::Downloads => "Downloads",
            Page::Settings => "Settings",
            Page::About => "About",
            Page::Details => "Application",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Page::Discover => IconName::Sparkles,
            Page::Explore => IconName::Search,
            Page::Categories => IconName::LayoutGrid,
            Page::Installed => IconName::Package,
            Page::Updates => IconName::RefreshCw,
            Page::Github => IconName::Github,
            Page::Sources => IconName::Layers,
            Page::Downloads => IconName::Download,
            Page::Settings => IconName::Settings,
            Page::About => IconName::Info,
            Page::Details => IconName::Info,
        }
    }

    pub fn from_id(id: &str) -> Page {
        Page::ALL
            .into_iter()
            .find(|page| page.id() == id)
            .unwrap_or(Page::Discover)
    }
}

/// A small, licensed subset of the Lucide pack shipped by Sonora. Keeping the
/// glyphs as embedded bytes makes their rendering independent from the icon
/// theme installed on the host, while the remaining less common symbols keep
/// using GPUI Kit's Lucide catalogue.
fn sonora_sidebar_icon(page: Page, size: f32, tint: Hsla) -> Icon {
    let bytes: Option<&'static [u8]> = match page {
        Page::Discover => Some(include_bytes!(
            "../../../assets/third_party/sonora-lucide/house.svg"
        )),
        Page::Explore => Some(include_bytes!("../../../assets/third_party/sonora-lucide/search.svg")),
        Page::Categories => Some(include_bytes!(
            "../../../assets/third_party/sonora-lucide/layout-grid.svg"
        )),
        Page::Updates => Some(include_bytes!(
            "../../../assets/third_party/sonora-lucide/refresh-cw.svg"
        )),
        Page::Downloads => Some(include_bytes!(
            "../../../assets/third_party/sonora-lucide/download.svg"
        )),
        Page::Settings => Some(include_bytes!(
            "../../../assets/third_party/sonora-lucide/settings.svg"
        )),
        Page::About => None,
        Page::Installed => Some(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 7l9-4 9 4v10l-9 4-9-4zM3 7l9 4 9-4M12 11v10"/></svg>"#),
        Page::Sources => Some(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 7l9-4 9 4-9 4zM3 12l9 4 9-4M3 17l9 4 9-4"/></svg>"#),
        Page::Github | Page::Details => None,
    };
    match bytes {
        Some(bytes) => Icon::default().data(bytes).size(px(size)).text_color(tint),
        None => Icon::new(page.icon()).size(px(size)).text_color(tint),
    }
}

fn sonora_panel_icon(open: bool, size: f32, tint: Hsla) -> Icon {
    let bytes: &'static [u8] = if open {
        include_bytes!("../../../assets/third_party/sonora-lucide/panel-left-open.svg")
    } else {
        include_bytes!("../../../assets/third_party/sonora-lucide/panel-left-close.svg")
    };
    Icon::default().data(bytes).size(px(size)).text_color(tint)
}

pub struct OperationState {
    pub id: u64,
    pub key: String,
    pub label: String,
    pub message: String,
    pub fraction: Option<f32>,
    pub logs: Vec<String>,
    pub finished: bool,
    pub ok: bool,
    /// Inside a package-manager transaction: cancelling now is risky.
    pub critical: bool,
}

pub struct Toast {
    pub id: u64,
    pub message: String,
    pub ok: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DiscoverCarousel {
    Spotlight,
    Essential,
    Trending,
    RecentlyUpdated,
    GitHubMonthly,
    GitHub,
    AppImagePopular,
    AppImageRecent,
}

#[derive(Clone)]
pub(crate) struct DiscoverCollection {
    pub title: String,
    pub entries: Arc<Vec<AppEntry>>,
    pub sort: Option<CategorySort>,
    pub visible: usize,
}

pub(crate) const DISCOVER_SPOTLIGHT_ITEMS: usize = 5;

pub(crate) fn flathub_trending_split(total: usize) -> (usize, usize) {
    let spotlight = total.min(DISCOVER_SPOTLIGHT_ITEMS);
    (spotlight, total - spotlight)
}

pub(crate) struct DiscoverCarouselState {
    pub scroll: ScrollHandle,
    pub index: usize,
    pub hovered: bool,
    pub pause_until: Option<Instant>,
}

impl Default for DiscoverCarouselState {
    fn default() -> Self {
        Self {
            scroll: ScrollHandle::new(),
            index: 0,
            hovered: false,
            pause_until: None,
        }
    }
}

impl DiscoverCarouselState {
    fn scroll_to_item_start(&self, index: usize) {
        let Some(item_bounds) = self.scroll.bounds_for_item(index) else {
            self.scroll.scroll_to_top_of_item(index);
            return;
        };
        let viewport = self.scroll.bounds();
        let max_offset = self.scroll.max_offset();
        let offset = self.scroll.offset();
        let x = (viewport.left() - item_bounds.left()).clamp(-max_offset.x, px(0.));
        self.scroll.set_offset(point(x, offset.y));
    }

    fn nearest_item(&self, count: usize) -> usize {
        let current_offset = self.scroll.offset().x;
        let viewport_left = self.scroll.bounds().left();
        let max_offset = self.scroll.max_offset().x;
        let mut nearest = None;
        for index in 0..count {
            let Some(bounds) = self.scroll.bounds_for_item(index) else {
                continue;
            };
            let target_offset = (viewport_left - bounds.left()).clamp(-max_offset, px(0.));
            let distance = if current_offset > target_offset {
                current_offset - target_offset
            } else {
                target_offset - current_offset
            };
            if nearest.is_none_or(|(_, nearest_distance)| distance < nearest_distance) {
                nearest = Some((index, distance));
            }
        }
        nearest
            .map(|(index, _)| index)
            .unwrap_or_else(|| self.index.min(count.saturating_sub(1)))
    }
}

#[derive(Clone)]
pub(crate) enum ConfirmAction {
    Remove(Box<InstalledApp>),
    Install(Box<AppEntry>),
    Upgrade(Backend),
    ReleaseAsset {
        repo: String,
        release: Box<Release>,
        name: String,
    },
    LocalFile(PathBuf),
    ConvertPackage(PathBuf),
    DeleteDownloads,
    DeleteDownloadFile(i64),
    RemoveDownloadRecord(i64),
    ClearDownloadHistory,
    ClearOperationHistory,
    CloseAfterOperation,
    CancelOperation,
}

pub(crate) struct Confirmation {
    title: String,
    detail: String,
    action_label: String,
    action: ConfirmAction,
}

#[derive(Clone, PartialEq, Eq)]
struct TranslationKey {
    language: &'static str,
    source: String,
    name: String,
}

pub struct KelowaApp {
    pub(crate) services: Arc<Services>,
    navigation_back: Vec<NavigationState>,
    navigation_forward: Vec<NavigationState>,
    history_restoring: bool,
    pending_local_files: VecDeque<PathBuf>,
    pub(crate) settings: Settings,
    pub(crate) settings_appearance: bool,
    pub(crate) page: Page,
    /// Page that opened the current application detail view, so "Back"
    /// returns to the list the user actually came from.
    detail_origin: Page,
    pub(crate) sidebar_collapsed: bool,
    sidebar_width: f32,
    sidebar_resizing: bool,
    pub(crate) capabilities: Capabilities,
    pub(crate) opacity_slider: Entity<SliderState>,
    pub(crate) accent_picker: Entity<ColorPickerState>,
    applied_background: WindowBackgroundAppearance,
    effects_tx: tokio::sync::watch::Sender<(u8, bool)>,
    pub(crate) hovered_nav: Option<Page>,

    pub(crate) catalog_recent: Vec<AppEntry>,
    pub(crate) catalog_categories: Vec<(String, usize)>,
    pub(crate) catalog_category_identities: HashMap<String, HashSet<String>>,
    pub(crate) catalog_identities: HashSet<String>,
    pub(crate) catalog_count: usize,
    pub(crate) catalog_loading: Option<String>,
    pub(crate) catalog_error: Option<String>,
    pub(crate) flathub_trending: Vec<TrendingApp>,
    pub(crate) flathub_popular: Vec<TrendingApp>,
    pub(crate) flathub_popular_loaded: bool,
    pub(crate) featured_apps: Vec<AppEntry>,
    pub(crate) featured_active_key: Option<String>,
    pub(crate) featured_generation: u64,
    pub(crate) featured_screenshots_requested: HashSet<String>,
    pub(crate) featured_screenshot_validation_pending: HashSet<String>,
    pub(crate) featured_screenshot_validation_done: HashSet<String>,
    pub(crate) featured_screenshot_paths: HashMap<String, Option<crate::featured::FeaturedVisual>>,
    pub(crate) flathub_trending_loading: bool,
    pub(crate) flathub_trending_error: Option<String>,
    pub(crate) github_trending: Vec<TrendingRepo>,
    pub(crate) github_monthly_trending: Vec<TrendingRepo>,
    pub(crate) github_monthly_trending_loading: bool,
    pub(crate) github_monthly_trending_error: Option<String>,
    pub(crate) github_trending_loading: bool,
    pub(crate) github_trending_error: Option<String>,
    pub(crate) appimage_catalog: Vec<AppEntry>,
    pub(crate) appimage_catalog_loading: bool,
    pub(crate) appimage_catalog_error: Option<String>,
    pub(crate) appimage_catalog_partial: bool,
    pub(crate) discover_carousels: HashMap<DiscoverCarousel, DiscoverCarouselState>,
    pub(crate) discover_collection: Option<DiscoverCollection>,
    pub(crate) discover_collection_search: Entity<InputState>,
    pub(crate) discover_content_width: f32,
    pub(crate) discover_github_monthly: bool,
    pub(crate) discover_scroll_offset: Point<Pixels>,

    pub(crate) installed: Vec<InstalledApp>,
    pub(crate) updates: Vec<Update>,
    pub(crate) updates_stale: bool,
    pub(crate) updates_checking: bool,
    pub(crate) updates_loaded: bool,
    pub(crate) updates_last_checked: Option<std::time::SystemTime>,
    pub(crate) updates_selected: HashSet<String>,
    pub(crate) updates_filter: &'static str,
    pub(crate) updates_search: Entity<InputState>,
    pub(crate) updates_sort: &'static str,
    pub(crate) updates_expanded: Option<String>,
    pub(crate) updates_show_reviews: bool,
    pub(crate) updates_limit: usize,
    pub(crate) system_packages: Vec<InstalledApp>,
    pub(crate) system_packages_loaded: bool,
    pub(crate) show_system_packages: bool,
    pub(crate) installed_sort: ListSort,
    pub(crate) installed_grid: bool,
    pub(crate) installed_limit: usize,
    pub(crate) installed_filter: String,
    pub(crate) installed_search: Entity<InputState>,
    pub(crate) hovered_card: Option<String>,
    pub(crate) downloads_sort: ListSort,
    pub(crate) downloads_search: Entity<InputState>,
    pub(crate) downloads_files_search: Entity<InputState>,
    pub(crate) downloads_filter: &'static str,
    pub(crate) downloads_tab: &'static str,
    pub(crate) downloads_menu: Option<i64>,
    pub(crate) downloads_details: Option<i64>,
    pub(crate) downloads_options_open: bool,
    pub(crate) downloads_limit: usize,
    pub(crate) system: Option<SystemInfo>,
    pub(crate) remotes: Vec<FlatpakRemote>,
    pub(crate) remotes_loaded: bool,
    pub(crate) sources_expanded: HashSet<String>,
    pub(crate) sources_other_expanded: bool,
    pub(crate) sources_detecting: bool,
    pub(crate) downloads: Vec<DownloadRow>,
    pub(crate) operation_queue: Vec<OperationState>,
    pub(crate) operation_history: Vec<OperationRow>,
    pub(crate) operation_status_counts: HashMap<String, usize>,

    pub(crate) github_query: Entity<InputState>,
    pub(crate) github_results: Vec<Repo>,
    pub(crate) github_selected_repo: Option<Repo>,
    pub(crate) release_history: Vec<Release>,
    pub(crate) github_release: Option<Release>,
    pub(crate) github_loading: bool,
    pub(crate) github_error: Option<String>,
    pub(crate) github_repo: Option<String>,
    github_generation: u64,
    github_origin: Page,
    pub(crate) release_versions_open: bool,
    pub(crate) github_release_expanded: bool,
    pub(crate) github_assets_expanded: bool,
    pub(crate) detail_menu_open: bool,
    pub(crate) github_readme_expanded: bool,
    pub(crate) readmes: HashMap<String, String>,
    pub(crate) readme_pending: HashSet<String>,
    pub(crate) github_screenshots: HashMap<String, Vec<PathBuf>>,
    pub(crate) github_screenshots_pending: HashSet<String>,
    pub(crate) github_icons: HashMap<String, PathBuf>,
    pub(crate) github_icons_pending: HashSet<String>,

    pub(crate) search_input: Entity<InputState>,
    pub(crate) search_query: String,
    search_origin: Page,
    pub(crate) search_results: Vec<AppEntry>,
    pub(crate) search_local_loading: bool,
    pub(crate) search_local_error: Option<String>,
    pub(crate) search_github_results: Vec<Repo>,
    pub(crate) search_github_error: Option<String>,
    pub(crate) search_github_loading: bool,
    pub(crate) apt_results: Vec<AppEntry>,
    pub(crate) aur_results: Vec<kelowa_backends::AurPackage>,
    pub(crate) aur_status: Option<String>,
    pub(crate) search_generation: u64,

    pub(crate) selected: Option<AppEntry>,
    pub(crate) category: Option<String>,
    pub(crate) category_entries: Vec<AppEntry>,
    pub(crate) category_view_key: Option<String>,
    pub(crate) category_view_entries: Vec<AppEntry>,
    pub(crate) category_view_total: usize,
    pub(crate) category_view_subcategories: Vec<String>,
    pub(crate) category_icons_requested: HashSet<String>,
    pub(crate) appimage_catalog_revision: u64,
    pub(crate) category_sort: CategorySort,
    pub(crate) category_loading: bool,
    pub(crate) category_generation: u64,
    pub(crate) category_error: Option<String>,
    pub(crate) category_source: CatalogSourceFilter,
    pub(crate) category_search: Entity<InputState>,
    pub(crate) category_app_search: Entity<InputState>,
    pub(crate) category_subcategory: Option<String>,
    pub(crate) icons: HashMap<String, PathBuf>,
    pub(crate) screenshots: HashMap<String, Vec<PathBuf>>,
    flathub_stats: HashMap<String, u64>,
    flathub_stats_pending: HashSet<String>,
    flatpak_metadata: HashMap<String, (Option<u64>, Option<String>)>,
    flatpak_metadata_pending: HashSet<String>,
    pub(crate) screenshot_index: usize,
    gallery_scroll: ScrollHandle,
    repo_screenshot_index: usize,
    repo_gallery_scroll: ScrollHandle,
    pub(crate) page_scroll: ScrollHandle,
    expanded_screenshot: Option<usize>,
    preview_images: Vec<PathBuf>,
    preview_focus: FocusHandle,
    description_expanded: bool,
    translating: Option<TranslationKey>,
    translated: Option<(TranslationKey, String)>,
    translated_visible: bool,
    translation_paused: Option<TranslationKey>,

    pub(crate) operation: Option<OperationState>,
    pub(crate) about_update_status: Option<(String, bool)>,
    pub(crate) contributors: Vec<Contributor>,
    pub(crate) contributors_loading: bool,
    pub(crate) contributors_error: Option<String>,
    pub(crate) self_update_available: Option<String>,
    pub(crate) self_update_dismissed: bool,
    pub(crate) restart_update_ready: bool,
    close_when_operation_finishes: bool,
    pub(crate) interrupted_install: Option<String>,
    /// True when a previous run stopped inside the Flatpak setup; the value
    /// says whether it was inside the package-manager transaction.
    pub(crate) interrupted_setup: Option<bool>,
    pub(crate) confirmation: Option<Confirmation>,
    pub(crate) toasts: Vec<Toast>,
    next_toast: u64,

    _subscriptions: Vec<Subscription>,
}

impl KelowaApp {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        services: Arc<Services>,
        events: async_channel::Receiver<AppEvent>,
        settings: Settings,
    ) -> Self {
        apply_theme(window, cx, &settings);

        let target = Target::for_window(window);
        let (effects_tx, mut effects_rx) =
            tokio::sync::watch::channel((settings.window_opacity, settings.blur));
        let events_tx = services.tx.clone();
        services.runtime.spawn(async move {
            loop {
                let (percent, blur) = *effects_rx.borrow_and_update();
                let result = tokio::task::spawn_blocking(move || {
                    kelowa_desktop::effects::configure(target, percent, blur)
                })
                .await;
                let caps = match result {
                    Ok(Ok(caps)) => caps,
                    error => {
                        tracing::warn!(?error, "Window composition unavailable");
                        Capabilities::default()
                    }
                };
                if events_tx.send(AppEvent::WindowEffects(caps)).await.is_err()
                    || effects_rx.changed().await.is_err()
                {
                    break;
                }
            }
        });
        let opacity_slider = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .default_value(settings.window_opacity as f32)
        });
        let accent_picker = cx.new(|cx| {
            ColorPickerState::new(window, cx)
                .default_value(rgb(kelowa_ui::theme::accent(&settings.accent)))
        });

        let search_placeholder = if ui::is_pt_br() {
            "Buscar apps, pacotes e projetos no GitHub"
        } else if settings.language == "es" {
            "Buscar apps, paquetes y GitHub"
        } else {
            "Search apps, packages and GitHub"
        };
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder(search_placeholder));
        let github_query = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if ui::is_pt_br() {
                "Buscar projetos no GitHub, ex.: zed-industries/zed"
            } else {
                "Search GitHub projects, e.g. zed-industries/zed"
            })
        });
        let installed_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if ui::is_pt_br() {
                "Buscar aplicativos instalados"
            } else {
                "Search installed apps"
            })
        });
        let downloads_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if ui::is_pt_br() {
                "Buscar atividades…"
            } else if settings.language == "es" {
                "Buscar actividad…"
            } else {
                "Search activity…"
            })
        });
        let downloads_files_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if ui::is_pt_br() {
                "Buscar arquivos…"
            } else if settings.language == "es" {
                "Buscar archivos…"
            } else {
                "Search files…"
            })
        });
        let updates_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if ui::is_pt_br() {
                "Buscar atualizações…"
            } else if settings.language == "es" {
                "Buscar actualizaciones…"
            } else {
                "Search updates…"
            })
        });
        let category_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if ui::is_pt_br() {
                "Buscar categorias..."
            } else if settings.language == "es" {
                "Buscar categorías..."
            } else {
                "Search categories..."
            })
        });
        let category_app_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if ui::is_pt_br() {
                "Buscar aplicativos..."
            } else if settings.language == "es" {
                "Buscar aplicaciones..."
            } else {
                "Search applications..."
            })
        });
        let discover_collection_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if ui::is_pt_br() {
                "Buscar nesta coleção..."
            } else if settings.language == "es" {
                "Buscar en la colección..."
            } else {
                "Search this collection..."
            })
        });

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(
            &search_input,
            |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.on_search_changed(cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &discover_collection_search,
            |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change)
                    && this.page == Page::Explore
                    && this.discover_collection.is_some()
                {
                    cx.notify();
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &github_query,
            |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.run_github_search(cx);
                }
            },
        ));

        subscriptions.push(
            cx.subscribe(&opacity_slider, |this: &mut Self, _, event, cx| {
                match event {
                    SliderEvent::Change(SliderValue::Single(value)) => {
                        // Preview immediately while dragging. Persisting waits
                        // for release so the configuration file is not written
                        // dozens of times per second.
                        this.settings.window_opacity = *value as u8;
                        kelowa_ui::theme::set_glass(
                            this.settings.window_opacity,
                            this.settings.blur,
                        );
                        gpui_kit::component::Theme::global_mut(cx).colors.background = color(BG);
                        cx.notify();
                    }
                    SliderEvent::Release(SliderValue::Single(value)) => {
                        this.settings.window_opacity = *value as u8;
                        kelowa_ui::theme::set_glass(
                            this.settings.window_opacity,
                            this.settings.blur,
                        );
                        gpui_kit::component::Theme::global_mut(cx).colors.background = color(BG);
                        this.save_preferences();
                        cx.notify();
                    }
                    _ => {}
                }
            }),
        );
        subscriptions.push(cx.subscribe_in(
            &accent_picker,
            window,
            |this: &mut Self, _, event: &ColorPickerEvent, window, cx| {
                let ColorPickerEvent::Change(Some(color)) = event else {
                    return;
                };
                let accent = hsla_to_hex(*color);
                if this.settings.accent != accent {
                    this.settings.accent = accent;
                    this.persist(window, cx);
                }
            },
        ));
        subscriptions.push(
            cx.observe_window_appearance(window, |this: &mut Self, window, cx| {
                if this.settings.theme == ThemeChoice::System {
                    apply_theme(window, cx, &this.settings);
                    cx.notify();
                }
            }),
        );
        let page = Page::from_id(&settings.last_page);
        let sidebar_collapsed = settings.sidebar_collapsed;
        let sidebar_width = settings.sidebar_width;
        let flathub_trending_loading = settings.source_enabled(Backend::Flatpak);
        let github_trending_loading = settings.source_enabled(Backend::GitHub);
        let appimage_catalog_loading = settings.source_enabled(Backend::AppImage);

        let mut app = Self {
            services,
            navigation_back: Vec::new(),
            navigation_forward: Vec::new(),
            history_restoring: false,
            pending_local_files: VecDeque::new(),
            settings,
            settings_appearance: false,
            page,
            detail_origin: Page::Discover,
            sidebar_collapsed,
            sidebar_width,
            sidebar_resizing: false,
            capabilities: Capabilities::default(),
            applied_background: WindowBackgroundAppearance::Opaque,
            effects_tx,
            opacity_slider,
            accent_picker,
            hovered_nav: None,
            catalog_recent: Vec::new(),
            catalog_categories: Vec::new(),
            catalog_category_identities: HashMap::new(),
            catalog_identities: HashSet::new(),
            catalog_count: 0,
            catalog_loading: None,
            catalog_error: None,
            flathub_trending: Vec::new(),
            flathub_popular: Vec::new(),
            flathub_popular_loaded: false,
            featured_apps: Vec::new(),
            featured_active_key: None,
            featured_generation: 0,
            featured_screenshots_requested: HashSet::new(),
            featured_screenshot_validation_pending: HashSet::new(),
            featured_screenshot_validation_done: HashSet::new(),
            featured_screenshot_paths: HashMap::new(),
            flathub_trending_loading,
            flathub_trending_error: None,
            github_trending: Vec::new(),
            github_monthly_trending: Vec::new(),
            github_monthly_trending_loading: github_trending_loading,
            github_monthly_trending_error: None,
            github_trending_loading,
            github_trending_error: None,
            appimage_catalog: Vec::new(),
            appimage_catalog_loading,
            appimage_catalog_error: None,
            appimage_catalog_partial: false,
            discover_carousels: [
                DiscoverCarousel::Spotlight,
                DiscoverCarousel::Essential,
                DiscoverCarousel::Trending,
                DiscoverCarousel::RecentlyUpdated,
                DiscoverCarousel::GitHubMonthly,
                DiscoverCarousel::GitHub,
                DiscoverCarousel::AppImagePopular,
                DiscoverCarousel::AppImageRecent,
            ]
            .into_iter()
            .map(|key| (key, DiscoverCarouselState::default()))
            .collect(),
            discover_collection: None,
            discover_collection_search,
            discover_content_width: 1000.,
            discover_github_monthly: false,
            discover_scroll_offset: point(px(0.), px(0.)),

            installed: Vec::new(),
            updates: Vec::new(),
            updates_stale: false,
            updates_checking: false,
            updates_loaded: false,
            updates_last_checked: None,
            updates_selected: HashSet::new(),
            updates_filter: "all",
            updates_search,
            updates_sort: "name",
            updates_expanded: None,
            updates_show_reviews: false,
            updates_limit: 100,
            system_packages: Vec::new(),
            system_packages_loaded: false,
            show_system_packages: false,
            installed_sort: ListSort::Recent,
            installed_grid: false,
            installed_limit: 100,
            installed_filter: "all".into(),
            installed_search,
            hovered_card: None,
            downloads_sort: ListSort::Recent,
            downloads_search,
            downloads_files_search,
            downloads_filter: "all",
            downloads_tab: "activity",
            downloads_menu: None,
            downloads_details: None,
            downloads_options_open: false,
            downloads_limit: 100,
            system: None,
            remotes: Vec::new(),
            remotes_loaded: false,
            sources_expanded: HashSet::new(),
            sources_other_expanded: false,
            sources_detecting: false,
            downloads: Vec::new(),
            operation_queue: Vec::new(),
            operation_history: Vec::new(),
            operation_status_counts: HashMap::new(),
            github_query,
            github_results: Vec::new(),
            github_selected_repo: None,
            release_history: Vec::new(),
            github_release: None,
            github_loading: false,
            github_error: None,
            github_repo: None,
            github_generation: 0,
            github_origin: Page::Discover,
            release_versions_open: false,
            github_release_expanded: false,
            github_assets_expanded: false,
            detail_menu_open: false,
            github_readme_expanded: false,
            readmes: HashMap::new(),
            readme_pending: HashSet::new(),
            github_screenshots: HashMap::new(),
            github_screenshots_pending: HashSet::new(),
            github_icons: HashMap::new(),
            github_icons_pending: HashSet::new(),
            search_input,
            search_query: String::new(),
            search_origin: Page::Discover,
            search_results: Vec::new(),
            search_local_loading: false,
            search_local_error: None,
            search_github_results: Vec::new(),
            search_github_error: None,
            search_github_loading: false,
            apt_results: Vec::new(),
            aur_results: Vec::new(),
            aur_status: None,
            search_generation: 0,
            selected: None,
            category: None,
            category_entries: Vec::new(),
            category_view_key: None,
            category_view_entries: Vec::new(),
            category_view_total: 0,
            category_view_subcategories: Vec::new(),
            category_icons_requested: HashSet::new(),
            appimage_catalog_revision: 0,
            category_sort: CategorySort::Name,
            category_loading: false,
            category_generation: 0,
            category_error: None,
            category_source: CatalogSourceFilter::All,
            category_search,
            category_app_search,
            category_subcategory: None,
            icons: HashMap::new(),
            screenshots: HashMap::new(),
            flathub_stats: HashMap::new(),
            flathub_stats_pending: HashSet::new(),
            flatpak_metadata: HashMap::new(),
            flatpak_metadata_pending: HashSet::new(),
            screenshot_index: 0,
            gallery_scroll: ScrollHandle::new(),
            repo_screenshot_index: 0,
            repo_gallery_scroll: ScrollHandle::new(),
            page_scroll: ScrollHandle::new(),
            expanded_screenshot: None,
            preview_images: Vec::new(),
            preview_focus: cx.focus_handle(),
            description_expanded: false,
            translating: None,
            translated: None,
            translated_visible: false,
            translation_paused: None,
            operation: None,
            about_update_status: None,
            contributors: Vec::new(),
            contributors_loading: true,
            contributors_error: None,
            self_update_available: None,
            self_update_dismissed: false,
            restart_update_ready: false,
            close_when_operation_finishes: false,
            interrupted_install: None,
            interrupted_setup: None,
            confirmation: None,
            toasts: Vec::new(),
            next_toast: 1,
            _subscriptions: subscriptions,
        };
        app.load_cached_state(cx);
        app.spawn_event_pump(events, cx);
        let app_entity = cx.entity();
        window.on_window_should_close(cx, move |_, cx| {
            app_entity.update(cx, |app, cx| {
                    if app.close_when_operation_finishes {
                        app.push_toast(
                            if ui::is_pt_br() { "O Kelowa será fechado assim que a operação terminar." } else if app.settings.language == "es" {
                                "Kelowa se cerrará en cuanto termine la operación."
                            } else {
                                "Kelowa will close as soon as the operation finishes."
                            },
                            true,
                            cx,
                        );
                        return false;
                    }
                    let operation = app.operation.as_ref().filter(|op| !op.finished);
                    if operation.is_none() && !app.services.operation_active() {
                        return true;
                    }
                    let spanish = app.settings.language == "es";
                    app.confirmation = Some(Confirmation {
                        title: if ui::is_pt_br() { format!("{} em andamento", operation.map(|op| ui::tr(&op.label)).unwrap_or_else(|| "Instalação".into())) } else if spanish {
                            format!("{} en curso", operation.map(|op| op.label.as_str()).unwrap_or("Instalación"))
                        } else {
                            format!("{} in progress", operation.map(|op| op.label.as_str()).unwrap_or("Installation"))
                        },
                        detail: if ui::is_pt_br() { "Fechar o Kelowa agora pode interromper esta operação. Você pode voltar ao aplicativo ou fechá-lo quando a operação terminar.".into() } else if spanish {
                            "Si cierras Kelowa ahora, la operación podría interrumpirse. Puedes volver a la app o cerrarla cuando termine.".into()
                        } else {
                            "Closing Kelowa now could interrupt this operation. You can return to the app or close it after the operation finishes.".into()
                        },
                        action_label: if ui::is_pt_br() { "Fechar ao terminar" } else if spanish { "Cerrar al terminar" } else { "Close when finished" }.into(),
                        action: ConfirmAction::CloseAfterOperation,
                    });
                    cx.notify();
                    false
                })
        });
        app
    }

    pub(crate) fn discover_carousel_count(&self, key: DiscoverCarousel) -> usize {
        let (spotlight_count, trending_count) = flathub_trending_split(self.flathub_trending.len());
        match key {
            DiscoverCarousel::Spotlight => spotlight_count,
            DiscoverCarousel::Trending => trending_count,
            DiscoverCarousel::Essential => self.flathub_popular.len(),
            DiscoverCarousel::RecentlyUpdated => self.catalog_recent.len(),
            DiscoverCarousel::GitHubMonthly => self.github_monthly_trending.len(),
            DiscoverCarousel::GitHub => self.github_trending.len(),
            DiscoverCarousel::AppImagePopular => self.appimage_catalog.len().min(24),
            DiscoverCarousel::AppImageRecent => self.appimage_catalog.len().min(24),
        }
    }

    fn refresh_featured_selection(&mut self) {
        if self.flathub_trending_loading || !self.flathub_popular_loaded {
            return;
        }
        self.featured_generation = self.featured_generation.wrapping_add(1);
        self.services.select_flathub_featured(
            self.featured_generation,
            self.flathub_trending.clone(),
            self.flathub_popular.clone(),
        );
    }

    pub(crate) fn discover_carousel_scroll(&self, key: DiscoverCarousel) -> &ScrollHandle {
        &self.discover_carousels[&key].scroll
    }

    pub(crate) fn set_discover_carousel_hovered(
        &mut self,
        key: DiscoverCarousel,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        let count = self.discover_carousel_count(key);
        if let Some(state) = self.discover_carousels.get_mut(&key) {
            state.hovered = hovered;
            if !hovered && count > 0 {
                state.index = state.nearest_item(count);
                state.scroll_to_item_start(state.index);
            }
        }
        cx.notify();
    }

    pub(crate) fn scroll_discover_carousel(
        &mut self,
        key: DiscoverCarousel,
        forward: bool,
        cx: &mut Context<Self>,
    ) {
        let count = self.discover_carousel_count(key);
        if count < 2 {
            return;
        }
        let Some(state) = self.discover_carousels.get_mut(&key) else {
            return;
        };
        state.index = cycle_carousel_index(state.nearest_item(count), count, forward);
        state.pause_until = Some(Instant::now() + Duration::from_secs(15));
        state.scroll_to_item_start(state.index);
        cx.notify();
    }

    fn load_cached_state(&mut self, cx: &mut Context<Self>) {
        let db = self.services.db.clone();
        let tx = self.services.tx.clone();
        let runtime = self.services.runtime.clone();
        runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                (
                    db.catalog_count().unwrap_or(0),
                    db.recently_updated(48).unwrap_or_default(),
                    db.categories().unwrap_or_default(),
                    db.category_identity_index().unwrap_or_default(),
                    db.catalog_identities().unwrap_or_default(),
                    db.installed().unwrap_or_default(),
                    db.updates().unwrap_or_default(),
                )
            })
            .await;
            if let Ok((
                count,
                recent,
                categories,
                category_identities,
                catalog_identities,
                installed,
                updates,
            )) = result
            {
                let _ = tx
                    .send(AppEvent::CatalogReady {
                        recent,
                        categories,
                        category_identities,
                        catalog_identities,
                        count,
                    })
                    .await;
                let _ = tx.send(AppEvent::Installed(installed)).await;
                let _ = tx.send(AppEvent::Updates(updates, true)).await;
            }
        });
        cx.notify();
    }

    fn spawn_event_pump(
        &mut self,
        events: async_channel::Receiver<AppEvent>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                let alive = this.update(cx, |this, cx| this.handle_event(event, cx));
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn handle_event(&mut self, event: AppEvent, cx: &mut Context<Self>) {
        match event {
            AppEvent::OpenLocalFile(path) => self.enqueue_local_file(path, cx),
            AppEvent::Contributors(result) => {
                self.contributors_loading = false;
                match result {
                    Ok(contributors) => {
                        self.contributors = contributors;
                        self.contributors_error = None;
                    }
                    Err(error) => {
                        if self.contributors.is_empty() {
                            self.contributors_error = Some(error);
                        }
                    }
                }
            }
            AppEvent::WindowEffects(caps) => self.capabilities = caps,
            AppEvent::CatalogProgress(message) => {
                self.catalog_loading = Some(message);
            }
            AppEvent::CatalogReady {
                recent,
                categories,
                category_identities,
                catalog_identities,
                count,
            } => {
                self.catalog_recent = recent.clone();
                self.catalog_categories = categories;
                self.catalog_category_identities = category_identities
                    .into_iter()
                    .map(|(group, ids)| (group, ids.into_iter().collect()))
                    .collect();
                self.catalog_identities = catalog_identities.into_iter().collect();
                self.catalog_count = count;
                self.catalog_loading = None;
                self.catalog_error = None;
                self.services.fetch_icons(recent);
                self.refresh_featured_selection();
            }
            AppEvent::CatalogError(message) => {
                self.catalog_loading = None;
                self.catalog_error = Some(message);
            }
            AppEvent::FlathubTrending(result) => {
                self.flathub_trending_loading = false;
                match result {
                    Ok(trending) => {
                        self.flathub_trending_error = None;
                        self.services
                            .fetch_icons(trending.iter().map(|item| item.entry.clone()).collect());
                        self.flathub_trending = trending;
                    }
                    Err(error) => self.flathub_trending_error = Some(error),
                }
                self.refresh_featured_selection();
            }
            AppEvent::FlathubPopular(result) => {
                self.flathub_popular_loaded = true;
                if let Ok(popular) = result {
                    self.services
                        .fetch_icons(popular.iter().map(|item| item.entry.clone()).collect());
                    self.flathub_popular = popular;
                }
                self.refresh_featured_selection();
            }
            AppEvent::FeaturedSelection {
                generation,
                entries,
            } => {
                if generation == self.featured_generation {
                    self.featured_apps = entries;
                    self.services.fetch_icons(self.featured_apps.clone());
                    if !self
                        .featured_apps
                        .iter()
                        .any(|entry| self.featured_active_key.as_deref() == Some(&entry.key))
                    {
                        self.featured_active_key =
                            self.featured_apps.first().map(|entry| entry.key.clone());
                    }
                    let visible: HashSet<_> = self
                        .featured_apps
                        .iter()
                        .map(|entry| entry.key.clone())
                        .collect();
                    self.featured_screenshots_requested
                        .retain(|key| visible.contains(key));
                }
            }
            AppEvent::FeaturedScreenshot { key, visual } => {
                self.featured_screenshot_validation_pending.remove(&key);
                self.featured_screenshot_validation_done.insert(key.clone());
                self.featured_screenshot_paths.insert(key, visual);
            }
            AppEvent::AppImageCatalog(result) => {
                self.appimage_catalog_loading = false;
                match result {
                    Ok((entries, partial)) => {
                        self.appimage_catalog_error = None;
                        self.appimage_catalog_partial = partial;
                        let mut icons = Vec::new();
                        let mut by_popularity = entries.clone();
                        by_popularity.sort_by_key(|entry| {
                            std::cmp::Reverse(entry.stars.unwrap_or_default())
                        });
                        let mut by_recency = entries.clone();
                        by_recency.sort_by_key(|entry| {
                            std::cmp::Reverse(entry.updated_at.unwrap_or_default())
                        });
                        for entry in by_popularity
                            .iter()
                            .take(24)
                            .chain(by_recency.iter().take(24))
                        {
                            if !icons
                                .iter()
                                .any(|cached: &AppEntry| cached.key == entry.key)
                            {
                                icons.push(entry.clone());
                            }
                        }
                        self.services.fetch_icons(icons);
                        self.appimage_catalog = entries;
                        self.appimage_catalog_revision += 1;
                    }
                    Err(error) => {
                        self.appimage_catalog_error = Some(error);
                        self.appimage_catalog_partial = !self.appimage_catalog.is_empty();
                    }
                }
            }
            AppEvent::Search {
                generation,
                results,
            } => {
                if generation == self.search_generation {
                    self.search_local_loading = false;
                    match results {
                        Ok(results) => {
                            self.search_local_error = None;
                            self.search_results = results;
                            let visible: Vec<AppEntry> =
                                self.search_results.iter().take(48).cloned().collect();
                            self.services.fetch_icons(visible);
                        }
                        Err(error) => self.search_local_error = Some(error),
                    }
                }
            }
            AppEvent::GithubSearch {
                generation,
                results,
            } => {
                if generation == self.search_generation {
                    self.search_github_loading = false;
                    match results {
                        Ok(repos) => {
                            self.search_github_results = repos;
                            self.search_github_error = None;
                            for repo in self.search_github_results.iter().take(4) {
                                if !self.github_icons.contains_key(&repo.full_name)
                                    && self.github_icons_pending.insert(repo.full_name.clone())
                                {
                                    self.services.github_icon(repo.full_name.clone());
                                }
                            }
                        }
                        Err(error) => {
                            self.search_github_results.clear();
                            self.search_github_error = Some(error);
                        }
                    }
                }
            }
            AppEvent::Category {
                generation,
                name,
                result,
            } => {
                if generation == self.category_generation
                    && self.category.as_deref() == Some(name.as_str())
                {
                    self.category_loading = false;
                    match result {
                        Ok(entries) => {
                            self.category_error = None;
                            self.category_entries = entries;
                            self.category_view_key = None;
                        }
                        Err(error) => self.category_error = Some(error),
                    }
                }
            }
            AppEvent::AurSearch(generation, result) => {
                if generation == self.search_generation {
                    match result {
                        Ok(list) => {
                            self.aur_status = list.is_empty().then(|| {
                                (if ui::is_pt_br() {
                                    "Nenhum pacote do AUR encontrado."
                                } else {
                                    "No AUR packages matched."
                                })
                                .into()
                            });
                            self.aur_results = list;
                        }
                        Err(message) => self.aur_status = Some(message),
                    }
                }
            }
            AppEvent::AptSearch {
                generation,
                results,
            } => {
                if generation == self.search_generation {
                    self.apt_results = results;
                }
            }
            AppEvent::Installed(list) => {
                self.installed = list;
            }
            AppEvent::SystemPackages(list) => {
                self.system_packages = list;
                self.system_packages_loaded = true;
            }
            AppEvent::Updates(list, stale) => {
                self.updates_loaded = true;
                if !stale {
                    self.updates_last_checked = Some(std::time::SystemTime::now());
                }
                self.updates_checking = false;
                let available: HashSet<String> = list.iter().map(|item| item.key.clone()).collect();
                self.updates_selected.retain(|key| available.contains(key));
                self.updates = list;
                self.updates_stale = stale;
            }
            AppEvent::System(info) => {
                self.system = Some(*info);
                self.sources_detecting = false;
            }
            AppEvent::Remotes(list) => {
                self.remotes = list;
                self.remotes_loaded = true;
            }
            AppEvent::Icons(batch) => {
                for (key, path) in batch {
                    self.icons.insert(key, path);
                }
            }
            AppEvent::Screenshots { key, paths } => {
                self.screenshot_index = self.screenshot_index.min(paths.len().saturating_sub(1));
                if self.selected.as_ref().is_some_and(|entry| entry.key == key) {
                    self.expanded_screenshot = self.expanded_screenshot.and_then(|index| {
                        (!paths.is_empty()).then_some(index.min(paths.len() - 1))
                    });
                }
                if self.featured_apps.iter().any(|entry| entry.key == key) {
                    if paths.is_empty() {
                        self.featured_screenshot_validation_done.insert(key.clone());
                        self.featured_screenshot_paths.insert(key.clone(), None);
                    } else if !self.featured_screenshot_validation_done.contains(&key)
                        && self
                            .featured_screenshot_validation_pending
                            .insert(key.clone())
                    {
                        self.services
                            .resolve_featured_screenshot(key.clone(), paths.clone());
                    }
                }
                self.screenshots.insert(key.clone(), paths);
            }
            AppEvent::FlathubStats {
                app_id,
                installs_total,
            } => {
                self.flathub_stats_pending.remove(&app_id);
                if let Some(total) = installs_total {
                    self.flathub_stats.insert(app_id, total);
                }
            }
            AppEvent::FlatpakMetadata {
                app_id,
                size,
                license,
            } => {
                self.flatpak_metadata_pending.remove(&app_id);
                self.flatpak_metadata.insert(app_id, (size, license));
            }
            AppEvent::GithubScreenshots {
                repo,
                paths,
                complete,
            } => {
                if complete {
                    self.github_screenshots_pending.remove(&repo);
                }
                self.github_screenshots.insert(repo, paths);
            }
            AppEvent::GithubIcon { repo, path } => {
                self.github_icons_pending.remove(&repo);
                if let Some(path) = path {
                    self.github_icons.insert(repo, path);
                }
            }
            AppEvent::OperationStarted { id, key, label } => {
                self.operation_queue.retain(|operation| operation.id != id);
                if label == "Setting up Flathub" {
                    self.interrupted_setup = None;
                }
                if label == "Updating Kelowa" {
                    self.about_update_status = Some((
                        if ui::is_pt_br() {
                            "Buscando a versão estável mais recente…".into()
                        } else if self.settings.language == "es" {
                            "Buscando la última versión estable…".into()
                        } else {
                            "Checking for the latest stable version…".into()
                        },
                        true,
                    ));
                }
                self.operation = Some(OperationState {
                    id,
                    key,
                    label,
                    message: "Starting".into(),
                    fraction: None,
                    logs: Vec::new(),
                    finished: false,
                    ok: true,
                    critical: false,
                });
            }
            AppEvent::OperationQueued { id, key, label } => {
                self.operation_queue.push(OperationState {
                    id,
                    key,
                    label,
                    message: if ui::is_pt_br() {
                        "Aguardando".into()
                    } else if self.settings.language == "es" {
                        "En espera".into()
                    } else {
                        "Waiting".into()
                    },
                    fraction: None,
                    logs: Vec::new(),
                    finished: false,
                    ok: true,
                    critical: false,
                });
            }
            AppEvent::Operation { id, event } => {
                let is_update = self
                    .operation
                    .as_ref()
                    .is_some_and(|op| op.id == id && op.label == "Updating Kelowa");
                if let Some(operation) = self.operation.as_mut().filter(|op| op.id == id) {
                    match event {
                        ProgressEvent::Critical(critical) => {
                            operation.critical = critical;
                        }
                        ProgressEvent::Stage(message) => {
                            operation.message = message;
                            operation.fraction = None;
                        }
                        ProgressEvent::Fraction(fraction, message) => {
                            operation.fraction = Some(fraction.clamp(0.0, 1.0));
                            operation.message = friendly_progress(&message);
                        }
                        ProgressEvent::Log(line) => {
                            if !line.trim().is_empty() {
                                let clean = line.trim();
                                // Package managers emit terminal glyphs and
                                // locale bytes that GPUI may render as "?".
                                // Keep the accessible stage label in the bar;
                                // detailed output is retained only when useful.
                                if clean.chars().any(|ch| ch.is_alphanumeric())
                                    && !clean.contains('?')
                                    && !clean.contains('\u{fffd}')
                                {
                                    operation.logs.push(clean.to_string());
                                    if operation.logs.len() > 200 {
                                        operation.logs.remove(0);
                                    }
                                }
                            }
                        }
                        ProgressEvent::Done(message) => {
                            operation.message = message;
                            operation.fraction = Some(1.0);
                        }
                        ProgressEvent::Failed(message) => {
                            operation.message = message;
                        }
                    }
                }
                if is_update
                    && let Some(operation) = self.operation.as_ref().filter(|op| op.id == id)
                {
                    let message = operation
                        .fraction
                        .map(|fraction| {
                            format!("{} · {}%", operation.message, (fraction * 100.0) as u8)
                        })
                        .unwrap_or_else(|| operation.message.clone());
                    self.about_update_status = Some((message, true));
                }
            }
            AppEvent::OperationDone { id, ok, message } => {
                let is_kelowa_update = self.operation.as_ref().is_some_and(|operation| {
                    operation.id == id && operation.label == "Updating Kelowa"
                });
                if let Some(operation) = self.operation.as_mut().filter(|op| op.id == id) {
                    operation.finished = true;
                    operation.ok = ok;
                    operation.message = message.clone();
                    if ok {
                        operation.fraction = Some(1.0);
                    }
                }
                if is_kelowa_update {
                    self.restart_update_ready = ok
                        && (message.contains("Restart the application")
                            || message.contains("Reinicia la aplicación")
                            || message.contains("Reinicie o aplicativo"));
                    if !ok {
                        self.self_update_dismissed = false;
                        self.push_toast(message.clone(), false, cx);
                    }
                    let message = if ok
                        && message.contains("already up to date")
                        && (ui::is_pt_br() || self.settings.language == "es")
                    {
                        if ui::is_pt_br() {
                            "O Kelowa já está na versão mais recente.".into()
                        } else {
                            "Kelowa está al día con la última versión.".into()
                        }
                    } else {
                        message
                    };
                    self.about_update_status = Some((message, ok));
                } else if !ok {
                    self.push_toast(message, false, cx);
                }
                if self.close_when_operation_finishes && !ok {
                    self.close_when_operation_finishes = false;
                    self.push_toast(
                        if ui::is_pt_br() {
                            "O Kelowa permaneceu aberto porque a operação falhou."
                        } else if self.settings.language == "es" {
                            "Kelowa sigue abierta porque la operación no terminó bien."
                        } else {
                            "Kelowa stayed open because the operation failed."
                        },
                        false,
                        cx,
                    );
                }
                let clear_at = id;
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_secs(4)).await;
                    let _ = this.update(cx, |this, cx| {
                        if this.operation.as_ref().map(|op| op.id) == Some(clear_at) {
                            this.operation = None;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            AppEvent::OperationsIdle => {
                if self.close_when_operation_finishes {
                    self.close_when_operation_finishes = false;
                    self.operation = None;
                    cx.quit();
                }
            }
            AppEvent::SetupInterrupted { in_transaction } => {
                self.interrupted_setup = Some(in_transaction);
                if in_transaction {
                    self.push_toast(
                        if ui::is_pt_br() { "A configuração do Flathub foi interrompida enquanto o gerenciador de pacotes estava em execução." } else if self.settings.language == "es" {
                            "La preparación de Flathub se interrumpió mientras el gestor de paquetes trabajaba."
                        } else {
                            "Flathub setup was interrupted while the package manager was working."
                        },
                        false,
                        cx,
                    );
                }
            }
            AppEvent::QuitRequested => {
                cx.quit();
            }
            AppEvent::Downloads(list) => {
                self.downloads = list;
            }
            AppEvent::OperationHistory(list, counts) => {
                self.operation_history = list;
                self.operation_status_counts = counts;
            }
            AppEvent::GithubResults(generation, list) => {
                if generation == self.github_generation {
                    self.github_results = list;
                    self.github_loading = false;
                    self.github_error = None;
                }
            }
            AppEvent::GithubMonthlyTrending(result) => {
                self.github_monthly_trending_loading = false;
                match result {
                    Ok(repositories) => {
                        self.github_monthly_trending_error = None;
                        for item in &repositories {
                            if !self.github_icons.contains_key(&item.repo.full_name)
                                && self
                                    .github_icons_pending
                                    .insert(item.repo.full_name.clone())
                            {
                                self.services.github_icon(item.repo.full_name.clone());
                            }
                        }
                        self.github_monthly_trending = repositories;
                    }
                    Err(error) => self.github_monthly_trending_error = Some(error),
                }
            }
            AppEvent::GithubTrending(result) => {
                self.github_trending_loading = false;
                match result {
                    Ok(repositories) => {
                        self.github_trending_error = None;
                        for item in &repositories {
                            if !self.github_icons.contains_key(&item.repo.full_name)
                                && self
                                    .github_icons_pending
                                    .insert(item.repo.full_name.clone())
                            {
                                self.services.github_icon(item.repo.full_name.clone());
                            }
                        }
                        self.github_trending = repositories;
                    }
                    Err(error) => self.github_trending_error = Some(error),
                }
            }
            AppEvent::GithubRepository(repo, generation, details) => {
                if self.github_repo.as_deref() == Some(repo.as_str())
                    && generation == self.github_generation
                {
                    self.github_selected_repo = Some(*details);
                }
            }
            AppEvent::GithubReadme(repo, markdown) => {
                self.readme_pending.remove(&repo);
                if let Some(markdown) = markdown {
                    self.readmes.insert(repo, markdown);
                }
            }
            AppEvent::GithubReleases(repo, generation, releases) => {
                if self.github_repo.as_ref() != Some(&repo) || generation != self.github_generation
                {
                    return;
                }
                self.github_release = releases.first().cloned();
                self.github_error = None;
                self.release_history = releases;
                self.github_loading = false;
            }
            AppEvent::GithubError {
                repo,
                generation,
                message,
            } => {
                if repo.as_ref() == self.github_repo.as_ref()
                    && self.page == Page::Github
                    && generation.is_none_or(|generation| generation == self.github_generation)
                {
                    self.github_loading = false;
                    self.github_error = Some(message);
                }
            }
            AppEvent::Toast { message, ok } => {
                self.push_toast(message, ok, cx);
            }
            AppEvent::SelfUpdateCheck(Ok(Some(version))) => {
                self.about_update_status = Some((
                    if ui::is_pt_br() {
                        format!("Atualização disponível: Kelowa {version}")
                    } else if self.settings.language == "es" {
                        format!("Actualización disponible: Kelowa {version}")
                    } else {
                        format!("Update available: Kelowa {version}")
                    },
                    true,
                ));
                self.self_update_available = Some(version);
                self.self_update_dismissed = false;
            }
            AppEvent::SelfUpdateCheck(Ok(None)) => {
                self.self_update_available = None;
                self.about_update_status = Some((
                    if ui::is_pt_br() {
                        "O Kelowa está atualizado."
                    } else if self.settings.language == "es" {
                        "Kelowa está al día."
                    } else {
                        "Kelowa is up to date."
                    }
                    .into(),
                    true,
                ));
            }
            AppEvent::SelfUpdateCheck(Err(error)) => {
                self.about_update_status = Some((
                    if ui::is_pt_br() {
                        format!("Não foi possível verificar se há atualizações: {error}")
                    } else if self.settings.language == "es" {
                        format!("No se pudo comprobar: {error}")
                    } else {
                        format!("Could not check for updates: {error}")
                    },
                    false,
                ));
                tracing::debug!(%error, "Kelowa update check failed");
            }
            AppEvent::InstallInterrupted(label) => {
                self.interrupted_install = Some(label);
            }
        }
        cx.notify();
    }

    pub(crate) fn push_toast(
        &mut self,
        message: impl Into<String>,
        ok: bool,
        cx: &mut Context<Self>,
    ) {
        let id = self.next_toast;
        self.next_toast += 1;
        self.toasts.push(Toast {
            id,
            message: message.into(),
            ok,
        });
        if self.toasts.len() > 2 {
            self.toasts.remove(0);
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(7)).await;
            let _ = this.update(cx, |this, cx| {
                this.toasts.retain(|toast| toast.id != id);
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.switch_page(page);
        if page == Page::Discover {
            self.align_discover_carousels(true);
        }
        if page != Page::Details && page != Page::Explore {
            self.settings.last_page = page.id().to_string();
            self.save_preferences();
        }
        if page == Page::Downloads {
            self.services.load_downloads();
            self.services.load_operation_history();
        }
        if page == Page::Installed && !self.system_packages_loaded && self.show_system_packages {
            self.services.load_system_packages();
        }
        cx.notify();
    }

    fn navigation_state(&self) -> NavigationState {
        NavigationState {
            page: self.page,
            selected: self.selected.clone(),
            github_repo: self.github_repo.clone(),
            category: self.category.clone(),
            search_query: self.search_query.clone(),
            collection: self.discover_collection.clone(),
        }
    }

    pub(crate) fn remember_navigation(&mut self) {
        if self.history_restoring {
            return;
        }
        let current = self.navigation_state();
        if self
            .navigation_back
            .last()
            .is_none_or(|previous| !previous.same_place(&current))
        {
            self.navigation_back.push(current);
            if self.navigation_back.len() > 100 {
                self.navigation_back.remove(0);
            }
        }
        self.navigation_forward.clear();
    }

    fn restore_navigation(
        &mut self,
        state: NavigationState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.history_restoring = true;
        self.selected = state.selected;
        self.github_repo = state.github_repo.clone();
        self.category = state.category;
        self.discover_collection = state.collection;
        self.search_query = state.search_query.clone();
        self.search_input.update(cx, |input, cx| {
            input.set_value(&state.search_query, window, cx)
        });
        self.switch_page_raw(state.page);
        self.history_restoring = false;
        if state.page == Page::Explore && state.search_query.chars().count() >= 2 {
            let generation = self.services.next_generation();
            self.search_generation = generation;
            self.services.search(state.search_query, generation);
        }
        if state.page == Page::Github
            && let Some(repo) = state.github_repo
        {
            self.github_loading = true;
            self.github_generation = self.github_generation.wrapping_add(1);
            self.services
                .github_release(repo.clone(), self.github_generation);
            self.request_readme(repo);
        }
        if state.page == Page::Downloads {
            self.services.load_downloads();
            self.services.load_operation_history();
        }
        if state.page == Page::Categories
            && let Some(category) = self.category.clone()
        {
            self.category_loading = true;
            self.category_error = None;
            self.category_generation = self.services.next_generation();
            self.services
                .load_category(category, self.category_generation);
        }
        if state.page != Page::Details && state.page != Page::Explore {
            self.settings.last_page = state.page.id().to_string();
            self.save_preferences();
        }
        cx.notify();
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(previous) = self.navigation_back.pop() {
            self.navigation_forward.push(self.navigation_state());
            self.restore_navigation(previous, window, cx);
        }
    }

    fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.navigation_forward.pop() {
            self.navigation_back.push(self.navigation_state());
            self.restore_navigation(next, window, cx);
        }
    }

    fn switch_page(&mut self, page: Page) {
        if self.page != page {
            self.remember_navigation();
            self.switch_page_raw(page);
        }
    }

    fn switch_page_raw(&mut self, page: Page) {
        if self.page == Page::Discover {
            self.discover_scroll_offset = self.page_scroll.offset();
        }
        self.page_scroll.set_offset(if page == Page::Discover {
            self.discover_scroll_offset
        } else {
            point(px(0.), px(0.))
        });
        self.page = page;
    }

    fn align_discover_carousels(&mut self, pause: bool) {
        let keys = [
            DiscoverCarousel::Spotlight,
            DiscoverCarousel::Essential,
            DiscoverCarousel::Trending,
            DiscoverCarousel::RecentlyUpdated,
            DiscoverCarousel::GitHubMonthly,
            DiscoverCarousel::GitHub,
            DiscoverCarousel::AppImagePopular,
            DiscoverCarousel::AppImageRecent,
        ];
        for key in keys {
            let count = self.discover_carousel_count(key);
            let Some(state) = self.discover_carousels.get_mut(&key) else {
                continue;
            };
            if count == 0 {
                continue;
            }
            state.index = state.nearest_item(count);
            if pause {
                state.pause_until = Some(Instant::now() + Duration::from_secs(15));
            }
            state.scroll_to_item_start(state.index);
        }
    }

    pub(crate) fn navigate(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.set_page(page, cx);
        self.search_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.search_query.clear();
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        self.settings.sidebar_collapsed = self.sidebar_collapsed;
        self.save_preferences();
        cx.notify();
    }

    fn set_sidebar_resizing(&mut self, resizing: bool, cx: &mut Context<Self>) {
        self.sidebar_resizing = resizing;
        if !resizing {
            self.settings.sidebar_width = self.sidebar_width;
            self.save_preferences();
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.page == Page::Discover {
                        this.align_discover_carousels(true);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn save_preferences(&self) {
        self.services.update_settings(self.settings.clone());
        let requested = (self.settings.window_opacity, self.settings.blur);
        self.effects_tx.send_if_modified(|previous| {
            if *previous == requested {
                return false;
            }
            *previous = requested;
            true
        });
    }

    pub(crate) fn persist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_preferences();
        apply_theme(window, cx, &self.settings);
        cx.notify();
    }

    pub(crate) fn select(&mut self, entry: AppEntry, cx: &mut Context<Self>) {
        self.remember_navigation();
        if self.page != Page::Details {
            self.detail_origin = self.page;
        }
        self.services.fetch_icons(vec![entry.clone()]);
        self.services.fetch_screenshots(entry.clone());
        if entry.backend == Backend::Flatpak
            && (entry.size.is_none() || entry.license.trim().is_empty())
            && !self.flatpak_metadata.contains_key(&entry.app_id)
            && self.flatpak_metadata_pending.insert(entry.app_id.clone())
        {
            self.services.fetch_flatpak_metadata(entry.app_id.clone());
        }
        if self.settings.source_enabled(Backend::GitHub)
            && let Some(repo) = entry
                .homepage
                .as_deref()
                .and_then(kelowa_backends::github::repo_from_url)
            && !self.github_screenshots.contains_key(&repo)
            && self.github_screenshots_pending.insert(repo.clone())
        {
            self.services.github_screenshots(repo);
        }
        if entry.backend == Backend::Flatpak
            && entry.origin.as_deref() == Some("flathub")
            && !self.flathub_stats.contains_key(&entry.app_id)
            && self.flathub_stats_pending.insert(entry.app_id.clone())
        {
            self.services.fetch_flathub_stats(entry.app_id.clone());
        }
        if self.settings.source_enabled(Backend::GitHub)
            && let Some(repo) = entry
                .homepage
                .as_deref()
                .and_then(kelowa_backends::github::repo_from_url)
        {
            self.request_readme(repo);
        }
        self.selected = Some(entry);
        self.screenshot_index = 0;
        self.gallery_scroll.set_offset(point(px(0.), px(0.)));
        self.repo_screenshot_index = 0;
        self.repo_gallery_scroll.set_offset(point(px(0.), px(0.)));
        self.expanded_screenshot = None;
        self.preview_images.clear();
        self.description_expanded = false;
        self.github_readme_expanded = false;
        self.detail_menu_open = false;
        self.switch_page_raw(Page::Details);
        cx.notify();
    }

    pub(crate) fn screenshot_gallery(
        &mut self,
        id: &'static str,
        paths: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let current = self
            .repo_screenshot_index
            .min(paths.len().saturating_sub(1));
        let count = paths.len();
        let image_width = if count == 1 { 590. } else { 390. };
        let image_height = if count == 1 { 330. } else { 220. };
        let children = paths.iter().cloned().enumerate().map(|(number, path)| {
            let preview = paths.to_vec();
            div()
                .id((id, number))
                .v_flex()
                .w(px(image_width))
                .max_w_full()
                .flex_shrink_0()
                .gap_2()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_preview(preview.clone(), number, window, cx);
                }))
                .child(
                    div()
                        .w(px(image_width))
                        .max_w_full()
                        .h(px(image_height))
                        .overflow_hidden()
                        .rounded(px(11.))
                        .bg(alpha(SURFACE, 0.45))
                        .border_1()
                        .border_color(kelowa_ui::theme::outline())
                        .child(img(path).size_full().object_fit(ObjectFit::Contain)),
                )
        });
        let controls = div()
            .h_flex()
            .gap_2()
            .items_center()
            .when(current > 0, |row| {
                row.child(
                    ui::icon_button(format!("{id}-previous"), IconName::ChevronLeft).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.repo_screenshot_index =
                                this.repo_screenshot_index.saturating_sub(1);
                            this.repo_gallery_scroll
                                .scroll_to_item(this.repo_screenshot_index);
                            cx.notify();
                        }),
                    ),
                )
            })
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(color(TEXT_MUTED))
                    .child(format!("{} / {}", current + 1, count)),
            )
            .when(current + 1 < count, |row| {
                row.child(
                    ui::icon_button(format!("{id}-next"), IconName::ChevronRight).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.repo_screenshot_index =
                                (this.repo_screenshot_index + 1).min(count - 1);
                            this.repo_gallery_scroll
                                .scroll_to_item(this.repo_screenshot_index);
                            cx.notify();
                        }),
                    ),
                )
            });
        div()
            .v_flex()
            .gap_3()
            .w_full()
            .child(
                div()
                    .h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(ui::tr("Screenshots")),
                    )
                    .when(count > 1, |row| row.child(controls)),
            )
            .child(
                div()
                    .id(id)
                    .track_scroll(&self.repo_gallery_scroll)
                    .h_flex()
                    .gap_3()
                    .w_full()
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .pb(px(8.))
                    .children(children),
            )
            .into_any_element()
    }

    fn open_preview(
        &mut self,
        paths: Vec<PathBuf>,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        self.preview_images = paths;
        self.expanded_screenshot = Some(index.min(self.preview_images.len() - 1));
        self.screenshot_index = self.expanded_screenshot.unwrap_or(0);
        window.focus(&self.preview_focus, cx);
        cx.notify();
    }

    fn close_preview(&mut self, cx: &mut Context<Self>) {
        self.expanded_screenshot = None;
        cx.notify();
    }

    fn step_preview(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(index) = self.expanded_screenshot else {
            return;
        };
        let count = self.preview_images.len();
        if count < 2 {
            return;
        }
        let next = cycle_preview_index(index, count, step);
        self.expanded_screenshot = Some(next);
        self.screenshot_index = next;
        self.gallery_scroll.scroll_to_item(next);
        cx.notify();
    }

    pub(crate) fn flatpak_remote_ready(&self, remote: Option<&str>) -> bool {
        let Some(system) = self.system.as_ref() else {
            return false;
        };
        if !system
            .backend(Backend::Flatpak)
            .is_some_and(|backend| backend.available)
            || !self.remotes_loaded
        {
            return false;
        }
        let remote = remote.unwrap_or(&self.settings.flathub_remote);
        self.remotes
            .iter()
            .any(|configured| configured.name == remote)
    }

    pub(crate) fn installed_for_entry(&self, entry: &AppEntry) -> Option<&InstalledApp> {
        self.system_packages
            .iter()
            .find(|app| app.backend == entry.backend && app.package == entry.package)
            .or_else(|| {
                self.installed
                    .iter()
                    .filter(|app| app.app_id == entry.app_id && app.backend == entry.backend)
                    .filter(|app| {
                        entry.backend == Backend::Flatpak
                            || entry.backend == Backend::AppImage
                            || app.package == entry.package
                    })
                    .min_by_key(|app| app.scope.as_deref() != Some("user"))
            })
            .or_else(|| {
                // Native packages often publish a desktop ID instead of their
                // package name. Match the launcher only when its identity is exact.
                (kelowa_backends::native::adapter(entry.backend).is_some())
                    .then(|| {
                        self.installed.iter().find(|app| {
                            app.backend == Backend::Desktop
                                && (app.app_id.eq_ignore_ascii_case(&entry.app_id)
                                    || app.name.eq_ignore_ascii_case(&entry.name))
                        })
                    })
                    .flatten()
            })
    }

    pub(crate) fn catalog_entry_for_installed(&self, installed: &InstalledApp) -> Option<AppEntry> {
        let mut entries: Vec<&AppEntry> = self
            .catalog_recent
            .iter()
            .chain(self.search_results.iter())
            .chain(self.apt_results.iter())
            .chain(self.category_entries.iter())
            .collect();
        entries.extend(self.flathub_trending.iter().map(|app| &app.entry));
        entries.extend(self.flathub_popular.iter().map(|app| &app.entry));

        entries
            .iter()
            .copied()
            .find(|entry| entry.app_id == installed.app_id && entry.backend == installed.backend)
            .or_else(|| {
                entries
                    .iter()
                    .copied()
                    .find(|entry| entry.app_id == installed.app_id)
            })
            .or_else(|| {
                let installed_name = crate::services::identity_key(&installed.name);
                entries.iter().copied().find(|entry| {
                    entry.backend == installed.backend
                        && crate::services::identity_key(&entry.name) == installed_name
                })
            })
            .cloned()
    }

    /// Finds the installed package that corresponds to a GitHub repository.
    ///
    /// A project installed through Kelowa uses the derived `github.*` id, but
    /// many upstream releases ship their own desktop id (MailCraft publishes
    /// `io.github.billsecond.mailcraft`). Falling back to the normalised
    /// repository name keeps the project page in sync with the system.
    pub(crate) fn installed_for_repo(
        &self,
        repo: &str,
        project_name: Option<&str>,
    ) -> Option<&InstalledApp> {
        let github_id = crate::services::github_app_id(repo);
        self.installed
            .iter()
            .find(|app| app.app_id.eq_ignore_ascii_case(&github_id))
            .or_else(|| {
                let prefix = format!("https://github.com/{repo}/releases/download/");
                self.downloads
                    .iter()
                    .filter(|record| {
                        record.status == "installed"
                            && record
                                .url
                                .to_ascii_lowercase()
                                .starts_with(&prefix.to_ascii_lowercase())
                    })
                    .find_map(|record| {
                        self.system_packages
                            .iter()
                            .find(|app| app.package == record.app_id)
                            .or_else(|| {
                                self.installed
                                    .iter()
                                    .find(|app| app.app_id == record.app_id)
                            })
                    })
            })
            .or_else(|| {
                self.installed.iter().find(|app| {
                    matches!(
                        app.backend,
                        Backend::AppImage
                            | Backend::Flatpak
                            | Backend::Apt
                            | Backend::Dnf
                            | Backend::Zypper
                            | Backend::Desktop
                    ) && crate::services::github_repo_matches_installed(app, repo, project_name)
                })
            })
            .or_else(|| {
                self.system_packages.iter().find(|app| {
                    crate::services::github_repo_matches_installed(app, repo, project_name)
                })
            })
    }

    pub(crate) fn icon_for(&self, key: &str, icon: &IconRef) -> Option<PathBuf> {
        if let Some(path) = self.icons.get(key) {
            return Some(path.clone());
        }
        if let IconRef::Local(path) = icon {
            let path = PathBuf::from(path);
            if path.is_file() {
                return Some(path);
            }
        }
        None
    }

    fn on_search_changed(&mut self, cx: &mut Context<Self>) {
        let query = self.search_input.read(cx).value().to_string();
        if query == self.search_query {
            return;
        }
        let previous_query = self.search_query.clone();
        self.aur_results.clear();
        self.aur_status = None;
        self.search_query = query.clone();
        let trimmed = query.trim().to_string();
        if trimmed.chars().count() < 2 {
            self.search_results.clear();
            self.search_local_loading = false;
            self.search_local_error = None;
            self.search_github_results.clear();
            self.search_github_error = None;
            self.search_github_loading = false;
            self.apt_results.clear();
            self.search_generation = 0;
            if self.page == Page::Explore {
                self.search_query = previous_query;
                self.set_page(self.search_origin, cx);
                self.search_query = query;
            }
            cx.notify();
            return;
        }
        if self.page != Page::Explore {
            self.search_origin = self.page;
            self.switch_page(Page::Explore);
        }
        self.discover_collection = None;
        let generation = self.services.next_generation();
        self.search_generation = generation;
        self.search_results.clear();
        self.search_local_loading = true;
        self.apt_results.clear();
        self.search_github_results.clear();
        self.search_local_error = None;
        self.search_github_error = None;
        self.search_github_loading = self.settings.source_enabled(Backend::GitHub);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let _ = this.update(cx, |app, _| {
                if app.search_generation == generation {
                    app.services.search(trimmed, generation);
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn run_github_search(&mut self, cx: &mut Context<Self>) {
        let query = self.github_query.read(cx).value().to_string();
        let trimmed = query.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if self.github_repo.is_some() {
            self.remember_navigation();
        }
        self.github_loading = true;
        self.github_error = None;
        self.github_release = None;
        self.github_repo = None;
        self.github_release_expanded = false;
        self.github_assets_expanded = false;
        self.detail_menu_open = false;
        self.github_readme_expanded = false;
        self.github_generation = self.github_generation.wrapping_add(1);
        self.services.github_search(trimmed, self.github_generation);
        cx.notify();
    }

    pub(crate) fn open_release(&mut self, repo: String, cx: &mut Context<Self>) {
        self.remember_navigation();
        if self.page != Page::Github {
            self.github_origin = self.page;
        }
        self.switch_page_raw(Page::Github);
        self.github_loading = true;
        self.github_error = None;
        self.github_release = None;
        self.github_selected_repo = self
            .github_results
            .iter()
            .chain(self.search_github_results.iter())
            .find(|item| item.full_name == repo)
            .cloned();
        self.github_repo = Some(repo.clone());
        self.repo_screenshot_index = 0;
        self.repo_gallery_scroll.set_offset(point(px(0.), px(0.)));
        self.release_versions_open = false;
        self.github_release_expanded = false;
        self.github_assets_expanded = false;
        self.detail_menu_open = false;
        self.github_readme_expanded = false;
        self.request_readme(repo.clone());
        if self.github_icons_pending.insert(repo.clone()) {
            self.services.github_icon(repo.clone());
        }
        if self.github_screenshots_pending.insert(repo.clone()) {
            self.services.github_screenshots(repo.clone());
        }
        self.github_generation = self.github_generation.wrapping_add(1);
        self.services.github_release(repo, self.github_generation);
        cx.notify();
    }

    fn request_readme(&mut self, repo: String) {
        if !self.readmes.contains_key(&repo) && self.readme_pending.insert(repo.clone()) {
            self.services.github_readme(repo);
        }
    }

    pub(crate) fn ask_confirmation(
        &mut self,
        title: impl Into<String>,
        detail: impl Into<String>,
        action_label: impl Into<String>,
        action: ConfirmAction,
        cx: &mut Context<Self>,
    ) {
        self.confirmation = Some(Confirmation {
            title: title.into(),
            detail: detail.into(),
            action_label: action_label.into(),
            action,
        });
        cx.notify();
    }

    pub(crate) fn enqueue_local_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.pending_local_files.push_back(path);
        self.show_next_local_file(cx);
    }

    fn show_next_local_file(&mut self, cx: &mut Context<Self>) {
        if self.confirmation.is_some() {
            return;
        }
        while let Some(path) = self.pending_local_files.pop_front() {
            match self.services.inspect_local_file(&path) {
                Ok((path, kind, size)) => {
                    let name = path
                        .file_name()
                        .map(|part| part.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let title = if ui::is_pt_br() {
                        format!("Instalar {name}?")
                    } else if self.settings.language == "es" {
                        format!("¿Instalar {name}?")
                    } else {
                        format!("Install {name}?")
                    };
                    let detail = if ui::is_pt_br() {
                        format!(
                            "Arquivo local · {} · {}\n{}\nO arquivo original permanecerá na pasta de origem.",
                            kind.label(),
                            kelowa_core::util::human_bytes(size),
                            path.display()
                        )
                    } else if self.settings.language == "es" {
                        format!(
                            "Archivo local · {} · {}\n{}\nEl archivo original permanecerá en su carpeta.",
                            kind.label(),
                            kelowa_core::util::human_bytes(size),
                            path.display()
                        )
                    } else {
                        format!(
                            "Local file · {} · {}\n{}\nThe original file will stay in its folder.",
                            kind.label(),
                            kelowa_core::util::human_bytes(size),
                            path.display()
                        )
                    };
                    self.ask_confirmation(
                        title,
                        detail,
                        if ui::is_pt_br() || self.settings.language == "es" {
                            "Instalar"
                        } else {
                            "Install"
                        },
                        ConfirmAction::LocalFile(path),
                        cx,
                    );
                    break;
                }
                Err(error) => {
                    let message = if ui::is_pt_br() || self.settings.language == "es" {
                        match &error {
                            kelowa_core::Error::Unsupported(_) => {
                                if let Some(kind) =
                                    crate::services::LocalPackageKind::from_path(&path)
                                {
                                    if ui::is_pt_br() {
                                        format!(
                                            "Não há um gerenciador de {} disponível neste sistema.",
                                            kind.label()
                                        )
                                    } else {
                                        format!(
                                            "No hay un gestor de {} disponible en este sistema.",
                                            kind.label()
                                        )
                                    }
                                } else {
                                    (if ui::is_pt_br() {
                                        "Formato de pacote local incompatível."
                                    } else {
                                        "Formato de paquete local no compatible."
                                    })
                                    .into()
                                }
                            }
                            kelowa_core::Error::Verification(_) => (if ui::is_pt_br() {
                                "O pacote local está vazio ou excede o limite de tamanho."
                            } else {
                                "El paquete local está vacío o supera el límite de tamaño."
                            })
                            .into(),
                            kelowa_core::Error::Io { .. } => {
                                if ui::is_pt_br() {
                                    format!("Não foi possível abrir {}.", path.display())
                                } else {
                                    format!("No se pudo abrir {}.", path.display())
                                }
                            }
                            _ => error.user_message(),
                        }
                    } else {
                        error.user_message()
                    };
                    self.push_toast(message, false, cx);
                }
            }
        }
    }

    pub(crate) fn open_local_file_picker(&mut self, convert: bool, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: !convert,
            prompt: Some(ui::tr("Choose packages").into()),
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => {
                    for path in paths {
                        if convert {
                            this.ask_confirmation(
                                ui::tr("Convert DEB/RPM to AppImage"),
                                format!("{}\n\n{} {}", path.display(), ui::tr("Only convert trusted packages. No installation scripts will run. Homebrew libraries may be copied. The result is saved in Downloads and may not work on other systems."), ui::tr("Kelowa may download a SHA-256-verified AppImage runtime.")),
                                ui::tr("Convert"),
                                ConfirmAction::ConvertPackage(path),
                                cx,
                            );
                        } else {
                            this.enqueue_local_file(path, cx);
                        }
                    }
                }
                Ok(Ok(None)) => {}
                Ok(Err(error)) => this.push_toast(error.to_string(), false, cx),
                Err(error) => this.push_toast(error.to_string(), false, cx),
            });
        })
        .detach();
    }

    pub(crate) fn confirm_delete_downloads(&mut self, cx: &mut Context<Self>) {
        let count = self
            .downloads
            .iter()
            .filter(|row| !matches!(row.status.as_str(), "installing" | "downloading"))
            .count();
        if count == 0 {
            return;
        }
        self.ask_confirmation(
            if ui::is_pt_br() { "Excluir downloads?" } else if self.settings.language == "es" { "¿Borrar las descargas?" } else { "Delete downloads?" },
            if ui::is_pt_br() { "Os arquivos salvos pelo Kelowa e seus registros serão excluídos. Os aplicativos instalados e os arquivos externos serão mantidos." } else if self.settings.language == "es" { "Se borrarán los archivos guardados por Kelowa y sus registros. Las aplicaciones instaladas y los archivos externos se conservarán." } else { "Kelowa's saved files and records will be deleted. Installed applications and external files will stay." },
            if ui::is_pt_br() { "Excluir" } else if self.settings.language == "es" { "Borrar" } else { "Delete" },
            ConfirmAction::DeleteDownloads, cx,
        );
    }

    pub(crate) fn confirm_remove(&mut self, item: InstalledApp, cx: &mut Context<Self>) {
        self.ask_confirmation(
            if ui::is_pt_br() {
                format!("Remover {}?", item.name)
            } else {
                format!("Remove {}?", item.name)
            },
            format!("{} · {}", item.backend, item.package),
            "Remove",
            ConfirmAction::Remove(Box::new(item)),
            cx,
        );
    }

    fn resolve_confirmation(&mut self, confirmed: bool, cx: &mut Context<Self>) {
        let Some(dialog) = self.confirmation.take() else {
            return;
        };
        if confirmed {
            match dialog.action {
                ConfirmAction::Remove(item) => {
                    self.services.uninstall_app(
                        item.backend,
                        item.app_id,
                        item.package,
                        item.name,
                        item.scope,
                    );
                }
                ConfirmAction::Install(entry) => {
                    self.services.install_app(*entry);
                }
                ConfirmAction::Upgrade(backend) => {
                    self.services.update_all(backend);
                }
                ConfirmAction::ReleaseAsset {
                    repo,
                    release,
                    name,
                } => {
                    let icon_hint = self.github_icons.get(&repo).cloned();
                    self.services
                        .install_release_asset(repo, *release, name, icon_hint);
                }
                ConfirmAction::LocalFile(path) => {
                    self.services.install_local_file(path);
                }
                ConfirmAction::ConvertPackage(path) => {
                    self.services.convert_package(path);
                }
                ConfirmAction::DeleteDownloads => {
                    self.services.clear_downloads();
                }
                ConfirmAction::DeleteDownloadFile(id) => self.services.delete_download(id),
                ConfirmAction::RemoveDownloadRecord(id) => self.services.forget_download(id),
                ConfirmAction::ClearDownloadHistory => self.services.clear_download_history(),
                ConfirmAction::ClearOperationHistory => self.services.clear_operation_history(),
                ConfirmAction::CancelOperation => {
                    self.services.cancel_operation();
                }
                ConfirmAction::CloseAfterOperation => {
                    self.close_when_operation_finishes = true;
                    self.push_toast(
                        if ui::is_pt_br() {
                            "O Kelowa será fechado quando a operação terminar.".into()
                        } else if self.settings.language == "es" {
                            "Kelowa se cerrará cuando termine la operación.".to_string()
                        } else {
                            "Kelowa will close when the operation finishes.".to_string()
                        },
                        true,
                        cx,
                    );
                }
            }
        }
        self.show_next_local_file(cx);
        cx.notify();
    }

    pub(crate) fn launch_installed(&mut self, app: &InstalledApp, cx: &mut Context<Self>) {
        let result = if app.backend == Backend::AppImage {
            let binary = self.services.paths.local_bin_dir().join(format!(
                "{}.AppImage",
                kelowa_core::util::safe_file_name(&app.app_id)
            ));
            kelowa_desktop::launch::launch_managed_appimage(&app.app_id, &binary)
        } else if app.backend == Backend::Flatpak {
            if let Some(scope) = app.scope.as_deref() {
                kelowa_desktop::launch::launch_flatpak(&app.app_id, scope)
            } else {
                kelowa_desktop::launch::launch_desktop(&app.app_id)
            }
        } else {
            kelowa_desktop::launch::launch_desktop(&app.app_id)
        };
        if let Err(error) = result {
            self.push_toast(error.user_message(), false, cx);
        }
    }

    // ------------------------------------------------------------------
    // Layout
    // ------------------------------------------------------------------

    fn title_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        TitleBar::new()
            .bg(alpha(BG, 0.0))
            .child(
                div()
                    .h_flex()
                    .h_full()
                    .gap_2()
                    .items_center()
                    .child(
                        svg()
                            .data(include_bytes!("../../../docs/kelowa.svg"))
                            .text_color(color(ACCENT))
                            .size(px(19.)),
                    )
                    .child(
                        div()
                            .max_w(px(270.))
                            .truncate()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(TEXT))
                            .child("Kelowa"),
                    )
                    .child(
                        div()
                            .id("title-sidebar-toggle")
                            .size(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(7.))
                            .cursor_pointer()
                            .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)))
                            .child(sonora_panel_icon(
                                self.sidebar_collapsed,
                                16.,
                                color(TEXT_MUTED),
                            )),
                    )
                    .child(
                        ui::icon_button("title-back", IconName::ChevronLeft)
                            .opacity(if self.navigation_back.is_empty() {
                                0.35
                            } else {
                                1.0
                            })
                            .on_click(cx.listener(|this, _, window, cx| this.go_back(window, cx))),
                    )
                    .child(
                        ui::icon_button("title-forward", IconName::ChevronRight)
                            .opacity(if self.navigation_forward.is_empty() {
                                0.35
                            } else {
                                1.0
                            })
                            .on_click(
                                cx.listener(|this, _, window, cx| this.go_forward(window, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let collapsed = self.sidebar_collapsed;
        let width = if collapsed { 72.0 } else { self.sidebar_width };
        let updates = self
            .updates
            .iter()
            .filter(|update| {
                update.backend != Backend::GitHub || update.github_asset_name.is_some()
            })
            .count();
        let downloads_needing_attention =
            usize::from(self.operation.as_ref().is_some_and(|op| !op.finished))
                + self.operation_queue.len();

        let mut nav = div().v_flex().w_full().gap(px(2.)).mt(px(6.));
        let mut bottom_nav = div().v_flex().w_full();
        for page in Page::ALL {
            let selected = self.page == page;
            let hovered = self.hovered_nav == Some(page);
            let badge = match page {
                Page::Updates => updates,
                Page::Downloads => downloads_needing_attention,
                _ => 0,
            };
            let item = div()
                .id(("nav", page as usize))
                .relative()
                .v_flex()
                .w_full()
                .h(px(if collapsed { 44. } else { 58. }))
                .gap(px(3.))
                .items_center()
                .justify_center()
                .rounded(px(9.))
                .cursor_pointer()
                .when(selected, |this| {
                    this.bg(alpha(ACCENT, 0.13)).text_color(color(TEXT))
                })
                .when(!selected, |this| {
                    this.text_color(color(TEXT_MUTED))
                        .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
                })
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    this.hovered_nav = hovered.then_some(page);
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, window, cx| this.navigate(page, window, cx)))
                .child(
                    div()
                        .size(px(27.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(sonora_sidebar_icon(
                            page,
                            23.,
                            if selected {
                                color(ACCENT)
                            } else if hovered {
                                color(TEXT)
                            } else {
                                color(TEXT_MUTED)
                            },
                        )),
                )
                .when(!collapsed, |this| {
                    this.child(
                        div()
                            .w_full()
                            .truncate()
                            .text_center()
                            .text_size(px(12.5))
                            .font_weight(if selected {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(ui::tr(page.label())),
                    )
                })
                .when(badge > 0 && !collapsed, |this| {
                    this.child(
                        div()
                            .absolute()
                            .right(px(12.))
                            .top(px(7.))
                            .h(px(17.))
                            .min_w(px(17.))
                            .px(px(5.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(alpha(ACCENT, 0.18))
                            .text_size(px(9.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(ACCENT))
                            .child(badge.to_string()),
                    )
                });
            if page == Page::Settings {
                bottom_nav = bottom_nav.child(item);
            } else {
                nav = nav.child(item);
            }
        }

        let content = div()
            .v_flex()
            .h_full()
            .p(px(10.))
            .gap_1()
            .child(nav)
            .child(div().flex_1())
            .child(bottom_nav);

        let base = div()
            .v_flex()
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            // The whole window shares one background and one opacity layer.
            .child(content);

        if self.settings.animations {
            base.with_spring(
                "sidebar-width",
                SpringAnimation::new(SpringConfig::new(320., 32., 1.))
                    .to(width)
                    .from(if collapsed { self.sidebar_width } else { 72.0 }),
                |element, width| element.w(px(width)),
            )
            .into_any_element()
        } else {
            base.w(px(width)).into_any_element()
        }
    }

    fn header(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let embedded_scroll_top = self.page == Page::Discover
            || (self.page == Page::Explore && self.discover_collection.is_some());
        let show_scroll_top = self.page_scroll.offset().y < px(-80.);
        div()
            .h_flex()
            .h(px(44.))
            .items_center()
            .flex_shrink_0()
            .px(px(14.))
            .gap_4()
            .justify_between()
            .when(self.page != Page::Details, |bar| {
                bar.child(
                    div()
                        .v_flex()
                        .relative()
                        .top(px(5.))
                        .w(px(170.))
                        .flex_shrink_0()
                        .gap(px(2.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(TEXT))
                                .child(if self.page == Page::Explore {
                                    self.discover_collection
                                        .as_ref()
                                        .map(|collection| collection.title.clone())
                                        .unwrap_or_else(|| ui::tr(self.page.label()))
                                } else {
                                    ui::tr(self.page.label())
                                }),
                        ),
                )
            })
            .child(
                div()
                    .h_flex()
                    .relative()
                    .top(px(5.))
                    .flex_1()
                    .min_w(px(0.))
                    .justify_end()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .max_w(px(300.))
                            .min_w(px(0.))
                            .h(px(32.))
                            .h_flex()
                            .gap_2()
                            .px(px(9.))
                            .rounded(px(8.))
                            .bg(alpha(ELEVATED, 0.18))
                            .border_1()
                            .border_color(kelowa_ui::theme::outline())
                            .child(ui::icon(IconName::Search, 14., color(TEXT_MUTED)))
                            .child(
                                div().flex_1().child(
                                    Input::new(&self.search_input)
                                        .appearance(false)
                                        .bordered(false)
                                        .h(px(30.)),
                                ),
                            )
                            .when(!self.search_query.is_empty(), |field| {
                                field.child(
                                    div()
                                        .id("clear-search")
                                        .aria_label(ui::tr("Clear search"))
                                        .size(px(24.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(6.))
                                        .cursor_pointer()
                                        .hover(|style| {
                                            style.bg(kelowa_ui::theme::card_hover_surface())
                                        })
                                        .text_size(px(19.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(color(TEXT))
                                        .child("×")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.search_input.update(cx, |input, cx| {
                                                input.set_value("", window, cx)
                                            });
                                        })),
                                )
                            }),
                    )
                    .child(
                        ui::icon_button("refresh-all", IconName::RotateCw)
                            .aria_label(ui::tr("Refresh catalog and installed packages"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.services.refresh_state_now();
                                this.services.refresh_catalog();
                                this.push_toast(
                                    if ui::is_pt_br() {
                                        "Atualizando o catálogo e os pacotes instalados"
                                    } else {
                                        "Refreshing catalog and installed packages"
                                    },
                                    true,
                                    cx,
                                );
                            })),
                    )
                    .when(embedded_scroll_top, |row| {
                        row.child(div().size(px(32.)).when(show_scroll_top, |slot| {
                            slot.child(
                                ui::icon_button("discover-scroll-to-top", IconName::ArrowUp)
                                    .aria_label(ui::tr("Back to top"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.page_scroll.set_offset(point(px(0.), px(0.)));
                                        cx.notify();
                                    })),
                            )
                        }))
                    }),
            )
            .into_any_element()
    }

    fn toasts(&mut self, _cx: &mut Context<Self>) -> AnyElement {
        let mut stack = div()
            .v_flex()
            .absolute()
            .bottom(px(84.))
            .right(px(16.))
            .gap_2()
            .w(px(320.))
            .max_w(px(320.));
        for toast in &self.toasts {
            let (tone, icon_name) = if toast.ok {
                (ACCENT, IconName::Check)
            } else {
                (ERROR, IconName::CircleAlert)
            };
            stack = stack.child(
                div()
                    .id(("toast", toast.id as usize))
                    .h_flex()
                    .gap_2()
                    .items_start()
                    .p(px(11.))
                    .rounded(px(10.))
                    .bg(kelowa_ui::theme::overlay_surface())
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .min_w(px(0.))
                    .child(ui::icon(icon_name, 15., color(tone)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(11.5))
                            .line_height(px(17.))
                            .text_color(color(TEXT))
                            .child(toast.message.clone()),
                    ),
            );
        }
        stack.into_any_element()
    }

    fn confirmation_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.confirmation.as_ref()?;
        let danger = matches!(
            dialog.action,
            ConfirmAction::Remove(_) | ConfirmAction::CancelOperation
        );
        let cancel_label = if ui::is_pt_br() {
            "Voltar"
        } else if self.settings.language == "es" {
            "Volver"
        } else {
            "Stay"
        };
        let title = dialog.title.clone();
        let detail = dialog.detail.clone();
        let action = dialog.action_label.clone();
        Some(
            div()
                .id("confirmation-overlay")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.stop_propagation()),
                )
                .flex()
                .items_center()
                .justify_center()
                .bg(kelowa_ui::theme::overlay_backdrop())
                .child(
                    div()
                        .v_flex()
                        .gap_4()
                        .w_full()
                        .min_w(px(0.))
                        .max_w(px(420.))
                        .p(px(22.))
                        .rounded(px(16.))
                        .bg(kelowa_ui::theme::dialog_surface())
                        .border_1()
                        .border_color(kelowa_ui::theme::outline())
                        .shadow_lg()
                        .child(
                            div()
                                .h_flex()
                                .w_full()
                                .min_w(px(0.))
                                .gap_3()
                                .items_start()
                                .child(ui::icon(
                                    if danger {
                                        IconName::CircleAlert
                                    } else {
                                        IconName::Info
                                    },
                                    21.,
                                    color(if danger { ERROR } else { ACCENT }),
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .line_clamp(3)
                                        .text_size(px(17.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT))
                                        .child(title),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_w(px(0.))
                                .line_clamp(6)
                                .text_size(px(12.))
                                .line_height(px(19.))
                                .text_color(color(TEXT_MUTED))
                                .child(detail),
                        )
                        .child(
                            div()
                                .h_flex()
                                .justify_end()
                                .gap_2()
                                .child(
                                    ui::button(
                                        "confirmation-cancel",
                                        cancel_label,
                                        ui::ButtonTone::Secondary,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.resolve_confirmation(false, cx);
                                        },
                                    )),
                                )
                                .child(
                                    ui::button(
                                        "confirmation-accept",
                                        action,
                                        if danger {
                                            ui::ButtonTone::Danger
                                        } else {
                                            ui::ButtonTone::Primary
                                        },
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.resolve_confirmation(true, cx);
                                        },
                                    )),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn operation_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let operation = self.operation.as_ref()?;
        let operation_entry = operation
            .label
            .strip_prefix("Installing ")
            .and_then(|name| {
                self.catalog_recent
                    .iter()
                    .chain(self.search_results.iter())
                    .chain(self.apt_results.iter())
                    .chain(self.category_entries.iter())
                    .chain(self.appimage_catalog.iter())
                    .chain(self.flathub_trending.iter().map(|item| &item.entry))
                    .chain(self.flathub_popular.iter().map(|item| &item.entry))
                    .find(|entry| entry.name == name)
                    .cloned()
            });
        let operation_icon = operation_entry
            .as_ref()
            .and_then(|entry| self.icon_for(&entry.key, &entry.icon));
        let tone = if operation.finished {
            if operation.ok { SUCCESS } else { ERROR }
        } else {
            ACCENT
        };
        let percent = operation
            .fraction
            .map(|fraction| format!("{:.0}%", fraction * 100.0))
            .unwrap_or_else(|| {
                (if ui::is_pt_br() {
                    "Preparando…"
                } else {
                    "Preparing…"
                })
                .into()
            });
        let mut bar = div()
            .v_flex()
            .flex_shrink_0()
            .w_full()
            .px(px(22.))
            .py(px(10.))
            .gap(px(6.))
            .bg(kelowa_ui::theme::bar_surface())
            .border_t_1()
            .border_color(kelowa_ui::theme::outline())
            .child(
                div()
                    .h_flex()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .h_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap_2()
                            .items_center()
                            .when_some(operation_entry.as_ref(), |row, entry| {
                                row.child(kelowa_ui::app_icon(
                                    operation_icon.clone(),
                                    &entry.name,
                                    30.,
                                ))
                            })
                            .when(!operation.finished, |this| {
                                this.child(Spinner::new().color(color(tone)))
                            })
                            .when(operation.finished, |this| {
                                this.child(ui::icon(
                                    if operation.ok {
                                        IconName::Check
                                    } else {
                                        IconName::CircleAlert
                                    },
                                    14.,
                                    color(tone),
                                ))
                            })
                            .child(
                                div()
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(color(TEXT))
                                    .child(ui::tr(&operation.label)),
                            )
                            .child(
                                div()
                                    .max_w(px(520.))
                                    .truncate()
                                    .text_size(px(11.))
                                    .text_color(color(TEXT_MUTED))
                                    .child(ui::tr(&operation.message)),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .when(!self.operation_queue.is_empty(), |row| {
                                let count = self.operation_queue.len();
                                row.child(
                                    ui::button(
                                        "queued-operations",
                                        if ui::is_pt_br() { format!("{} na fila", count) } else if self.settings.language == "es" {
                                            format!("{} en cola", count)
                                        } else {
                                            format!("{} queued", count)
                                        },
                                        ui::ButtonTone::Secondary,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.set_page(Page::Downloads, cx);
                                        },
                                    )),
                                )
                            })
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(color(tone))
                                    .child(percent),
                            )
                            .when(
                                self.close_when_operation_finishes && !operation.finished,
                                |this| {
                                    this.child(
                                        ui::button(
                                            "keep-kelowa-open",
                                            if ui::is_pt_br() { "Manter aberto" } else if self.settings.language == "es" {
                                                "Seguir abierto"
                                            } else {
                                                "Keep open"
                                            },
                                            ui::ButtonTone::Secondary,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.close_when_operation_finishes = false;
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                },
                            )
                            .when(!operation.finished && operation.critical, |this| {
                                let spanish = self.settings.language == "es";
                                this.child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(color(kelowa_ui::WARNING))
                                        .child(if ui::is_pt_br() { "Transação do sistema em andamento" } else if spanish {
                                            "Transacción del sistema en curso"
                                        } else {
                                            "System transaction in progress"
                                        }),
                                )
                            })
                            .when(!operation.finished, |this| {
                                this.child(
                                    ui::button(
                                        "cancel-operation",
                                        "Cancel",
                                        ui::ButtonTone::Ghost,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            if this
                                                .operation
                                                .as_ref()
                                                .is_some_and(|operation| operation.critical)
                                            {
                                                let spanish =
                                                    this.settings.language == "es";
                                                this.confirmation = Some(Confirmation {
                                                    title: if ui::is_pt_br() { "Transação do sistema em andamento".into() } else if spanish {
                                                        "Transacción del sistema en curso".into()
                                                    } else {
                                                        "System transaction in progress".into()
                                                    },
                                                    detail: if ui::is_pt_br() { "Cancelar agora pode interromper o gerenciador de pacotes no meio da operação. É mais seguro esperar até que ela termine.".into() } else if spanish {
                                                        "Cancelar ahora puede dejar el gestor de paquetes a medias. Lo más seguro es esperar a que termine."
                                                            .into()
                                                    } else {
                                                        "Cancelling now can leave the package manager half-done. Waiting for it to finish is safer."
                                                            .into()
                                                    },
                                                    action_label: if ui::is_pt_br() { "Cancelar mesmo assim".into() } else if spanish {
                                                        "Cancelar igualmente".into()
                                                    } else {
                                                        "Cancel anyway".into()
                                                    },
                                                    action: ConfirmAction::CancelOperation,
                                                });
                                            } else {
                                                this.services.cancel_operation();
                                            }
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .when(operation.finished, |this| {
                                this.child(
                                    ui::button(
                                        "dismiss-operation",
                                        if ui::is_pt_br() { "Fechar" } else if self.settings.language == "es" {
                                            "Cerrar"
                                        } else {
                                            "Dismiss"
                                        },
                                        ui::ButtonTone::Ghost,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.operation = None;
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    ),
            )
            .child(kelowa_ui::progress_track(operation.fraction));
        if !operation.logs.is_empty() {
            bar = bar.child(
                div()
                    .max_h(px(16.))
                    .overflow_hidden()
                    .text_size(px(10.))
                    .text_color(alpha(TEXT_MUTED, 0.7))
                    .child(operation.logs.last().cloned().unwrap_or_default()),
            );
        }
        Some(bar.into_any_element())
    }

    fn start_translation(&mut self, source: String, name: String, cx: &mut Context<Self>) {
        let Some(target) = crate::translation::target_language(ui::language()) else {
            return;
        };
        if self.translating.is_some() {
            return;
        }
        let key = TranslationKey {
            language: target,
            source,
            name,
        };
        self.translating = Some(key.clone());
        self.translation_paused = None;
        let cache = self.services.paths.app_cache_dir();
        let source = key.source.clone();
        let app_name = key.name.clone();
        let job = self.services.runtime.spawn_blocking(move || {
            crate::translation::translate(&cache, &source, target, &app_name)
        });
        cx.spawn(async move |this, cx| {
            let result = job
                .await
                .unwrap_or(Err(crate::translation::TranslateError::Failed));
            let _ = this.update(cx, |this, cx| {
                if this.translating.as_ref() == Some(&key) {
                    this.translating = None;
                }
                if this.settings.language.as_str() != key.language {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(output) => {
                        let mut value = output.text;
                        if output.partial {
                            value.push_str("… ");
                            value.push_str(&ui::tr("(partial translation)"));
                        }
                        this.translated = Some((key, value));
                        this.translated_visible = true;
                    }
                    Err(error) => {
                        this.translation_paused = Some(key);
                        this.push_toast(ui::tr(error.message()), false, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn translation_panel(
        &mut self,
        text: String,
        app_name: String,
        cx: &mut Context<Self>,
    ) -> Div {
        let panel = div().v_flex().items_start().gap_1();
        let Some(target) = crate::translation::target_language(ui::language()) else {
            return panel;
        };
        if text.trim().is_empty() {
            return panel;
        }
        let key = TranslationKey {
            language: target,
            source: text.clone(),
            name: app_name.clone(),
        };
        if let Some((translated_key, translated)) = &self.translated
            && translated_key == &key
        {
            // Render third-party output as plain text, never Markdown or links.
            let translated = translated.clone();
            let showing_translation = self.translated_visible;
            return panel
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(color(TEXT_MUTED))
                                .child(ui::tr(if showing_translation {
                                    "Translated with MyMemory"
                                } else {
                                    "Original description"
                                })),
                        )
                        .child(
                            ui::button(
                                "toggle-description-translation",
                                ui::tr(if showing_translation {
                                    "View original"
                                } else {
                                    "View translation"
                                }),
                                ui::ButtonTone::Ghost,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.translated_visible = !this.translated_visible;
                                cx.notify();
                            })),
                        ),
                )
                .child(div().w_full().child(if showing_translation {
                    translated
                } else {
                    text
                }));
        }
        if let Some(pending) = &self.translating {
            return panel.child(div().w_full().child(text)).child(
                div()
                    .text_size(px(11.))
                    .text_color(color(TEXT_MUTED))
                    .child(if pending == &key {
                        ui::tr("Translating…")
                    } else {
                        ui::tr("Another translation is in progress…")
                    }),
            );
        }
        if self.settings.translate_catalog
            && self.translation_paused.as_ref() != Some(&key)
            && crate::translation::should_translate(target, &text)
            && (self.page != Page::Github
                || (std::env::var_os("GITHUB_TOKEN").is_none()
                    && std::env::var_os("KELOWA_GITHUB_TOKEN").is_none()))
        {
            self.start_translation(text.clone(), app_name, cx);
            return panel.child(div().w_full().child(text)).child(
                div()
                    .text_size(px(11.))
                    .text_color(color(TEXT_MUTED))
                    .child(ui::tr("Translating…")),
            );
        }
        let source = text.clone();
        panel
            .child(
                ui::button(
                    "translate-catalog",
                    ui::tr("Translate description"),
                    ui::ButtonTone::Ghost,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_translation(source.clone(), app_name.clone(), cx);
                    cx.notify();
                })),
            )
            .child(div().w_full().child(text))
    }

    pub(crate) fn detail_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(entry) = self.selected.clone() else {
            return kelowa_ui::empty_state(
                IconName::Package,
                if ui::is_pt_br() {
                    "Nenhum aplicativo selecionado"
                } else {
                    "No application selected"
                },
                if ui::is_pt_br() {
                    "Escolha um aplicativo para ver os detalhes."
                } else {
                    "Choose an application to view details."
                },
            )
            .into_any_element();
        };
        let installed = self.installed_for_entry(&entry).cloned();
        let icon = self.icon_for(&entry.key, &entry.icon);
        let appimage_available = self
            .system
            .as_ref()
            .and_then(|system| system.backend(Backend::AppImage))
            .is_some_and(|backend| backend.available);
        let can_manage = (matches!(entry.backend, Backend::Flatpak)
            || kelowa_backends::native::adapter(entry.backend).is_some())
            && self
                .system
                .as_ref()
                .and_then(|system| system.backend(entry.backend))
                .is_some_and(|backend| backend.available)
            || (entry.backend == Backend::AppImage && appimage_available);
        let mut screenshots = self
            .screenshots
            .get(&entry.key)
            .cloned()
            .unwrap_or_default();
        let related_repo = entry
            .homepage
            .as_deref()
            .and_then(kelowa_backends::github::repo_from_url);
        if screenshots.is_empty()
            && let Some(repo) = related_repo.as_deref()
            && let Some(images) = self.github_screenshots.get(repo)
        {
            screenshots = images.clone();
        }

        let mut actions = div().h_flex().gap_2().flex_wrap();
        let mut secondary = div().v_flex().gap_1().min_w(px(170.));
        let mut has_secondary = false;
        if !entry.app_id.is_empty() {
            has_secondary = true;
            let app_id = entry.app_id.clone();
            secondary = secondary.child(
                ui::button("detail-copy-id", "Copy identifier", ui::ButtonTone::Ghost).on_click(
                    cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(app_id.clone()));
                        this.detail_menu_open = false;
                        cx.notify();
                    }),
                ),
            );
        }
        if let Some(item) = installed.clone() {
            let available_update = self
                .updates
                .iter()
                .find(|update| {
                    update.backend == item.backend
                        && update.package == item.package
                        && update.scope == item.scope
                        && matches!(
                            update.backend,
                            Backend::Flatpak | Backend::Apt | Backend::Dnf | Backend::Zypper
                        )
                })
                .cloned();
            let update_key = format!(
                "update:{}:{}:{}",
                item.backend.id(),
                item.scope.as_deref().unwrap_or(""),
                item.package
            );
            let active_update = self
                .operation
                .as_ref()
                .filter(|operation| !operation.finished && operation.key == update_key);
            let has_update = available_update.is_some();
            if let Some(operation) = active_update {
                actions = actions.child(
                    div()
                        .v_flex()
                        .gap_1()
                        .w(px(210.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(color(ACCENT))
                                .child(ui::tr("Updating")),
                        )
                        .child(kelowa_ui::progress_track(operation.fraction)),
                );
            } else if let Some(update) = available_update {
                actions = actions.child(
                    ui::button("detail-update", "Update", ui::ButtonTone::Primary).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.services.update_item(update.clone());
                            cx.notify();
                        }),
                    ),
                );
            }
            let launch = item.clone();
            actions = actions.child(
                ui::button(
                    "detail-open",
                    "Open",
                    if has_update {
                        ui::ButtonTone::Secondary
                    } else {
                        ui::ButtonTone::Primary
                    },
                )
                .on_click(cx.listener(move |this, _, _, cx| this.launch_installed(&launch, cx))),
            );
            if matches!(item.backend, Backend::Flatpak | Backend::AppImage)
                || kelowa_backends::native::adapter(item.backend).is_some()
            {
                has_secondary = true;
                secondary = secondary.child(
                    ui::button("detail-remove", "Remove", ui::ButtonTone::Danger).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.detail_menu_open = false;
                            this.confirm_remove(item.clone(), cx)
                        }),
                    ),
                );
            }
        } else if entry.backend == Backend::Flatpak
            && self.system.is_some()
            && !self.flatpak_remote_ready(entry.origin.as_deref())
        {
            actions = actions.child(
                ui::button(
                    "detail-setup-flathub",
                    "Set up Flathub",
                    ui::ButtonTone::Primary,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.services.setup_flatpak();
                    cx.notify();
                })),
            );
        } else if can_manage {
            let install_key = crate::services::install_operation_key(&entry);
            let operation_matches_entry = |operation: &OperationState| {
                operation.key == install_key
                    || (operation.label.starts_with("Installing ")
                        && crate::services::release_operation_matches_entry(&operation.key, &entry))
            };
            if let Some(operation) = self
                .operation
                .as_ref()
                .filter(|operation| !operation.finished && operation_matches_entry(operation))
            {
                let downloading = operation.message.to_ascii_lowercase().contains("download");
                let status = if ui::is_pt_br() {
                    if downloading {
                        "Baixando"
                    } else {
                        "Instalando"
                    }
                } else {
                    match (self.settings.language == "es", downloading) {
                        (true, true) => "Descargando",
                        (true, false) => "Instalando",
                        (false, true) => "Downloading",
                        (false, false) => "Installing",
                    }
                };
                let progress_label = operation
                    .fraction
                    .map(|value| format!("{status} · {:.0}%", value * 100.))
                    .unwrap_or_else(|| {
                        if ui::is_pt_br() {
                            "Preparando a instalação…".into()
                        } else if self.settings.language == "es" {
                            "Preparando instalación…".into()
                        } else {
                            "Preparing installation…".into()
                        }
                    });
                actions = actions.child(
                    div()
                        .v_flex()
                        .gap_1()
                        .w(px(220.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(ACCENT))
                                .child(progress_label),
                        )
                        .child(kelowa_ui::progress_track(operation.fraction)),
                );
            } else if let Some((position, operation)) = self
                .operation_queue
                .iter()
                .enumerate()
                .find(|(_, operation)| operation_matches_entry(operation))
            {
                let id = operation.id;
                actions = actions.child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(ui::icon(IconName::Clock, 14., color(ACCENT)))
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color(ACCENT))
                                .child(if ui::is_pt_br() {
                                    format!("Na fila · posição {}", position + 1)
                                } else if self.settings.language == "es" {
                                    format!("En cola · posición {}", position + 1)
                                } else {
                                    format!("Queued · position {}", position + 1)
                                }),
                        )
                        .child(
                            ui::button(
                                "detail-remove-queued",
                                if ui::is_pt_br() {
                                    "Remover"
                                } else if self.settings.language == "es" {
                                    "Quitar"
                                } else {
                                    "Remove"
                                },
                                ui::ButtonTone::Ghost,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.services.cancel_operation_by_id(id);
                                    cx.notify();
                                },
                            )),
                        ),
                );
            } else {
                let install = entry.clone();
                actions = actions.child(
                    ui::button("detail-install", "Install", ui::ButtonTone::Primary).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if this.services.install_app(install.clone()).is_none() {
                                this.push_toast(
                                    if ui::is_pt_br() {
                                        "A instalação por esta fonte não está disponível"
                                    } else {
                                        "Installation is unavailable from this source"
                                    },
                                    false,
                                    cx,
                                );
                            }
                        }),
                    ),
                );
            }
        }
        if let Some(homepage) = entry.homepage.clone() {
            has_secondary = true;
            secondary = secondary.child(
                ui::button("detail-homepage", "Project website", ui::ButtonTone::Ghost).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.detail_menu_open = false;
                        if let Err(error) = this.services.open_url(homepage.clone()) {
                            this.push_toast(error.user_message(), false, cx);
                        }
                    }),
                ),
            );
        }
        if let Some(release_url) = entry.release_url.clone() {
            has_secondary = true;
            secondary = secondary.child(
                ui::button(
                    "detail-release",
                    "View GitHub release",
                    ui::ButtonTone::Secondary,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.detail_menu_open = false;
                    if let Err(error) = this.services.open_url(release_url.clone()) {
                        this.push_toast(error.user_message(), false, cx);
                    }
                })),
            );
        }
        if has_secondary {
            actions = actions.child(
                div()
                    .v_flex()
                    .items_end()
                    .gap_1()
                    .child(
                        ui::icon_button_sized("detail-more-actions", IconName::Ellipsis, 22.)
                            .aria_label(ui::tr("More actions"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.detail_menu_open = !this.detail_menu_open;
                                cx.notify();
                            })),
                    )
                    .when(self.detail_menu_open, |menu| {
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
        }
        let metric = ui::detail_metric;
        let (remote_size, remote_license) = self
            .flatpak_metadata
            .get(&entry.app_id)
            .cloned()
            .unwrap_or((None, None));
        let display_size = remote_size.or(entry.size);
        let display_license = remote_license
            .filter(|license| !license.trim().is_empty())
            .unwrap_or_else(|| entry.license.clone());
        let mut metrics = div()
            .h_flex()
            .gap_4()
            .flex_wrap()
            .py(px(18.))
            .border_b_1()
            .border_color(kelowa_ui::theme::outline())
            .child(metric(entry.backend.label().into(), "Source"));
        if let Some(size) = display_size {
            metrics = metrics.child(metric(
                kelowa_core::util::human_bytes(size),
                "Download size",
            ));
        }
        if !display_license.trim().is_empty() {
            metrics = metrics.child(metric(friendly_license(&display_license), "License"));
        }
        if !entry.version.trim().is_empty() {
            metrics = metrics.child(metric(entry.version.clone(), "Version"));
        }
        if let Some(stars) = entry.stars {
            metrics = metrics.child(metric(format_count(stars), "GitHub stars"));
        }
        if let Some(downloads) = entry.downloads {
            metrics = metrics.child(metric(format_count(downloads), "GitHub downloads"));
        }
        if entry.backend == Backend::Flatpak
            && entry.origin.as_deref() == Some("flathub")
            && let Some(&total) = self.flathub_stats.get(&entry.app_id)
        {
            metrics = metrics.child(metric(format_count(total), "Flathub installs"));
        }
        let installed_status = installed.clone();
        let update_status = installed_status
            .as_ref()
            .and_then(|item| {
                self.updates.iter().find(|update| {
                    update.backend == item.backend
                        && update.package == item.package
                        && update.scope == item.scope
                })
            })
            .cloned();
        let mut page = div()
            .v_flex()
            .w_full()
            .min_w(px(0.))
            .max_w(px(1280.))
            .gap(px(26.))
            .child(ui::detail_header(
                kelowa_ui::app_icon(icon, &entry.name, 86.).into_any_element(),
                entry.name.clone(),
                entry.developer.clone(),
                entry.summary.clone(),
                div()
                    .h_flex()
                    .gap_2()
                    .child(ui::backend_tag(entry.backend))
                    .when_some(installed_status, |row, item| {
                        row.child(ui::installed_tag()).child(ui::tag(
                            ui::installed_version(&item.version),
                            color(TEXT_MUTED),
                            kelowa_ui::theme::card_surface(),
                        ))
                    })
                    .when_some(update_status, |row, update| {
                        row.child(ui::tag(
                            format!("{} · {}", ui::tr("Update available"), update.new_version),
                            color(ACCENT),
                            alpha(ACCENT, 0.12),
                        ))
                    }),
                actions,
            ))
            .child(metrics);
        let can_translate_description = !entry.description.trim().is_empty()
            && crate::translation::target_language(ui::language()).is_some()
            && ((entry.backend == Backend::Flatpak && entry.origin.as_deref() == Some("flathub"))
                || (entry.backend == Backend::AppImage
                    && matches!(
                        entry.catalog_provider.as_deref(),
                        Some("AppImage Vault" | "PkgForge AnyLinux")
                    )));
        let identity = entry.canonical_app_id.as_deref().unwrap_or(&entry.app_id);
        let mut seen_alternatives = std::collections::HashSet::new();
        let alternatives: Vec<AppEntry> = self
            .appimage_catalog
            .iter()
            .chain(self.catalog_recent.iter())
            .chain(self.search_results.iter())
            .chain(self.category_entries.iter())
            .filter(|candidate| {
                candidate.key != entry.key
                    && candidate
                        .canonical_app_id
                        .as_deref()
                        .unwrap_or(&candidate.app_id)
                        == identity
            })
            .filter(|candidate| seen_alternatives.insert(candidate.key.clone()))
            .take(6)
            .cloned()
            .collect();
        if !alternatives.is_empty() {
            let mut sources = div().h_flex().gap_2().flex_wrap();
            sources = sources.child(ui::tag(
                format!(
                    "{} · {}",
                    entry.backend.label(),
                    entry
                        .catalog_provider
                        .as_deref()
                        .unwrap_or(if ui::is_pt_br() {
                            "Catálogo"
                        } else {
                            "Catalog"
                        })
                ),
                color(ACCENT),
                alpha(ACCENT, 0.12),
            ));
            for alternative in alternatives {
                let label = format!(
                    "{} · {}",
                    alternative.backend.label(),
                    alternative
                        .catalog_provider
                        .as_deref()
                        .unwrap_or(if ui::is_pt_br() {
                            "Catálogo"
                        } else {
                            "Catalog"
                        })
                );
                sources = sources.child(
                    ui::button(
                        format!("source-{}", alternative.key),
                        label,
                        ui::ButtonTone::Secondary,
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.select(alternative.clone(), cx)),
                    ),
                );
            }
            page = page.child(
                div()
                    .v_flex()
                    .gap_2()
                    .child(ui::tr("Installation source"))
                    .child(sources),
            );
        }
        if let Some(architecture) = entry.architecture.as_deref()
            && architecture != std::env::consts::ARCH
        {
            page = page.child(
                div()
                    .text_size(px(12.))
                    .text_color(color(TEXT_MUTED))
                    .child(format!(
                        "{} {architecture}",
                        ui::tr("Package architecture:")
                    )),
            );
        }
        if entry.backend == Backend::AppImage
            && let Some(requirement) = entry.origin.as_deref()
            && requirement.to_ascii_lowercase().contains("glibc")
        {
            page = page.child(
                div()
                    .text_size(px(12.))
                    .text_color(color(TEXT_MUTED))
                    .child(format!(
                        "{} {}",
                        ui::tr("Requires"),
                        requirement.strip_prefix("Requires ").unwrap_or(requirement)
                    )),
            );
        }
        if !screenshots.is_empty() {
            page = page.child(self.screenshot_gallery("detail-screenshots", &screenshots, cx));
        } else if !entry.screenshots.is_empty() && !self.screenshots.contains_key(&entry.key) {
            page = page.child(div().child(ui::tr("Loading project screenshots…")));
        }
        let translated_description = can_translate_description
            .then(|| self.translation_panel(entry.description.clone(), entry.name.clone(), cx));
        page = page
            .child(div().v_flex().gap_2().when(
                translated_description.is_some()
                    || (!entry.description.trim().is_empty()
                        && entry.description.trim() != entry.summary.trim()),
                |section| {
                    if let Some(panel) = translated_description {
                        return section.child(
                            div()
                                .v_flex()
                                .gap_3()
                                .w_full()
                                .max_w(px(860.))
                                .child(
                                    div()
                                        .text_size(px(17.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(ui::tr("Description")),
                                )
                                .child(panel),
                        );
                    }
                    let long = entry.description.chars().count() > 360;
                    let description = if long && !self.description_expanded {
                        kelowa_core::util::truncate_chars(&entry.description, 360)
                    } else {
                        entry.description.clone()
                    };
                    section.child(
                        div()
                            .v_flex()
                            .gap_3()
                            .w_full()
                            .max_w(px(860.))
                            .child(
                                div()
                                    .text_size(px(17.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(ui::tr("Description")),
                            )
                            .child(TextView::markdown(
                                format!("app-description-{}", entry.key),
                                description.replace("• ", "- "),
                            ))
                            .when(long, |panel| {
                                panel.child(
                                    ui::button(
                                        "toggle-description",
                                        if self.description_expanded {
                                            "Show less"
                                        } else {
                                            "Read more"
                                        },
                                        ui::ButtonTone::Ghost,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.description_expanded = !this.description_expanded;
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    )
                },
            ))
            .child(
                div()
                    .v_flex()
                    .gap_1()
                    .when(!entry.package.is_empty(), |section| {
                        section.child(ui::meta_row("Package", entry.package.clone()))
                    })
                    .when(!display_license.is_empty(), |section| {
                        section.child(ui::meta_row(
                            "Declared license",
                            friendly_license(&display_license),
                        ))
                    })
                    .when_some(installed, |section, item| {
                        section.child(ui::meta_row(
                            "Installed version",
                            if item.version.is_empty() {
                                ui::tr("Unknown")
                            } else {
                                item.version
                            },
                        ))
                    })
                    .when_some(entry.architecture.clone(), |section, architecture| {
                        section.child(ui::meta_row("Architecture", architecture))
                    })
                    .when_some(entry.sha256.clone(), |section, hash| {
                        section.child(ui::meta_row("Published SHA-256", hash))
                    })
                    .when_some(entry.catalog_provider.clone(), |section, provider| {
                        section.child(ui::meta_row("Catalog", provider))
                    })
                    .when(
                        entry.catalog_provider.as_deref() == Some("PkgForge AnyLinux"),
                        |section| {
                            section.child(ui::meta_row(
                                "Distribution",
                                entry.origin.clone().unwrap_or_else(|| {
                                    (if ui::is_pt_br() {
                                        "Não verificada"
                                    } else {
                                        "Unverified"
                                    })
                                    .into()
                                }),
                            ))
                        },
                    )
                    .when(
                        entry.backend == Backend::AppImage
                            && entry
                                .origin
                                .as_deref()
                                .is_some_and(|origin| origin.contains("glibc")),
                        |section| {
                            section.child(ui::meta_row(
                                "Runtime requirement",
                                entry
                                    .origin
                                    .as_deref()
                                    .map(|requirement| {
                                        format!(
                                            "{} {}",
                                            ui::tr("Requires"),
                                            requirement
                                                .strip_prefix("Requires ")
                                                .unwrap_or(requirement)
                                        )
                                    })
                                    .unwrap_or_default(),
                            ))
                        },
                    ),
            );
        if let Some(repo) = entry
            .homepage
            .as_deref()
            .and_then(kelowa_backends::github::repo_from_url)
        {
            if let Some(markdown) = self.readmes.get(&repo) {
                if !markdown.trim().is_empty() && markdown.trim() != entry.description.trim() {
                    page = page.child(crate::pages::github_readme_section(
                        self,
                        markdown.clone(),
                        cx,
                    ));
                }
            } else if self.readme_pending.contains(&repo) {
                page = page.child(
                    div()
                        .text_size(px(11.))
                        .text_color(color(TEXT_MUTED))
                        .child(ui::tr("Loading project README…")),
                );
            }
        }
        page.into_any_element()
    }

    pub(crate) fn body(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        crate::pages::render_page(self, window, cx)
    }

    pub(crate) fn content_area_width(&self, viewport_width: f32) -> f32 {
        let sidebar_width = if self.sidebar_collapsed {
            72.
        } else {
            self.sidebar_width
        };
        (viewport_width - sidebar_width - 64.).max(330.)
    }
}

impl Render for KelowaApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::set_language(&self.settings.language);
        let frosted_glass = self.settings.blur;
        // Every platform gets Kelowa's translucent glass surfaces. When the
        // compositor implements the protocol we additionally request a real
        // blur of the desktop underneath; otherwise this remains an honest,
        // readable transparent fallback rather than a disabled switch.
        kelowa_ui::theme::set_glass(self.settings.window_opacity, frosted_glass);
        let body = self.body(window, cx);
        let show_scroll_top = self.page_scroll.offset().y < px(-80.);
        let operation = if self.page == Page::Downloads {
            None
        } else {
            self.operation_bar(cx)
        };
        let toasts = self.toasts(cx);
        let confirmation = self.confirmation_dialog(cx);
        let hovered_tooltip = if self.sidebar_collapsed {
            self.hovered_nav.map(|page| {
                let index = Page::ALL.iter().position(|p| *p == page).unwrap_or(0);
                (page.label(), index)
            })
        } else {
            None
        };
        let background = if frosted_glass && self.settings.window_opacity < 100 {
            WindowBackgroundAppearance::Blurred
        } else if self.settings.window_opacity < 100 {
            WindowBackgroundAppearance::Transparent
        } else {
            WindowBackgroundAppearance::Opaque
        };
        if self.applied_background != background {
            window.set_background_appearance(background);
            self.applied_background = background;
        }

        let mut root = div()
            .id("kelowa-root")
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if !this.sidebar_resizing {
                    return;
                }
                if event.pressed_button == Some(MouseButton::Left) {
                    this.sidebar_width = event.position.x.as_f32().clamp(144., 380.);
                    this.settings.sidebar_width = this.sidebar_width;
                    cx.notify();
                } else {
                    this.set_sidebar_resizing(false, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.sidebar_resizing {
                        this.set_sidebar_resizing(false, cx);
                    }
                }),
            )
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.expanded_screenshot.is_none() {
                    if event.keystroke.key == "escape" && this.detail_menu_open {
                        this.detail_menu_open = false;
                        cx.notify();
                        cx.stop_propagation();
                        return;
                    }
                    if event.keystroke.modifiers.alt {
                        match event.keystroke.key.as_str() {
                            "left" => this.go_back(window, cx),
                            "right" => this.go_forward(window, cx),
                            _ => return,
                        }
                        cx.stop_propagation();
                    }
                    return;
                }
                match event.keystroke.key.as_str() {
                    "escape" => this.close_preview(cx),
                    "left" => this.step_preview(-1, cx),
                    "right" => this.step_preview(1, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(color(BG))
            .text_color(color(TEXT))
            .font_family("Inter")
            .child(
                div().v_flex().size_full().child(self.title_bar(cx)).child(
                    div()
                        .h_flex()
                        .flex_1()
                        .min_h(px(0.))
                        .min_w(px(0.))
                        .child(self.sidebar(cx))
                        .child(
                            div()
                                .v_flex()
                                .flex_1()
                                .min_w(px(0.))
                                .h_full()
                                .child(self.header(cx))
                                .when_some(
                                    self.self_update_available.clone().filter(|_| !self.self_update_dismissed),
                                    |column, version| column.child(
                                        div().h_flex().flex_wrap().items_center().gap_3().mx(px(18.)).mb(px(8.)).p(px(12.))
                                            .rounded(px(10.)).bg(color(SURFACE)).border_1().border_color(kelowa_ui::theme::outline())
                                            .child(div().v_flex().flex_1().min_w(px(0.))
                                                .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(color(TEXT))
                                                    .child(format!("Kelowa {} → {}", env!("CARGO_PKG_VERSION"), version)))
                                                .child(div().text_size(px(11.)).text_color(color(TEXT_MUTED)).child(if ui::is_pt_br() { "Há uma atualização estável disponível." } else if self.settings.language == "es" { "Hay una actualización estable disponible." } else { "A stable update is available." })))
                                            .child(ui::button("install-self-update-banner", "Install", ui::ButtonTone::Primary)
                                                .on_click(cx.listener(|this, _, _, cx| { this.self_update_dismissed = true; this.services.update_kelowa(); cx.notify(); })))
                                            .child(ui::button("dismiss-self-update-banner", if ui::is_pt_br() { "Agora não" } else if self.settings.language == "es" { "Ahora no" } else { "Later" }, ui::ButtonTone::Secondary)
                                                .on_click(cx.listener(|this, _, _, cx| { this.self_update_dismissed = true; cx.notify(); })))
                                    ),
                                )
                                .when(self.restart_update_ready, |column| column.child(
                                    div().h_flex().flex_wrap().items_center().justify_between().gap_3().mx(px(18.)).mb(px(8.)).p(px(12.))
                                        .rounded(px(10.)).bg(color(SURFACE)).border_1().border_color(kelowa_ui::theme::outline())
                                        .child(div().flex_1().min_w(px(0.)).text_size(px(12.)).text_color(color(TEXT))
                                            .child(if ui::is_pt_br() { "Atualização instalada. Reinicie o Kelowa para usá-la." } else if self.settings.language == "es" { "Actualización instalada. Reinicia Kelowa para usarla." } else { "Update installed. Restart Kelowa to use it." }))
                                        .child(ui::button("restart-kelowa-banner", if ui::is_pt_br() || self.settings.language == "es" { "Reiniciar" } else { "Restart" }, ui::ButtonTone::Primary)
                                            .on_click(cx.listener(|_, _, _, cx| {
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
                                            })))
                                ))
                                .when_some(self.interrupted_install.clone(), |column, label| {
                                    let spanish = self.settings.language == "es";
                                    let name = label.strip_prefix("Installing ").unwrap_or(&label).to_string();
                                    column.child(
                                        div().h_flex().flex_wrap().items_center().gap_3().mx(px(18.)).mb(px(8.)).p(px(12.))
                                            .rounded(px(10.)).bg(color(SURFACE)).border_1().border_color(kelowa_ui::theme::outline())
                                            .child(div().v_flex().flex_1().min_w(px(0.))
                                                .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(color(TEXT))
                                                    .child(if ui::is_pt_br() { format!("Instalação interrompida: {name}") } else if spanish { format!("Instalación interrumpida: {name}") } else { format!("Installation interrupted: {name}") }))
                                                .child(div().text_size(px(11.)).text_color(color(TEXT_MUTED))
                                                    .child(if ui::is_pt_br() { "Verifique se o aplicativo foi instalado antes de tentar novamente." } else if spanish { "Revisa si la app quedó instalada antes de volver a intentarlo." } else { "Check whether the app was installed before trying again." })))
                                            .child(ui::button("review-interrupted-install", if ui::is_pt_br() { "Ver instalados" } else if spanish { "Revisar instaladas" } else { "Review installed apps" }, ui::ButtonTone::Secondary)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.interrupted_install = None;
                                                    this.page = Page::Installed;
                                                    this.services.refresh_state_now();
                                                    cx.notify();
                                                })))
                                            .child(ui::button("dismiss-interrupted-install", if ui::is_pt_br() { "Fechar aviso" } else if spanish { "Cerrar aviso" } else { "Dismiss" }, ui::ButtonTone::Ghost)
                                                .on_click(cx.listener(|this, _, _, cx| { this.interrupted_install = None; cx.notify(); })))
                                    )
                                })
                                .child(
                                    div()
                                        .id("page-scroll")
                                        .flex_1()
                                        .min_h(px(0.))
                                        .min_w(px(0.))
                                        .track_scroll(&self.page_scroll)
                                        .overflow_y_scroll()
                                        .on_scroll(cx.listener(|this, _, _, cx| {
                                            if this.page == Page::Categories && this.category.is_some() {
                                                cx.notify();
                                            }
                                        }))
                                        .child(body),
                                )
                                .when_some(operation, |this, operation| this.child(operation)),
                        ),
                ),
            );

        let sidebar_edge = if self.sidebar_collapsed {
            kelowa_ui::SIDEBAR_COLLAPSED_WIDTH
        } else {
            self.sidebar_width
        };
        let radius = 18.;
        let curve_extent = radius * 2.;
        let separator = div()
            .absolute()
            .top(px(kelowa_ui::TITLEBAR_HEIGHT - 1.))
            .left(px(sidebar_edge - 1.))
            .right_0()
            .bottom_0()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size(px(curve_extent))
                    .border_t_1()
                    .border_l_1()
                    .border_color(kelowa_ui::theme::outline())
                    .rounded_tl(px(radius)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(curve_extent))
                    .left_0()
                    .bottom_0()
                    .w(px(1.))
                    .bg(kelowa_ui::theme::outline()),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(curve_extent))
                    .right_0()
                    .h(px(1.))
                    .bg(kelowa_ui::theme::outline()),
            );
        let separator = if self.settings.animations {
            separator
                .with_spring(
                    "sidebar-separator-width",
                    SpringAnimation::new(SpringConfig::new(320., 32., 1.))
                        .to(sidebar_edge)
                        .from(if self.sidebar_collapsed {
                            self.sidebar_width
                        } else {
                            kelowa_ui::SIDEBAR_COLLAPSED_WIDTH
                        }),
                    |element, width| element.left(px(width - 1.)),
                )
                .into_any_element()
        } else {
            separator.into_any_element()
        };
        root = root.child(separator);

        if let Some((label, index)) = hovered_tooltip {
            root = root.child(
                div()
                    .absolute()
                    .left(px(78.))
                    .top(px(108. + index as f32 * 40.))
                    .px(px(9.))
                    .py(px(5.))
                    .rounded(px(6.))
                    .bg(alpha(ELEVATED, 0.98))
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .shadow_md()
                    .text_size(px(11.))
                    .text_color(color(TEXT))
                    .child(ui::tr(label)),
            );
        }

        root = root.child(toasts);
        if show_scroll_top
            && self.page != Page::Discover
            && !(self.page == Page::Explore && self.discover_collection.is_some())
        {
            root = root.child(
                div()
                    .id("scroll-to-top")
                    .absolute()
                    .right(px(24.))
                    .bottom(px(72.))
                    .size(px(40.))
                    .rounded_full()
                    .bg(color(SURFACE))
                    .border_1()
                    .border_color(kelowa_ui::theme::outline())
                    .shadow_md()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|style| style.bg(color(ELEVATED)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.page_scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }))
                    .child(ui::icon(IconName::ArrowUp, 17., color(TEXT))),
            );
        }
        if !self.sidebar_collapsed {
            root = root.child(
                div()
                    .id("sidebar-resize-handle")
                    .absolute()
                    .left(px(self.sidebar_width - 3.))
                    .top(px(34.))
                    .bottom_0()
                    .w(px(7.))
                    .cursor_col_resize()
                    .hover(|style| style.bg(alpha(ACCENT, 0.38)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.set_sidebar_resizing(true, cx);
                        }),
                    ),
            );
        }
        if let Some(confirmation) = confirmation {
            root = root.child(confirmation);
        }
        if let Some(index) = self.expanded_screenshot
            && let Some(path) = self.preview_images.get(index)
        {
            let count = self.preview_images.len();
            root = root.child(
                div()
                    .id("screenshot-overlay")
                    .track_focus(&self.preview_focus)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .v_flex()
                    .gap_3()
                    .p(px(28.))
                    .bg(alpha(BG, 0.94))
                    .on_click(cx.listener(|this, _, _, cx| this.close_preview(cx)))
                    .child(
                        div()
                            .h_flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1()
                                    .child(if ui::is_pt_br() {
                                        format!("Captura de tela {} de {}", index + 1, count)
                                    } else {
                                        format!("Screenshot {} of {}", index + 1, count)
                                    })
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(color(TEXT_MUTED))
                                            .child(if ui::is_pt_br() {
                                                "← → para navegar · Esc para fechar"
                                            } else {
                                                "← → to browse · Esc to close"
                                            }),
                                    ),
                            )
                            .child(
                                ui::button("close-screenshot", "Close", ui::ButtonTone::Secondary)
                                    .on_click(cx.listener(|this, _, _, cx| this.close_preview(cx))),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .flex_1()
                            .min_h(px(0.))
                            .w_full()
                            .items_center()
                            .gap_3()
                            .when(count > 1, |row| {
                                row.child(
                                    ui::icon_button("preview-previous", IconName::ChevronLeft)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.step_preview(-1, cx);
                                        })),
                                )
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .h_full()
                                    .min_w(px(0.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        img(path.clone())
                                            .id("preview-image")
                                            .max_w_full()
                                            .max_h_full()
                                            .object_fit(ObjectFit::Contain)
                                            .on_click(|_, _, cx| cx.stop_propagation()),
                                    ),
                            )
                            .when(count > 1, |row| {
                                row.child(
                                    ui::icon_button("preview-next", IconName::ChevronRight)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.step_preview(1, cx);
                                        })),
                                )
                            }),
                    ),
            );
        }
        root
    }
}

fn hsla_to_hex(color: Hsla) -> String {
    // The settings schema stores an opaque #RRGGBB accent. The picker exposes
    // an alpha slider, so ignore its alpha component rather than silently
    // producing a value that would be rejected by Settings::sanitize.
    let mut color = color;
    color.a = 1.0;
    let rgba = color.to_rgb();
    format!(
        "#{:02X}{:02X}{:02X}",
        (rgba.r * 255.0).round() as u8,
        (rgba.g * 255.0).round() as u8,
        (rgba.b * 255.0).round() as u8
    )
}

pub(crate) fn apply_theme(window: &mut Window, cx: &mut App, settings: &Settings) {
    let mode = match settings.theme {
        ThemeChoice::Light => ThemeMode::Light,
        ThemeChoice::Dark => ThemeMode::Dark,
        ThemeChoice::System => ThemeMode::from(window.appearance()),
    };
    kelowa_ui::theme::set_glass(settings.window_opacity, settings.blur);
    kelowa_ui::theme::install(cx, &settings.accent, mode);
}

pub(crate) fn format_count(value: u64) -> String {
    let digits = value.to_string();
    let mut formatted = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            formatted.push(',');
        }
        formatted.push(digit);
    }
    formatted
}

fn friendly_license(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return (if ui::is_pt_br() {
            "Não informada"
        } else {
            "Not listed"
        })
        .into();
    }
    if value
        .to_ascii_lowercase()
        .starts_with("licenseref-proprietary")
    {
        return (if ui::is_pt_br() {
            "Proprietária"
        } else {
            "Proprietary"
        })
        .into();
    }
    kelowa_core::util::truncate_chars(value.split_once('=').map_or(value, |(label, _)| label), 34)
}

fn friendly_progress(message: &str) -> String {
    let message = message.to_ascii_lowercase();
    if message.contains("download") {
        "Downloading package".into()
    } else if message.contains("install") {
        "Installing package".into()
    } else if message.contains("update") {
        "Updating package".into()
    } else if message.contains("apply") {
        "Applying changes".into()
    } else if message.contains("deploy") {
        "Preparing files".into()
    } else {
        "Working…".into()
    }
}

fn cycle_preview_index(index: usize, count: usize, step: isize) -> usize {
    (index as isize + step).rem_euclid(count as isize) as usize
}

fn cycle_carousel_index(index: usize, count: usize, forward: bool) -> usize {
    if forward {
        (index + 1) % count
    } else {
        (index + count - 1) % count
    }
}

pub(crate) fn density_padding(settings: &Settings) -> f32 {
    match settings.density {
        Density::Comfortable => 26.0,
        Density::Compact => 18.0,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Page, cycle_carousel_index, cycle_preview_index, flathub_trending_split, format_count,
    };
    #[test]
    fn every_sidebar_destination_round_trips() {
        assert_eq!(Page::ALL.len(), 8);
        for page in Page::ALL {
            assert_eq!(Page::from_id(page.id()), page);
            assert!(!page.label().is_empty());
        }
        assert_eq!(Page::from_id("removed-page"), Page::Discover);
    }

    #[test]
    fn screenshot_navigation_wraps_in_both_directions() {
        assert_eq!(cycle_preview_index(0, 3, -1), 2);
        assert_eq!(cycle_preview_index(2, 3, 1), 0);
        assert_eq!(cycle_preview_index(1, 3, 1), 2);
    }

    #[test]
    fn carousel_buttons_advance_and_reverse_from_the_current_index() {
        assert_eq!(cycle_carousel_index(0, 4, true), 1);
        assert_eq!(cycle_carousel_index(1, 4, true), 2);
        assert_eq!(cycle_carousel_index(2, 4, false), 1);
        assert_eq!(cycle_carousel_index(0, 4, false), 3);
    }

    #[test]
    fn installation_counts_are_readable_without_losing_precision() {
        assert_eq!(format_count(17701), "17,701");
        assert_eq!(format_count(737219), "737,219");
    }

    #[test]
    fn trending_and_spotlight_sections_partition_the_collection() {
        for total in [0, 1, 5, 6, 12] {
            let (spotlight, trending) = flathub_trending_split(total);
            assert_eq!(spotlight, total.min(5));
            assert_eq!(spotlight + trending, total);
        }
    }
}
