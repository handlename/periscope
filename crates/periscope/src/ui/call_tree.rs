//! The note's call tree: one box per function, joined to its caller by
//! connector lines, colored by what the PR did to it.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::{Icon, IconName, h_flex, v_flex};
use periscope_core::note::{CallChange, CallNode, call_rows};
use rust_i18n::t;

use crate::theme::{Palette, c};

/// The width of each level of indentation, and where in it the line runs.
const INDENT: f32 = 22.;
const RAIL_X: f32 = 9.;
/// How far down a row its connector meets the box: the middle of its first line.
const ELBOW_Y: f32 = 17.;

pub fn change_colors(p: &Palette, change: CallChange) -> (Hsla, Hsla) {
    match change {
        CallChange::Added => (c(p.ok), c(p.ok).opacity(0.12)),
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
        .rounded(px(4.))
        .border_1()
        .border_color(fg)
        .bg(soft)
        .text_color(fg)
        .text_size(px(10.5))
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

fn node_box(
    n: &CallNode,
    children: usize,
    collapsed: bool,
    p: &Palette,
    mono: &SharedString,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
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
                d.text_size(px(11.)).child(format!("+{children}"))
            })
            .on_click(move |_, window, cx| on_toggle(window, cx))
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
        .rounded(px(6.))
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
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(n.name.clone()),
                )
                .child(badge(p, n.change)),
        )
        .children(n.location.clone().map(|l| {
            div()
                .font_family(mono.clone())
                .text_size(px(11.))
                .text_color(c(p.muted))
                .child(l)
        }))
        .children(
            n.note
                .clone()
                .map(|note| div().text_size(px(12.)).child(note)),
        )
        .when(n.change != CallChange::Existing, |d| d.bg(soft))
}

/// Folds or unfolds the node with the given id.
pub type ToggleFn = dyn Fn(&String, &mut Window, &mut App);

/// The tree as rows; `toggle` folds or unfolds the node with the given id.
pub fn render(
    nodes: &[CallNode],
    collapsed: &HashSet<String>,
    p: &Palette,
    mono: &SharedString,
    toggle: Rc<ToggleFn>,
) -> AnyElement {
    v_flex()
        .debug_selector(|| "call-tree".into())
        .child(legend(p))
        .children(call_rows(nodes, collapsed).into_iter().map(|row| {
            let id = row.node.id.clone();
            let toggle = toggle.clone();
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
                ))
        }))
        .into_any_element()
}
