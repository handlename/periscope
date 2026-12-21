//! The note's diagram (plan D5-B): nodes are absolutely positioned divs, edges
//! are drawn on a canvas underneath them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, Bounds, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder,
    Pixels, Point, SharedString, Styled, Window, canvas, div, point, px,
};
use periscope_core::note::{Node, NodeKind, Scene, Step};

use crate::theme::{Palette, c};
use crate::theme::{alpha, radius, text};

const NODE_W: f32 = 140.;
const NODE_H: f32 = 52.;
/// How wide a node grows for its text before the text wraps.
const NODE_MAX_W: f32 = 260.;

/// The size a node is given, which its text may make it outgrow.
/// The room kept above the topmost and below the bottommost node when the
/// frame is fitted to the drawing.
const FIT_MARGIN: f32 = 32.;

fn node_size(n: &Node) -> (f32, f32) {
    (n.w.unwrap_or(NODE_W), n.h.unwrap_or(NODE_H))
}

/// `text` with a zero-width space where a long identifier may wrap: after
/// `.`, `_`, `/` and `:`, and between a lower-case letter and a capital.
fn breakable(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev = ' ';
    for ch in text.chars() {
        if prev.is_lowercase() && ch.is_uppercase() {
            out.push('\u{200b}');
        }
        out.push(ch);
        if matches!(ch, '.' | '_' | '/' | ':') {
            out.push('\u{200b}');
        }
        prev = ch;
    }
    out
}

/// Where the line from the center of a `w` by `h` node toward `toward`
/// leaves it.
fn border_point(n: &Node, size: (f32, f32), toward: (f32, f32)) -> (f32, f32) {
    border_point_at((n.x, n.y), size, toward)
}

fn border_point_at((x, y): (f32, f32), (w, h): (f32, f32), toward: (f32, f32)) -> (f32, f32) {
    let (dx, dy) = (toward.0 - x, toward.1 - y);
    if dx == 0. && dy == 0. {
        return (x, y);
    }
    let scale = ((w / 2.) / dx.abs()).min((h / 2.) / dy.abs());
    (x + dx * scale, y + dy * scale)
}

/// The sub text of each node as of `step`: every `set` up to and including it.
fn sub_text<'a>(scene: &'a Scene, node: &'a Node, step: Option<usize>) -> Option<&'a str> {
    let Some(step) = step else {
        return node.sub.as_deref();
    };
    scene.steps[..(step + 1).min(scene.steps.len())]
        .iter()
        .rev()
        .find_map(|s| s.set.get(&node.id).map(String::as_str))
        .or(node.sub.as_deref())
}

/// An edge between the nodes with these ids and centers; where it meets
/// them is known once the nodes are sized.
struct EdgePaint {
    from: (String, (f32, f32)),
    to: (String, (f32, f32)),
    control: (f32, f32),
    color: Hsla,
    width: f32,
    dashed: bool,
}

