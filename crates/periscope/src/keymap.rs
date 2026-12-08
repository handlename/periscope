//! Key bindings: the defaults, overridden by `keymap.json` in the config
//! directory. The file uses Zed's shape, a list of sections:
//!
//! ```json
//! [
//!   { "bindings": { "cmd-r": "periscope::Rereview" } },
//!   { "context": "Panes", "bindings": { "j": "periscope::SelectNextPr", "down": null } }
//! ]
//! ```
//!
//! An entry replaces the default for the same keystroke and context; `null`
//! removes it. Entries that cannot be used are reported and skipped.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{App, KeyBinding, KeyBindingContextPredicate};
use serde::Deserialize;

/// (context, keystrokes, action)
pub const DEFAULTS: &[(Option<&str>, &str, &str)] = &[
    (None, "cmd-q", "periscope::Quit"),
    (None, "cmd-k", "periscope::ToggleCommandPalette"),
    (None, "cmd-h", "periscope::Hide"),
    (None, "alt-cmd-h", "periscope::HideOthers"),
    (None, "cmd-m", "periscope::Minimize"),
    (None, "cmd-,", "periscope::OpenSettings"),
    (None, "cmd-\\", "periscope::ToggleRightPane"),
    (None, "alt-cmd-\\", "periscope::ToggleAgentPane"),
    (None, "cmd-r", "periscope::Rereview"),
    (None, "cmd-o", "periscope::OpenInEditor"),
    (None, "shift-cmd-r", "periscope::RefreshList"),
    (None, "cmd-1", "periscope::ShowDescription"),
    (None, "cmd-2", "periscope::ShowDiff"),
    (None, "cmd-3", "periscope::ShowComments"),
    (Some("Panes"), "up", "periscope::SelectPrevPr"),
    (Some("Panes"), "down", "periscope::SelectNextPr"),
    (Some("Panes"), "left", "periscope::PrevStep"),
    (Some("Panes"), "right", "periscope::NextStep"),
    (Some("Settings"), "escape", "periscope::CloseSettings"),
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
    let (bindings, mut errors) = merge(user);
    let mut loaded = Vec::new();
    for b in bindings {
        let action = match cx.build_action(&b.action, None) {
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
    fn user_entries_replace_and_remove_defaults() {
        let (b, errors) = merge(Some(
            r#"[
                { "bindings": { "cmd-r": "periscope::RefreshList", "cmd-k  cmd-o": "periscope::OpenInEditor" } },
                { "context": "Panes", "bindings": { "j": "periscope::SelectNextPr", "down": null } }
            ]"#,
        ));
        assert!(errors.is_empty());
        assert_eq!(find(&b, None, "cmd-r"), Some("periscope::RefreshList"));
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
            Some("periscope::SelectPrevPr")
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
