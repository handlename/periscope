//! The note's call tree: one box per function, joined to its caller by
//! connector lines, colored by what the PR did to it.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{Icon, Sizable, h_flex, v_flex};
use periscope_core::note::{CallChange, CallNode, PointTarget, call_rows};
use rust_i18n::t;

use crate::icons::IconName;
use crate::theme::{Palette, c};
use crate::theme::{alpha, radius, text};
use crate::ui::kit;
use crate::ui::note_pane::InDiff;

/// The width of each level of indentation, and where in it the line runs.
const INDENT: f32 = 22.;
const RAIL_X: f32 = 9.;
/// How far down a row its connector meets the box: the middle of its first line.
const ELBOW_Y: f32 = 17.;

pub fn change_colors(p: &Palette, change: CallChange) -> (Hsla, Hsla) {
    match change {
        CallChange::Added => (c(p.ok), c(p.ok).opacity(alpha::TINT)),
        CallChange::Changed => (c(p.accent), c(p.accent_soft)),
        CallChange::Existing => (c(p.muted), gpui::transparent_black()),
    }
}

pub fn change_label(change: CallChange) -> String {
    match change {
        CallChange::Added => t!("call.added"),
        CallChange::Changed => t!("call.changed"),
        CallChange::Existing => t!("call.existing"),
    }
    .to_string()
}

fn badge(p: &Palette, change: CallChange) -> impl IntoElement {
    let (fg, soft) = change_colors(p, change);
    div()
        .flex_none()
        .px_1p5()
        .rounded(radius::SM)
        .border_1()
        .border_color(fg)
        .bg(soft)
        .text_color(fg)
        .text_size(text::XS)
        .child(change_label(change))
}

pub fn legend(p: &Palette) -> impl IntoElement {
    h_flex().gap_2().mb_2().children(
        [CallChange::Added, CallChange::Changed, CallChange::Existing].map(|ch| badge(p, ch)),
    )
}

fn line(p: &Palette) -> gpui::Div {
    div().absolute().bg(c(p.line))
}

/// The connector column of one level: a straight line for an ancestor that
/// has more children below, and an elbow into the box on the row's own level.
fn connector(p: &Palette, own: bool, runs_on: bool) -> impl IntoElement {
    div()
        .relative()
        .flex_none()
        .w(px(INDENT))
        .when(runs_on, |d| {
            d.child(line(p).left(px(RAIL_X)).top_0().bottom_0().w(px(1.)))
        })
        .when(own && !runs_on, |d| {
            d.child(line(p).left(px(RAIL_X)).top_0().h(px(ELBOW_Y)).w(px(1.)))
        })
        .when(own, |d| {
            d.child(
                line(p)
                    .left(px(RAIL_X))
                    .top(px(ELBOW_Y))
                    .w(px(INDENT - RAIL_X))
                    .h(px(1.)),
            )
        })
}

/// Runs on a click.
type ClickFn = Box<dyn Fn(&mut Window, &mut App)>;

/// What a function's box can do with its location.
struct Place {
    /// Shows its lines in the diff; `None` when the diff has no such file.
    open: Option<ClickFn>,
    /// Opens it in the editor, which reads the PR's worktree.
    edit: ClickFn,
    /// The diff does not show its lines.
    not_in_diff: bool,
}

