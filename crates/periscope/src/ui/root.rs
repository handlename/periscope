use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Bounds, Context, DispatchPhase, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyBinding, MouseDownEvent, ParentElement, Pixels, Render, Styled, Subscription,
    Window, actions, canvas, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::resizable::{ResizableState, h_resizable, resizable_panel};
use gpui_component::{Selectable, Sizable, h_flex, v_flex};
use rust_i18n::t;

use crate::app_state::AppState;
use crate::theme::{c, palette};
use crate::ui::agent_pane::AgentPane;
use crate::ui::note_pane::NotePane;
use crate::ui::pr_list::{PrListView, grouped};
use crate::ui::pr_pane::{PrPane, PrTab};
use crate::ui::settings_view::SettingsView;

actions!(
    periscope,
    [
        OpenSettings,
        ToggleRightPane,
        ToggleAgentPane,
        OpenInEditor,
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
            MenuItem::action(t!("menu.toggle_agents").to_string(), ToggleAgentPane),
            MenuItem::action(t!("menu.toggle_pr").to_string(), ToggleRightPane),
            MenuItem::action(t!("pr.description").to_string(), ShowDescription),
            MenuItem::action(t!("pr.diff").to_string(), ShowDiff),
            MenuItem::action(t!("pr.comments").to_string(), ShowComments),
            MenuItem::separator(),
            MenuItem::action(t!("menu.prev_pr").to_string(), SelectPrevPr),
            MenuItem::action(t!("menu.next_pr").to_string(), SelectNextPr),
            MenuItem::separator(),
            MenuItem::action(t!("menu.review").to_string(), Rereview),
            MenuItem::action(t!("menu.open_editor").to_string(), OpenInEditor),
            MenuItem::action(t!("menu.refresh").to_string(), RefreshList),
        ]),
    ]);
}

/// The default width of each pane, left to right; double-clicking a divider
/// restores the pane beside it that is not the note pane.
pub const PANE_WIDTHS: [f32; 4] = [260., 340., 520., 600.];
const NOTE_PANE: usize = 2;
/// How far from a divider a double click still counts as on it: the width of
/// the band that drags it.
const DIVIDER_SLOP: f32 = 5.;

/// The divider within reach of `x`, counted from the left. Panels are
/// `sizes` wide and laid out from `left`.
pub fn divider_at(x: f32, left: f32, sizes: &[f32]) -> Option<usize> {
    let mut edge = left;
    sizes[..sizes.len().saturating_sub(1)].iter().position(|w| {
        edge += w;
        (x - edge).abs() <= DIVIDER_SLOP
    })
}

/// The pane a divider's double click restores, with its default width.
fn reset_target(divider: usize) -> (usize, f32) {
    let pane = if divider < NOTE_PANE {
        divider
    } else {
        divider + 1
    };
    (pane, PANE_WIDTHS[pane])
}

pub fn bind_keys(cx: &mut gpui::App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-\\", ToggleRightPane, None),
        KeyBinding::new("alt-cmd-\\", ToggleAgentPane, None),
        KeyBinding::new("up", SelectPrevPr, Some("Panes")),
        KeyBinding::new("down", SelectNextPr, Some("Panes")),
        KeyBinding::new("cmd-r", Rereview, None),
        KeyBinding::new("cmd-o", OpenInEditor, None),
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
    pub agents: Entity<AgentPane>,
    pub note: Entity<NotePane>,
    pub pr_pane: Entity<PrPane>,
    pub settings: Option<Entity<SettingsView>>,
    pub right_open: bool,
    pub panes: Entity<ResizableState>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl RootView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pr_list = cx.new(|cx| PrListView::new(state.clone(), window, cx));
        let agents = cx.new(|cx| AgentPane::new(state.clone(), window, cx));
        let note = cx.new(|cx| NotePane::new(state.clone(), window, cx));
        let pr_pane = cx.new(|cx| PrPane::new(state.clone(), window, cx));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let subscriptions = vec![cx.observe(&state, |_, _, cx| cx.notify())];
        Self {
            state,
            pr_list,
            agents,
            note,
            pr_pane,
            settings: None,
            right_open: true,
            panes: cx.new(|_| ResizableState::default()),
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

    pub fn toggle_agent_pane(&mut self, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| {
            let mut settings = s.settings.clone();
            settings.agent_pane = !settings.agent_pane;
            s.save_error = s.save_settings(settings, cx).err();
        });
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

/// Listens for double clicks on the dividers. The group draws its own
/// dividers and takes no listeners for them, and a divider's band hides it
/// from the elements behind, so this listens to the window's mouse events.
fn divider_reset(panes: Entity<ResizableState>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble
                    || e.click_count != 2
                    || !bounds.contains(&e.position)
                {
                    return;
                }
                let sizes: Vec<f32> = panes
                    .read(cx)
                    .sizes()
                    .iter()
                    .map(|w| f32::from(*w))
                    .collect();
                let Some(divider) = divider_at(e.position.x.into(), bounds.left().into(), &sizes)
                else {
                    return;
                };
                let (pane, width) = reset_target(divider);
                panes.update(cx, |s, cx| s.resize_panel(pane, px(width), window, cx));
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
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
        let agents_open = self.state.read(cx).settings.agent_pane;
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
                            Button::new("toggle-agents")
                                .ghost()
                                .small()
                                .selected(agents_open)
                                .label(if agents_open {
                                    t!("root.hide_agents").to_string()
                                } else {
                                    t!("root.show_agents").to_string()
                                })
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_agent_pane(cx))),
                        )
                        .child(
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
            None => div()
                .relative()
                .size_full()
                .child(
                    h_resizable("panes")
                        .with_state(&self.panes)
                        .child(
                            resizable_panel()
                                .size(px(PANE_WIDTHS[0]))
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
                            resizable_panel()
                                .visible(agents_open)
                                .size(px(PANE_WIDTHS[1]))
                                .child(
                                    div()
                                        .debug_selector(|| "pane-agents".into())
                                        .size_full()
                                        .border_r_1()
                                        .border_color(c(p.line))
                                        .child(self.agents.clone()),
                                ),
                        )
                        .child(
                            resizable_panel().size(px(PANE_WIDTHS[2])).child(
                                div()
                                    .debug_selector(|| "pane-note".into())
                                    .size_full()
                                    .child(self.note.clone()),
                            ),
                        )
                        .child(
                            resizable_panel()
                                .visible(self.right_open)
                                .size(px(PANE_WIDTHS[3]))
                                .child(
                                    div()
                                        .debug_selector(|| "pane-pr".into())
                                        .size_full()
                                        .border_l_1()
                                        .border_color(c(p.line))
                                        .child(self.pr_pane.clone()),
                                ),
                        ),
                )
                .child(divider_reset(self.panes.clone()))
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
            .on_action(cx.listener(|this, _: &ToggleAgentPane, _, cx| this.toggle_agent_pane(cx)))
            .on_action(cx.listener(|this, _: &SelectPrevPr, _, cx| this.select_relative(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNextPr, _, cx| this.select_relative(1, cx)))
            .on_action(cx.listener(|this, _: &RefreshList, _, cx| {
                this.state.update(cx, |s, cx| s.refresh(cx))
            }))
            .on_action(cx.listener(|this, _: &OpenInEditor, _, cx| {
                if let Some(key) = this.state.read(cx).selected.clone() {
                    this.state.update(cx, |s, cx| s.open_in_editor(&key, cx));
                }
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
