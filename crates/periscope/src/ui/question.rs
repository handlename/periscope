use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use gpui_component::text::TextView;
use gpui_component::{Sizable, h_flex, v_flex};
use periscope_core::pr::PrKey;
use periscope_core::record::Question;
use rust_i18n::t;

use crate::app_state::AppState;
use crate::theme::{Palette, c, palette};

/// Questions about the selected PR, answered in its Claude Code session.
pub struct QuestionBox {
    state: Entity<AppState>,
    pub input: Entity<TextareaState>,
    asking_for: Option<PrKey>,
    _subscriptions: Vec<Subscription>,
}

impl QuestionBox {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(3)
                .placeholder(t!("question.placeholder").to_string())
        });
        let subscriptions = vec![
            // A half-written question belongs to the PR it was written for.
            cx.observe_in(&state, window, |this, state, window, cx| {
                let selected = state.read(cx).selected.clone();
                if selected != this.asking_for {
                    this.asking_for = selected;
                    this.input.update(cx, |s, cx| s.set_value("", window, cx));
                }
                cx.notify();
            }),
            cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter {
                    secondary: true, ..
                } = ev
                {
                    this.ask(window, cx);
                }
            }),
        ];
        Self {
            state,
            input,
            asking_for: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().trim().to_string();
        let Some(key) = self.state.read(cx).selected.clone() else {
            return;
        };
        if text.is_empty() {
            return;
        }
        self.state.update(cx, |s, cx| s.ask(key, text, cx));
        self.input.update(cx, |s, cx| s.set_value("", window, cx));
    }
}

impl Render for QuestionBox {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let state = self.state.read(cx);
        let root = v_flex().id("questions").gap_2();
        let Some(key) = state.selected.clone() else {
            return root;
        };
        let Some(record) = state.records.get(&key) else {
            return root;
        };
        // Questions resume the review's session; a PR without a note has none.
        if record.reviewed_head_sha.is_none() {
            return root;
        }
        let mut prev_head: Option<&str> = None;
        let mut items: Vec<AnyElement> = Vec::new();
        for q in &record.questions {
            let head = q.head_sha.as_deref();
            if head != prev_head
                && let Some(h) = head
            {
                items.push(
                    div()
                        .mt_2()
                        .pb_1()
                        .border_b_1()
                        .border_color(c(p.line))
                        .text_size(px(11.5))
                        .text_color(c(p.muted))
                        .child(t!("question.since", head = &h[..h.len().min(7)]).to_string())
                        .into_any_element(),
                );
            }
            prev_head = head;
            let status = question_status(state, &key, q);
            items.push(question_view(&key, q, status, p).into_any_element());
        }
        root.child(
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(p.muted))
                .child(t!("question.title").to_string().to_uppercase()),
        )
        .children(items)
        .child(
            div()
                .id("question-input")
                .debug_selector(|| "question-input".into())
                .child(Textarea::new(&self.input).h(px(72.))),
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
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx))),
                ),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestionStatus {
    Waiting,
    Running,
    Failed(String),
    Answered(String),
}

pub fn question_status(state: &AppState, key: &PrKey, q: &Question) -> QuestionStatus {
    match (&q.answer, &q.error) {
        (Some(a), _) => QuestionStatus::Answered(a.clone()),
        (None, Some(e)) => QuestionStatus::Failed(e.clone()),
        _ if state.queue.is_ask_running(key, q.id) => QuestionStatus::Running,
        _ => QuestionStatus::Waiting,
    }
}

fn question_view(
    key: &PrKey,
    q: &Question,
    status: QuestionStatus,
    p: &Palette,
) -> impl IntoElement {
    let id = format!("question-{}-{}", key.file_stem(), q.id);
    let answer = match status {
        QuestionStatus::Answered(md) => {
            TextView::markdown(SharedString::from(format!("{id}-answer")), md)
                .selectable(true)
                .into_any_element()
        }
        QuestionStatus::Failed(reason) => div()
            .text_color(c(p.severity[0].0))
            .child(format!("{}: {reason}", t!("job.failed")))
            .into_any_element(),
        QuestionStatus::Running => div()
            .text_color(c(p.muted))
            .child(t!("job.running").to_string())
            .into_any_element(),
        QuestionStatus::Waiting => div()
            .text_color(c(p.muted))
            .child(t!("job.waiting").to_string())
            .into_any_element(),
    };
    v_flex()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .gap_1()
        .child(
            div()
                .bg(c(p.accent_soft))
                .rounded(px(6.))
                .px_3()
                .py_2()
                .child(q.text.clone()),
        )
        .child(div().pl_3().child(answer))
}
