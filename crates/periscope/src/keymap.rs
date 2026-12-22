//! Key bindings: the defaults, overridden by `keymap.json` in the config
//! directory. The file uses Zed's shape, a list of sections:
//!
//! ```json
//! [
//!   { "bindings": { "cmd-r": "periscope.review.start" } },
//!   { "context": "Panes", "bindings": { "j": "periscope.list.selectNext", "down": null } }
//! ]
//! ```
//!
//! An entry replaces the default for the same keystroke and context; `null`
//! removes it. Entries that cannot be used are reported and skipped.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{App, KeyBinding, KeyBindingContextPredicate};
use serde::Deserialize;

/// Command IDs and the actions they dispatch. The ID names a command in
/// keymap.json and the command palette; the action name
/// (`periscope::Quit`) is still accepted in keymap.json as a deprecated alias.
pub const COMMANDS: &[(&str, &str)] = &[
    ("periscope.app.quit", "periscope::Quit"),
    ("periscope.app.hide", "periscope::Hide"),
    ("periscope.app.hideOthers", "periscope::HideOthers"),
    ("periscope.app.showAll", "periscope::ShowAll"),
    ("periscope.app.openHelp", "periscope::OpenHelp"),
    ("periscope.window.minimize", "periscope::Minimize"),
    ("periscope.window.zoom", "periscope::Zoom"),
    (
        "periscope.view.showCommands",
        "periscope::ToggleCommandPalette",
    ),
    ("periscope.view.togglePrPane", "periscope::ToggleRightPane"),
    (
        "periscope.view.toggleAgentPane",
        "periscope::ToggleAgentPane",
    ),
    ("periscope.view.toggleListPane", "periscope::ToggleListPane"),
    ("periscope.view.toggleZoom", "periscope::ToggleZoom"),
    ("periscope.view.toggleFileTree", "periscope::ToggleFileTree"),
    ("periscope.view.toggleChecks", "periscope::ToggleChecks"),
    (
        "periscope.view.toggleHideWhitespace",
        "periscope::ToggleHideWhitespace",
    ),
    ("periscope.settings.open", "periscope::OpenSettings"),
    ("periscope.settings.close", "periscope::CloseSettings"),
    ("periscope.list.refresh", "periscope::RefreshList"),
    ("periscope.list.selectPrevious", "periscope::SelectPrevPr"),
    ("periscope.list.selectNext", "periscope::SelectNextPr"),
    ("periscope.list.groupByTopic", "periscope::GroupByTopic"),
    (
        "periscope.list.groupByRepository",
        "periscope::GroupByRepository",
    ),
    (
        "periscope.list.groupByCreatedOldest",
        "periscope::GroupByCreatedOldest",
    ),
    (
        "periscope.list.groupByCreatedNewest",
        "periscope::GroupByCreatedNewest",
    ),
    ("periscope.review.start", "periscope::Rereview"),
    ("periscope.review.toggleForm", "periscope::ToggleReviewForm"),
    ("periscope.review.comment", "periscope::SubmitReviewComment"),
    ("periscope.review.approve", "periscope::ApproveReview"),
    (
        "periscope.review.requestChanges",
        "periscope::RequestChanges",
    ),
    ("periscope.draft.discard", "periscope::DiscardDraft"),
    ("periscope.pr.openInEditor", "periscope::OpenInEditor"),
    ("periscope.pr.refresh", "periscope::RefreshPr"),
    ("periscope.pane.find", "periscope::FindInPane"),
    (
        "periscope.draft.togglePreview",
        "periscope::ToggleDraftPreview",
    ),
    (
        "periscope.draft.insertSuggestion",
        "periscope::InsertSuggestion",
    ),
    (
        "periscope.draft.addReviewComment",
        "periscope::AddReviewComment",
    ),
    (
        "periscope.draft.addSingleComment",
        "periscope::AddSingleComment",
    ),
    (
        "periscope.conversation.addSelection",
        "periscope::AddSelectionToConversation",
    ),
    (
        "periscope.conversation.quoteReviewPoint",
        "periscope::QuoteReviewPoint",
    ),
    (
        "periscope.conversation.focusInput",
        "periscope::FocusQuestion",
    ),
    ("periscope.pane.findNext", "periscope::FindNext"),
    ("periscope.pane.findPrevious", "periscope::FindPrevious"),
    (
        "periscope.diff.openLineInEditor",
        "periscope::OpenLineInEditor",
    ),
    (
        "periscope.diff.previewMarkdown",
        "periscope::PreviewMarkdown",
    ),
    ("periscope.pr.openOnGitHub", "periscope::OpenOnGitHub"),
    ("periscope.pr.showDescription", "periscope::ShowDescription"),
    ("periscope.pr.showDiff", "periscope::ShowDiff"),
    ("periscope.pr.showComments", "periscope::ShowComments"),
    ("periscope.pr.showCommits", "periscope::ShowCommits"),
    ("periscope.pr.showArtifacts", "periscope::ShowArtifacts"),
    ("periscope.pane.focusList", "periscope::FocusListPane"),
    ("periscope.pane.focusAgents", "periscope::FocusAgentPane"),
    ("periscope.pane.focusNote", "periscope::FocusNotePane"),
    ("periscope.pane.focusPr", "periscope::FocusPrPane"),
    ("periscope.pane.selectNext", "periscope::SelectNext"),
    ("periscope.pane.selectPrevious", "periscope::SelectPrevious"),
    ("periscope.note.commentOnPoint", "periscope::CommentOnPoint"),
    ("periscope.note.openPoint", "periscope::OpenPoint"),
    (
        "periscope.note.openPointInEditor",
        "periscope::OpenPointInEditor",
    ),
    ("periscope.note.previousStep", "periscope::PrevStep"),
    ("periscope.note.nextStep", "periscope::NextStep"),
    ("periscope.diagram.zoomIn", "periscope::DiagramZoomIn"),
    ("periscope.diagram.zoomOut", "periscope::DiagramZoomOut"),
    (
        "periscope.diagram.actualSize",
        "periscope::DiagramActualSize",
    ),
    ("periscope.diagram.fit", "periscope::DiagramFit"),
    ("periscope.diagram.close", "periscope::CloseDiagram"),
];

