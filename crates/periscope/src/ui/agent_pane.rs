//! The agent conversations pane: the questions asked of the selected PR's
//! Claude Code session, and the log of its review session.

use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Textarea;
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, h_flex, v_flex};
use periscope_core::pr::PrKey;
use periscope_core::session_log::{LogEntry, LogKind, parse_log};
use rust_i18n::t;

use crate::app_state::{AppState, ReviewDisplay};
use crate::theme::{Palette, c, palette};
use crate::ui::find::{self, FindBar, FindOp, Findable};
use crate::ui::question::QuestionBox;

pub struct AgentPane {
    state: Entity<AppState>,
    pub question: Entity<QuestionBox>,
    /// The newest session log of the selected PR, reread every second.
    pub log: Vec<LogEntry>,
    /// Whether the whole log is shown rather than its last line.
    pub log_expanded: bool,
    log_for: Option<PrKey>,
    _log_task: Task<()>,
    pub find: FindBar,
    _subscriptions: Vec<Subscription>,
}

impl AgentPane {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let question = cx.new(|cx| QuestionBox::new(state.clone(), window, cx));
        // Another PR's log is read at once rather than at the next tick.
        let find = FindBar::new(find::Pane::Agent, window, cx);
        let find_subscription = find::subscribe(&find.input, window, cx);
        let subscriptions = vec![
            find_subscription,
            cx.observe(&state, |this, state, cx| {
                let selected = state.read(cx).selected.clone();
                if selected != this.log_for {
                    this.log_for = selected;
                    this.log.clear();
                    this._log_task = Self::follow_log(cx);
                }
                cx.notify();
            }),
        ];
        Self {
            log_for: state.read(cx).selected.clone(),
            state,
            question,
            log: Vec::new(),
            log_expanded: false,
            _log_task: Self::follow_log(cx),
            find,
            _subscriptions: subscriptions,
        }
    }

    /// Rereads the newest session log of the selected PR every second, so a
    /// running review can be followed.
    fn follow_log(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(path) = this.update(cx, |this, cx| {
                    let s = this.state.read(cx);
                    s.selected.as_ref().and_then(|k| s.latest_log(k))
                }) else {
                    return;
                };
                let entries = cx
                    .background_spawn(async move {
                        path.and_then(|p| std::fs::read_to_string(p).ok())
                            .map(|text| parse_log(&text))
                            .unwrap_or_default()
                    })
                    .await;
                let updated = this.update(cx, |this, cx| {
                    if this.log != entries {
                        this.log = entries;
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        })
    }

    pub fn set_log_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        self.log_expanded = expanded;
        cx.notify();
    }

    /// The last log line, which expands into the whole log on click.
    fn log_view(&self, p: &Palette, mono: &SharedString, cx: &Context<Self>) -> AnyElement {
        let row = |e: &LogEntry| {
            let secs = e.elapsed_ms / 1000;
            let color = match e.kind {
                LogKind::ToolError | LogKind::Failed => p.severity[0].0,
                LogKind::Tool | LogKind::Info => p.muted,
                LogKind::Text | LogKind::Done => p.fg,
            };
            h_flex()
                .items_start()
                .gap_2()
                .child(
                    div()
                        .flex_shrink_0()
                        .w(px(44.))
                        .font_family(mono.clone())
                        .text_color(c(p.muted))
                        .child(format!("{}:{:02}", secs / 60, secs % 60)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .when(matches!(e.kind, LogKind::Tool), |d| {
                            d.font_family(mono.clone())
                        })
                        .text_color(c(color))
                        .child(e.text.clone()),
                )
        };
        let expanded = self.log_expanded;
        let last = match self.log.last() {
            Some(e) => row(e).into_any_element(),
            None => div()
                .text_color(c(p.muted))
                .child(t!("note.log_empty").to_string())
                .into_any_element(),
        };
        v_flex()
            .id("session-log")
            .debug_selector(|| "session-log".into())
            .w_full()
            .rounded(px(6.))
            .border_1()
            .border_color(c(p.line))
            .bg(c(p.surface))
            .text_size(px(12.))
            .when(expanded, |el| {
                el.child(
                    v_flex()
                        .id("session-log-entries")
                        .debug_selector(|| "session-log-entries".into())
                        .max_h(px(240.))
                        .overflow_y_scrollbar()
                        .p_2()
                        .gap_1()
                        .border_b_1()
                        .border_color(c(p.line))
                        .children(self.log.iter().map(row)),
                )
            })
            .child(
                h_flex()
                    .id("session-log-last")
                    .debug_selector(|| "session-log-last".into())
                    .gap_2()
                    .px_2()
                    .py_1()
                    .cursor_pointer()
                    .hover(|el| el.bg(c(p.bg)))
                    .tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new(if expanded {
                            t!("note.hide_log").to_string()
                        } else {
                            t!("note.show_log").to_string()
                        })
                        .build(window, cx)
                    })
                    .on_click(
                        cx.listener(|this, _, _, cx| this.set_log_expanded(!this.log_expanded, cx)),
                    )
                    .child(
                        Icon::new(if expanded {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronUp
                        })
                        .text_color(c(p.muted)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(last)),
            )
            .into_any_element()
    }
}

