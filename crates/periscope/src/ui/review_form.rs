use std::rc::Rc;

use gpui::{
    AppContext, Context, DismissEvent, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, Styled, Window, div,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Textarea, TextareaState};
use gpui_component::{ActiveTheme, Disableable, Sizable, h_flex, v_flex};
use periscope_core::diff::Side;
use periscope_core::pr::PrKey;
use rust_i18n::t;

use crate::app_state::{AppState, SubmitState};
use crate::github::ReviewEvent;
use crate::theme::text;
use crate::theme::{c, palette};
use crate::ui::{details, find, pr_pane, threads};

/// The body and event of a review that carries the PR's drafts.
pub struct ReviewForm {
    state: Entity<AppState>,
    key: PrKey,
    pub body: Entity<TextareaState>,
    /// Whether a review of this form is being sent, so the body is cleared
    /// once it is sent.
    sending: bool,
    /// The `<details>` sections in the drafts whose folding was flipped.
    details: details::Toggled,
}

impl EventEmitter<DismissEvent> for ReviewForm {}

impl ReviewForm {
    pub fn new(
        state: Entity<AppState>,
        key: PrKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        state.update(cx, |s, _| {
            if s.submits.get(&key) != Some(&SubmitState::Sending) {
                s.submits.remove(&key);
            }
        });
        cx.observe_in(&state, window, |this: &mut Self, state, window, cx| {
            if this.sending {
                match state.read(cx).submits.get(&this.key) {
                    Some(SubmitState::Sent) => {
                        this.sending = false;
                        this.body.update(cx, |b, cx| b.set_value("", window, cx));
                    }
                    Some(SubmitState::Failed(_)) => this.sending = false,
                    _ => {}
                }
            }
            cx.notify()
        })
        .detach();
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(4, super::GROWN_ROWS)
                .placeholder(t!("review.body_placeholder").to_string())
        });
        Self {
            state,
            key,
            body,
            sending: false,
            details: details::Toggled::new(),
        }
    }

    pub fn key(&self) -> &PrKey {
        &self.key
    }

    pub fn submit(&mut self, event: ReviewEvent, cx: &mut Context<Self>) {
        let body = self.body.read(cx).value().to_string();
        let key = self.key.clone();
        self.sending = true;
        self.state
            .update(cx, |s, cx| s.submit_review(key, event, body, cx));
    }
}

impl Render for ReviewForm {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let state = self.state.read(cx);
        let drafts = state.drafts.get(&self.key).map_or(0, Vec::len);
        let outdated = state.outdated_drafts(&self.key);
        let submit = state.submits.get(&self.key).cloned();
        let sending = submit == Some(SubmitState::Sending);
        let disabled = sending || !state.has_pat;
        let on_toggle: details::OnToggle = {
            let form = cx.entity().downgrade();
            Rc::new(move |id, cx| {
                form.update(cx, |this, cx| {
                    details::flip(&mut this.details, id);
                    cx.notify();
                })
                .ok();
            })
        };
        let folding = threads::Folding {
            toggled: &self.details,
            on_toggle: &on_toggle,
            mono: cx.theme().mono_font_family.clone(),
        };
        let draft_rows: Vec<_> = state
            .drafts
            .get(&self.key)
            .into_iter()
            .flatten()
            .map(|d| {
                let id = d.id;
                let key = self.key.clone();
                let app = self.state.clone();
                let original = if !d.comment.on_file && d.comment.side == Side::Right {
                    pr_pane::lines_of_new_file(
                        state,
                        &self.key,
                        &d.comment.path,
                        d.comment.start_line.unwrap_or(d.comment.line),
                        d.comment.line,
                    )
                } else {
                    Vec::new()
                };
                let body = threads::body_view(
                    &format!("form-draft-body-{id}"),
                    &d.comment.body,
                    &original,
                    &folding,
                    &|id, text| {
                        find::view(find::Pane::Pr, SharedString::from(id), text)
                            .image_source(crate::images::source)
                            .selectable(true)
                    },
                    p,
                );
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(c(p.muted))
                            .child(if d.comment.on_file {
                                d.comment.path.clone()
                            } else {
                                format!("{}:{}", d.comment.path, d.comment.line)
                            }),
                    )
                    .child(div().flex_1().min_w_0().text_color(c(p.fg)).child(body))
                    .child(
                        Button::new(SharedString::from(format!("form-remove-draft-{id}")))
                            .ghost()
                            .xsmall()
                            .label(t!("draft.remove").to_string())
                            .on_click(move |_, _, cx| {
                                app.update(cx, |s, cx| s.remove_draft(&key, id, cx));
                            }),
                    )
            })
            .collect();
        let event_button = |id: &'static str, label: String, event: ReviewEvent| {
            Button::new(id)
                .small()
                .label(label)
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, _, cx| this.submit(event, cx)))
        };
        let status = match &submit {
            Some(SubmitState::Sending) => Some((t!("review.sending").to_string(), p.muted)),
            Some(SubmitState::Failed(reason)) => Some((
                format!("{}: {reason}", t!("review.failed")),
                p.severity[0].0,
            )),
            Some(SubmitState::Sent) => Some((t!("review.sent").to_string(), p.ok)),
            None if !state.has_pat => Some((t!("list.no_pat").to_string(), p.muted)),
            None => None,
        };
        v_flex()
            .id("review-form")
            .debug_selector(|| "review-form".into())
            .gap_2()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(c(p.line))
            .bg(c(p.bg))
            .text_size(text::MD)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(p.fg))
                            .child(t!("review.title").to_string()),
                    )
                    .child(
                        div()
                            .text_color(c(p.muted))
                            .child(t!("review.drafts", n = drafts).to_string()),
                    ),
            )
            .children((outdated > 0).then(|| {
                div()
                    .text_color(c(p.severity[1].0))
                    .child(t!("review.outdated", n = outdated).to_string())
            }))
            .children(draft_rows)
            .child(Textarea::new(&self.body))
            .children(status.map(|(text, color)| div().text_color(c(color)).child(text)))
            .child(
                h_flex()
                    .gap_2()
                    .child(event_button(
                        "review-comment",
                        t!("review.comment").to_string(),
                        ReviewEvent::Comment,
                    ))
                    .child(
                        event_button(
                            "review-approve",
                            t!("review.approve").to_string(),
                            ReviewEvent::Approve,
                        )
                        .primary(),
                    )
                    .child(event_button(
                        "review-request-changes",
                        t!("review.request_changes").to_string(),
                        ReviewEvent::RequestChanges,
                    ))
                    .child(div().flex_1())
                    .child(
                        Button::new("review-close")
                            .ghost()
                            .small()
                            .label(t!("review.close").to_string())
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                    ),
            )
    }
}