/// The action a command ID names; anything else is taken as an action name.
pub fn action_name(name: &str) -> &str {
    COMMANDS
        .iter()
        .find(|(id, _)| *id == name)
        .map_or(name, |(_, action)| action)
}

/// The command ID of an action name such as `periscope::Quit`.
pub fn command_id(action: &str) -> Option<&'static str> {
    COMMANDS
        .iter()
        .find(|(_, a)| *a == action)
        .map(|(id, _)| *id)
}

/// The panes while no text field has the keyboard and Settings is closed:
/// where plain letter keys act.
pub const PANES_NOT_TYPING: &str = "Panes && !Input && !Settings && !DiagramViewer";

/// (context, keystrokes, command ID)
pub const DEFAULTS: &[(Option<&str>, &str, &str)] = &[
    (None, "cmd-q", "periscope.app.quit"),
    // Zed's key for its command palette. ⌘K, as there, is the first stroke of
    // the rarer commands below, so nothing may be bound to it alone.
    (None, "shift-cmd-p", "periscope.view.showCommands"),
    (None, "cmd-h", "periscope.app.hide"),
    (None, "alt-cmd-h", "periscope.app.hideOthers"),
    (None, "cmd-m", "periscope.window.minimize"),
    (None, "cmd-,", "periscope.settings.open"),
    (None, "cmd-\\", "periscope.view.togglePrPane"),
    // Zed's keys for the left and right docks and for zoom.
    (None, "cmd-b", "periscope.view.toggleListPane"),
    (None, "alt-cmd-b", "periscope.view.toggleAgentPane"),
    (None, "shift-escape", "periscope.view.toggleZoom"),
    (None, "cmd-r", "periscope.review.start"),
    (None, "cmd-o", "periscope.pr.openInEditor"),
    (None, "shift-cmd-r", "periscope.list.refresh"),
    (None, "alt-cmd-r", "periscope.pr.refresh"),
    // Left to right, as the panes are laid out.
    (None, "cmd-1", "periscope.pane.focusList"),
    (None, "cmd-2", "periscope.pane.focusPr"),
    (None, "cmd-3", "periscope.pane.focusNote"),
    (None, "cmd-4", "periscope.pane.focusAgents"),
    (None, "ctrl-1", "periscope.pr.showDescription"),
    (None, "ctrl-2", "periscope.pr.showDiff"),
    (None, "ctrl-3", "periscope.pr.showComments"),
    (None, "ctrl-4", "periscope.pr.showCommits"),
    (None, "ctrl-5", "periscope.pr.showArtifacts"),
    (None, "cmd-f", "periscope.pane.find"),
    // Zed's key for its Markdown preview: of a comment while it is written,
    // elsewhere of the diff's file. That one is on the panes rather than
    // without a context, which would win over the comment's.
    (
        Some("Panes"),
        "shift-cmd-v",
        "periscope.diff.previewMarkdown",
    ),
    (
        Some("DraftEditor"),
        "shift-cmd-v",
        "periscope.draft.togglePreview",
    ),
    (
        Some("ReviewForm"),
        "shift-cmd-v",
        "periscope.draft.togglePreview",
    ),
    // Beside ⌘O, which opens the PR in the editor.
    (None, "shift-cmd-o", "periscope.pr.openOnGitHub"),
    // Zed's keys for the project panel, the diagnostics, and the git panel
    // (where a commit is written).
    (None, "shift-cmd-e", "periscope.view.toggleFileTree"),
    (None, "shift-cmd-m", "periscope.view.toggleChecks"),
    (None, "ctrl-shift-g", "periscope.review.toggleForm"),
    (None, "cmd-k w", "periscope.view.toggleHideWhitespace"),
    // In the order of the list's menu.
    (None, "cmd-k 1", "periscope.list.groupByTopic"),
    (None, "cmd-k 2", "periscope.list.groupByRepository"),
    (None, "cmd-k 3", "periscope.list.groupByCreatedOldest"),
    (None, "cmd-k 4", "periscope.list.groupByCreatedNewest"),
    // Only in the review form, as a sent review cannot be taken back: Zed's
    // keys for committing, and for keeping and rejecting an agent's edits.
    (Some("ReviewForm"), "cmd-enter", "periscope.review.comment"),
    (Some("ReviewForm"), "cmd-y", "periscope.review.approve"),
    (
        Some("ReviewForm"),
        "alt-cmd-z",
        "periscope.review.requestChanges",
    ),
    // Only in the draft editor: elsewhere Cmd-Enter belongs to the input
    // (the question to the agent, a reply).
    (
        Some("DraftEditor"),
        "cmd-enter",
        "periscope.draft.addReviewComment",
    ),
    (
        Some("DraftEditor"),
        "shift-cmd-enter",
        "periscope.draft.addSingleComment",
    ),
    (
        Some("DraftEditor"),
        "shift-cmd-backspace",
        "periscope.draft.discard",
    ),
    (None, "cmd->", "periscope.conversation.addSelection"),
    // Zed's key for moving to the agent panel.
    (None, "cmd-?", "periscope.conversation.focusInput"),
    (None, "cmd-g", "periscope.pane.findNext"),
    // GitHub's key in its comment fields. A binding without a context counts
    // as the innermost one, so this has to name the text field and come later.
    (
        Some("(DraftEditor || ReplyBox) > Input"),
        "cmd-g",
        "periscope.draft.insertSuggestion",
    ),
    (None, "shift-cmd-g", "periscope.pane.findPrevious"),
    // The PR list's previous / next from any pane. A text field keeps them
    // for the start / end of its text.
    (None, "cmd-up", "periscope.list.selectPrevious"),
    (None, "cmd-down", "periscope.list.selectNext"),
    (Some("Panes"), "up", "periscope.pane.selectPrevious"),
    (Some("Panes"), "down", "periscope.pane.selectNext"),
    // Letter keys only where nothing is being typed.
    (Some(PANES_NOT_TYPING), "k", "periscope.pane.selectPrevious"),
    (Some(PANES_NOT_TYPING), "j", "periscope.pane.selectNext"),
    (Some(PANES_NOT_TYPING), "c", "periscope.note.commentOnPoint"),
    (
        Some(PANES_NOT_TYPING),
        "?",
        "periscope.conversation.quoteReviewPoint",
    ),
    (Some(PANES_NOT_TYPING), "enter", "periscope.note.openPoint"),
    (Some(PANES_NOT_TYPING), "o", "periscope.note.openPoint"),
    (
        Some(PANES_NOT_TYPING),
        "e",
        "periscope.note.openPointInEditor",
    ),
    // Zed's key for opening an excerpt's file.
    (
        Some(PANES_NOT_TYPING),
        "alt-enter",
        "periscope.diff.openLineInEditor",
    ),
    (Some("Panes"), "left", "periscope.note.previousStep"),
    (Some("Panes"), "right", "periscope.note.nextStep"),
    (Some("Settings"), "escape", "periscope.settings.close"),
    // In the summary's input the form handles Escape itself, after the emoji
    // choices; its preview has no input.
    (
        Some("ReviewPreview"),
        "escape",
        "periscope.review.toggleForm",
    ),
    // The key that opens Settings closes it again.
    (Some("Settings"), "cmd-,", "periscope.settings.close"),
    // Zed's image viewer keys.
    (Some("DiagramViewer"), "cmd-=", "periscope.diagram.zoomIn"),
    (Some("DiagramViewer"), "cmd-+", "periscope.diagram.zoomIn"),
    (Some("DiagramViewer"), "cmd--", "periscope.diagram.zoomOut"),
    (
        Some("DiagramViewer"),
        "cmd-0",
        "periscope.diagram.actualSize",
    ),
    (
        Some("DiagramViewer"),
        "shift-cmd-0",
        "periscope.diagram.fit",
    ),
    (Some("DiagramViewer"), "escape", "periscope.diagram.close"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub context: Option<String>,
    pub keys: String,
    pub action: String,
    /// Whether keymap.json added it, rather than the defaults.
    pub user: bool,
}

impl Binding {
    /// The command ID it runs, whether it names one or an action.
    pub fn command(&self) -> &str {
        command_id(action_name(&self.action)).unwrap_or(&self.action)
    }
}

#[derive(Deserialize)]
struct Section {
    #[serde(default)]
    context: Option<String>,
    bindings: BTreeMap<String, Option<String>>,
}

/// One entry of keymap.json: `keys` in `context` run `action`, or with no
/// action, lose the default bound there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserEntry {
    pub context: Option<String>,
    pub keys: String,
    pub action: Option<String>,
}