fn node_box(
    n: &CallNode,
    children: usize,
    collapsed: bool,
    p: &Palette,
    mono: &SharedString,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
    place: Option<Place>,
) -> impl IntoElement {
    let (fg, soft) = change_colors(p, n.change);
    let toggle = (children > 0).then(|| {
        h_flex()
            .id(SharedString::from(format!("call-toggle-{}", n.id)))
            .debug_selector({
                let id = format!("call-toggle-{}", n.id);
                move || id
            })
            .flex_none()
            .gap_0p5()
            .cursor_pointer()
            .text_color(c(p.muted))
            .child(Icon::new(if collapsed {
                IconName::ChevronRight
            } else {
                IconName::ChevronDown
            }))
            .when(collapsed, |d| {
                d.text_size(text::XS).child(format!("+{children}"))
            })
            .on_click(move |_, window, cx| on_toggle(window, cx))
    });
    let (open, edit, not_in_diff) = match place {
        Some(Place {
            open,
            edit,
            not_in_diff,
        }) => (open, Some(edit), not_in_diff),
        None => (None, None, false),
    };
    // Like Zed's "open file" buttons: a small ghost icon button at the end
    // of the header, explained in its tooltip.
    let edit = edit.map(|edit| {
        let id = format!("call-editor-{}", n.id);
        div()
            .flex_none()
            .debug_selector({
                let id = id.clone();
                move || id
            })
            .child(
                Button::new(SharedString::from(id))
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::ArrowUpRight))
                    .tooltip(t!("note.key_editor").to_string())
                    .on_click(move |_, window, cx| edit(window, cx)),
            )
    });
    let location = n.location.clone().map(|l| {
        let location = div()
            .font_family(mono.clone())
            .text_size(text::XS)
            .text_color(c(p.muted))
            .child(l);
        let location = match open {
            Some(open) => {
                let id = format!("call-open-{}", n.id);
                div()
                    .id(SharedString::from(id.clone()))
                    .debug_selector(move || id)
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .tooltip(|window, cx| {
                        gpui_component::tooltip::Tooltip::new(t!("note.open_in_diff").to_string())
                            .build(window, cx)
                    })
                    .on_click(move |_, window, cx| open(window, cx))
                    .child(location.text_color(c(p.accent)))
                    .into_any_element()
            }
            None => location.into_any_element(),
        };
        // Lines the diff does not show are marked, as review points are.
        h_flex().gap_1().child(location).when(not_in_diff, |el| {
            let id = format!("call-not-in-diff-{}", n.id);
            el.child(
                kit::not_in_diff_tag(p, SharedString::from(id.clone())).debug_selector(move || id),
            )
        })
    });
    v_flex()
        .debug_selector({
            let id = format!("call-{}", n.id);
            move || id
        })
        .flex_1()
        .min_w_0()
        .mb_1p5()
        .px_2()
        .py_1()
        .rounded(radius::MD)
        .border_1()
        .border_color(fg)
        .when(n.change == CallChange::Existing, |d| {
            d.border_dashed().border_color(c(p.line))
        })
        .bg(c(p.surface))
        .child(
            h_flex()
                .gap_2()
                .min_h(px(ELBOW_Y * 2. - 8.))
                .children(toggle)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(mono.clone())
                        .text_size(text::SM)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(n.name.clone()),
                )
                .child(badge(p, n.change))
                .children(edit),
        )
        .children(location)
        .children(
            n.note
                .clone()
                .map(|note| div().text_size(text::SM).child(note)),
        )
        .when(n.change != CallChange::Existing, |d| d.bg(soft))
}

/// Folds or unfolds the node with the given id.
pub type ToggleFn = dyn Fn(&String, &mut Window, &mut App);

/// Shows a function's lines in the diff, or opens them in the editor.
pub type OpenFn = dyn Fn(&PointTarget, &mut Window, &mut App);

/// Where a function is, and how much of it the PR's diff shows (`None`
/// while the PR's files are loading).
pub type Places = HashMap<String, (PointTarget, Option<InDiff>)>;

/// The tree as rows; `toggle` folds or unfolds the node with the given id.
/// A node in `places` opens its lines in the diff with `open` when the diff
/// has its file, is marked when the diff does not show its lines, and opens
/// in the editor with `edit` in any case.
#[allow(clippy::too_many_arguments)]
pub fn render(
    nodes: &[CallNode],
    collapsed: &HashSet<String>,
    places: &Places,
    p: &Palette,
    mono: &SharedString,
    toggle: Rc<ToggleFn>,
    open: Rc<OpenFn>,
    edit: Rc<OpenFn>,
) -> AnyElement {
    v_flex()
        .debug_selector(|| "call-tree".into())
        .child(legend(p))
        .children(call_rows(nodes, collapsed).into_iter().map(|row| {
            let id = row.node.id.clone();
            let toggle = toggle.clone();
            let place = places.get(&row.node.id).cloned().map(|(target, in_diff)| {
                let open = in_diff.is_some_and(|d| d.file).then(|| {
                    let open = open.clone();
                    let target = target.clone();
                    Box::new(move |window: &mut Window, cx: &mut App| open(&target, window, cx))
                        as ClickFn
                });
                let edit = edit.clone();
                Place {
                    open,
                    not_in_diff: in_diff.is_some_and(|d| !d.lines),
                    edit: Box::new(move |window: &mut Window, cx: &mut App| {
                        edit(&target, window, cx)
                    }),
                }
            });
            h_flex()
                .items_stretch()
                .children(row.rails.iter().map(|&on| connector(p, false, on)))
                .when(row.depth > 0, |d| d.child(connector(p, true, !row.last)))
                .child(node_box(
                    row.node,
                    row.children,
                    collapsed.contains(&row.node.id),
                    p,
                    mono,
                    move |window, cx| toggle(&id, window, cx),
                    place,
                ))
        }))
        .into_any_element()
}