pub fn render(
    scene: &Scene,
    step: Option<usize>,
    p: &Palette,
    mono: SharedString,
) -> impl IntoElement {
    let current: Option<&Step> = step.and_then(|i| scene.steps.get(i));
    let focus = current.is_some();
    let has = |list: fn(&Step) -> &Vec<String>, id: &str| {
        current.is_some_and(|s| list(s).iter().any(|x| x == id))
    };
    let (must, must_soft) = p.severity[0];
    let (should, should_soft) = p.severity[1];

    let mut edges = Vec::new();
    let mut labels = Vec::new();
    for e in &scene.edges {
        let (Some(a), Some(b)) = (
            scene.nodes.iter().find(|n| n.id == e.from),
            scene.nodes.iter().find(|n| n.id == e.to),
        ) else {
            continue;
        };
        let bend = e.bend.unwrap_or(0.);
        let mid = ((a.x + b.x) / 2., (a.y + b.y) / 2.);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = (dx * dx + dy * dy).sqrt().max(1.);
        let control = (mid.0 - dy / len * bend, mid.1 + dx / len * bend);
        let from = border_point(a, node_size(a), control);
        let to = border_point(b, node_size(b), control);
        let bad = has(|s| &s.bad, &e.id);
        let flow = has(|s| &s.flow, &e.id);
        let (color, width, dashed) = if bad {
            (c(must), 2.2, true)
        } else if flow {
            (c(p.accent), 2.2, true)
        } else if focus {
            (c(p.line).opacity(alpha::DIMMED), 1.6, e.dashed)
        } else {
            (c(p.line), 1.6, e.dashed)
        };
        edges.push(EdgePaint {
            from: (a.id.clone(), (a.x, a.y)),
            to: (b.id.clone(), (b.x, b.y)),
            control,
            color,
            width,
            dashed,
        });
        if !e.label.is_empty() {
            // The curve's midpoint (t = 0.5 of the quadratic Bézier).
            let label_at = (
                (from.0 + to.0) / 4. + control.0 / 2.,
                (from.1 + to.1) / 4. + control.1 / 2.,
            );
            labels.push(
                div()
                    .absolute()
                    .left(px(label_at.0 - 60.))
                    .top(px(label_at.1 - 20.))
                    .w(px(120.))
                    .text_center()
                    .text_size(text::XS)
                    .text_color(c(p.muted))
                    .child(e.label.clone()),
            );
        }
    }

    // Each node records its size as laid out, for the edges to meet it.
    let sizes: Rc<RefCell<HashMap<String, (f32, f32)>>> = Rc::default();
    let measured = sizes.clone();
    let nodes = scene.nodes.iter().map(move |n| {
        let (w, h) = node_size(n);
        let on = has(|s| &s.on, &n.id);
        let bad = has(|s| &s.bad, &n.id);
        let mut el = div()
            .debug_selector({
                let id = format!("diagram-node-{}", n.id);
                move || id
            })
            .relative()
            .flex_none()
            .min_w(px(w))
            .max_w(px(w.max(NODE_MAX_W)))
            .min_h(px(h))
            .px_2()
            .py_1p5()
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .text_center()
            .rounded(radius::MD)
            .border(px(1.5))
            .border_color(c(p.line))
            .bg(c(p.surface));
        el = match n.kind {
            NodeKind::Svc => el,
            NodeKind::Store => el.bg(c(p.accent_soft)),
            NodeKind::Ext => el.border_dashed(),
            NodeKind::Note => el.bg(gpui::transparent_black()).border_dashed(),
            NodeKind::Gate => el.bg(c(should_soft)).border_color(c(should)),
            NodeKind::Data => el.bg(c(p.severity[3].1)),
        };
        if bad {
            el = el.border(px(2.5)).border_color(c(must)).bg(c(must_soft));
        } else if on {
            el = el.border(px(2.5)).border_color(c(p.accent));
        } else if focus {
            el = el.opacity(alpha::DIMMED);
        }
        let changed = current.is_some_and(|s| s.set.contains_key(&n.id));
        let id = n.id.clone();
        let sizes = measured.clone();
        let el = el
            .child(
                canvas(
                    move |b: Bounds<Pixels>, _, _| {
                        sizes
                            .borrow_mut()
                            .insert(id, (b.size.width.into(), b.size.height.into()));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .text_size(text::MD)
                    .font_weight(FontWeight::BOLD)
                    .text_color(c(p.fg))
                    .child(breakable(&n.label)),
            )
            .children(sub_text(scene, n, step).map(|s| {
                div()
                    .text_size(text::XS)
                    .font_family(mono.clone())
                    .text_color(if changed { c(p.accent) } else { c(p.muted) })
                    .child(breakable(s))
            }));
        // A box no taller and as wide as the widest node, centered on the
        // node's point, centers the node on it whatever size its text makes it.
        let room = w.max(NODE_MAX_W);
        div()
            .absolute()
            .left(px(n.x - room / 2.))
            .top(px(n.y))
            .w(px(room))
            .h(px(0.))
            .flex()
            .justify_center()
            .items_center()
            .child(el)
    });

    // The scene's height often leaves empty bands above and below what is
    // drawn: the frame keeps only the drawn rows, plus a margin for nodes
    // whose text makes them taller than their set size.
    let (mut top, mut bottom) = (f32::MAX, f32::MIN);
    for n in &scene.nodes {
        let (_, h) = node_size(n);
        top = top.min(n.y - h / 2.);
        bottom = bottom.max(n.y + h / 2.);
    }
    for e in &edges {
        top = top.min(e.control.1);
        bottom = bottom.max(e.control.1);
    }
    let (crop_top, crop_bottom) = if top <= bottom {
        (
            (top - FIT_MARGIN).max(0.),
            (bottom + FIT_MARGIN).min(scene.h),
        )
    } else {
        (0., scene.h)
    };
    let drawing = div()
        .relative()
        .top(px(-crop_top))
        .w(px(scene.w))
        .h(px(scene.h))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
                    let at = |(x, y): (f32, f32)| -> Point<Pixels> {
                        bounds.origin + point(px(x), px(y))
                    };
                    let sizes = sizes.borrow();
                    let end = |(id, center): &(String, (f32, f32)), toward| {
                        let (w, h) = sizes.get(id).copied().unwrap_or((NODE_W, NODE_H));
                        border_point_at(*center, (w, h), toward)
                    };
                    for e in &edges {
                        let (from, to) = (end(&e.from, e.control), end(&e.to, e.control));
                        let mut path = PathBuilder::stroke(px(e.width));
                        if e.dashed {
                            path = path.dash_array(&[px(5.), px(4.)]);
                        }
                        path.move_to(at(from));
                        path.curve_to(at(to), at(e.control));
                        if let Ok(built) = path.build() {
                            window.paint_path(built, e.color);
                        }
                        let (dx, dy) = (to.0 - e.control.0, to.1 - e.control.1);
                        let len = (dx * dx + dy * dy).sqrt().max(1.);
                        let (ux, uy) = (dx / len, dy / len);
                        let base = (to.0 - ux * 8., to.1 - uy * 8.);
                        let mut head = PathBuilder::fill();
                        head.add_polygon(
                            &[
                                at(to),
                                at((base.0 - uy * 4., base.1 + ux * 4.)),
                                at((base.0 + uy * 4., base.1 - ux * 4.)),
                            ],
                            true,
                        );
                        if let Ok(built) = head.build() {
                            window.paint_path(built, e.color);
                        }
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .children(labels)
        .children(nodes);
    div()
        .w(px(scene.w))
        .h(px(crop_bottom - crop_top))
        .overflow_hidden()
        .child(drawing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_may_wrap_at_their_parts() {
        assert_eq!(
            breakable("AlexaFuncs.createProps_x").replace('\u{200b}', "|"),
            "Alexa|Funcs.|create|Props_|x"
        );
        assert_eq!(breakable("照明 powerState"), "照明 power\u{200b}State");
    }

    #[test]
    fn sub_text_with_a_step_past_the_end() {
        let node = Node {
            id: "a".into(),
            x: 0.,
            y: 0.,
            label: "A".into(),
            sub: Some("base".into()),
            kind: NodeKind::Svc,
            w: None,
            h: None,
        };
        let scene = Scene {
            name: "s".into(),
            w: 100.,
            h: 100.,
            nodes: vec![node.clone()],
            edges: vec![],
            steps: vec![],
        };
        assert_eq!(sub_text(&scene, &node, Some(2)), Some("base"));
    }
}