/// The entries of keymap.json in file order, as the keybinding editor
/// changes them. Written back as one section per context.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserKeymap {
    pub entries: Vec<UserEntry>,
}

/// A context as written, or `None` for an empty one.
pub fn normalize_context(context: Option<&str>) -> Option<String> {
    context
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_string)
}

/// `keys` with each keystroke in gpui's spelling (`cmd-shift-r`, not
/// `shift-cmd-r`) and single spaces between strokes, so that two spellings of
/// the same keys compare equal. A stroke gpui cannot read is kept as typed.
pub fn normalize_keys(keys: &str) -> String {
    use gpui::{Keystroke, OperatingSystem};
    keys.split_whitespace()
        .map(
            |stroke| match Keystroke::parse_with_os(stroke, OperatingSystem::Mac) {
                Ok(k) => k.unparse(OperatingSystem::Mac),
                Err(_) => stroke.to_string(),
            },
        )
        .collect::<Vec<_>>()
        .join(" ")
}

fn same_place(a: (&Option<String>, &str), b: (&Option<String>, &str)) -> bool {
    a.0 == b.0 && normalize_keys(a.1) == normalize_keys(b.1)
}

fn defaults() -> Vec<Binding> {
    DEFAULTS
        .iter()
        .map(|(context, keys, action)| Binding {
            context: context.map(str::to_string),
            keys: keys.to_string(),
            action: action.to_string(),
            user: false,
        })
        .collect()
}

