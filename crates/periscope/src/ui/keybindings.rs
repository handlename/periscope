//! The keyboard shortcuts page of Settings, after Zed's keymap editor: every
//! command with its keys, context, and source in one table that can be
//! filtered by text or by pressing keys. A row's keys are changed by
//! recording them; the change is written to keymap.json and bound at once.

use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, ClickEvent, Context, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyBindingContextPredicate, Keystroke, KeystrokeEvent,
    OperatingSystem, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::kbd::Kbd;
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::{Disableable, Selectable, Sizable, h_flex, v_flex};
use rust_i18n::t;

use crate::app_state::AppState;
use crate::icons::IconName;
use crate::keymap::{Binding, COMMANDS, UserKeymap, conflicts, normalize_context, normalize_keys};
use crate::theme::{Palette, alpha, c, palette, text};
use crate::ui::kit::{self, Tone};

/// The widths of the table's columns, besides the command's, which takes
/// the rest.
const MARK_WIDTH: f32 = 16.;
const KEYS_WIDTH: f32 = 150.;
const SOURCE_WIDTH: f32 = 64.;
const ACTIONS_WIDTH: f32 = 96.;
/// The hover group of a table row, which shows the row's actions.
const ROW_GROUP: &str = "keys-row";
/// The width of a label in the edit panel.
const FIELD_LABEL_WIDTH: f32 = 96.;
/// Two strokes recorded within this time make a sequence such as `cmd-k cmd-o`.
const CHORD_GAP: Duration = Duration::from_millis(1200);

/// Which rows the table shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    All,
    Customized,
    Conflicts,
}

/// A command and one of its bindings, or the command alone when nothing
/// runs it.
#[derive(Clone, Debug)]
struct Row {
    command: String,
    label: String,
    binding: Option<Binding>,
    conflict: bool,
    customized: bool,
}

impl Row {
    fn id(&self) -> String {
        match &self.binding {
            Some(b) => format!(
                "{}@{}@{}",
                self.command,
                b.context.as_deref().unwrap_or(""),
                normalize_keys(&b.keys)
            ),
            None => self.command.clone(),
        }
    }
}

/// A binding being written: the command, the binding it replaces (none when
/// adding), and the keys and context so far.
struct Edit {
    row: String,
    command: String,
    old: Option<(Option<String>, String)>,
    keys: Vec<String>,
    last_stroke: Option<Instant>,
    recording: bool,
    context: Entity<InputState>,
    error: Option<String>,
}

pub struct KeybindingsView {
    state: Entity<AppState>,
    /// keymap.json, or why it could not be read (editing is off then).
    user: Result<UserKeymap, String>,
    filter: Entity<InputState>,
    show: Show,
    /// Keys pressed to search by, while that search is on.
    key_search: Option<Vec<String>>,
    edit: Option<Edit>,
    /// Holds the keyboard while keys are recorded, so no text field takes them.
    recorder: FocusHandle,
    message: Option<(bool, String)>,
    _subscriptions: Vec<Subscription>,
}

/// The name of a command as the palette shows it.
pub fn command_label(id: &str) -> String {
    let key = match id {
        "periscope.app.quit" => "cmd.quit",
        "periscope.app.hide" => "cmd.hide",
        "periscope.app.hideOthers" => "cmd.hide_others",
        "periscope.app.showAll" => "cmd.show_all",
        "periscope.app.openHelp" => "cmd.open_help",
        "periscope.window.minimize" => "cmd.minimize",
        "periscope.window.zoom" => "cmd.zoom",
        "periscope.view.showCommands" => "cmd.show_commands",
        "periscope.settings.close" => "cmd.close_settings",
        "periscope.diagram.zoomIn" => "cmd.diagram_zoom_in",
        "periscope.diagram.zoomOut" => "cmd.diagram_zoom_out",
        "periscope.diagram.actualSize" => "cmd.diagram_actual_size",
        "periscope.diagram.fit" => "cmd.diagram_fit",
        "periscope.diagram.close" => "cmd.diagram_close",
        _ => {
            return crate::ui::palette::commands()
                .into_iter()
                .find(|(_, action)| crate::keymap::command_id(action.name()) == Some(id))
                .map(|(label, _)| label)
                .unwrap_or_else(|| id.to_string());
        }
    };
    t!(key).to_string()
}

/// `stroke` as gpui reads it, for showing with `Kbd`.
fn keystroke(stroke: &str) -> Option<Keystroke> {
    Keystroke::parse_with_os(stroke, OperatingSystem::Mac).ok()
}

