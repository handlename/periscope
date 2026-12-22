pub mod agent_pane;
pub mod artifacts;
pub mod avatar;
pub mod call_tree;
pub mod commits;
pub mod details;
pub mod diagram;
pub mod diagram_viewer;
pub mod diff_view;
pub mod emoji;
pub mod find;
pub mod keybindings;
pub mod kit;
pub mod markdown_preview;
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
pub mod suggest;
pub mod threads;

/// The most lines a text field grows to as text is typed into it; past
/// this it scrolls.
pub const GROWN_ROWS: usize = 16;

/// Puts `text` in a field with the cursor after it, where writing goes on.
pub fn fill(
    input: &mut TextareaState,
    text: String,
    window: &mut Window,
    cx: &mut Context<TextareaState>,
) {
    let end = text.len();
    input.set_value(text, window, cx);
    input.set_selected_range(end..end, cx);
}

#[cfg(test)]
mod tests;

use gpui::{Context, InteractiveElement, ParentElement, Window};
use gpui_component::clipboard::Clipboard;
use gpui_component::input::TextareaState;
use periscope_core::commit_links::{CommitRef, link_commits};
use periscope_core::pr::PrKey;
use rust_i18n::t;

use crate::app_state::{AppState, PrBody};

/// The action a text field sends its text with: the input's secondary Enter
/// (⌘Enter on macOS, Ctrl-Enter elsewhere), so hints can show the key the
/// keymap binds to it instead of naming one.
pub fn send_action() -> gpui_component::input::Enter {
    gpui_component::input::Enter {
        secondary: true,
        shift: false,
    }
}

/// The key bound to [`send_action`] in text fields.
pub fn send_key(window: &gpui::Window) -> Option<gpui_component::kbd::Kbd> {
    gpui_component::kbd::Kbd::binding_for_action(&send_action(), Some("Input"), window)
}

/// Opens a link clicked in Markdown: a code location in the diff, a commit
/// in the Commits tab, anything else in the browser.
pub fn open_link(url: &str, window: &mut gpui::Window, cx: &mut gpui::App) {
    if let Some(target) = periscope_core::code_links::parse_link(url) {
        window.dispatch_action(Box::new(root::RevealLines(target)), cx)
    } else if let Some(commit) = CommitRef::parse_url(url) {
        window.dispatch_action(Box::new(root::OpenCommit(commit)), cx)
    } else {
        cx.open_url(url)
    }
}

/// What commit hashes in a PR's Markdown link to: the PR's repository and
/// its commits.
#[derive(Clone, Default)]
pub struct CommitLinks {
    owner: String,
    repo: String,
    shas: Vec<String>,
}

impl CommitLinks {
    pub fn of(state: &AppState, key: &PrKey) -> Self {
        let shas = match state.bodies.get(key) {
            Some(PrBody::Loaded {
                commits: Ok(commits),
                ..
            }) => commits.iter().map(|c| c.sha.clone()).collect(),
            _ => Vec::new(),
        };
        Self {
            owner: key.owner.clone(),
            repo: key.repo.clone(),
            shas,
        }
    }

    /// `markdown` with its commit hashes and commit URLs made links.
    pub fn apply(&self, markdown: &str) -> String {
        if self.owner.is_empty() {
            return markdown.to_string();
        }
        link_commits(markdown, &self.owner, &self.repo, &self.shas)
    }
}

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
            .code_block_actions(|block, _, _| {
                gpui::div().debug_selector(|| "copy-code".into()).child(
                    Clipboard::new("copy")
                        .value(block.code())
                        .tooltip(t!("code.copy").to_string()),
                )
            })
    })
}
