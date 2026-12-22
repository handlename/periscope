use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, SharedString, Styled, Subscription,
    Window, div, relative, rems,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, Disableable, Sizable, h_flex, v_flex};
use periscope_core::diff::Side;
use periscope_core::emoji::Completion;
use periscope_core::note::Severity;
use periscope_core::pr::PrKey;
use rust_i18n::t;

use crate::app_state::{AppState, SubmitState, UnsentTarget};
use crate::github::ReviewEvent;
use crate::theme::text;
use crate::theme::{c, palette};
use crate::ui::root::{ApproveReview, RequestChanges, SubmitReviewComment, ToggleReviewForm};
use crate::ui::{details, emoji, find, kit, pr_pane, threads};

/// The body and event of a review that carries the PR's drafts.
pub struct ReviewForm {
    state: Entity<AppState>,
    key: PrKey,
    pub body: Entity<TextareaState>,
    /// Whether the summary is shown rendered instead of being edited.
    pub preview: bool,
    /// Holds the keyboard while the summary is previewed: its input is not
    /// drawn then.
    preview_focus: FocusHandle,
    /// The emoji offered for the `:name` being typed in the body.
    pub emoji: Option<Completion>,
    /// Whether a review of this form is being sent, so the form closes once
    /// it is sent.
    sending: bool,
    /// The `<details>` sections in the drafts whose folding was flipped.
    details: details::Toggled,
    /// The verdict the form asks about once more before sending it: one asked
    /// for with its key, or an approval while must points still stand.
    confirm: Option<ReviewEvent>,
    _subscription: Subscription,
}

/// The most of the PR pane's height the form takes. Past it the drafts
/// scroll, while the title, the summary and the buttons stay in view (like
/// Zed's git panel, whose entries scroll above a pinned commit editor).
const MAX_HEIGHT: f32 = 0.6;

/// The most the summary's preview takes before it scrolls: the height the
/// input grows to.
const PREVIEW_MAX_HEIGHT: gpui::Rems = rems(super::GROWN_ROWS as f32 * 1.25);

/// The review of the form was sent; the form is done and closes. A toast
/// says it was sent.
pub struct Submitted;

impl EventEmitter<Submitted> for ReviewForm {}

/// Escape was pressed in the form: it closes, keeping its summary.
pub struct Dismissed;

impl EventEmitter<Dismissed> for ReviewForm {}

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
                        cx.emit(Submitted);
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
        // The summary written before the form last closed unsent.
        if let Some(text) = state.update(cx, |s, _| s.take_unsent(&key, &UnsentTarget::Review)) {
            body.update(cx, |b, cx| b.set_value(text, window, cx));
        }
        let subscription = cx.subscribe(&body, |this, _, event: &InputEvent, cx| {
            match event {
                InputEvent::Change => {
                    this.refresh_emoji(true, cx);
                    cx.notify();
                }
                // The input keeps Cmd-Enter, and says so with this event.
                InputEvent::PressEnter {
                    secondary: true,
                    shift: false,
                } => this.send_or_confirm(cx),
                _ => {}
            }
        });
        Self {
            state,
            key,
            body,
            preview: false,
            preview_focus: cx.focus_handle(),
            emoji: None,
            sending: false,
            details: details::Toggled::new(),
            confirm: None,
            _subscription: subscription,
        }
    }

    fn refresh_emoji(&mut self, changed: bool, cx: &mut Context<Self>) {
        emoji::refresh(&mut self.emoji, self.body.read(cx), changed);
    }

    /// Handles a key of the emoji choices; false when none are offered.
    pub fn emoji_key(
        &mut self,
        key: emoji::Key,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(accepted) = emoji::apply(&mut self.emoji, self.body.read(cx), key) else {
            return false;
        };
        if let Some((range, chosen)) = accepted {
            self.insert_emoji(range, chosen, window, cx);
        }
        cx.notify();
        true
    }

    fn insert_emoji(
        &mut self,
        range: std::ops::Range<usize>,
        chosen: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        emoji::insert(&self.body, range, chosen, window, cx);
        self.refresh_emoji(true, cx);
    }

    pub fn key(&self) -> &PrKey {
        &self.key
    }

    /// Whether the keyboard is in the summary or its preview.
    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.body
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx)
            || self.preview_focus.contains_focused(window, cx)
    }

    /// Switches the summary between writing and the rendered text. The
    /// keyboard stays in the form.
    pub fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preview = !self.preview;
        if self.preview {
            self.emoji = None;
            window.focus(&self.preview_focus, cx);
        } else {
            self.body.update(cx, |b, cx| b.focus(window, cx));
        }
        cx.notify();
    }

    /// The must points of the PR's note that still stand.
    fn open_musts(&self, cx: &App) -> usize {
        self.state
            .read(cx)
            .records
            .get(&self.key)
            .and_then(|r| r.note.as_ref())
            .map_or(0, |n| {
                periscope_core::point_edits::standing(&n.review_points)
                    .filter(|r| r.severity == Severity::Must)
                    .count()
            })
    }

    /// Whether a review can be sent now: none is being sent, and there is a
    /// token to send it with.
    fn can_send(&self, cx: &App) -> bool {
        let state = self.state.read(cx);
        state.has_pat && state.submits.get(&self.key) != Some(&SubmitState::Sending)
    }

    /// Sends the review as `event`. Approving a PR whose note still has must
    /// points first asks to confirm; asking to approve again confirms.
    pub fn submit(&mut self, event: ReviewEvent, cx: &mut Context<Self>) {
        if event == ReviewEvent::Approve && self.confirm != Some(event) && self.open_musts(cx) > 0 {
            self.confirm = Some(event);
            cx.notify();
            return;
        }
        self.send(event, cx);
    }

    /// Asks to confirm `event` before sending it, for its key: a slip cannot
    /// be taken back. Pressing (or holding) the key again keeps asking.
    fn ask(&mut self, event: ReviewEvent, cx: &mut Context<Self>) {
        if self.can_send(cx) {
            self.confirm = Some(event);
            cx.notify();
        }
    }

    /// Cmd-Enter: sends the verdict being confirmed, or else the review as a
    /// comment.
    fn send_or_confirm(&mut self, cx: &mut Context<Self>) {
        if self.can_send(cx) {
            self.send(self.confirm.unwrap_or(ReviewEvent::Comment), cx);
        }
    }

    /// Goes back from confirming a verdict to the form; false when it was
    /// not confirming one.
    fn cancel_confirm(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        self.confirm.take().is_some()
    }

    fn send(&mut self, event: ReviewEvent, cx: &mut Context<Self>) {
        self.confirm = None;
        let body = self.body.read(cx).value().to_string();
        let key = self.key.clone();
        self.sending = true;
        self.state
            .update(cx, |s, cx| s.submit_review(key, event, body, cx));
    }
}

