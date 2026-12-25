//! The shared building blocks of the periscope UI (UI_DESIGN.md section 8).
//!
//! Each function returns a styled element that callers may extend, e.g. with
//! a `debug_selector` or a click handler. Reach for these before styling a
//! `div` by hand: a heading, badge, panel, or error line that looks the same
//! everywhere is the point of the design system. Actions stay gpui-component
//! `Button`s; [`icon_button`] sets one up.

use gpui::prelude::FluentBuilder;
use gpui::{
    Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Rems, Styled, div, px,
};
use gpui_component::Sizable;
use gpui_component::button::{Button, ButtonVariants};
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

/// How many items a tab holds, after its label: the number in `XS` on a
/// `line` fill with the `SM` radius, as a GitHub tab counter. `fg` on the
/// selected tab, `muted` on the others, so the labels keep their weight.
/// Callers leave it out while the count is unknown or zero.
pub fn tab_count(p: &Palette, n: usize, selected: bool) -> Div {
    div()
        .flex_none()
        .px_1()
        .rounded(radius::SM)
        .bg(c(p.line))
        .text_size(text::XS)
        .text_color(c(if selected { p.fg } else { p.muted }))
        .child(n.to_string())
}

/// A count laid over the bottom right corner of an icon, as Zed's
/// `CountBadge`: the number in `XXS` `bg` on a `muted` pill, "99+" past 99. The
/// parent is `relative()` and leaves room for it right of the icon.
pub fn count_badge(p: &Palette, n: usize) -> Div {
    div()
        .absolute()
        .right_0()
        .bottom_0()
        .min_w_3()
        .h_3()
        .px_0p5()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(c(p.muted))
        .text_size(text::XXS)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(p.bg))
        .child(if n > 99 {
            "99+".to_string()
        } else {
            n.to_string()
        })
}

/// The column at the left of a PR in a stack, as in GitHub's stack menu: the
/// PR's `icon` (`size_3p5` in `p_0p5`) on the line that joins it to the PRs
/// above and below it, where `joined` says there are any. The row stretches
/// it over its full height, borders included, so the lines of two rows meet.
/// `lead` is how far down the icon starts; `None` centers it.
pub fn stack_rail(
    p: &Palette,
    icon: impl IntoElement,
    joined: (bool, bool),
    lead: Option<Rems>,
) -> Div {
    let line = |shown: bool| {
        // Under the icon's middle.
        div()
            .ml_2()
            .w_0p5()
            .when(shown, |d| d.bg(c(p.muted).opacity(alpha::SOFT_BORDER)))
    };
    v_flex()
        .flex_none()
        .self_stretch()
        .my(px(-1.))
        .child(match lead {
            Some(lead) => line(joined.0).flex_none().h(lead),
            None => line(joined.0).flex_1(),
        })
        .child(icon)
        .child(line(joined.1).flex_1())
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

/// One fact about a PR, such as its diff size or CI: a chip with a hairline
/// `line` outline, mono `XS` text in `muted`. The caller adds the content and
/// colors only the parts that carry a state (additions, deletions, CI).
pub fn fact_chip(p: &Palette) -> Div {
    let chip = h_flex()
        .flex_none()
        .gap_1()
        .px_1p5()
        .rounded(radius::SM)
        .border_1()
        .border_color(c(p.line))
        .text_size(text::XS)
        .text_color(c(p.muted));
    match crate::theme::mono_family() {
        Some(mono) => chip.font_family(mono),
        None => chip,
    }
}

/// A pane's name at its top: mono `XS` uppercase. The pane the keyboard
/// works in has it in `fg` with a 2px `accent` underline, like a selected
/// tab; the others are `muted`.
pub fn pane_label(p: &Palette, label: impl Into<String>, focused: bool) -> Div {
    let text = div()
        .pb_1()
        .border_b_2()
        .border_color(if focused {
            c(p.accent)
        } else {
            gpui::transparent_black()
        })
        .text_size(text::XS)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(if focused { p.fg } else { p.muted }))
        .child(label.into().to_uppercase());
    let text = match crate::theme::mono_family() {
        Some(mono) => text.font_family(mono),
        None => text,
    };
    h_flex().flex_none().px_4().pt_2().child(text)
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

/// A quiet action shown as an icon alone: a ghost `xsmall` button with its
/// name in the tooltip. UI_DESIGN.md section 6 says which actions may drop
/// their label.
pub fn icon_button(
    id: impl Into<gpui::ElementId>,
    icon: crate::icons::IconName,
    name: impl Into<gpui::SharedString>,
) -> Button {
    Button::new(id).ghost().xsmall().icon(icon).tooltip(name)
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

/// The keys that run `action` where the panes have the keyboard, one `Kbd`
/// per stroke: `Kbd` alone shows only the first stroke of a sequence such as
/// ⌘K W.
pub fn action_keys(
    action: &dyn gpui::Action,
    window: &gpui::Window,
    cx: &gpui::App,
) -> Option<Div> {
    let binding = crate::ui::root::panes_key_binding(action, window, cx)?;
    Some(
        h_flex()
            .flex_none()
            .gap_1()
            .children(binding.keystrokes().iter().map(|k| {
                gpui_component::kbd::Kbd::new(gpui::Keystroke {
                    modifiers: *k.modifiers(),
                    key: k.key().to_string(),
                    key_char: None,
                })
            })),
    )
}

/// Marks a location whose lines the PR's diff does not show (a review point,
/// a call tree function): an `EyeOff` icon and "not in the diff" in `XS`
/// `muted`, explained in a tooltip. `id` makes it hoverable for the tooltip.
pub fn not_in_diff_tag(p: &Palette, id: impl Into<gpui::ElementId>) -> gpui::Stateful<Div> {
    use gpui::{InteractiveElement, StatefulInteractiveElement};
    h_flex()
        .id(id)
        .flex_none()
        .gap_0p5()
        .text_size(text::XS)
        .text_color(c(p.muted))
        .child(gpui_component::Icon::new(crate::icons::IconName::EyeOff).xsmall())
        .child(rust_i18n::t!("note.not_in_diff").to_string())
        .tooltip(|window, cx| {
            gpui_component::tooltip::Tooltip::new(rust_i18n::t!("note.not_in_diff_tip").to_string())
                .build(window, cx)
        })
}

/// Marks a review point changed after the review (from a conversation, or
/// restored by the user): a `Pencil` icon and "edited" in `XS` `muted`, the
/// way a chat marks an edited message. A click opens the edit history, so it
/// takes a hover; `open` keeps it in `fg` while the history is shown.
pub fn edited_tag(p: &Palette, id: impl Into<gpui::ElementId>, open: bool) -> gpui::Stateful<Div> {
    use gpui::{InteractiveElement, StatefulInteractiveElement};
    let fg = if open { p.fg } else { p.muted };
    h_flex()
        .id(id)
        .flex_none()
        .gap_0p5()
        .px_0p5()
        .rounded(radius::SM)
        .cursor_pointer()
        .text_size(text::XS)
        .text_color(c(fg))
        .hover(|s| s.bg(c(p.surface)).text_color(c(p.fg)))
        .child(gpui_component::Icon::new(crate::icons::IconName::Pencil).xsmall())
        .child(rust_i18n::t!("note.edited").to_string())
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(if open {
                rust_i18n::t!("note.history_hide").to_string()
            } else {
                rust_i18n::t!("note.history_show").to_string()
            })
            .build(window, cx)
        })
}