impl UserKeymap {
    /// Reads the text of keymap.json; `None` is an empty keymap.
    pub fn parse(text: Option<&str>) -> Result<Self, String> {
        let Some(text) = text.filter(|t| !t.trim().is_empty()) else {
            return Ok(Self::default());
        };
        let sections: Vec<Section> =
            serde_json::from_str(text).map_err(|e| format!("keymap.json: {e}"))?;
        let entries = sections
            .into_iter()
            .flat_map(|section| {
                let context = normalize_context(section.context.as_deref());
                section
                    .bindings
                    .into_iter()
                    .map(move |(keys, action)| UserEntry {
                        context: context.clone(),
                        keys: keys.split_whitespace().collect::<Vec<_>>().join(" "),
                        action,
                    })
            })
            .collect();
        Ok(Self { entries })
    }

    /// The text of keymap.json: a section per context, in the order each
    /// context first appears.
    pub fn to_json(&self) -> String {
        let mut contexts: Vec<&Option<String>> = Vec::new();
        for e in &self.entries {
            if !contexts.contains(&&e.context) {
                contexts.push(&e.context);
            }
        }
        let quote = |s: &str| serde_json::to_string(s).unwrap_or_default();
        let sections: Vec<String> = contexts
            .into_iter()
            .map(|context| {
                let bindings: Vec<String> = self
                    .entries
                    .iter()
                    .filter(|e| &e.context == context)
                    .map(|e| {
                        let action = e.action.as_deref().map_or("null".to_string(), quote);
                        format!("      {}: {action}", quote(&e.keys))
                    })
                    .collect();
                let context = context
                    .as_deref()
                    .map(|c| format!("    \"context\": {},\n", quote(c)))
                    .unwrap_or_default();
                format!(
                    "  {{\n{context}    \"bindings\": {{\n{}\n    }}\n  }}",
                    bindings.join(",\n")
                )
            })
            .collect();
        if sections.is_empty() {
            return "[]\n".to_string();
        }
        format!("[\n{}\n]\n", sections.join(",\n"))
    }

