pub mod agent_pane;
pub mod avatar;
pub mod call_tree;
pub mod details;
pub mod diagram;
pub mod diff_view;
pub mod find;
pub mod note_pane;
pub mod palette;
pub mod pr_list;
pub mod pr_pane;
pub mod question;
pub mod review_form;
pub mod root;
pub mod settings_view;
pub mod threads;

#[cfg(test)]
mod tests;

use gpui::{InteractiveElement, ParentElement};
use gpui_component::clipboard::Clipboard;
use gpui_component::text::TextView;
use rust_i18n::t;

/// Markdown of `pane`, findable there, with a copy button on every fenced
/// code block.
pub fn markdown(
    pane: find::Pane,
    id: impl Into<gpui::SharedString>,
    text: impl Into<String>,
) -> TextView {
    find::view(pane, id.into(), text.into())
        .selectable(true)
        .code_block_actions(|block, _, _| {
            gpui::div().debug_selector(|| "copy-code".into()).child(
                Clipboard::new("copy")
                    .value(block.code())
                    .tooltip(t!("code.copy").to_string()),
            )
        })
}
