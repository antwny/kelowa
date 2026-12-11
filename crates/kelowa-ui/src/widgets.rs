//! Reusable visual building blocks for the Kelowa interface.

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::{
    ACCENT, ELEVATED, ERROR, SUCCESS, TEXT, TEXT_MUTED, WARNING, alpha, card_surface, color,
    outline,
};

/// A standard card surface.
pub fn card() -> Div {
    div()
        .bg(card_surface())
        .border_1()
        .border_color(outline())
        .rounded(px(14.))
}

/// A quieter panel that sits on top of a card.
pub fn inset() -> Div {
    div().border_1().border_color(outline()).rounded(px(10.))
}

pub fn divider() -> Div {
    div().h(px(1.)).w_full().bg(alpha(0xFFFFFF, 0.06))
}

pub fn icon(name: IconName, size: f32, tint: Hsla) -> Icon {
    Icon::new(name).size(px(size)).text_color(tint)
}

pub fn icon_muted(name: IconName, size: f32) -> Icon {
    icon(name, size, color(TEXT_MUTED))
}

/// Small colored status label.
pub fn pill(text: impl Into<SharedString>, tone: Tone) -> Div {
    let (fg, bg) = tone.colors();
    div()
        .h_flex()
        .gap_1()
        .px(px(8.))
        .py(px(3.))
        .rounded_full()
        .bg(bg)
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .child(text.into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Accent,
    Success,
    Warning,
    Danger,
    Neutral,
}

impl Tone {
    pub fn colors(self) -> (Hsla, Hsla) {
        match self {
            Tone::Accent => (color(ACCENT), alpha(ACCENT, 0.14)),
            Tone::Success => (color(SUCCESS), alpha(SUCCESS, 0.14)),
            Tone::Warning => (color(WARNING), alpha(WARNING, 0.14)),
            Tone::Danger => (color(ERROR), alpha(ERROR, 0.14)),
            Tone::Neutral => (color(TEXT_MUTED), alpha(TEXT, 0.06)),
        }
    }
}

/// A tiny status dot.
pub fn dot(tone: Tone) -> Div {
    let (fg, _) = tone.colors();
    div().size(px(7.)).rounded_full().bg(fg)
}

/// A horizontal progress track. `None` renders an empty track, never a fake
/// indeterminate animation that could be mistaken for real progress.
pub fn progress_track(fraction: Option<f32>) -> Div {
    let fraction = fraction.unwrap_or(0.0).clamp(0.0, 1.0);
    let width = (fraction * 100.0).max(if fraction > 0.0 { 1.5 } else { 0.0 });
    div()
        .relative()
        .h(px(6.))
        .w_full()
        .flex_shrink_0()
        .rounded_full()
        .bg(alpha(TEXT, 0.08))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(relative(width / 100.0))
                .rounded_full()
                .bg(color(ACCENT)),
        )
}

/// A large icon placeholder that uses the application's initials. This is
/// shown only when no real icon could be resolved.
pub fn monogram(name: &str, size: f32) -> Div {
    let initials: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    let initials = if initials.is_empty() {
        "?".to_string()
    } else {
        initials
    };
    let palette = [
        0x2A2E36u32,
        0x33272A,
        0x22302C,
        0x2A2A38,
        0x322C22,
        0x222E38,
    ];
    let hash = name.bytes().fold(0u32, |acc, byte| {
        acc.wrapping_mul(31).wrapping_add(byte as u32)
    });
    let background = palette[(hash as usize) % palette.len()];
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(size * 0.22))
        .bg(color(background))
        .border_1()
        .border_color(outline())
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(size * 0.34))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color(0xD8DAE2))
        .child(initials)
}

/// Draws an application icon from disk, falling back to a monogram.
pub fn app_icon(path: Option<PathBuf>, name: &str, size: f32) -> AnyElement {
    match path {
        Some(path) if path.is_file() => {
            // AppStream legitimately contains SVG, PNG, WebP and occasionally
            // malformed legacy icons. GPUI loads them asynchronously, so a
            // failed decoder must have a visible fallback instead of leaving a
            // blank square in the catalogue.
            let fallback_name = name.to_owned();
            img(path)
                .size(px(size))
                .flex_shrink_0()
                .rounded(px(size * 0.22))
                .object_fit(ObjectFit::Contain)
                .with_fallback(move || monogram(&fallback_name, size).into_any_element())
                .into_any_element()
        }
        _ => monogram(name, size).into_any_element(),
    }
}