impl Findable for AgentPane {
    fn find(&mut self, op: FindOp, window: &mut Window, cx: &mut Context<Self>) {
        self.find.run(op, None, window, cx);
        cx.notify();
    }
}

impl Render for AgentPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scroll = find::begin(find::Pane::Agent, window, cx);
        let body = self.body(&scroll, cx);
        find::flush(cx);
        let bar = self.find.render(palette(cx), find::handler(cx), cx);
        find::frame(bar, body)
    }
}

impl AgentPane {
    fn body(&mut self, scroll: &ScrollHandle, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let state = self.state.read(cx);
        let body = v_flex()
            .id("agent-pane")
            .debug_selector(|| "agent-pane".into())
            .size_full()
            .bg(c(p.bg))
            .child(
                div()
                    .px_4()
                    .pt_4()
                    .pb_2()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(p.muted))
                    .child(t!("agent.title").to_string().to_uppercase()),
            );
        let Some(key) = state.selected.clone() else {
            return body.child(
                div()
                    .px_4()
                    .text_color(c(p.muted))
                    .child(t!("note.no_selection").to_string()),
            );
        };
        let has_log = matches!(
            state.review_display(&key),
            Some(ReviewDisplay::Waiting | ReviewDisplay::Running)
        ) || state.latest_log(&key).is_some();
        let can_ask = state
            .records
            .get(&key)
            .is_some_and(|r| r.reviewed_head_sha.is_some());
        body.child(
            div()
                .id("agent-messages")
                .debug_selector(|| "agent-messages".into())
                .flex_1()
                .min_h_0()
                .px_4()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .vertical_scrollbar(scroll)
                .child(self.question.clone()),
        )
        .child(
            v_flex()
                .id("agent-dock")
                .debug_selector(|| "agent-dock".into())
                .flex_none()
                .gap_2()
                .p_4()
                .pt_2()
                .border_t_1()
                .border_color(c(p.line))
                .when(has_log, |el| el.child(self.log_view(p, &mono, cx)))
                .when(can_ask, |el| el.child(self.question_input(p, cx))),
        )
    }
}

impl AgentPane {
    fn question_input(&self, p: &Palette, cx: &Context<Self>) -> impl IntoElement {
        let question = self.question.clone();
        v_flex()
            .gap_2()
            .child(
                div()
                    .id("question-input")
                    .debug_selector(|| "question-input".into())
                    .child(Textarea::new(&question.read(cx).input).h(px(72.))),
            )
            .child(
                h_flex()
                    .justify_between()
                    .text_size(px(11.5))
                    .text_color(c(p.muted))
                    .child(t!("question.hint").to_string())
                    .child(
                        Button::new("ask")
                            .primary()
                            .small()
                            .label(t!("question.ask").to_string())
                            .on_click(move |_, window, cx| {
                                question.update(cx, |q, cx| q.ask(window, cx))
                            }),
                    ),
            )
    }
}
