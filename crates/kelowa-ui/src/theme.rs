//! Kelowa Store design tokens and GPUI theme installation.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

/// Base window background.
pub const BG: u32 = 0x101114;
/// Navigation rail.
pub const SIDEBAR: u32 = 0x15161A;
/// Cards and panels.
pub const SURFACE: u32 = 0x1C1E23;
/// Hovered or raised surfaces.
pub const ELEVATED: u32 = 0x24262C;
/// Primary text.
pub const TEXT: u32 = 0xF5F5F5;
/// Secondary text.
pub const TEXT_MUTED: u32 = 0x92959F;
/// Brand accent.
pub const ACCENT: u32 = 0xFF4D24;
pub const SUCCESS: u32 = 0x35C98B;
pub const WARNING: u32 = 0xF0B44D;
pub const ERROR: u32 = 0xF06464;

/// Text placed on top of the accent color.
pub const ON_ACCENT: u32 = 0x190D09;

// GPUI paints every Kelowa window on the application thread. Widgets resolve
// semantic colors at render time, including hover callbacks.
#[derive(Clone, Copy)]
struct Palette {
    light: bool,
    accent: u32,
    window_opacity: u8,
    glass: bool,
}

thread_local! {
    static PALETTE: std::cell::Cell<Palette> = const {
        std::cell::Cell::new(Palette {
            light: false,
            accent: ACCENT,
            window_opacity: 100,
            glass: false,
        })
    };
}

fn resolve(token: u32) -> u32 {
    let palette = PALETTE.get();
    match token {
        ACCENT => palette.accent,
        _ if !palette.light => token,
        BG => 0xF7F7F9,
        SIDEBAR => 0xEDEEF1,
        SURFACE => 0xFFFFFF,
        ELEVATED => 0xE3E5EA,
        TEXT => 0x18191E,
        TEXT_MUTED => 0x505461,
        SUCCESS => 0x17664A,
        WARNING => 0x865400,
        ERROR => 0xAA3441,
        0xFFFFFF => 0x272B36,
        _ => token,
    }
}

pub fn color(hex: u32) -> Hsla {
    let palette = PALETTE.get();
    let surface_hex = if palette.window_opacity < 100 && !palette.light {
        match hex {
            SURFACE => 0x3A3D45,
            ELEVATED => 0x494C55,
            _ => resolve(hex),
        }
    } else {
        resolve(hex)
    };
    let mut resolved: Hsla = rgb(surface_hex).into();
    // Cards need enough pigment to remain distinct above dark desktop
    // backgrounds. Keep more translucency when compositor blur is available.
    if hex == BG {
        resolved.a = f32::from(palette.window_opacity) / 100.0;
    } else if palette.window_opacity < 100 {
        resolved.a = match hex {
            SIDEBAR => {
                if palette.glass {
                    0.32
                } else {
                    0.48
                }
            }
            SURFACE => {
                if palette.glass {
                    0.38
                } else {
                    0.60
                }
            }
            ELEVATED => {
                if palette.glass {
                    0.52
                } else {
                    0.72
                }
            }
            _ => 1.0,
        };
    }
    resolved
}

/// A palette color with explicit alpha, used for borders and hover states.
pub fn alpha(hex: u32, alpha: f32) -> Hsla {
    let mut color = color(hex);
    color.a *= alpha.clamp(0.0, 1.0);
    color
}

/// Neutral fill for cards and panels. Keep the shared outline visible while
/// letting the window's own background and frosted glass show through.
pub fn card_surface() -> Hsla {
    let mut surface = color(SURFACE);
    surface.a = 0.0;
    surface
}

/// A restrained hover wash for outlined cards.
pub fn card_hover_surface() -> Hsla {
    alpha(ELEVATED, 0.18)
}

/// Neutral outline with enough contrast in both light and dark themes.
pub fn outline() -> Hsla {
    if PALETTE.get().light {
        alpha(0x22252D, 0.16)
    } else {
        alpha(0xFFFFFF, 0.08)
    }
}

