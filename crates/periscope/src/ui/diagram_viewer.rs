//! A diagram from the conversation enlarged over the window, after Zed's
//! image viewer: it opens fitted to the view, the wheel or a drag pans it,
//! ⌘-wheel or a pinch zooms at the pointer, and ⌘= / ⌘- / ⌘0 / ⇧⌘0 zoom in,
//! out, to the actual size and to fit.

use std::sync::Arc;

use gpui::{
    App, Bounds, Context, Corners, DismissEvent, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement,
    PinchEvent, Pixels, Point, Render, RenderImage, ScrollDelta, ScrollEvent, Size, Styled, Task,
    Window, actions, canvas, div, point, px, size,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{Sizable, h_flex, v_flex};
use rust_i18n::t;

use crate::icons::IconName;
use crate::theme::{c, palette, text};
use crate::ui::mermaid::Drawing;

actions!(
    periscope,
    [
        DiagramZoomIn,
        DiagramZoomOut,
        DiagramActualSize,
        DiagramFit,
        CloseDiagram
    ]
);

/// The zoom range and step of Zed's image viewer.
const MIN_ZOOM: f32 = 0.1;
const MAX_ZOOM: f32 = 20.;
const ZOOM_STEP: f32 = 1.1;
/// Pixels a wheel line moves.
const LINE: f32 = 20.;
/// The most the drawing is rasterized at, as a multiple of its size.
const MAX_SCALE: f32 = 8.;

/// The zoom that fits `image` into `view`, never past the actual size.
pub fn fit_zoom(view: (f32, f32), image: (f32, f32)) -> f32 {
    let (vw, vh) = view;
    let (iw, ih) = (image.0.max(1.), image.1.max(1.));
    (vw / iw).min(vh / ih).clamp(MIN_ZOOM, 1.)
}

/// The scale to rasterize the drawing at so it stays sharp at `zoom`: the
/// next power of two, so zooming does not rasterize it at every step.
pub fn raster_scale(zoom: f32) -> f32 {
    zoom.max(1.).log2().ceil().exp2().min(MAX_SCALE)
}

/// The pan that keeps the point under `at` (relative to the view's center)
/// in place when the zoom goes from `old` to `new`.
pub fn pan_for_zoom(pan: (f32, f32), at: (f32, f32), old: f32, new: f32) -> (f32, f32) {
    let ratio = new / old;
    (
        pan.0 + (at.0 - pan.0) * (1. - ratio),
        pan.1 + (at.1 - pan.1) * (1. - ratio),
    )
}

pub struct DiagramViewer {
    drawing: Drawing,
    /// The drawing rasterized, and the scale it was rasterized at.
    raster: Option<(f32, Arc<RenderImage>)>,
    /// Rasters replaced, to release from the window's atlas.
    stale: Vec<Arc<RenderImage>>,
    rasterizing: Option<(f32, Task<()>)>,
    /// `None` until the view is laid out, when it opens fitted.
    pub zoom: Option<f32>,
    /// The drawing's center from the view's center.
    pub pan: Point<Pixels>,
    view: Option<Bounds<Pixels>>,
    drag: Option<Point<Pixels>>,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for DiagramViewer {}

impl Focusable for DiagramViewer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DiagramViewer {
    pub fn new(drawing: Drawing, cx: &mut Context<Self>) -> Self {
        Self {
            drawing,
            raster: None,
            stale: Vec::new(),
            rasterizing: None,
            zoom: None,
            pan: Point::default(),
            view: None,
            drag: None,
            focus: cx.focus_handle(),
        }
    }

    fn zoom(&self) -> f32 {
        self.zoom.unwrap_or(1.)
    }

    /// Zooms to `zoom`, keeping the point under `at` (a window position)
    /// in place, or the view's center.
    pub fn set_zoom(&mut self, zoom: f32, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let old = self.zoom();
        let new = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        if let (Some(at), Some(view)) = (at, self.view) {
            let center = view.center();
            let pan = pan_for_zoom(
                (self.pan.x.into(), self.pan.y.into()),
                ((at.x - center.x).into(), (at.y - center.y).into()),
                old,
                new,
            );
            self.pan = point(px(pan.0), px(pan.1));
        }
        self.zoom = Some(new);
        cx.notify();
    }

    fn zoom_in(&mut self, _: &DiagramZoomIn, _: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.zoom() * ZOOM_STEP, None, cx);
    }

    fn zoom_out(&mut self, _: &DiagramZoomOut, _: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.zoom() / ZOOM_STEP, None, cx);
    }

    fn actual_size(&mut self, _: &DiagramActualSize, _: &mut Window, cx: &mut Context<Self>) {
        self.pan = Point::default();
        self.set_zoom(1., None, cx);
    }

    fn fit(&mut self, _: &DiagramFit, _: &mut Window, cx: &mut Context<Self>) {
        self.pan = Point::default();
        if let Some(view) = self.view {
            let zoom = fit_zoom(
                (view.size.width.into(), view.size.height.into()),
                self.drawing.size,
            );
            self.set_zoom(zoom, None, cx);
        }
    }

    fn close(&mut self, _: &CloseDiagram, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(DismissEvent);
    }

    fn on_scroll(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.modifiers.platform || e.modifiers.control {
            let dy: f32 = match e.delta {
                ScrollDelta::Pixels(d) => d.y.into(),
                ScrollDelta::Lines(d) => d.y * LINE,
            };
            let factor = if dy > 0. {
                1. + dy * 0.01
            } else {
                1. / (1. - dy * 0.01)
            };
            self.set_zoom(self.zoom() * factor, Some(e.position), cx);
        } else {
            self.pan += match e.delta {
                ScrollDelta::Pixels(d) => d,
                ScrollDelta::Lines(d) => d.map(|v| px(v * LINE)),
            };
            cx.notify();
        }
    }

    fn on_pinch(&mut self, e: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.zoom() * (1. + e.delta), Some(e.position), cx);
    }

    fn on_mouse_down(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.drag = Some(e.position);
        cx.notify();
    }

    fn on_mouse_up(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        cx.notify();
    }

    fn on_mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(last) = self.drag else { return };
        if e.pressed_button.is_none() {
            self.drag = None;
        } else {
            self.pan += e.position - last;
            self.drag = Some(e.position);
        }
        cx.notify();
    }

    /// The drawing rasterized for the current zoom: the raster at hand,
    /// while a sharper one is made in the background.
    fn raster(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        for stale in self.stale.drain(..) {
            window.drop_image(stale).ok();
        }
        let scale = raster_scale(self.zoom() * window.scale_factor() / 2.);
        let svg = cx.svg_renderer();
        if self.raster.is_none() {
            let raster = svg
                .render_single_frame(self.drawing.image.bytes(), 1.)
                .ok()?;
            self.raster = Some((1., raster));
        }
        let have = self.raster.as_ref().map_or(0., |(s, _)| *s);
        let pending = self.rasterizing.as_ref().map(|(s, _)| *s);
        if have != scale && pending != Some(scale) {
            let bytes = self.drawing.image.bytes().to_vec();
            let task = cx.spawn(async move |this, cx| {
                let raster = cx
                    .background_executor()
                    .spawn(async move { svg.render_single_frame(&bytes, scale).ok() })
                    .await;
                this.update(cx, |this, cx| {
                    this.rasterizing = None;
                    if let Some(raster) = raster {
                        if let Some((_, old)) = this.raster.replace((scale, raster)) {
                            this.stale.push(old);
                        }
                        cx.notify();
                    }
                })
                .ok();
            });
            self.rasterizing = Some((scale, task));
        }
        self.raster.as_ref().map(|(_, r)| r.clone())
    }

    /// Releases the rasters from the window's atlas once it closes.
    pub fn release(&mut self, window: &mut Window) {
        for stale in self.stale.drain(..) {
            window.drop_image(stale).ok();
        }
        if let Some((_, raster)) = self.raster.take() {
            window.drop_image(raster).ok();
        }
    }
}