    /// The defaults with these entries applied in order.
    pub fn bindings(&self) -> Vec<Binding> {
        let mut bindings = defaults();
        for e in &self.entries {
            bindings.retain(|b| !same_place((&b.context, &b.keys), (&e.context, &e.keys)));
            if let Some(action) = &e.action {
                bindings.push(Binding {
                    context: e.context.clone(),
                    keys: e.keys.clone(),
                    action: action.clone(),
                    user: true,
                });
            }
        }
        bindings
    }

    fn drop_place(&mut self, context: &Option<String>, keys: &str) {
        self.entries
            .retain(|e| !same_place((&e.context, &e.keys), (context, keys)));
    }

    fn is_default(context: &Option<String>, keys: &str, command: Option<&str>) -> bool {
        DEFAULTS.iter().any(|(c, k, id)| {
            same_place((&c.map(str::to_string), k), (context, keys))
                && command.is_none_or(|command| *id == command)
        })
    }

    /// Unbinds `keys` in `context`: drops what keymap.json bound there, and
    /// removes a default there with a `null` entry.
    pub fn remove(&mut self, context: &Option<String>, keys: &str) {
        self.drop_place(context, keys);
        if Self::is_default(context, keys, None) {
            self.entries.push(UserEntry {
                context: context.clone(),
                keys: normalize_keys(keys),
                action: None,
            });
        }
    }