/// Slightly stronger outline for application tiles in the light theme.
pub fn app_card_outline() -> Hsla {
    if PALETTE.get().light {
        alpha(0x22252D, 0.10)
    } else {
        alpha(0xFFFFFF, 0.06)
    }
}

/// Updates the local glass palette used by all Kelowa surfaces. This is kept
/// separate from the component theme so dragging the opacity slider takes
/// effect immediately rather than waiting for a restart or theme change.
pub fn set_glass(window_opacity: u8, glass: bool) {
    let mut palette = PALETTE.get();
    palette.window_opacity = window_opacity.min(100);
    palette.glass = glass;
    PALETTE.set(palette);
}

pub fn glass_active() -> bool {
    let palette = PALETTE.get();
    palette.glass && palette.window_opacity < 100
}

pub fn translucent_surfaces() -> bool {
    PALETTE.get().window_opacity < 100
}

/// A readable floating surface for popovers.
pub fn overlay_surface() -> Hsla {
    let palette = PALETTE.get();
    let mut surface: Hsla = rgb(if palette.light { 0xFAFAFC } else { 0x343840 }).into();
    surface.a = if translucent_surfaces() { 0.94 } else { 1.0 };
    surface
}

/// A confirmation surface that follows the configured window opacity and
/// frosted-glass mode. It uses the same translucent weight as panels so the
/// compositor blur remains visible behind install and remove dialogs.
pub fn dialog_surface() -> Hsla {
    let palette = PALETTE.get();
    let mut surface: Hsla = rgb(if palette.light { 0xFAFAFC } else { 0x343840 }).into();
    surface.a = if translucent_surfaces() {
        color(SURFACE).a * 0.14
    } else {
        1.0
    };
    surface
}

/// Surface used by the fixed operation/status bar at the bottom of the window.
/// Keeping it in step with panels means lowering the window opacity also
/// reveals the blurred desktop behind package installations.
pub fn bar_surface() -> Hsla {
    let mut surface = color(SURFACE);
    if translucent_surfaces() {
        surface.a *= 0.14;
    } else {
        surface.a = 1.0;
    }
    surface
}

/// A dim layer that preserves the configured window translucency and lets
/// compositor blur remain visible underneath confirmation dialogs.
pub fn overlay_backdrop() -> Hsla {
    let palette = PALETTE.get();
    let mut backdrop: Hsla = rgb(if palette.light { 0x272B36 } else { BG }).into();
    backdrop.a = if palette.window_opacity < 100 {
        if palette.glass { 0.32 } else { 0.42 }
    } else {
        0.58
    };
    backdrop
}

pub fn accent(hex: &str) -> u32 {
    let trimmed = hex.trim_start_matches('#');
    u32::from_str_radix(trimmed, 16).unwrap_or(ACCENT)
}

/// Lightens or darkens a color by mixing towards white or black.
pub fn mix(hex: u32, target: u32, amount: f32) -> Hsla {
    let hex = resolve(hex);
    let (r1, g1, b1) = (
        ((hex >> 16) & 0xFF) as f32,
        ((hex >> 8) & 0xFF) as f32,
        (hex & 0xFF) as f32,
    );
    let (r2, g2, b2) = (
        ((target >> 16) & 0xFF) as f32,
        ((target >> 8) & 0xFF) as f32,
        (target & 0xFF) as f32,
    );
    let amount = amount.clamp(0.0, 1.0);
    let r = (r1 + (r2 - r1) * amount) as u32;
    let g = (g1 + (g2 - g1) * amount) as u32;
    let b = (b1 + (b2 - b1) * amount) as u32;
    rgb((r << 16) | (g << 8) | b).into()
}

