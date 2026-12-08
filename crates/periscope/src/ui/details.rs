//! Markdown with GitHub's `<details>` sections drawn as rows that fold.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled,
};
use gpui_component::text::TextView;
use gpui_component::{Icon, IconName, h_flex, v_flex};
use periscope_core::details::{Block, split_details};
use rust_i18n::t;

use crate::theme::{Palette, c};

/// Section ids whose folding was flipped from how the text starts them.
pub type Toggled = HashSet<String>;

pub type OnToggle = Rc<dyn Fn(String, &mut App)>;

/// `text` as Markdown under `id`. Sections start folded unless the tag has
/// `open`; `toggled` flips that, and clicking a summary asks `on_toggle` to
/// flip its id.
pub fn render(
    id: &str,
    text: &str,
    toggled: &Toggled,
    on_toggle: &OnToggle,
    md: &dyn Fn(String, String) -> TextView,
    p: &Palette,
) -> AnyElement {
    let blocks = split_details(text);
    if let [Block::Markdown(text)] = blocks.as_slice() {
        return md(id.to_string(), text.clone()).into_any_element();
    }
    v_flex()
        .gap_2()
        .children(render_blocks(id, &blocks, toggled, on_toggle, md, p))
        .into_any_element()
}

fn render_blocks(
    id: &str,
    blocks: &[Block],
    toggled: &Toggled,
    on_toggle: &OnToggle,
    md: &dyn Fn(String, String) -> TextView,
    p: &Palette,
) -> Vec<AnyElement> {
    blocks
        .iter()
        .enumerate()
        .map(|(i, block)| {
            let id = format!("{id}-{i}");
            match block {
                Block::Markdown(text) => md(id, text.clone()).into_any_element(),
                Block::Details {
                    summary,
                    open,
                    body,
                } => {
                    let expanded = *open != toggled.contains(&id);
                    let summary = if summary.is_empty() {
                        t!("pr.details").to_string()
                    } else {
                        summary.clone()
                    };
                    let toggle = on_toggle.clone();
                    let row_id = id.clone();
                    v_flex()
                        .gap_2()
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("details-{id}")))
                                .debug_selector({
                                    let id = id.clone();
                                    move || format!("details-{id}")
                                })
                                .gap_1()
                                .cursor_pointer()
                                .text_color(c(p.fg))
                                .child(
                                    Icon::new(if expanded {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .text_color(c(p.muted)),
                                )
                                .child(summary)
                                .on_click(move |_, _, cx| toggle(row_id.clone(), cx)),
                        )
                        .when(expanded, |el| {
                            el.child(
                                v_flex()
                                    .debug_selector({
                                        let id = id.clone();
                                        move || format!("details-body-{id}")
                                    })
                                    .pl_5()
                                    .gap_2()
                                    .children(render_blocks(&id, body, toggled, on_toggle, md, p)),
                            )
                        })
                        .into_any_element()
                }
            }
        })
        .collect()
}

pub fn flip(toggled: &mut Toggled, id: String) {
    if !toggled.remove(&id) {
        toggled.insert(id);
    }
}
