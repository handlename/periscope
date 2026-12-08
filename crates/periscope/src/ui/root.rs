use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyBinding, ParentElement, Render, Styled, Subscription, Window, actions, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::resizable::{h_resizable, resizable_panel};
use gpui_component::{Selectable, Sizable, h_flex, v_flex};
use rust_i18n::t;

use crate::app_state::AppState;
use crate::theme::{c, palette};
use crate::ui::note_pane::NotePane;
use crate::ui::pr_list::{PrListView, grouped};
use crate::ui::pr_pane::{PrPane, PrTab};
use crate::ui::settings_view::SettingsView;

actions!(
    periscope,
    [
        OpenSettings,
        ToggleRightPane,
        SelectPrevPr,
        SelectNextPr,
        Rereview,
        RefreshList,
        ShowDescription,
        ShowDiff,
        ShowComments,
        PrevStep,
        NextStep,
        CloseSettings,
        Quit,
    ]
);

/// The menu bar. Called again when the UI language changes.
pub fn set_menus(cx: &mut gpui::App) {
    use gpui::{Menu, MenuItem};
    cx.set_menus([
        Menu::new("periscope").items([
            MenuItem::action(t!("menu.settings").to_string(), OpenSettings),
            MenuItem::separator(),
            MenuItem::action(t!("menu.quit").to_string(), Quit),
        ]),
        Menu::new(t!("menu.view").to_string()).items([
            MenuItem::action(t!("menu.toggle_pr").to_string(), ToggleRightPane),
            MenuItem::action(t!("pr.description").to_string(), ShowDescription),
            MenuItem::action(t!("pr.diff").to_string(), ShowDiff),
            MenuItem::action(t!("pr.comments").to_string(), ShowComments),
            MenuItem::separator(),
            MenuItem::action(t!("menu.prev_pr").to_string(), SelectPrevPr),
            MenuItem::action(t!("menu.next_pr").to_string(), SelectNextPr),
            MenuItem::separator(),
            MenuItem::action(t!("list.rereview").to_string(), Rereview),
            MenuItem::action(t!("menu.refresh").to_string(), RefreshList),
        ]),
    ]);
}

pub fn bind_keys(cx: &mut gpui::App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-\\", ToggleRightPane, None),
        KeyBinding::new("up", SelectPrevPr, Some("Panes")),
        KeyBinding::new("down", SelectNextPr, Some("Panes")),
        KeyBinding::new("cmd-r", Rereview, None),
        KeyBinding::new("shift-cmd-r", RefreshList, None),
        KeyBinding::new("cmd-1", ShowDescription, None),
        KeyBinding::new("cmd-2", ShowDiff, None),
        KeyBinding::new("cmd-3", ShowComments, None),
        KeyBinding::new("left", PrevStep, Some("Panes")),
        KeyBinding::new("right", NextStep, Some("Panes")),
        KeyBinding::new("escape", CloseSettings, Some("Settings")),
    ]);
}

pub struct RootView {
    pub state: Entity<AppState>,
    pub pr_list: Entity<PrListView>,
    pub note: Entity<NotePane>,
    pub pr_pane: Entity<PrPane>,
    pub settings: Option<Entity<SettingsView>>,
    pub right_open: bool,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl RootView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pr_list = cx.new(|cx| PrListView::new(state.clone(), window, cx));
        let note = cx.new(|cx| NotePane::new(state.clone(), window, cx));
        let pr_pane = cx.new(|cx| PrPane::new(state.clone(), window, cx));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let subscriptions = vec![cx.observe(&state, |_, _, cx| cx.notify())];
        Self {
            state,
            pr_list,
            note,
            pr_pane,
            settings: None,
            right_open: true,
            focus,
            _subscriptions: subscriptions,
        }
    }

    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_none() {
            self.settings = Some(cx.new(|cx| SettingsView::new(self.state.clone(), window, cx)));
            cx.notify();
        }
    }

    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Moves the selection through the PRs in the order the list shows them.
    pub fn select_relative(&mut self, delta: isize, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let order: Vec<_> = grouped(state, "")
            .into_iter()
            .flat_map(|(_, prs)| prs.into_iter().map(|p| p.key.clone()))
            .collect();
        if order.is_empty() {
            return;
        }
        let current = state
            .selected
            .as_ref()
            .and_then(|k| order.iter().position(|o| o == k));
        let next = match current {
            None => 0,
            Some(i) => (i as isize + delta).clamp(0, order.len() as isize - 1) as usize,
        };
        let key = order[next].clone();
        self.state.update(cx, |s, cx| s.select(key, cx));
    }
}

