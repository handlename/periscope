//! ` ```mermaid ` and ` ```svg ` blocks of Markdown drawn as diagrams and
//! images.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{
    AnyElement, Image, ImageFormat, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, img, prelude::FluentBuilder, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::text::TextView;
use gpui_component::{Sizable, h_flex, v_flex};
use periscope_core::mermaid::{self, Drawing as Part};
use rust_i18n::t;

use crate::icons::IconName;
use crate::theme::{LIGHT, Palette, c};

/// A drawn diagram: the SVG image and the size it is drawn at, in pixels.
#[derive(Clone)]
pub struct Drawing {
    pub image: Arc<Image>,
    pub size: (f32, f32),
}

impl Drawing {
    fn new(svg: Vec<u8>, size: (f32, f32)) -> Self {
        Self {
            image: Arc::new(Image::from_bytes(ImageFormat::Svg, svg)),
            size,
        }
    }
}

type Drawn = Result<Drawing, String>;

thread_local! {
    /// Diagrams shown as their source.
    static SOURCE_SHOWN: RefCell<HashSet<String>> = RefCell::default();
    // ponytail: drawn diagrams are kept for the life of the app; evict if memory matters.
    // Keyed by the theme's name and the source.
    static DRAWN: RefCell<HashMap<(&'static str, String), Drawn>> = RefCell::default();
    static SVGS: RefCell<HashMap<String, Drawn>> = RefCell::default();
    static SHOWN: Cell<&'static Palette> = const { Cell::new(&LIGHT) };
}

/// Diagrams drawn from now on are in the colors of the theme `p`.
pub fn set_palette(p: &'static Palette) {
    SHOWN.set(p);
}

fn palette() -> &'static Palette {
    SHOWN.get()
}

fn hex(c: u32) -> String {
    format!("#{c:06x}")
}

/// `text` as Markdown under `id`, its Mermaid blocks drawn as diagrams, its
/// SVG blocks as images, and
/// the code of its GitHub permalinks shown under it.
pub fn render(id: &str, text: &str, md: &dyn Fn(String, String) -> TextView) -> AnyElement {
    super::permalink::with_cards(id, text, drawn_markdown(id, text, md), md)
}

fn drawn_markdown(id: &str, text: &str, md: &dyn Fn(String, String) -> TextView) -> AnyElement {
    let parts = mermaid::drawings(text);
    if !parts.iter().any(|p| !matches!(p, Part::Markdown(_))) {
        return md(id.to_string(), text.to_string()).into_any_element();
    }
    v_flex()
        .gap_2()
        .children(parts.into_iter().enumerate().map(|(i, part)| {
            let id = format!("{id}-{i}");
            match part {
                Part::Markdown(text) => md(id, text.to_string()).into_any_element(),
                Part::Mermaid(source) => diagram(id, "mermaid", source, drawn(source), md),
                Part::Svg(source) => diagram(id, "svg", source, drawn_svg(source), md),
            }
        }))
        .into_any_element()
}

/// The block `source` fenced as `lang` (`mermaid` or `svg`) as drawn, or
/// why it cannot be drawn.
pub fn drawing(lang: &str, source: &str) -> Drawn {
    if lang == "svg" {
        drawn_svg(source)
    } else {
        drawn(source)
    }
}

fn drawn(source: &str) -> Drawn {
    let p = palette();
    // The diagram sits on `bg` with its nodes raised on `surface`, as Zed
    // draws them on the editor background. Arrows are in `fg` and outlines
    // and lifelines in `muted`, so they stand out in dark themes.
    let theme = [
        ("--pele-bg", hex(p.bg)),
        ("--pele-fg", hex(p.fg)),
        ("--pele-muted", hex(p.muted)),
        ("--pele-line", hex(p.fg)),
        ("--pele-surface", hex(p.surface)),
        ("--pele-surface-alt", hex(p.accent_soft)),
        ("--pele-border", hex(p.muted)),
        ("--pele-accent", hex(p.accent)),
        ("--pele-font", "Helvetica, Hiragino Sans, sans-serif".into()),
    ];
    let theme: Vec<(&str, &str)> = theme.iter().map(|(k, v)| (*k, v.as_str())).collect();
    DRAWN.with_borrow_mut(|d| {
        d.entry((p.name, source.to_string()))
            .or_insert_with(|| {
                let svg = mermaid::svg(source, &theme)?;
                let size = mermaid::svg_size(&svg)?;
                Ok(Drawing::new(svg.into_bytes(), size))
            })
            .clone()
    })
}

