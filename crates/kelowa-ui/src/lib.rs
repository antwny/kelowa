//! Kelowa Store design system.
//!
//! The crate owns the palette, spacing and reusable widgets. It contains no
//! business logic: pages receive data and callbacks from `kelowa-app`.

pub mod theme;
pub mod widgets;

pub use gpui_kit;
pub use theme::{
    ACCENT, BG, ELEVATED, ERROR, SIDEBAR, SUCCESS, SURFACE, TEXT, TEXT_MUTED, WARNING, alpha, color,
};
pub use widgets::{
    Tone, app_icon, app_screenshot, card, divider, dot, empty_state, empty_state_plain, icon,
    icon_muted, inset, meta_row, monogram, notice, pill, progress_track, section_title, skeleton,
    tile,
};

/// Standard page padding.
pub const PAGE_PADDING: f32 = 26.0;
pub const SIDEBAR_WIDTH: f32 = 244.0;
pub const SIDEBAR_COLLAPSED_WIDTH: f32 = 72.0;
pub const TITLEBAR_HEIGHT: f32 = 38.0;
