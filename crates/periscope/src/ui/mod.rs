pub mod agent_pane;
pub mod avatar;
pub mod call_tree;
pub mod details;
pub mod diagram;
pub mod diff_view;
pub mod emoji;
pub mod find;
pub mod keybindings;
pub mod kit;
pub mod mermaid;
pub mod note_pane;
pub mod palette;
pub mod permalink;
pub mod pr_list;
pub mod pr_pane;
pub mod question;
pub mod review_form;
pub mod root;
pub mod settings_view;
pub mod threads;

/// The most lines a text field grows to as text is typed into it; past
/// this it scrolls.
pub const GROWN_ROWS: usize = 16;

#[cfg(test)]
mod tests;

use gpui::{InteractiveElement, ParentElement};
use gpui_component::clipboard::Clipboard;
use rust_i18n::t;

/// Markdown of `pane`, findable there, with a copy button on every fenced
/// code block and Mermaid blocks drawn.
pub fn markdown(
    pane: find::Pane,
    id: impl Into<gpui::SharedString>,
    text: impl Into<String>,
) -> gpui::AnyElement {
    let (id, text) = (id.into(), text.into());
    mermaid::render(&id, &text, &|id, text| {
        find::view(pane, id.into(), text)
            .selectable(true)
            .on_link_click(
                |url, _, window, cx| match periscope_core::code_links::parse_link(url) {
                    Some(target) => window.dispatch_action(Box::new(root::RevealLines(target)), cx),
                    None => cx.open_url(url),
                },
            )
            .code_block_actions(|block, _, _| {
                gpui::div().debug_selector(|| "copy-code".into()).child(
                    Clipboard::new("copy")
                        .value(block.code())
                        .tooltip(t!("code.copy").to_string()),
                )
            })
    })
}
