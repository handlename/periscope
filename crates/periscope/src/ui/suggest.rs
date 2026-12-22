//! The button that starts a suggested change in a comment on the diff, as
//! GitHub's "Add a suggestion": a ` ```suggestion ` block with the lines the
//! comment is on, to edit.

use gpui::{
    App, Entity, Focusable, IntoElement, ParentElement, SharedString, Window, div, prelude::*,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::TextareaState;
use gpui_component::kbd::Kbd;
use gpui_component::tooltip::Tooltip;
use gpui_component::{Icon, Sizable as _};
use periscope_core::suggestion;
use rust_i18n::t;

use crate::icons::IconName;
use crate::ui::root::InsertSuggestion;

/// Inserts a suggestion block with `code` at the cursor of `input`, leaving
/// the cursor at the end of the code.
pub fn insert(input: &Entity<TextareaState>, code: &str, window: &mut Window, cx: &mut App) {
    input.update(cx, |s, cx| {
        let at = s.cursor();
        let (block, cursor) = suggestion::insertion(&s.value(), at, code);
        s.set_selected_range(at..at, cx);
        s.replace(block, window, cx);
        s.set_selected_range(at + cursor..at + cursor, cx);
        s.focus(window, cx);
    });
}

/// The button, named `id`, of the comment field `input`.
pub fn button(
    id: &'static str,
    input: &Entity<TextareaState>,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let input = input.clone();
    div()
        .id(SharedString::from(format!("{id}-tip")))
        .debug_selector(move || id.into())
        // The key works in the field, where the lookup has to start.
        .tooltip(move |window, cx| {
            let field = input.read(cx).focus_handle(cx);
            Tooltip::new(t!("draft.suggest_tip").to_string())
                .key_binding(Kbd::binding_for_action_in(
                    &InsertSuggestion,
                    &field,
                    window,
                ))
                .build(window, cx)
        })
        .child(
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(Icon::new(IconName::Diff))
                .on_click(move |_, window, cx| on_click(window, cx)),
        )
}