impl Focusable for RootView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let in_settings = self.settings.is_some();
        let toolbar = h_flex()
            .h(px(40.))
            .flex_none()
            .px_3()
            .justify_between()
            .border_b_1()
            .border_color(c(p.line))
            .bg(c(p.surface))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(c(p.muted))
                    .child("periscope"),
            )
            .child(
                h_flex()
                    .gap_1()
                    .when(!in_settings, |el| {
                        el.child(
                            Button::new("toggle-right")
                                .ghost()
                                .small()
                                .selected(self.right_open)
                                .label(if self.right_open {
                                    t!("root.hide_pr").to_string()
                                } else {
                                    t!("root.show_pr").to_string()
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.right_open = !this.right_open;
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        Button::new("open-settings")
                            .ghost()
                            .small()
                            .selected(in_settings)
                            .label(if in_settings {
                                t!("root.close_settings").to_string()
                            } else {
                                t!("root.settings").to_string()
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.settings.is_some() {
                                    this.close_settings(window, cx);
                                } else {
                                    this.open_settings(window, cx);
                                }
                            })),
                    ),
            );
        let body = match &self.settings {
            Some(settings) => div()
                .key_context("Settings")
                .size_full()
                .child(settings.clone())
                .into_any_element(),
            None => h_resizable("panes")
                .child(
                    resizable_panel()
                        .size(px(260.))
                        .size_range(px(200.)..px(420.))
                        .child(
                            div()
                                .debug_selector(|| "pane-list".into())
                                .size_full()
                                .border_r_1()
                                .border_color(c(p.line))
                                .child(self.pr_list.clone()),
                        ),
                )
                .child(
                    resizable_panel().size(px(520.)).child(
                        div()
                            .debug_selector(|| "pane-note".into())
                            .size_full()
                            .child(self.note.clone()),
                    ),
                )
                .child(
                    resizable_panel()
                        .visible(self.right_open)
                        .size(px(600.))
                        .child(
                            div()
                                .debug_selector(|| "pane-pr".into())
                                .size_full()
                                .border_l_1()
                                .border_color(c(p.line))
                                .child(self.pr_pane.clone()),
                        ),
                )
                .into_any_element(),
        };
        v_flex()
            .key_context("Panes")
            .track_focus(&self.focus)
            .size_full()
            .bg(c(p.bg))
            .text_color(c(p.fg))
            .on_action(
                cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &CloseSettings, window, cx| this.close_settings(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleRightPane, _, cx| {
                this.right_open = !this.right_open;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectPrevPr, _, cx| this.select_relative(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNextPr, _, cx| this.select_relative(1, cx)))
            .on_action(cx.listener(|this, _: &RefreshList, _, cx| {
                this.state.update(cx, |s, cx| s.refresh(cx))
            }))
            .on_action(cx.listener(|this, _: &Rereview, _, cx| {
                if let Some(key) = this.state.read(cx).selected.clone() {
                    this.state.update(cx, |s, cx| s.rereview(&key, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ShowDescription, _, cx| {
                this.pr_pane
                    .update(cx, |p, cx| p.set_tab(PrTab::Description, cx))
            }))
            .on_action(cx.listener(|this, _: &ShowDiff, _, cx| {
                this.pr_pane.update(cx, |p, cx| p.set_tab(PrTab::Diff, cx))
            }))
            .on_action(cx.listener(|this, _: &ShowComments, _, cx| {
                this.pr_pane
                    .update(cx, |p, cx| p.set_tab(PrTab::Comments, cx))
            }))
            .on_action(cx.listener(|this, _: &PrevStep, _, cx| {
                this.note.update(cx, |n, cx| n.step_by(-1, cx))
            }))
            .on_action(cx.listener(|this, _: &NextStep, _, cx| {
                this.note.update(cx, |n, cx| n.step_by(1, cx))
            }))
            .child(toolbar)
            .child(div().flex_1().min_h_0().child(body))
    }
}