/// A wide, verified screenshot for an application detail page. Screenshots
/// are supplied by AppStream and cached locally by the application crate.
pub fn app_screenshot(path: PathBuf, name: &str) -> AnyElement {
    let fallback_name = name.to_owned();
    img(path)
        .w(px(520.))
        .max_w_full()
        .h(px(200.))
        .min_h(px(200.))
        .max_h(px(200.))
        .flex_shrink_0()
        .rounded(px(14.))
        .bg(alpha(0xFFFFFF, 0.04))
        .object_fit(ObjectFit::Contain)
        .with_fallback(move || {
            div()
                .size_full()
                .rounded(px(14.))
                .bg(alpha(0xFFFFFF, 0.04))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.))
                .text_color(color(TEXT_MUTED))
                .child(format!(
                    "Screenshot for {fallback_name} could not be decoded"
                ))
                .into_any_element()
        })
        .into_any_element()
}

/// Empty state with an icon, headline and explanation.
pub fn empty_state(
    icon_name: IconName,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
) -> Div {
    empty_state_content(Some(icon_name), title, body)
}

/// Empty state without a decorative icon panel.
pub fn empty_state_plain(title: impl Into<SharedString>, body: impl Into<SharedString>) -> Div {
    empty_state_content(None, title, body)
}

fn empty_state_content(
    icon_name: Option<IconName>,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
) -> Div {
    div()
        .v_flex()
        .items_center()
        .justify_center()
        .gap_3()
        .w_full()
        .py(px(64.))
        .when_some(icon_name, |panel, icon_name| {
            panel.child(
                div()
                    .size(px(52.))
                    .rounded(px(16.))
                    .bg(alpha(0xFFFFFF, 0.04))
                    .border_1()
                    .border_color(outline())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon_muted(icon_name, 24.)),
            )
        })
        .child(
            div()
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(TEXT))
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(420.))
                .text_center()
                .text_size(px(12.5))
                .line_height(px(19.))
                .text_color(color(TEXT_MUTED))
                .child(body.into()),
        )
}

/// A section heading with an optional right-aligned caption.
pub fn section_title(title: impl Into<SharedString>, caption: Option<String>) -> Div {
    div()
        .h_flex()
        .justify_between()
        .w_full()
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(TEXT))
                .child(title.into()),
        )
        .when_some(caption, |this, caption| {
            this.child(
                div()
                    .text_size(px(11.5))
                    .text_color(color(TEXT_MUTED))
                    .child(caption),
            )
        })
}

/// A key/value row used in detail panes.
pub fn meta_row(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .h_flex()
        .justify_between()
        .gap_4()
        .py(px(6.))
        .child(
            div()
                .text_size(px(12.))
                .text_color(color(TEXT_MUTED))
                .child(label.into()),
        )
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color(TEXT))
                .child(value.into()),
        )
}

/// A skeleton line used while real data loads.
pub fn skeleton(width: f32, height: f32, animate: bool) -> AnyElement {
    let line = div()
        .w(px(width))
        .h(px(height))
        .rounded(px(height / 2.0))
        .bg(alpha(TEXT_MUTED, 0.20));
    if animate {
        line.with_animation(
            format!("skeleton-{width}-{height}"),
            Animation::new(Duration::from_millis(900)).repeat(),
            |line, progress| line.opacity(0.45 + 0.55 * (std::f32::consts::PI * progress).sin()),
        )
        .into_any_element()
    } else {
        line.into_any_element()
    }
}

/// Highlighted container used for warnings and notices.
pub fn notice(text: impl Into<SharedString>, tone: Tone) -> Div {
    let (fg, bg) = tone.colors();
    div()
        .h_flex()
        .gap_2()
        .items_start()
        .w_full()
        .p(px(12.))
        .rounded(px(10.))
        .bg(bg)
        .border_1()
        .border_color(outline())
        .child(div().mt(px(1.)).child(icon(IconName::Info, 14., fg)))
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(fg)
                .child(text.into()),
        )
}

/// Elevated tile used for selectable sources and categories.
pub fn tile() -> Div {
    div()
        .bg(alpha(ELEVATED, 0.6))
        .border_1()
        .border_color(outline())
        .rounded(px(12.))
}