/// The backdrop color behind a modal overlay: black at `alpha::SCRIM` in both
/// appearances.
pub fn scrim() -> gpui::Hsla {
    gpui::black().opacity(alpha::SCRIM)
}

/// A modal panel floating over the window on the `scrim` (Settings, the
/// diagram viewer): `bg`, a `line` border, the `LG` radius and a large
/// shadow. The caller sets its size.
pub fn modal(p: &Palette) -> Div {
    div()
        .occlude()
        .bg(c(p.bg))
        .border_1()
        .border_color(c(p.line))
        .rounded(radius::LG)
        .shadow_lg()
        .overflow_hidden()
}

/// A toast: a short message floating at the bottom of the window, like Zed's
/// status toast. A `surface` card with a `line` border, the `LG` radius and a
/// large shadow, `MD` `fg` text; the caller adds an icon, the text, and
/// ghost buttons.
pub fn toast(p: &Palette) -> Div {
    h_flex()
        .flex_none()
        .gap_2()
        .py_1p5()
        .pl_3()
        .pr_1p5()
        .rounded(radius::LG)
        .border_1()
        .border_color(c(p.line))
        .bg(c(p.surface))
        .shadow_lg()
        .text_size(text::MD)
        .text_color(c(p.fg))
}

/// Switches a comment input between writing and its rendered text, above the
/// input, as on GitHub: two ghost buttons, the shown one selected, with the
/// shortcut in their tooltip. Element ids start with `prefix`
/// (`draft-write`, `draft-preview`); `context` is the key context the input
/// is in, for the shortcut; `on_toggle` runs when the other one is clicked.
pub fn write_preview(
    prefix: &str,
    context: &'static str,
    previewing: bool,
    on_toggle: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> Div {
    use gpui_component::Selectable;
    use gpui_component::button::{Button, ButtonVariants};
    use rust_i18n::t;
    let on_toggle = std::rc::Rc::new(on_toggle);
    let mode = |name: &str, label: String, selected: bool| {
        let on_toggle = on_toggle.clone();
        let id = format!("{prefix}-{name}");
        let button = Button::new(gpui::SharedString::from(id.clone()))
            .ghost()
            .xsmall()
            .label(label)
            .selected(selected)
            .tooltip_with_action(
                t!("draft.toggle_preview_tip").to_string(),
                &crate::ui::root::ToggleDraftPreview,
                Some(context),
            )
            .on_click(move |_, window, cx| {
                if !selected {
                    on_toggle(window, cx);
                }
            });
        div().debug_selector(move || id).child(button)
    };
    h_flex()
        .gap_1()
        .child(mode("write", t!("draft.write").to_string(), !previewing))
        .child(mode("preview", t!("draft.preview").to_string(), previewing))
}