/// Registers the Inter family bundled with Kelowa.
///
/// Sonora ships the same family, so using it here keeps headings, labels and
/// numerals at identical metrics on every machine instead of inheriting an
/// arbitrary distribution font. The files are embedded so a packaged build
/// does not depend on system font discovery.
pub fn register_fonts(cx: &mut App) {
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = vec![
        std::borrow::Cow::Borrowed(include_bytes!(
            "../../../assets/third_party/sonora-inter/Inter-Regular.ttf"
        )),
        std::borrow::Cow::Borrowed(include_bytes!(
            "../../../assets/third_party/sonora-inter/Inter-Italic.ttf"
        )),
        std::borrow::Cow::Borrowed(include_bytes!(
            "../../../assets/third_party/sonora-inter/Inter-Medium.ttf"
        )),
        std::borrow::Cow::Borrowed(include_bytes!(
            "../../../assets/third_party/sonora-inter/Inter-SemiBold.ttf"
        )),
        std::borrow::Cow::Borrowed(include_bytes!(
            "../../../assets/third_party/sonora-inter/Inter-Bold.ttf"
        )),
    ];
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        tracing::warn!(?error, "Could not register the bundled Inter family");
    }
}

/// Installs the Kelowa palette into GPUI Component's global theme.
pub fn install(cx: &mut App, accent_hex: &str, mode: ThemeMode) {
    let previous = PALETTE.get();
    PALETTE.set(Palette {
        light: mode == ThemeMode::Light,
        accent: accent(accent_hex),
        window_opacity: previous.window_opacity,
        glass: previous.glass,
    });
    let accent_color = ACCENT;
    Theme::change(mode, None, cx);
    let theme = Theme::global_mut(cx);

    // Inter is embedded by `register_fonts`, matching Sonora's typography.
    // Declaring a family that is not bundled used to fall back to an
    // inconsistent system face and made the UI look different on each machine.
    theme.font_family = "Inter".into();
    theme.font_size = px(13.5);
    theme.mono_font_family = "Ubuntu Sans Mono".into();
    theme.radius = px(10.);
    theme.radius_lg = px(16.);
    theme.window_radius = px(12.);
    theme.shadow = true;
    theme.colors.background = color(BG);
    theme.colors.foreground = color(TEXT);
    theme.colors.muted = alpha(ELEVATED, 0.85);
    theme.colors.muted_foreground = color(TEXT_MUTED);
    theme.colors.popover = overlay_surface();
    theme.colors.popover_foreground = color(TEXT);
    theme.colors.border = alpha(0xFFFFFF, 0.08);
    theme.colors.input = alpha(0xFFFFFF, 0.05);
    theme.colors.ring = color(accent_color);
    theme.colors.primary = color(accent_color);
    theme.colors.primary_hover = mix(accent_color, 0xFFFFFF, 0.12);
    theme.colors.primary_active = mix(accent_color, 0x000000, 0.12);
    theme.colors.primary_foreground = color(ON_ACCENT);
    theme.colors.secondary = alpha(0xFFFFFF, 0.06);
    theme.colors.secondary_hover = alpha(0xFFFFFF, 0.10);
    theme.colors.secondary_active = alpha(0xFFFFFF, 0.14);
    theme.colors.secondary_foreground = color(TEXT);
    theme.colors.danger = color(ERROR);
    theme.colors.danger_foreground = color(0x1A0A0A);
    theme.colors.success = color(SUCCESS);
    theme.colors.success_foreground = color(0x06170F);
    theme.colors.warning = color(WARNING);
    theme.colors.warning_foreground = color(0x1A1206);
    theme.colors.info = mix(accent_color, 0x4DA3FF, 0.5);
    theme.colors.info_foreground = color(0x06121F);
    theme.colors.link = color(accent_color);
    theme.colors.link_hover = mix(accent_color, 0xFFFFFF, 0.18);
    theme.colors.selection = alpha(accent_color, 0.22);
    theme.colors.caret = color(accent_color);

    theme.colors.sidebar = color(BG);
    theme.colors.sidebar_foreground = color(TEXT_MUTED);
    theme.colors.sidebar_accent = alpha(accent_color, 0.14);
    theme.colors.sidebar_accent_foreground = color(TEXT);
    theme.colors.sidebar_border = alpha(0xFFFFFF, 0.06);
    theme.colors.sidebar_primary = color(accent_color);
    theme.colors.sidebar_primary_foreground = color(ON_ACCENT);

    // The root paints one uniform backplate beneath both chrome and content.
    theme.colors.title_bar = alpha(BG, 0.0);
    theme.colors.title_bar_border = outline();
    theme.colors.status_bar = alpha(BG, 0.0);
    theme.colors.status_bar_border = alpha(0xFFFFFF, 0.06);

    theme.colors.list = alpha(0x000000, 0.0);
    theme.colors.list_hover = alpha(0xFFFFFF, 0.045);
    theme.colors.list_active = alpha(accent_color, 0.12);
    theme.colors.list_active_border = color(accent_color);
    theme.colors.list_even = alpha(0xFFFFFF, 0.015);
    theme.colors.list_head = alpha(0xFFFFFF, 0.03);
    theme.colors.list_highlight_foreground = color(accent_color);

    theme.colors.tab_bar = alpha(0x000000, 0.0);
    theme.colors.tab = alpha(0xFFFFFF, 0.04);
    theme.colors.tab_active = alpha(accent_color, 0.14);
    theme.colors.tab_active_foreground = color(TEXT);
    theme.colors.tab_foreground = color(TEXT_MUTED);

    theme.colors.scrollbar = alpha(0x000000, 0.0);
    theme.colors.scrollbar_thumb = alpha(0xFFFFFF, 0.14);
    theme.colors.scrollbar_thumb_hover = alpha(0xFFFFFF, 0.24);
    theme.colors.skeleton = alpha(0xFFFFFF, 0.06);
    theme.colors.progress_bar = color(accent_color);
    theme.colors.switch = alpha(0xFFFFFF, 0.14);
    theme.colors.switch_thumb = color(TEXT);

    theme.colors.group_box = alpha(0xFFFFFF, 0.04);
    theme.colors.group_box_foreground = color(TEXT);
    theme.colors.accordion = alpha(0xFFFFFF, 0.03);
    theme.colors.description_list_label = alpha(0xFFFFFF, 0.03);
    theme.colors.description_list_label_foreground = color(TEXT_MUTED);
}