/// What a row's context menu copies, as (menu label, text): the command's
/// name, its ID, and its keys in keymap.json's spelling when it has any.
fn copy_texts(row: &Row) -> Vec<(String, String)> {
    let mut texts = vec![
        (t!("keys.copy_name").to_string(), row.label.clone()),
        (t!("keys.copy_id").to_string(), row.command.clone()),
    ];
    if let Some(b) = &row.binding {
        texts.push((t!("keys.copy_keys").to_string(), normalize_keys(&b.keys)));
    }
    texts
}

/// A row's right-click menu, after Zed's keymap editor: one item per text
/// the row can copy.
fn copy_menu(menu: PopupMenu, row: &Row) -> PopupMenu {
    copy_texts(row)
        .into_iter()
        .fold(menu, |menu, (label, text)| {
            menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()))
            }))
        })
}

fn keys_chips(keys: &str) -> gpui::Div {
    h_flex().gap_1().children(
        keys.split_whitespace()
            .filter_map(keystroke)
            .map(|k| Kbd::new(k).into_any_element()),
    )
}

impl KeybindingsView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = state.read(cx).store.load_keymap();
        let user = match text {
            Ok(text) => UserKeymap::parse(text.as_deref()),
            Err(e) => Err(e.to_string()),
        };
        let filter =
            cx.new(|cx| InputState::new(window, cx).placeholder(t!("keys.filter_placeholder")));
        let mut subscriptions = vec![cx.subscribe_in(&filter, window, |_, _, event, _, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        })];
        let view = cx.entity().downgrade();
        subscriptions.push(cx.intercept_keystrokes(move |event, window, cx| {
            let _ = view.update(cx, |v, cx| v.intercept(event, window, cx));
        }));
        Self {
            state,
            user,
            filter,
            show: Show::All,
            key_search: None,
            edit: None,
            recorder: cx.focus_handle(),
            message: None,
            _subscriptions: subscriptions,
        }
    }

    fn recording(&self) -> bool {
        self.key_search.is_some() || self.edit.as_ref().is_some_and(|e| e.recording)
    }

    /// Takes the keys pressed while recording, before any binding sees them.
    fn intercept(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.recording() || !self.recorder.is_focused(window) {
            return;
        }
        let stroke = &event.keystroke;
        if stroke.is_modifier_key() {
            return;
        }
        cx.stop_propagation();
        let escape = stroke.key == "escape" && !stroke.modifiers.modified();
        let spelled = Keystroke {
            key_char: None,
            ..stroke.clone()
        }
        .unparse(OperatingSystem::Mac);
        if let Some(search) = &mut self.key_search {
            if escape {
                self.key_search = None;
            } else {
                search.push(spelled);
                if search.len() > 2 {
                    search.remove(0);
                }
            }
        } else if let Some(edit) = &mut self.edit {
            if escape {
                edit.recording = false;
            } else {
                let now = Instant::now();
                let chord = edit.keys.len() == 1
                    && edit
                        .last_stroke
                        .is_some_and(|at| now.duration_since(at) < CHORD_GAP);
                if !chord {
                    edit.keys.clear();
                }
                edit.keys.push(spelled);
                edit.last_stroke = Some(now);
                edit.error = None;
            }
        }
        cx.notify();
    }

    fn rows(&self) -> Vec<Row> {
        let empty = UserKeymap::default();
        let user = self.user.as_ref().unwrap_or(&empty);
        let bindings = user.bindings();
        let mut conflicted = vec![false; bindings.len()];
        for (i, j) in conflicts(&bindings) {
            conflicted[i] = true;
            conflicted[j] = true;
        }
        let mut rows: Vec<Row> = bindings
            .iter()
            .zip(conflicted)
            .map(|(b, conflict)| Row {
                command: b.command().to_string(),
                label: command_label(b.command()),
                binding: Some(b.clone()),
                conflict,
                customized: b.user || user.is_customized(b.command()),
            })
            .collect();
        for (id, _) in COMMANDS {
            if !rows.iter().any(|r| r.command == *id) {
                rows.push(Row {
                    command: id.to_string(),
                    label: command_label(id),
                    binding: None,
                    conflict: false,
                    customized: user.is_customized(id),
                });
            }
        }
        rows.sort_by(|a, b| {
            a.label.cmp(&b.label).then_with(|| {
                let keys = |r: &Row| r.binding.as_ref().map(|b| normalize_keys(&b.keys));
                keys(a).cmp(&keys(b))
            })
        });
        rows
    }

    fn shown(&self, rows: Vec<Row>, cx: &Context<Self>) -> Vec<Row> {
        let rows: Vec<Row> = rows
            .into_iter()
            .filter(|r| match self.show {
                Show::All => true,
                Show::Customized => r.customized,
                Show::Conflicts => r.conflict,
            })
            .filter(|r| match &self.key_search {
                Some(keys) if !keys.is_empty() => r.binding.as_ref().is_some_and(|b| {
                    let mine = normalize_keys(&b.keys);
                    let wanted = keys.join(" ");
                    mine == wanted || mine.starts_with(&format!("{wanted} "))
                }),
                _ => true,
            })
            .collect();
        let query = self.filter.read(cx).value().trim().to_string();
        if query.is_empty() {
            return rows;
        }
        let texts: Vec<[String; 3]> = rows
            .iter()
            .map(|r| {
                [
                    r.label.clone(),
                    r.command.clone(),
                    r.binding
                        .as_ref()
                        .and_then(|b| b.context.clone())
                        .unwrap_or_default(),
                ]
            })
            .collect();
        let order =
            crate::ui::palette::rank(&query, texts.iter().map(|t| t.iter().map(String::as_str)));
        order.into_iter().map(|i| rows[i].clone()).collect()
    }

    fn start_edit(&mut self, row: &Row, add: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (context, old, keys) = match (&row.binding, add) {
            (Some(b), false) => (
                b.context.clone(),
                Some((b.context.clone(), b.keys.clone())),
                b.keys.split_whitespace().map(normalize_keys).collect(),
            ),
            (Some(b), true) => (b.context.clone(), None, Vec::new()),
            (None, _) => (None, None, Vec::new()),
        };
        let context = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(context.unwrap_or_default())
                .placeholder(t!("keys.context_placeholder"))
        });
        self.key_search = None;
        self.edit = Some(Edit {
            row: row.id(),
            command: row.command.clone(),
            old,
            keys,
            last_stroke: None,
            recording: true,
            context,
            error: None,
        });
        window.focus(&self.recorder, cx);
        cx.notify();
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.edit else { return };
        if edit.keys.is_empty() {
            edit.error = Some(t!("keys.no_keys").to_string());
            cx.notify();
            return;
        }
        let context = normalize_context(Some(&edit.context.read(cx).value()));
        if let Some(context) = &context
            && let Err(e) = KeyBindingContextPredicate::parse(context)
        {
            edit.error = Some(t!("keys.bad_context", reason = e).to_string());
            cx.notify();
            return;
        }
        let keys = edit.keys.join(" ");
        let command = edit.command.clone();
        let old = edit.old.clone();
        self.change(window, cx, |user| {
            user.set(
                old.as_ref().map(|(c, k)| (c, k.as_str())),
                context,
                &keys,
                &command,
            )
        });
    }

    /// Applies `f` to keymap.json, writes it, and binds the result.
    fn change(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut UserKeymap),
    ) {
        let Ok(user) = &mut self.user else { return };
        f(user);
        let text = user.to_json();
        let saved = self.state.read(cx).store.save_keymap(&text);
        self.message = Some(match saved {
            Err(e) => (false, e.to_string()),
            Ok(()) => {
                let errors = crate::keymap::reload(Some(&text), cx);
                crate::ui::root::set_menus(cx);
                self.state.update(cx, |s, cx| {
                    s.keymap_errors = errors;
                    cx.notify();
                });
                (true, t!("keys.saved").to_string())
            }
        });
        self.edit = None;
        cx.notify();
    }

    fn open_file(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let path = state.store.keymap_path();
        if !path.exists()
            && let Err(e) = state.store.save_keymap("[]\n")
        {
            self.message = Some((false, e.to_string()));
            cx.notify();
            return;
        }
        let dir = path.parent().map(|d| d.to_path_buf()).unwrap_or_default();
        let opened = crate::app_state::launch_editor(
            &state.settings.editor,
            &dir,
            Some((&path, 1)),
            &state.tools.path,
        );
        if let Err(e) = opened {
            self.message = Some((false, e));
            cx.notify();
        }
    }

    fn toolbar(&self, p: &Palette, rows: &[Row], cx: &mut Context<Self>) -> impl IntoElement {
        let customized = rows.iter().filter(|r| r.customized).count();
        let conflicted = rows.iter().filter(|r| r.conflict).count();
        let segment = |show: Show, id: &'static str, label: String| {
            Button::new(id)
                .small()
                .outline()
                .selected(self.show == show)
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.show = show;
                    cx.notify();
                }))
        };
        let searching_keys = self.key_search.is_some();
        let key_search = match &self.key_search {
            Some(keys) if !keys.is_empty() => keys_chips(&keys.join(" ")).into_any_element(),
            Some(_) => div()
                .text_size(text::SM)
                .text_color(c(p.accent))
                .child(t!("keys.search_keys_recording").to_string())
                .into_any_element(),
            None => div().into_any_element(),
        };
        h_flex()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.filter).small().cleanable(true)),
            )
            .child(key_search)
            .child(
                div().debug_selector(|| "keys-search-by-keys".into()).child(
                    Button::new("keys-search-by-keys")
                        .small()
                        .outline()
                        .selected(searching_keys)
                        .icon(IconName::Keyboard)
                        .tooltip(t!("keys.search_keys").to_string())
                        .on_click(cx.listener(|this, _, window, cx| {
                            if this.key_search.take().is_none() {
                                this.edit = None;
                                this.key_search = Some(Vec::new());
                                window.focus(&this.recorder, cx);
                            }
                            cx.notify();
                        })),
                ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(segment(
                        Show::All,
                        "keys-show-all",
                        t!("keys.all").to_string(),
                    ))
                    .child(segment(
                        Show::Customized,
                        "keys-show-customized",
                        format!("{} {customized}", t!("keys.customized")),
                    ))
                    .child(
                        div()
                            .debug_selector(|| "keys-show-conflicts".into())
                            .child(segment(
                                Show::Conflicts,
                                "keys-show-conflicts",
                                format!("{} {conflicted}", t!("keys.conflicts")),
                            )),
                    ),
            )
            .child(
                Button::new("keys-open-file")
                    .small()
                    .ghost()
                    .label(t!("keys.open_file").to_string())
                    .on_click(cx.listener(|this, _, _, cx| this.open_file(cx))),
            )
    }

    fn header(&self, p: &Palette) -> impl IntoElement {
        let cell = |w: f32, label: String| kit::section_heading(p, label).w(px(w)).flex_none();
        h_flex()
            .gap_3()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(c(p.line))
            .child(div().w(px(MARK_WIDTH)).flex_none())
            .child(
                kit::section_heading(
                    p,
                    format!(
                        "{} · ID · {}",
                        t!("keys.col_command"),
                        t!("keys.col_context")
                    ),
                )
                .flex_1(),
            )
            .child(cell(KEYS_WIDTH, t!("keys.col_keys").to_string()))
            .child(cell(SOURCE_WIDTH, t!("keys.col_source").to_string()))
            .child(div().w(px(ACTIONS_WIDTH)).flex_none())
    }

    fn row(
        &self,
        p: &Palette,
        row: &Row,
        editable: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id = row.id();
        let editing = self.edit.as_ref().is_some_and(|e| e.row == id);
        let mono = crate::theme::mono_family();
        let icon_button = |name: &str, icon: IconName, tip: String| {
            Button::new(SharedString::from(format!("keys-{name}-{id}")))
                .ghost()
                .xsmall()
                .icon(icon)
                .tooltip(tip)
                .disabled(!editable)
        };
        let edit_row = row.clone();
        let add_row = row.clone();
        let click_row = row.clone();
        let actions =
            h_flex()
                .w(px(ACTIONS_WIDTH))
                .flex_none()
                .justify_end()
                .when(!editing, |el| {
                    el.opacity(0.).group_hover(ROW_GROUP, |s| s.opacity(1.))
                })
                .gap_0p5()
                .child(
                    icon_button("edit", IconName::Pencil, t!("keys.edit").to_string()).on_click(
                        cx.listener(move |this, _, window, cx| {
                            let add = edit_row.binding.is_none();
                            this.start_edit(&edit_row, add, window, cx)
                        }),
                    ),
                )
                .when(row.binding.is_some(), |el| {
                    let remove = row.binding.clone();
                    el.child(
                        icon_button("add", IconName::Plus, t!("keys.add").to_string()).on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.start_edit(&add_row, true, window, cx)
                            }),
                        ),
                    )
                    .child(
                        icon_button("remove", IconName::Trash, t!("keys.remove").to_string())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(b) = &remove {
                                    let (context, keys) = (b.context.clone(), b.keys.clone());
                                    this.change(window, cx, |u| u.remove(&context, &keys));
                                }
                            })),
                    )
                })
                .when(row.customized, |el| {
                    let command = row.command.clone();
                    el.child(
                        icon_button("reset", IconName::Undo2, t!("keys.reset").to_string())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let command = command.clone();
                                this.change(window, cx, |u| u.reset(&command));
                            })),
                    )
                });
        let keys = match &row.binding {
            Some(b) => keys_chips(&b.keys),
            None => div().text_color(c(p.muted)).child("—"),
        };
        let context = row.binding.as_ref().and_then(|b| b.context.clone());
        let source = match &row.binding {
            Some(b) if b.user => kit::badge(p, Tone::Accent, t!("keys.source_user").to_string()),
            _ => div(),
        };
        let selector = format!("keys-row-{id}");
        let menu_row = row.clone();
        h_flex()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector.clone())
            .group(ROW_GROUP)
            .gap_3()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(c(p.line))
            .when(row.conflict, |el| {
                el.bg(c(p.severity[0].1).opacity(alpha::SETTLED))
            })
            .when(editing, |el| el.bg(c(p.surface)))
            .when(!row.conflict, |el| el.hover(|el| el.bg(c(p.surface))))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if editable && event.click_count() >= 2 {
                    let add = click_row.binding.is_none();
                    this.start_edit(&click_row, add, window, cx);
                }
            }))
            .child(
                div()
                    .id(SharedString::from(format!("keys-conflict-{id}")))
                    .w(px(MARK_WIDTH))
                    .flex_none()
                    .when(row.conflict, |el| {
                        el.text_color(c(p.severity[0].0))
                            .child(gpui_component::Icon::new(IconName::TriangleAlert).xsmall())
                            .tooltip(|window, cx| {
                                gpui_component::tooltip::Tooltip::new(
                                    t!("keys.conflict").to_string(),
                                )
                                .build(window, cx)
                            })
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(row.label.clone()))
                    .child(
                        div()
                            .truncate()
                            .text_size(text::XS)
                            .text_color(c(p.muted))
                            .when_some(mono, |el, f| el.font_family(f))
                            .child(match context {
                                Some(context) => format!("{} · {context}", row.command),
                                None => row.command.clone(),
                            }),
                    ),
            )
            .child(div().w(px(KEYS_WIDTH)).flex_none().child(keys))
            .child(div().w(px(SOURCE_WIDTH)).flex_none().child(source))
            .child(actions)
            .context_menu(move |menu, _, _| copy_menu(menu, &menu_row))
    }

    /// The panel under a row being edited: the recorder, the context, what
    /// else the keys run, and Save.
    fn edit_panel(
        &self,
        p: &Palette,
        rows: &[Row],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let edit = self.edit.as_ref().expect("an edit");
        let field = |label: String| {
            div()
                .w(px(FIELD_LABEL_WIDTH))
                .flex_none()
                .text_size(text::SM)
                .text_color(c(p.muted))
                .child(label)
        };
        let recording = edit.recording && self.recorder.is_focused(window);
        let recorder = h_flex()
            .id("keys-recorder")
            .debug_selector(|| "keys-recorder".into())
            .flex_1()
            .min_w_0()
            .h(px(28.))
            .px_2()
            .gap_2()
            .rounded(crate::theme::radius::MD)
            .border_1()
            .border_color(c(if recording { p.accent } else { p.line }))
            .bg(c(p.bg))
            .cursor_pointer()
            .when(recording, |el| {
                el.child(div().size_2().rounded_full().bg(c(p.severity[0].0)))
            })
            .child(keys_chips(&edit.keys.join(" ")))
            .child(
                div()
                    .text_size(text::SM)
                    .text_color(c(p.muted))
                    .child(if recording {
                        t!("keys.recording").to_string()
                    } else if edit.keys.is_empty() {
                        t!("keys.record_placeholder").to_string()
                    } else {
                        String::new()
                    }),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                if let Some(edit) = &mut this.edit {
                    edit.recording = true;
                    edit.last_stroke = None;
                }
                window.focus(&this.recorder, cx);
                cx.notify();
            }));
        // What else the recorded keys run.
        let keys = edit.keys.join(" ");
        let context = normalize_context(Some(&edit.context.read(cx).value()));
        let notes: Vec<String> = if keys.is_empty() {
            Vec::new()
        } else {
            rows.iter()
                .filter_map(|r| {
                    let b = r.binding.as_ref()?;
                    if normalize_keys(&b.keys) != keys
                        || edit
                            .old
                            .as_ref()
                            .is_some_and(|(c, k)| *c == b.context && normalize_keys(k) == keys)
                    {
                        return None;
                    }
                    Some(if b.context == context {
                        t!("keys.replaces", command = r.label).to_string()
                    } else {
                        let where_ = b
                            .context
                            .clone()
                            .unwrap_or_else(|| t!("keys.everywhere").to_string());
                        t!("keys.also_bound", command = r.label, context = where_).to_string()
                    })
                })
                .collect()
        };
        kit::block(p)
            .debug_selector(|| "keys-edit".into())
            .mx_3()
            .my_2()
            .p_3()
            .gap_2()
            .bg(c(p.surface))
            .child(
                h_flex()
                    .gap_3()
                    .child(field(t!("keys.label_keys").to_string()))
                    .child(recorder)
                    .child(
                        Button::new("keys-clear")
                            .small()
                            .outline()
                            .label(t!("keys.clear").to_string())
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(edit) = &mut this.edit {
                                    edit.keys.clear();
                                    edit.recording = true;
                                    edit.last_stroke = None;
                                }
                                window.focus(&this.recorder, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(field(t!("keys.label_context").to_string()))
                    .child(div().flex_1().child(Input::new(&edit.context).small())),
            )
            .children(notes.into_iter().map(|n| {
                h_flex()
                    .gap_1()
                    .pl(px(FIELD_LABEL_WIDTH))
                    .ml_3()
                    .text_size(text::SM)
                    .text_color(c(p.severity[1].0))
                    .child(gpui_component::Icon::new(IconName::CircleAlert).xsmall())
                    .child(n)
            }))
            .children(edit.error.clone().map(|e| kit::error_line(p, e)))
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("keys-cancel")
                            .small()
                            .outline()
                            .label(t!("keys.cancel").to_string())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.edit = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        div().debug_selector(|| "keys-save".into()).child(
                            Button::new("keys-save")
                                .small()
                                .primary()
                                .label(t!("keys.save").to_string())
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.save_edit(window, cx)),
                                ),
                        ),
                    ),
            )
    }
}