impl Render for DiagramViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let raster = self.raster(window, cx);
        let (w, h) = self.drawing.size;
        let entity = cx.entity();
        let percent = format!("{}%", (self.zoom() * 100.).round() as i32);
        let tool = |id: &'static str, icon: IconName, tip: String| {
            Button::new(id).ghost().xsmall().icon(icon).tooltip(tip)
        };
        let toolbar = h_flex()
            .flex_none()
            .px_3()
            .py_1p5()
            .gap_1()
            .border_b_1()
            .border_color(c(p.line))
            .child(
                div()
                    .flex_1()
                    .text_size(text::MD)
                    .text_color(c(p.fg))
                    .child(t!("diagram_viewer.title").to_string()),
            )
            .child(
                tool(
                    "diagram-zoom-out",
                    IconName::Minus,
                    t!("diagram_viewer.zoom_out").into(),
                )
                .on_click(
                    cx.listener(|this, _, window, cx| this.zoom_out(&DiagramZoomOut, window, cx)),
                ),
            )
            .child(
                // The zoom as a percentage; a click shows the actual size.
                div().debug_selector(|| "diagram-zoom".into()).child(
                    Button::new("diagram-zoom")
                        .ghost()
                        .xsmall()
                        .label(percent)
                        .tooltip(t!("diagram_viewer.actual_size").to_string())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.actual_size(&DiagramActualSize, window, cx)
                        })),
                ),
            )
            .child(
                tool(
                    "diagram-zoom-in",
                    IconName::Plus,
                    t!("diagram_viewer.zoom_in").into(),
                )
                .on_click(
                    cx.listener(|this, _, window, cx| this.zoom_in(&DiagramZoomIn, window, cx)),
                ),
            )
            .child(
                tool(
                    "diagram-fit",
                    IconName::Maximize,
                    t!("diagram_viewer.fit").into(),
                )
                .on_click(cx.listener(|this, _, window, cx| this.fit(&DiagramFit, window, cx))),
            )
            .child(
                tool(
                    "diagram-close",
                    IconName::Close,
                    t!("diagram_viewer.close").into(),
                )
                .on_click(cx.listener(|this, _, window, cx| this.close(&CloseDiagram, window, cx))),
            );
        let line = c(p.line);
        let stage = div()
            .id("diagram-stage")
            .debug_selector(|| "diagram-stage".into())
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .bg(c(p.bg))
            .cursor(if self.drag.is_some() {
                gpui::CursorStyle::ClosedHand
            } else {
                gpui::CursorStyle::OpenHand
            })
            .on_scroll(cx.listener(Self::on_scroll))
            .on_pinch(cx.listener(Self::on_pinch))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_mouse_down))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.on_mouse_up(cx)),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, _, _, cx| this.on_mouse_up(cx)),
            )
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        entity.update(cx, |this, cx| {
                            this.view = Some(bounds);
                            if this.zoom.is_none() {
                                // Opened fitted to the view, now that its size is
                                // known; drawn again for the percentage to follow.
                                this.zoom = Some(fit_zoom(
                                    (bounds.size.width.into(), bounds.size.height.into()),
                                    (w, h),
                                ));
                                cx.notify();
                            }
                            (this.zoom(), this.pan)
                        })
                    },
                    move |bounds, (zoom, pan), window, _| {
                        let Some(raster) = raster else { return };
                        let size: Size<Pixels> = size(px(w * zoom), px(h * zoom));
                        let origin =
                            bounds.center() + pan - point(size.width / 2., size.height / 2.);
                        let image = Bounds { origin, size };
                        window.paint_quad(gpui::outline(image, line, gpui::BorderStyle::Solid));
                        window
                            .paint_image(bounds, image, Corners::default(), raster, 0, false)
                            .ok();
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        v_flex()
            .id("diagram-viewer")
            .debug_selector(|| "diagram-viewer".into())
            .key_context("DiagramViewer")
            .track_focus(&self.focus)
            .size_full()
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::actual_size))
            .on_action(cx.listener(Self::fit))
            .on_action(cx.listener(Self::close))
            .child(toolbar)
            .child(stage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_fits_but_never_past_the_actual_size() {
        assert_eq!(fit_zoom((1000., 500.), (4000., 400.)), 0.25);
        assert_eq!(fit_zoom((1000., 500.), (100., 1000.)), 0.5);
        assert_eq!(fit_zoom((1000., 500.), (100., 100.)), 1.);
    }

    #[test]
    fn rasters_come_in_powers_of_two() {
        assert_eq!(raster_scale(0.3), 1.);
        assert_eq!(raster_scale(1.), 1.);
        assert_eq!(raster_scale(1.1), 2.);
        assert_eq!(raster_scale(3.), 4.);
        assert_eq!(raster_scale(20.), MAX_SCALE);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        // The drawing's center at the view's center; the pointer 100px right.
        // Doubling the zoom moves the drawing 100px left.
        assert_eq!(pan_for_zoom((0., 0.), (100., 0.), 1., 2.), (-100., 0.));
        assert_eq!(pan_for_zoom((10., 20.), (10., 20.), 1., 3.), (10., 20.));
    }
}
