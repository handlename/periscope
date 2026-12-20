//! `:shortcode:` emoji completion for a text field: the choices under it and
//! the keys that pick among them. Each field that offers it (the draft comment
//! editor, the review summary) keeps its own `Option<Completion>`.

use std::ops::Range;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Div, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Window,
};
use gpui_component::input::{Enter, Escape, IndentInline, MoveDown, MoveUp, TextareaState};
use gpui_component::{h_flex, v_flex};
use periscope_core::emoji::Completion;

use crate::theme::{Palette, c, radius};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Accept,
    Close,
}

/// Brings the completion in `slot` up to date with `input`, keeping the
/// choice while the `:name` is unchanged. Closed choices open again only when
/// the text `changed`.
pub fn refresh<'a>(
    slot: &'a mut Option<Completion>,
    input: &TextareaState,
    changed: bool,
) -> Option<&'a mut Completion> {
    if slot.is_none() && !changed {
        return None;
    }
    let mut fresh = Completion::at(&input.value(), input.cursor());
    if let (Some(fresh), Some(old)) = (&mut fresh, &*slot)
        && fresh.range == old.range
        && fresh.choices == old.choices
    {
        fresh.selected = old.selected;
    }
    *slot = fresh;
    slot.as_mut()
}

/// Applies `key` to the completion in `slot`; false when none is offered.
/// Returns the emoji to insert, with the range it replaces, on `Accept`.
pub fn apply(
    slot: &mut Option<Completion>,
    input: &TextareaState,
    key: Key,
) -> Option<Option<(Range<usize>, &'static str)>> {
    let completion = refresh(slot, input, false)?;
    Some(match key {
        Key::Up => {
            completion.step(-1);
            None
        }
        Key::Down => {
            completion.step(1);
            None
        }
        Key::Accept => Some((completion.range.clone(), completion.chosen().emoji)),
        Key::Close => {
            *slot = None;
            None
        }
    })
}

/// Replaces `range` of the input's text with `emoji` and keeps the focus there.
pub fn insert(
    input: &Entity<TextareaState>,
    range: Range<usize>,
    emoji: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let emoji = emoji.to_string();
    input.update(cx, |s, cx| {
        s.set_selected_range(range, cx);
        s.replace(emoji, window, cx);
        s.focus(window, cx);
    });
}

/// What picking a choice with the mouse does: insert `emoji` over `range`.
pub type OnPick = Rc<dyn Fn(Range<usize>, &'static str, &mut Window, &mut App)>;

/// The emoji offered for the `:name` being typed, the selected one marked.
/// Element ids start with `prefix` (`emoji-choices`, `emoji-<shortcode>` for
/// the prefix `emoji`).
pub fn choices(prefix: &str, completion: &Completion, on_pick: OnPick, p: &Palette) -> AnyElement {
    let selected = completion.selected;
    let soft = c(p.accent_soft);
    let list = format!("{prefix}-choices");
    v_flex()
        .id(SharedString::from(list.clone()))
        .debug_selector(move || list)
        .py_1()
        .rounded(radius::SM)
        .border_1()
        .border_color(c(p.line))
        .bg(c(p.bg))
        .children(completion.choices.iter().enumerate().map(|(i, choice)| {
            let on_pick = on_pick.clone();
            let range = completion.range.clone();
            let emoji = choice.emoji;
            let id = format!("{prefix}-{}", choice.shortcode);
            h_flex()
                .id(SharedString::from(id.clone()))
                .debug_selector(move || id)
                .gap_2()
                .px_2()
                .cursor_pointer()
                .when(i == selected, |el| el.bg(soft))
                .child(emoji)
                .child(format!(":{}:", choice.shortcode))
                .on_click(move |_, window, cx| on_pick(range.clone(), emoji, window, cx))
        }))
        .into_any_element()
}

/// What a key does while emoji may be offered; true when it was used, so it
/// does not reach the input.
pub type OnKey = Rc<dyn Fn(Key, &mut Window, &mut App) -> bool>;

/// Routes the arrow keys, Enter, Tab, and Escape of the field inside `el` to
/// `on_key` first, so they choose among offered emoji instead of reaching
/// the input. Cmd-Enter still reaches the input.
pub fn capture_keys(el: Stateful<Div>, on_key: OnKey) -> Stateful<Div> {
    let key = |key: Key| {
        let on_key = on_key.clone();
        move |window: &mut Window, cx: &mut App| {
            if on_key(key, window, cx) {
                cx.stop_propagation();
            }
        }
    };
    let (up, down, enter, tab, escape) = (
        key(Key::Up),
        key(Key::Down),
        key(Key::Accept),
        key(Key::Accept),
        key(Key::Close),
    );
    el.capture_action(move |_: &MoveUp, window, cx| up(window, cx))
        .capture_action(move |_: &MoveDown, window, cx| down(window, cx))
        .capture_action(move |e: &Enter, window, cx| {
            if !e.secondary {
                enter(window, cx);
            }
        })
        .capture_action(move |_: &IndentInline, window, cx| tab(window, cx))
        .capture_action(move |_: &Escape, window, cx| escape(window, cx))
}