impl Focusable for KeybindingsView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.recorder.clone()
    }
}

impl Render for KeybindingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let editable = self.user.is_ok();
        let all = self.rows();
        let shown = self.shown(all.clone(), cx);
        let mut table = v_flex()
            .debug_selector(|| "keys-table".into())
            .border_1()
            .border_color(c(p.line))
            .rounded(crate::theme::radius::MD)
            .overflow_hidden()
            .child(self.header(p));
        if shown.is_empty() {
            table = table.child(
                div()
                    .p_3()
                    .child(kit::hint(p, t!("keys.no_match").to_string())),
            );
        }
        for row in &shown {
            table = table.child(self.row(p, row, editable, cx));
            if self.edit.as_ref().is_some_and(|e| e.row == row.id()) {
                table = table.child(self.edit_panel(p, &all, window, cx));
            }
        }
        v_flex()
            .id("keys-view")
            .debug_selector(|| "keys-view".into())
            .track_focus(&self.recorder)
            .gap_3()
            .child(self.toolbar(p, &all, cx))
            .when_some(self.user.as_ref().err(), |el, e| {
                el.child(kit::error_line(
                    p,
                    t!("keys.unreadable", reason = e).to_string(),
                ))
            })
            .when_some(self.message.clone(), |el, (ok, m)| {
                el.child(
                    div()
                        .text_size(text::SM)
                        .font_weight(FontWeight::NORMAL)
                        .text_color(c(if ok { p.ok } else { p.severity[0].0 }))
                        .child(m),
                )
            })
            .child(table)
    }
}

#[cfg(test)]
impl KeybindingsView {
    /// Starts changing the first binding of `command`.
    pub fn edit_for_test(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        let row = self
            .rows()
            .into_iter()
            .find(|r| r.command == command)
            .expect("a row");
        let add = row.binding.is_none();
        self.start_edit(&row, add, window, cx);
    }

    pub fn reset_for_test(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        let command = command.to_string();
        self.change(window, cx, |u| u.reset(&command));
    }

    pub fn filter_for_test(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.filter
            .update(cx, |s, cx| s.set_value(query.to_string(), window, cx));
        cx.notify();
    }
}
