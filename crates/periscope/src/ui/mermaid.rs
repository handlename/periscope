//! ` ```mermaid ` and ` ```svg ` blocks of Markdown drawn as diagrams and
//! images.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{
    AnyElement, Image, ImageFormat, InteractiveElement, IntoElement, ParentElement, Styled, div,
    img,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::text::TextView;
use gpui_component::{Sizable, h_flex, v_flex};
use periscope_core::mermaid::{self, Drawing};
use rust_i18n::t;

use crate::theme::{DARK, LIGHT, Palette, c};

type Drawn = Result<Arc<Image>, String>;

thread_local! {
    /// Diagrams shown as their source.
    static SOURCE_SHOWN: RefCell<HashSet<String>> = RefCell::default();
    // ponytail: drawn diagrams are kept for the life of the app; evict if memory matters.
    static DRAWN: RefCell<HashMap<(bool, String), Drawn>> = RefCell::default();
    static SVGS: RefCell<HashMap<String, Drawn>> = RefCell::default();
    static DARK_SHOWN: Cell<bool> = const { Cell::new(false) };
}

/// Diagrams drawn from now on are in the colors of the dark appearance
/// or the light one.
pub fn set_dark(dark: bool) {
    DARK_SHOWN.set(dark);
}

fn palette() -> &'static Palette {
    if DARK_SHOWN.get() { &DARK } else { &LIGHT }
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
    if !parts.iter().any(|p| !matches!(p, Drawing::Markdown(_))) {
        return md(id.to_string(), text.to_string()).into_any_element();
    }
    v_flex()
        .gap_2()
        .children(parts.into_iter().enumerate().map(|(i, part)| {
            let id = format!("{id}-{i}");
            match part {
                Drawing::Markdown(text) => md(id, text.to_string()).into_any_element(),
                Drawing::Mermaid(source) => diagram(id, "mermaid", source, drawn(source), md),
                Drawing::Svg(source) => diagram(id, "svg", source, drawn_svg(source), md),
            }
        }))
        .into_any_element()
}

fn drawn(source: &str) -> Result<Arc<Image>, String> {
    let p = palette();
    // The diagram sits on `bg` with its nodes raised on `surface`, as Zed
    // draws them on the editor background. Arrows are in `fg` and outlines
    // and lifelines in `muted`, so they stand out in the dark appearance.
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
        d.entry((DARK_SHOWN.get(), source.to_string()))
            .or_insert_with(|| {
                mermaid::svg(source, &theme)
                    .map(|svg| Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes())))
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
                mermaid::check_svg(source).map(|()| {
                    Arc::new(Image::from_bytes(
                        ImageFormat::Svg,
                        source.as_bytes().to_vec(),
                    ))
                })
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
    let image = match drawn {
        Ok(image) => image,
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
                Button::new(gpui::SharedString::from(format!("mermaid-toggle-{id}")))
                    .ghost()
                    .xsmall()
                    .label(
                        if source_shown {
                            t!("mermaid.show_diagram")
                        } else {
                            t!("mermaid.show_source")
                        }
                        .to_string(),
                    )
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
    let body = if source_shown {
        code.into_any_element()
    } else {
        div()
            .debug_selector({
                let id = id.clone();
                move || format!("mermaid-{id}")
            })
            .child(
                super::kit::block(palette())
                    .p_2()
                    .bg(c(palette().bg))
                    .child(img(image).max_w_full()),
            )
            .into_any_element()
    };
    v_flex()
        .gap_1()
        .child(h_flex().justify_end().child(toggle))
        .child(body)
        .into_any_element()
}
