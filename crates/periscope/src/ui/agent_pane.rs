//! The agent conversations pane: the questions asked of the selected PR's
//! Claude Code session, with the session logs, and the input to ask more.

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, ScrollHandle, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Textarea;
use gpui_component::scroll::ScrollableElement;
use gpui_component::{Sizable, h_flex, v_flex};
use rust_i18n::t;

use crate::app_state::AppState;
use crate::theme::{Palette, c, palette};
use crate::ui::find::{self, FindBar, FindOp, Findable};
use crate::ui::question::QuestionBox;

pub struct AgentPane {
    state: Entity<AppState>,
    pub question: Entity<QuestionBox>,
    pub find: FindBar,
    _subscriptions: Vec<Subscription>,
}

impl AgentPane {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let question = cx.new(|cx| QuestionBox::new(state.clone(), window, cx));
        let find = FindBar::new(find::Pane::Agent, window, cx);
        let find_subscription = find::subscribe(&find.input, window, cx);
        let subscriptions = vec![
            find_subscription,
            cx.observe(&state, |_, _, cx| cx.notify()),
        ];
        Self {
            state,
            question,
            find,
            _subscriptions: subscriptions,
        }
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
