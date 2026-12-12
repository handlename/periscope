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
    ("periscope.view.toggleFileTree", "periscope::ToggleFileTree"),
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
    ("periscope.review.openForm", "periscope::OpenReviewForm"),
    ("periscope.pr.openInEditor", "periscope::OpenInEditor"),
    ("periscope.pr.refresh", "periscope::RefreshPr"),
    ("periscope.pane.find", "periscope::FindInPane"),
    (
        "periscope.draft.togglePreview",
        "periscope::ToggleDraftPreview",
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
    ("periscope.pane.findNext", "periscope::FindNext"),
    ("periscope.pane.findPrevious", "periscope::FindPrevious"),
    (
        "periscope.diff.openLineInEditor",
        "periscope::OpenLineInEditor",
    ),
    ("periscope.pr.openOnGitHub", "periscope::OpenOnGitHub"),
    ("periscope.pr.showDescription", "periscope::ShowDescription"),
    ("periscope.pr.showDiff", "periscope::ShowDiff"),
    ("periscope.pr.showComments", "periscope::ShowComments"),
    ("periscope.pane.focusList", "periscope::FocusListPane"),
    ("periscope.pane.focusAgents", "periscope::FocusAgentPane"),
    ("periscope.pane.focusNote", "periscope::FocusNotePane"),
    ("periscope.pane.focusPr", "periscope::FocusPrPane"),
    ("periscope.pane.selectNext", "periscope::SelectNext"),
    ("periscope.pane.selectPrevious", "periscope::SelectPrevious"),
    ("periscope.note.commentOnPoint", "periscope::CommentOnPoint"),
    ("periscope.note.openPoint", "periscope::OpenPoint"),
    ("periscope.note.previousStep", "periscope::PrevStep"),
    ("periscope.note.nextStep", "periscope::NextStep"),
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
pub const PANES_NOT_TYPING: &str = "Panes && !Input && !Settings";

/// (context, keystrokes, command ID)
pub const DEFAULTS: &[(Option<&str>, &str, &str)] = &[
    (None, "cmd-q", "periscope.app.quit"),
    (None, "cmd-k", "periscope.view.showCommands"),
    (None, "cmd-h", "periscope.app.hide"),
    (None, "alt-cmd-h", "periscope.app.hideOthers"),
    (None, "cmd-m", "periscope.window.minimize"),
    (None, "cmd-,", "periscope.settings.open"),
    (None, "cmd-\\", "periscope.view.togglePrPane"),
    (None, "alt-cmd-\\", "periscope.view.toggleAgentPane"),
    (None, "cmd-r", "periscope.review.start"),
    (None, "cmd-o", "periscope.pr.openInEditor"),
    (None, "shift-cmd-r", "periscope.list.refresh"),
    (None, "alt-cmd-r", "periscope.pr.refresh"),
    (None, "cmd-1", "periscope.pane.focusList"),
    (None, "cmd-2", "periscope.pane.focusAgents"),
    (None, "cmd-3", "periscope.pane.focusNote"),
    (None, "cmd-4", "periscope.pane.focusPr"),
    (None, "ctrl-1", "periscope.pr.showDescription"),
    (None, "ctrl-2", "periscope.pr.showDiff"),
    (None, "ctrl-3", "periscope.pr.showComments"),
    (None, "cmd-f", "periscope.pane.find"),
    (None, "shift-cmd-p", "periscope.draft.togglePreview"),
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
    (None, "cmd->", "periscope.conversation.addSelection"),
    (None, "cmd-g", "periscope.pane.findNext"),
    (None, "shift-cmd-g", "periscope.pane.findPrevious"),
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
    (Some("Panes"), "left", "periscope.note.previousStep"),
    (Some("Panes"), "right", "periscope.note.nextStep"),
    (Some("Settings"), "escape", "periscope.settings.close"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub context: Option<String>,
    pub keys: String,
    pub action: String,
}

#[derive(Deserialize)]
struct Section {
    #[serde(default)]
    context: Option<String>,
    bindings: BTreeMap<String, Option<String>>,
}

/// The defaults with `user` (the text of keymap.json) applied, and what in
/// it could not be read.
pub fn merge(user: Option<&str>) -> (Vec<Binding>, Vec<String>) {
    let mut bindings: Vec<Binding> = DEFAULTS
        .iter()
        .map(|(context, keys, action)| Binding {
            context: context.map(str::to_string),
            keys: keys.to_string(),
            action: action.to_string(),
        })
        .collect();
    let Some(user) = user else {
        return (bindings, Vec::new());
    };
    let sections: Vec<Section> = match serde_json::from_str(user) {
        Ok(s) => s,
        Err(e) => return (bindings, vec![format!("keymap.json: {e}")]),
    };
    for section in sections {
        let context = section.context.filter(|c| !c.trim().is_empty());
        for (keys, action) in section.bindings {
            let keys = keys.split_whitespace().collect::<Vec<_>>().join(" ");
            bindings.retain(|b| !(b.context == context && b.keys == keys));
            if let Some(action) = action {
                bindings.push(Binding {
                    context: context.clone(),
                    keys,
                    action,
                });
            }
        }
    }
    (bindings, Vec::new())
}

/// Binds the defaults and `user` on top of what gpui-component bound, and
/// returns the problems found, one line each.
pub fn apply(user: Option<&str>, cx: &mut App) -> Vec<String> {
    // Emacs-style line moves in every text field, as in other macOS apps;
    // bound with gpui-component's own keys, so keymap.json can rebind them.
    use gpui_component::input::{MoveDown, MoveUp};
    cx.bind_keys([
        KeyBinding::new("ctrl-p", MoveUp, Some("Input")),
        KeyBinding::new("ctrl-n", MoveDown, Some("Input")),
    ]);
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