    /// Binds `keys` in `context` to `command`, replacing whatever was bound
    /// there, and unbinds `old` (the binding being changed) when it differs.
    pub fn set(
        &mut self,
        old: Option<(&Option<String>, &str)>,
        context: Option<String>,
        keys: &str,
        command: &str,
    ) {
        if let Some((old_context, old_keys)) = old
            && !same_place((old_context, old_keys), (&context, keys))
        {
            self.remove(old_context, old_keys);
        }
        self.drop_place(&context, keys);
        if !Self::is_default(&context, keys, Some(command)) {
            self.entries.push(UserEntry {
                context,
                keys: normalize_keys(keys),
                action: Some(command.to_string()),
            });
        }
    }

    /// Whether keymap.json changes how `command` is bound: binds it, or
    /// removes or rebinds one of its defaults.
    pub fn is_customized(&self, command: &str) -> bool {
        self.entries.iter().any(|e| self.touches(e, command))
    }

    fn touches(&self, e: &UserEntry, command: &str) -> bool {
        e.action
            .as_deref()
            .is_some_and(|a| command_id(action_name(a)).unwrap_or(a) == command)
            || Self::is_default(&e.context, &e.keys, Some(command))
    }

    /// Puts `command` back to its defaults: drops the entries that bind it
    /// and those that removed or took over its default keys.
    pub fn reset(&mut self, command: &str) {
        let keep: Vec<bool> = self
            .entries
            .iter()
            .map(|e| !self.touches(e, command))
            .collect();
        let mut keep = keep.into_iter();
        self.entries.retain(|_| keep.next().unwrap_or(true));
    }
}

/// The defaults with `user` (the text of keymap.json) applied, and what in
/// it could not be read.
pub fn merge(user: Option<&str>) -> (Vec<Binding>, Vec<String>) {
    match UserKeymap::parse(user) {
        Ok(keymap) => (keymap.bindings(), Vec::new()),
        Err(e) => (defaults(), vec![e]),
    }
}

/// Pairs of bindings that share keys but run different commands, by their
/// indexes in `bindings`, where keymap.json made at least one of them. Which
/// one a key press reaches depends on where the keyboard is, so the editor
/// flags both. Two defaults that share keys do so on purpose, in different
/// contexts (`cmd-,` opens Settings and, inside it, closes it).
pub fn conflicts(bindings: &[Binding]) -> Vec<(usize, usize)> {
    let keys: Vec<String> = bindings.iter().map(|b| normalize_keys(&b.keys)).collect();
    let mut pairs = Vec::new();
    for i in 0..bindings.len() {
        for j in i + 1..bindings.len() {
            if keys[i] == keys[j]
                && bindings[i].command() != bindings[j].command()
                && (bindings[i].user || bindings[j].user)
            {
                pairs.push((i, j));
            }
        }
    }
    pairs
}

/// Binds the defaults and `user` on top of what gpui-component bound, and
/// returns the problems found, one line each.
pub fn apply(user: Option<&str>, cx: &mut App) -> Vec<String> {
    // Emacs-style line moves in every text field, as in other macOS apps;
    // bound with gpui-component's own keys, so keymap.json can rebind them.
    use gpui_component::input::{MoveDown, MoveUp};
    if !cx.has_global::<BaseBindings>() {
        cx.bind_keys([
            KeyBinding::new("ctrl-p", MoveUp, Some("Input")),
            KeyBinding::new("ctrl-n", MoveDown, Some("Input")),
        ]);
        let base = cx.key_bindings().borrow().bindings().cloned().collect();
        cx.set_global(BaseBindings(base));
    }
    let (bindings, mut errors) = merge(user);
    let mut loaded = Vec::new();
    for b in bindings {
        let action = match cx.build_action(action_name(&b.action), None) {
            Ok(a) => a,
            Err(e) => {
                errors.push(format!("{}: {e}", b.keys));
                continue;
            }
        };
        let predicate = match b.context.as_deref().map(KeyBindingContextPredicate::parse) {
            None => None,
            Some(Ok(p)) => Some(Rc::new(p)),
            Some(Err(e)) => {
                errors.push(format!("{}: {e}", b.keys));
                continue;
            }
        };
        match KeyBinding::load(&b.keys, action, predicate, false, None, cx) {
            Ok(k) => loaded.push(k),
            Err(e) => errors.push(format!("{}: {e}", b.keys)),
        }
    }
    cx.bind_keys(loaded);
    errors
}

