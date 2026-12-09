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
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, Sizable, h_flex, v_flex};
use periscope_core::session_log::{LogEntry, LogKind, parse_log};
use rust_i18n::t;

use crate::app_state::{AppState, ReviewDisplay};
use crate::theme::{Palette, c, palette};
use crate::ui::find::{self, FindBar, FindOp, Findable};
use crate::ui::question::QuestionBox;

pub struct AgentPane {
    state: Entity<AppState>,
    pub question: Entity<QuestionBox>,
    /// The session log of the selected PR, followed while shown.
    pub log: Option<Vec<LogEntry>>,
    _log_task: Option<Task<()>>,
    pub find: FindBar,
    _subscriptions: Vec<Subscription>,
}

impl AgentPane {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let question = cx.new(|cx| QuestionBox::new(state.clone(), window, cx));
        let find = FindBar::new(find::Pane::Agent, window, cx);
        let subscriptions = vec![
            find::subscribe(&find.input, window, cx),
            cx.observe(&state, |_, _, cx| cx.notify()),
        ];
        Self {
            state,
            question,
            log: None,
            _log_task: None,
            find,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the newest session log of the selected PR and rereads it every
    /// second, so a running review can be followed.
    pub fn set_log_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.log = shown.then(Vec::new);
        self._log_task = shown.then(|| {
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
                        if this.log.as_ref() != Some(&entries) {
                            this.log = Some(entries);
                            cx.notify();
                        }
                    });
                    if updated.is_err() {
                        return;
                    }
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                }
            })
        });
        cx.notify();
    }
    fn log_view(&self, p: &Palette, mono: &SharedString, cx: &Context<Self>) -> AnyElement {
        let toggle = Button::new("session-log-toggle")
            .ghost()
            .xsmall()
            .label(if self.log.is_some() {
                t!("note.hide_log").to_string()
            } else {
                t!("note.show_log").to_string()
            })
            .on_click(cx.listener(|this, _, _, cx| {
                let shown = this.log.is_none();
                this.set_log_shown(shown, cx);
            }));
        let mut view = v_flex()
            .id("session-log")
            .debug_selector(|| "session-log".into())
            .mt_3()
            .items_start()
            .child(toggle);
        let Some(entries) = &self.log else {
            return view.into_any_element();
        };
        let rows = v_flex()
            .w_full()
            .mt_1()
            .p_3()
            .gap_1()
            .rounded(px(6.))
            .border_1()
            .border_color(c(p.line))
            .bg(c(p.surface))
            .text_size(px(12.))
            .when(entries.is_empty(), |el| {
                el.child(
                    div()
                        .text_color(c(p.muted))
                        .child(t!("note.log_empty").to_string()),
                )
            })
            .children(entries.iter().map(|e| {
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
            }));
        view = view.child(rows);
        view.into_any_element()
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
            .p_4()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .vertical_scrollbar(scroll)
            .child(
                div()
                    .mb_2()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(p.muted))
                    .child(t!("agent.title").to_string().to_uppercase()),
            );
        let Some(key) = state.selected.clone() else {
            return body.child(
                div()
                    .text_color(c(p.muted))
                    .child(t!("note.no_selection").to_string()),
            );
        };
        let has_log = matches!(
            state.review_display(&key),
            Some(ReviewDisplay::Waiting | ReviewDisplay::Running)
        ) || state.latest_log(&key).is_some();
        body.when(has_log, |el| el.child(self.log_view(p, &mono, cx)))
            .child(div().mt_4().child(self.question.clone()))
    }
}
