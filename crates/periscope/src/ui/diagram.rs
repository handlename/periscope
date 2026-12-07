//! The note's diagram (plan D5-B): nodes are absolutely positioned divs, edges
//! are drawn on a canvas underneath them.

use gpui::{
    App, Bounds, FontWeight, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Point,
    SharedString, Styled, Window, canvas, div, point, px,
};
use periscope_core::note::{Node, NodeKind, Scene, Step};

use crate::theme::{Palette, c};

const NODE_W: f32 = 140.;
const NODE_H: f32 = 52.;

fn node_rect(n: &Node) -> (f32, f32, f32, f32) {
    let (w, h) = (n.w.unwrap_or(NODE_W), n.h.unwrap_or(NODE_H));
    (n.x - w / 2., n.y - h / 2., w, h)
}

/// Where the line from the node's center toward `toward` leaves its rectangle.
fn border_point(n: &Node, toward: (f32, f32)) -> (f32, f32) {
    let (_, _, w, h) = node_rect(n);
    let (dx, dy) = (toward.0 - n.x, toward.1 - n.y);
    if dx == 0. && dy == 0. {
        return (n.x, n.y);
    }
    let scale = ((w / 2.) / dx.abs()).min((h / 2.) / dy.abs());
    (n.x + dx * scale, n.y + dy * scale)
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

struct EdgePaint {
    from: (f32, f32),
    to: (f32, f32),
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
        let from = border_point(a, control);
        let to = border_point(b, control);
        let bad = has(|s| &s.bad, &e.id);
        let flow = has(|s| &s.flow, &e.id);
        let (color, width, dashed) = if bad {
            (c(must), 2.2, true)
        } else if flow {
            (c(p.accent), 2.2, true)
        } else if focus {
            (c(p.line).opacity(0.35), 1.6, e.dashed)
        } else {
            (c(p.line), 1.6, e.dashed)
        };
        edges.push(EdgePaint {
            from,
            to,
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
                    .text_size(px(10.5))
                    .text_color(c(p.muted))
                    .child(e.label.clone()),
            );
        }
    }

    let nodes = scene.nodes.iter().map(|n| {
        let (x, y, w, h) = node_rect(n);
        let on = has(|s| &s.on, &n.id);
        let bad = has(|s| &s.bad, &n.id);
        let mut el = div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .rounded(px(6.))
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
            el = el.opacity(0.38);
        }
        let changed = current.is_some_and(|s| s.set.contains_key(&n.id));
        el.child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::BOLD)
                .text_color(c(p.fg))
                .child(n.label.clone()),
        )
        .children(sub_text(scene, n, step).map(|s| {
            div()
                .text_size(px(11.))
                .font_family(mono.clone())
                .text_color(if changed { c(p.accent) } else { c(p.muted) })
                .child(s.to_string())
        }))
    });

    div()
        .relative()
        .w(px(scene.w))
        .h(px(scene.h))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
                    let at = |(x, y): (f32, f32)| -> Point<Pixels> {
                        bounds.origin + point(px(x), px(y))
                    };
                    for e in &edges {
                        let mut path = PathBuilder::stroke(px(e.width));
                        if e.dashed {
                            path = path.dash_array(&[px(5.), px(4.)]);
                        }
                        path.move_to(at(e.from));
                        path.curve_to(at(e.to), at(e.control));
                        if let Ok(built) = path.build() {
                            window.paint_path(built, e.color);
                        }
                        let (dx, dy) = (e.to.0 - e.control.0, e.to.1 - e.control.1);
                        let len = (dx * dx + dy * dy).sqrt().max(1.);
                        let (ux, uy) = (dx / len, dy / len);
                        let base = (e.to.0 - ux * 8., e.to.1 - uy * 8.);
                        let mut head = PathBuilder::fill();
                        head.add_polygon(
                            &[
                                at(e.to),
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
        .children(nodes)
}

#[cfg(test)]
mod tests {
    use super::*;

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