/// The bindings in place before periscope's own: gpui-component's, such as
/// the text fields' keys. Kept so that [`reload`] can start over from them.
struct BaseBindings(Vec<KeyBinding>);

impl gpui::Global for BaseBindings {}

/// Replaces periscope's bindings with the defaults and `user`, as after an
/// edit of keymap.json, and returns the problems found.
pub fn reload(user: Option<&str>, cx: &mut App) -> Vec<String> {
    if let Some(BaseBindings(base)) = cx.try_global::<BaseBindings>() {
        let base = base.clone();
        cx.clear_key_bindings();
        cx.bind_keys(base);
    }
    apply(user, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(b: &'a [Binding], context: Option<&str>, keys: &str) -> Option<&'a str> {
        b.iter()
            .find(|b| b.context.as_deref() == context && b.keys == keys)
            .map(|b| b.action.as_str())
    }

    #[test]
    fn every_default_names_a_command() {
        for (_, keys, id) in DEFAULTS {
            assert!(command_id(action_name(id)) == Some(*id), "{keys}: {id}");
        }
    }

    #[test]
    fn user_entries_replace_and_remove_defaults() {
        let (b, errors) = merge(Some(
            r#"[
                { "bindings": { "cmd-r": "periscope.list.refresh", "cmd-k  cmd-o": "periscope::OpenInEditor" } },
                { "context": "Panes", "bindings": { "j": "periscope::SelectNextPr", "down": null } }
            ]"#,
        ));
        assert!(errors.is_empty());
        assert_eq!(find(&b, None, "cmd-r"), Some("periscope.list.refresh"));
        assert_eq!(
            find(&b, None, "cmd-k cmd-o"),
            Some("periscope::OpenInEditor")
        );
        assert_eq!(
            find(&b, Some("Panes"), "j"),
            Some("periscope::SelectNextPr")
        );
        assert_eq!(find(&b, Some("Panes"), "down"), None);
        assert_eq!(
            find(&b, Some("Panes"), "up"),
            Some("periscope.pane.selectPrevious")
        );
        assert_eq!(b.iter().filter(|b| b.keys == "cmd-r").count(), 1);
    }

    #[test]
    fn a_broken_file_keeps_the_defaults() {
        let (b, errors) = merge(Some("{ not json"));
        assert_eq!(b.len(), DEFAULTS.len());
        assert_eq!(errors.len(), 1);
    }

    #[test]
    fn spellings_of_the_same_keys_match() {
        assert_eq!(normalize_keys("shift-cmd-r"), "cmd-shift-r");
        assert_eq!(normalize_keys(" cmd-k   cmd-o "), "cmd-k cmd-o");
        let (b, _) = merge(Some(
            r#"[{ "bindings": { "cmd-shift-r": "periscope.pr.refresh" } }]"#,
        ));
        assert_eq!(
            b.iter()
                .filter(|b| b.command() == "periscope.list.refresh")
                .count(),
            0
        );
    }

    #[test]
    fn the_editor_round_trips_keymap_json() {
        let text = r#"[
            { "bindings": { "cmd-r": "periscope.list.refresh" } },
            { "context": "Panes", "bindings": { "down": null, "x": "periscope.pr.openOnGitHub" } }
        ]"#;
        let keymap = UserKeymap::parse(Some(text)).unwrap();
        let again = UserKeymap::parse(Some(&keymap.to_json())).unwrap();
        assert_eq!(keymap, again);
        assert_eq!(merge(Some(text)).0, merge(Some(&keymap.to_json())).0);
        assert_eq!(UserKeymap::default().to_json(), "[]\n");
    }

    #[test]
    fn rebinding_a_default_writes_the_change_and_reset_undoes_it() {
        let mut k = UserKeymap::default();
        let panes = Some("Panes".to_string());
        // Move "next" from Down to ctrl-n.
        k.set(
            Some((&panes, "down")),
            panes.clone(),
            "ctrl-n",
            "periscope.pane.selectNext",
        );
        let b = k.bindings();
        assert_eq!(find(&b, Some("Panes"), "down"), None);
        assert_eq!(
            find(&b, Some("Panes"), "ctrl-n"),
            Some("periscope.pane.selectNext")
        );
        assert!(k.is_customized("periscope.pane.selectNext"));
        assert!(!k.is_customized("periscope.pane.selectPrevious"));
        k.reset("periscope.pane.selectNext");
        assert_eq!(k, UserKeymap::default());

        // Binding a default back to itself leaves no entry.
        k.set(None, None, "cmd-r", "periscope.review.start");
        assert!(k.entries.is_empty());
    }

    #[test]
    fn removing_a_default_writes_null_and_removing_a_user_binding_drops_it() {
        let mut k = UserKeymap::default();
        k.remove(&None, "cmd-r");
        assert_eq!(k.entries.len(), 1);
        assert_eq!(k.entries[0].action, None);
        assert_eq!(find(&k.bindings(), None, "cmd-r"), None);
        k.set(None, None, "cmd-y", "periscope.pr.openOnGitHub");
        k.remove(&None, "cmd-y");
        assert_eq!(k.entries.len(), 1);
    }

    #[test]
    fn taking_over_keys_is_undone_by_resetting_either_command() {
        let mut k = UserKeymap::default();
        // ⌘R moves from Review to Refresh list.
        k.set(None, None, "cmd-r", "periscope.list.refresh");
        let b = k.bindings();
        assert_eq!(find(&b, None, "cmd-r"), Some("periscope.list.refresh"));
        assert!(k.is_customized("periscope.review.start"));
        k.reset("periscope.review.start");
        assert_eq!(
            find(&k.bindings(), None, "cmd-r"),
            Some("periscope.review.start")
        );
    }

    #[test]
    fn shared_keys_across_contexts_are_conflicts() {
        assert!(conflicts(&merge(None).0).is_empty(), "the defaults agree");
        let (b, _) = merge(Some(
            r#"[{ "context": "Panes", "bindings": { "cmd-r": "periscope.list.refresh" } }]"#,
        ));
        let pairs = conflicts(&b);
        assert_eq!(pairs.len(), 1);
        let (i, j) = pairs[0];
        let mut commands = [b[i].command(), b[j].command()];
        commands.sort();
        assert_eq!(
            commands,
            ["periscope.list.refresh", "periscope.review.start"]
        );
    }

    /// A default that is also the first stroke of a sequence would run only
    /// after waiting for the second.
    #[test]
    fn no_default_starts_another() {
        for (_, short, _) in DEFAULTS {
            for (_, long, _) in DEFAULTS {
                assert!(
                    !normalize_keys(long).starts_with(&format!("{} ", normalize_keys(short))),
                    "{short} starts {long}"
                );
            }
        }
    }

    #[gpui::test]
    fn command_ids_and_action_names_both_bind(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            for (id, action) in COMMANDS {
                assert_eq!(cx.build_action(action_name(id), None).unwrap().name(), *action);
                assert_eq!(command_id(action), Some(*id));
            }
            let errors = apply(
                Some(r#"[{ "bindings": { "cmd-y": "periscope.pr.openOnGitHub", "cmd-u": "periscope::OpenOnGitHub" } }]"#),
                cx,
            );
            assert!(errors.is_empty(), "{errors:?}");
        });
    }

    #[gpui::test]
    fn unusable_entries_are_reported(cx: &mut gpui::TestAppContext) {
        let errors = cx.update(|cx| {
            apply(
                Some(
                    r#"[{ "bindings": {
                        "cmd-y": "periscope::NoSuchAction",
                        "cmd-shift-foo-bar baz-": "periscope::Quit",
                        "cmd-u": "periscope::Rereview"
                    } }, { "context": "((", "bindings": { "cmd-i": "periscope::Quit" } }]"#,
                ),
                cx,
            )
        });
        assert_eq!(errors.len(), 3, "{errors:#?}");
    }
}
