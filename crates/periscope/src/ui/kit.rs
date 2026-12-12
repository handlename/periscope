//! The shared building blocks of the periscope UI (UI_DESIGN.md section 8).
//!
//! Each function returns a styled element that callers may extend, e.g. with
//! a `debug_selector` or a click handler. Reach for these before styling a
//! `div` by hand: a heading, badge, panel, or error line that looks the same
//! everywhere is the point of the design system. Actions stay gpui-component
//! `Button`s.

use gpui::{Div, FontWeight, IntoElement, ParentElement, Styled, div};
use gpui_component::{h_flex, v_flex};
use periscope_core::note::Severity;

use crate::theme::{Palette, alpha, c, radius, severity_colors, text};

/// The colors a badge is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// A review severity: its color on its soft background.
    Severity(Severity),
    /// Success, approval, added: `ok` on the nit soft background.
    Ok,
    /// Selection and in-progress: `accent` on `accent_soft`.
    Accent,
    /// Neutral state such as "draft": `muted` text with a `line` border and
    /// no fill.
    Neutral,
}

impl Tone {
    /// (text, background, border) colors.
    fn colors(self, p: &Palette) -> (gpui::Hsla, Option<gpui::Hsla>, Option<gpui::Hsla>) {
        match self {
            Tone::Severity(s) => {
                let (fg, soft) = severity_colors(p, s);
                (fg, Some(soft), None)
            }
            Tone::Ok => (c(p.ok), Some(c(p.severity[3].1)), None),
            Tone::Accent => (c(p.accent), Some(c(p.accent_soft)), None),
            Tone::Neutral => (c(p.muted), None, Some(c(p.line))),
        }
    }
}

/// A small label for a state or count: severity, "draft", "resolved".
/// `XS` text with an `SM` radius.
pub fn badge(p: &Palette, tone: Tone, label: impl IntoElement) -> Div {
    let (fg, bg, border) = tone.colors(p);
    let mut el = div()
        .flex_none()
        .px_1p5()
        .rounded(radius::SM)
        .text_size(text::XS)
        .text_color(fg)
        .child(label);
    if let Some(bg) = bg {
        el = el.bg(bg);
    }
    if let Some(border) = border {
        el = el.border_1().border_color(border);
    }
    el
}

/// A compact count of review points of one severity, such as `M2`: the
/// severity's initial and the count in its color, `XS` semibold, no fill.
/// For dense rows (the PR list) where a full [`badge`] would crowd the title.
pub fn count_tag(p: &Palette, severity: Severity, n: usize) -> Div {
    let (fg, _) = severity_colors(p, severity);
    let initial = match severity {
        Severity::Must => "M",
        Severity::Should => "S",
        Severity::Question => "Q",
        Severity::Nit => "N",
    };
    div()
        .flex_none()
        .text_size(text::XS)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg)
        .child(format!("{initial}{n}"))
}

/// The heading above a group of content inside a pane: `XS`, semibold,
/// uppercase, mono, `muted`. The caller sets the space around it (usually
/// `.mt_4().mb_2()`).
pub fn section_heading(p: &Palette, title: impl Into<String>) -> Div {
    let el = div()
        .text_size(text::XS)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(p.muted))
        .child(title.into().to_uppercase());
    match crate::theme::mono_family() {
        Some(mono) => el.font_family(mono),
        None => el,
    }
}

/// One fact about a PR, such as its CI or base branch: a hairline-bordered
/// chip with a `muted` label and a mono value, `XS` text.
pub fn fact_chip(p: &Palette, label: impl Into<String>, value: impl IntoElement) -> Div {
    let value = div().text_color(c(p.fg)).child(value);
    h_flex()
        .flex_none()
        .gap_1()
        .px_1p5()
        .py_0p5()
        .rounded(radius::SM)
        .border_1()
        .border_color(c(p.line))
        .text_size(text::XS)
        .child(div().text_color(c(p.muted)).child(label.into()))
        .child(match crate::theme::mono_family() {
            Some(mono) => value.font_family(mono),
            None => value,
        })
}

/// The heading of a list group (PR list groups, file groups): `XS`,
/// semibold, uppercase, `muted`. The caller sets the space around it.
pub fn group_heading(p: &Palette, title: impl Into<String>) -> Div {
    div()
        .text_size(text::XS)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(p.muted))
        .child(title.into().to_uppercase())
}

/// A top-level group inside a pane. Flat: it sits on the pane's background
/// with no fill or border, and groups are told apart by headings and
/// hairlines, not boxes. 8px / 12px padding.
pub fn panel(_p: &Palette) -> Div {
    v_flex().px_3().py_2()
}

/// A review point's severity as a word: uppercase, `XS` semibold, in the
/// severity's color with no fill. The caller sets the face (mono in the
/// note) and the width of the column it sits in.
pub fn severity_tag(p: &Palette, severity: Severity) -> Div {
    let (fg, _) = severity_colors(p, severity);
    let word = match severity {
        Severity::Must => "MUST",
        Severity::Should => "SHOULD",
        Severity::Question => "QUESTION",
        Severity::Nit => "NIT",
    };
    div()
        .flex_none()
        .text_size(text::XS)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg)
        .child(word)
}

/// A bordered block inside a panel, such as a code excerpt or a card:
/// `line` border, `MD` radius, clipped content.
pub fn block(p: &Palette) -> Div {
    v_flex()
        .border_1()
        .border_color(c(p.line))
        .rounded(radius::MD)
        .overflow_hidden()
}

/// A row of secondary facts: `SM`, `muted`, items 8px apart.
pub fn meta_row(p: &Palette) -> Div {
    h_flex()
        .flex_wrap()
        .gap_2()
        .text_size(text::SM)
        .text_color(c(p.muted))
}

/// A one-line failure message in the must color, `SM` text.
pub fn error_line(p: &Palette, message: impl Into<String>) -> Div {
    div()
        .text_size(text::SM)
        .text_color(c(p.severity[0].0))
        .child(message.into())
}

/// A quiet explanatory line, such as an empty state or a footer note:
/// `SM`, `muted`.
pub fn hint(p: &Palette, message: impl Into<String>) -> Div {
    div()
        .text_size(text::SM)
        .text_color(c(p.muted))
        .child(message.into())
}

/// A keyboard shortcut next to what it does, for the status bar:
/// the key in gpui-component's `Kbd` and an `XS`, `muted` label 4px after it.
pub fn key_hint(p: &Palette, kbd: gpui_component::kbd::Kbd, label: impl Into<String>) -> Div {
    h_flex()
        .gap_1()
        .text_size(text::XS)
        .text_color(c(p.muted))
        .child(kbd)
        .child(label.into())
}

/// The backdrop color behind a modal overlay: black at `alpha::SCRIM` in both
/// appearances.
pub fn scrim() -> gpui::Hsla {
    gpui::black().opacity(alpha::SCRIM)
}