/// Returns the active accent color from the theme.
pub fn accent_color(cx: &App) -> Hsla {
    use gpui_kit::component::ActiveTheme as _;
    cx.theme().primary
}

pub fn is_dark(cx: &App) -> bool {
    use gpui_kit::component::ActiveTheme as _;
    matches!(cx.theme().mode, ThemeMode::Dark)
}

#[cfg(test)]
mod tests {
    use super::{
        ACCENT, BG, ELEVATED, SURFACE, TEXT, TEXT_MUTED, bar_surface, color, dialog_surface,
        set_glass,
    };

    #[test]
    fn glass_keeps_surfaces_translucent_and_text_opaque() {
        set_glass(100, true);
        assert_eq!(color(BG).a, 1.0);
        assert_eq!(color(SURFACE).a, 1.0);
        set_glass(80, true);
        assert_eq!(color(BG).a, 0.8);
        assert_eq!(color(TEXT).a, 1.0);
        assert_eq!(color(ACCENT).a, 1.0);
        assert_eq!(color(SURFACE).a, 0.38);
        assert_eq!(color(ELEVATED).a, 0.52);
        set_glass(80, false);
        assert_eq!(color(SURFACE).a, 0.60);
        assert_eq!(color(ELEVATED).a, 0.72);
        set_glass(0, false);
        assert_eq!(color(BG).a, 0.0);
        assert_eq!(color(TEXT_MUTED).a, 1.0);
    }

    #[test]
    fn floating_surfaces_follow_opacity_and_glass() {
        set_glass(100, true);
        assert_eq!(dialog_surface().a, 1.0);
        assert_eq!(bar_surface().a, 1.0);

        set_glass(80, true);
        assert!(dialog_surface().a < 0.1);
        assert!(bar_surface().a < 0.1);

        set_glass(80, false);
        assert!(dialog_surface().a > 0.05);
        assert!(bar_surface().a > 0.05);
        assert!(dialog_surface().a < 0.2);
        assert!(bar_surface().a < 0.2);
    }
}