impl Render for ReviewForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let musts = self.open_musts(cx);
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
            code: crate::theme::code_font(cx),
            commits: super::CommitLinks::of(state, &self.key),
            key: &self.key,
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
                let body = |selector: String, text: &str| {
                    threads::body_view(
                        &selector,
                        text,
                        &original,
                        &folding,
                        &|id, text| {
                            find::view(find::Pane::Pr, SharedString::from(id), text)
                                .image_source(crate::images::source)
                                .selectable(true)
                        },
                        p,
                    )
                };
                // Replies follow the comment they answer, each under a label.
                let body = v_flex()
                    .gap_1()
                    .child(body(format!("form-draft-body-{id}"), &d.comment.body))
                    .children(d.replies.iter().map(|r| {
                        v_flex()
                            .debug_selector({
                                let rid = r.id;
                                move || format!("form-draft-reply-{rid}")
                            })
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(text::XS)
                                    .text_color(c(p.muted))
                                    .child(t!("draft.label_reply").to_string()),
                            )
                            .child(body(format!("form-draft-body-{}", r.id), &r.body))
                    }));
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
                        crate::ui::kit::icon_button(
                            SharedString::from(format!("form-remove-draft-{id}")),
                            crate::icons::IconName::Trash,
                            t!("draft.remove").to_string(),
                        )
                        .on_click(move |_, _, cx| {
                            app.update(cx, |s, cx| s.remove_draft(&key, id, cx));
                        }),
                    )
            })
            .collect();
        let preview = self.preview.then(|| {
            kit::block(p)
                .track_focus(&self.preview_focus)
                .key_context("ReviewPreview")
                .flex_shrink(1.)
                .min_h_0()
                .max_h(PREVIEW_MAX_HEIGHT)
                .child(
                    v_flex()
                        .id("review-preview-scroll")
                        .h_auto()
                        .flex_shrink(1.)
                        .min_h_0()
                        .px_3()
                        .py_2()
                        .child(
                            pr_pane::comment_preview(
                                "review-preview-body",
                                &self.body,
                                &[],
                                &folding,
                                p,
                                cx,
                            )
                            .text_color(c(p.fg)),
                        )
                        .overflow_y_scrollbar(),
                )
        });
        let on_mode = {
            let form = cx.entity().downgrade();
            move |window: &mut Window, cx: &mut App| {
                form.update(cx, |this, cx| this.toggle_preview(window, cx))
                    .ok();
            }
        };
        let event_button = |id: &'static str, label: String, event: ReviewEvent| {
            let action: Box<dyn gpui::Action> = match event {
                ReviewEvent::Comment => Box::new(SubmitReviewComment),
                ReviewEvent::Approve => Box::new(ApproveReview),
                ReviewEvent::RequestChanges => Box::new(RequestChanges),
            };
            Button::new(id)
                .small()
                .label(label.clone())
                .tooltip_with_action(label, action.as_ref(), Some("ReviewForm"))
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, _, cx| this.submit(event, cx)))
        };
        let status = match &submit {
            Some(SubmitState::Sending) => Some((t!("review.sending").to_string(), p.muted)),
            Some(SubmitState::Failed(reason)) => Some((
                format!("{}: {reason}", t!("review.failed")),
                p.severity[0].0,
            )),
            // The form closes once sent and a toast says so.
            Some(SubmitState::Sent) => None,
            None if !state.has_pat => Some((t!("list.no_pat").to_string(), p.muted)),
            None => None,
        };
        let on_key: emoji::OnKey = {
            let form = cx.entity().downgrade();
            Rc::new(move |key, window, cx| {
                form.update(cx, |this, cx| {
                    // Escape closes the emoji choices first, then the
                    // confirmation, then the form.
                    this.emoji_key(key, window, cx) || {
                        let close = key == emoji::Key::Close;
                        if close && !this.cancel_confirm(cx) {
                            cx.emit(Dismissed);
                        }
                        close
                    }
                })
                .unwrap_or(false)
            })
        };
        let on_pick: emoji::OnPick = {
            let form = cx.entity().downgrade();
            Rc::new(move |range, chosen, window, cx| {
                form.update(cx, |this, cx| {
                    this.insert_emoji(range, chosen, window, cx);
                    cx.notify();
                })
                .ok();
            })
        };
        let choices = self
            .emoji
            .as_ref()
            .map(|completion| emoji::choices("review-emoji", completion, on_pick, p));
        emoji::capture_keys(
            v_flex()
                .id("review-form")
                .key_context("ReviewForm")
                .debug_selector(|| "review-form".into()),
            on_key,
        )
        // These reach here from their keys, pressed in the form; from the
        // palette and the menu they reach the window instead.
        .on_action(cx.listener(|this, _: &SubmitReviewComment, _, cx| this.send_or_confirm(cx)))
        .on_action(cx.listener(|this, _: &ApproveReview, _, cx| this.ask(ReviewEvent::Approve, cx)))
        .on_action(
            cx.listener(|this, _: &RequestChanges, _, cx| {
                this.ask(ReviewEvent::RequestChanges, cx)
            }),
        )
        // Escape in the preview: the confirmation closes before the form.
        .on_action(cx.listener(|this, _: &ToggleReviewForm, _, cx| {
            if !this.cancel_confirm(cx) {
                cx.propagate();
            }
        }))
        .max_h(relative(MAX_HEIGHT))
        .gap_2()
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(c(p.line))
        .bg(c(p.bg))
        .text_size(text::MD)
        .child(
            h_flex()
                .flex_none()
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
                .flex_none()
                .text_color(c(p.severity[1].0))
                .child(t!("review.outdated", n = outdated).to_string())
        }))
        // The only part that gives way: the drafts shrink and scroll so the
        // rest of the form keeps its height.
        .when(!draft_rows.is_empty(), |el| {
            el.child(
                v_flex()
                    .id("review-drafts")
                    .debug_selector(|| "review-drafts".into())
                    .h_auto()
                    .flex_shrink(1.)
                    .min_h_0()
                    .gap_2()
                    .children(draft_rows)
                    .overflow_y_scrollbar(),
            )
        })
        .child(kit::write_preview("review", "ReviewForm", self.preview, on_mode).flex_none())
        .map(|el| match preview {
            Some(preview) => el.child(preview),
            None => el.child(div().flex_none().child(Textarea::new(&self.body))),
        })
        .when_some(choices, |el, choices| {
            el.child(div().flex_none().child(choices))
        })
        .children(status.map(|(text, color)| div().flex_none().text_color(c(color)).child(text)))
        .when_some(self.confirm, |el, event| {
            let approve = event == ReviewEvent::Approve;
            let question = match event {
                ReviewEvent::Approve if musts > 0 => {
                    crate::counted("review.confirm_approve", musts)
                }
                ReviewEvent::Approve => t!("review.confirm_approve_plain").to_string(),
                _ => t!("review.confirm_request_changes").to_string(),
            };
            let label = match event {
                ReviewEvent::Approve if musts > 0 => t!("review.approve_anyway"),
                ReviewEvent::Approve => t!("review.approve"),
                _ => t!("review.request_changes"),
            };
            el.child(
                h_flex()
                    .debug_selector(|| "review-confirm".into())
                    .flex_none()
                    .flex_wrap()
                    .gap_2()
                    .child(div().text_color(c(p.severity[0].0)).child(question))
                    .child(
                        Button::new("review-confirm-send")
                            .small()
                            .map(|b| if approve { b.success() } else { b.danger() })
                            .outline()
                            .label(label.to_string())
                            .disabled(disabled)
                            .on_click(cx.listener(move |this, _, _, cx| this.send(event, cx))),
                    )
                    .child(
                        Button::new("review-confirm-cancel")
                            .small()
                            .ghost()
                            .label(t!("review.cancel_approve").to_string())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_confirm(cx);
                            })),
                    )
                    .children(
                        super::send_key(window).map(|kbd| {
                            kit::key_hint(p, kbd, t!("review.confirm_hint").to_string())
                        }),
                    ),
            )
        })
        .when(self.confirm.is_none(), |el| {
            el.child(
                h_flex()
                    .debug_selector(|| "review-actions".into())
                    .flex_none()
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
                        .success()
                        .outline(),
                    )
                    .child(
                        event_button(
                            "review-request-changes",
                            t!("review.request_changes").to_string(),
                            ReviewEvent::RequestChanges,
                        )
                        .danger()
                        .outline(),
                    ),
            )
        })
    }
}