/// The SVG image `source`, or why it cannot be drawn. It is drawn as
/// written, in its own colors.
fn drawn_svg(source: &str) -> Drawn {
    SVGS.with_borrow_mut(|d| {
        d.entry(source.to_string())
            .or_insert_with(|| {
                mermaid::svg_size(source).map(|size| Drawing::new(source.as_bytes().to_vec(), size))
            })
            .clone()
    })
}

/// The block `source`, fenced as `lang`, as the image `drawn` with a button
/// to show its source.
fn diagram(
    id: String,
    lang: &str,
    source: &str,
    drawn: Drawn,
    md: &dyn Fn(String, String) -> TextView,
) -> AnyElement {
    let code = md(format!("{id}-source"), format!("```{lang}\n{source}\n```"));
    let drawing = match drawn {
        Ok(drawing) => drawing,
        Err(e) => {
            return v_flex()
                .gap_1()
                .child(code)
                .child(
                    super::kit::error_line(
                        palette(),
                        if lang == "svg" {
                            t!("mermaid.svg_failed", reason = e)
                        } else {
                            t!("mermaid.failed", reason = e)
                        },
                    )
                    .debug_selector({
                        let id = id.clone();
                        move || format!("mermaid-error-{id}")
                    }),
                )
                .into_any_element();
        }
    };
    let source_shown = SOURCE_SHOWN.with_borrow(|s| s.contains(&id));
    let toggle = {
        let id = id.clone();
        div()
            .debug_selector({
                let id = id.clone();
                move || format!("mermaid-toggle-{id}")
            })
            .child(
                {
                    let (icon, name) = if source_shown {
                        (IconName::Image, t!("mermaid.show_diagram"))
                    } else {
                        (IconName::Code, t!("mermaid.show_source"))
                    };
                    super::kit::icon_button(
                        gpui::SharedString::from(format!("mermaid-toggle-{id}")),
                        icon,
                        name.to_string(),
                    )
                }
                .on_click(move |_, window, _| {
                    SOURCE_SHOWN.with_borrow_mut(|s| {
                        if !s.remove(&id) {
                            s.insert(id.clone());
                        }
                    });
                    window.refresh();
                }),
            )
    };
    let open = {
        let (lang, source) = (lang.to_string(), source.to_string());
        move |_: &gpui::ClickEvent, window: &mut gpui::Window, cx: &mut gpui::App| {
            window.dispatch_action(
                Box::new(super::root::ViewDiagram {
                    lang: lang.clone(),
                    source: source.clone(),
                }),
                cx,
            )
        }
    };
    let enlarge = div()
        .debug_selector({
            let id = id.clone();
            move || format!("mermaid-enlarge-{id}")
        })
        .child(
            Button::new(gpui::SharedString::from(format!("mermaid-enlarge-{id}")))
                .ghost()
                .xsmall()
                .icon(IconName::Expand)
                .tooltip(t!("mermaid.enlarge").to_string())
                .on_click(open.clone()),
        );
    let body = if source_shown {
        code.into_any_element()
    } else {
        // As wide as the pane allows up to the drawing's own width, and as
        // tall as that width keeps its proportions, so the frame leaves no
        // empty space under a diagram, shrunk or not. The width is capped on
        // an outer box: an aspect ratio on the capped box itself would take
        // its height from the pane's full width. A narrower diagram sits in
        // the middle of the frame.
        let (w, h) = drawing.size;
        super::kit::block(palette())
            .id(gpui::SharedString::from(format!("mermaid-{id}")))
            .debug_selector({
                let id = id.clone();
                move || format!("mermaid-{id}")
            })
            .p_2()
            .bg(c(palette().bg))
            .cursor_pointer()
            .on_click(open)
            .items_center()
            .child(
                div().w_full().max_w(px(w)).child(
                    div()
                        .debug_selector({
                            let id = id.clone();
                            move || format!("mermaid-image-{id}")
                        })
                        .w_full()
                        .aspect_ratio(w / h.max(1.))
                        .child(img(drawing.image).size_full()),
                ),
            )
            .into_any_element()
    };
    v_flex()
        .gap_1()
        .child(
            h_flex()
                .justify_end()
                .gap_1()
                .when(!source_shown, |el| el.child(enlarge))
                .child(toggle),
        )
        .child(body)
        .into_any_element()
}
