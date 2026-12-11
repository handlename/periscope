use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Task,
    Window, div, px,
};
use gpui_component::input::{InputEvent, TextareaState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, Icon, IconName, h_flex, v_flex};
use periscope_core::code_links::link_locations;
use periscope_core::pr::PrKey;
use periscope_core::record::Question;
use periscope_core::session_log::{LogEntry, LogKind, parse_log};
use rust_i18n::t;

use crate::app_state::{AppState, PrBody, ReviewDisplay};
use crate::theme::{Palette, c, palette};
use crate::ui::find;

/// Whose session a log is: the review's, or a question's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LogOwner {
    Review,
    Question(u64),
}

impl LogOwner {
    /// The end of its log's kind, as the store names the file.
    fn kind(self) -> String {
        match self {
            LogOwner::Review => "-review".into(),
            LogOwner::Question(id) => format!("-ask-{id}"),
        }
    }

    fn selector(self) -> String {
        match self {
            LogOwner::Review => "session-log-review".into(),
            LogOwner::Question(id) => format!("session-log-q{id}"),
        }
    }
}

/// Questions about the selected PR, answered in its Claude Code session,
/// each with the log of the session that answered it.
pub struct QuestionBox {
    state: Entity<AppState>,
    pub input: Entity<TextareaState>,
    asking_for: Option<PrKey>,
    /// The session logs of the selected PR, reread every second.
    pub logs: HashMap<LogOwner, Vec<LogEntry>>,
    /// The logs shown whole rather than as their last line.
    pub log_expanded: HashSet<LogOwner>,
    _log_task: Task<()>,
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
                    // Another PR's logs are read at once rather than at the next tick.
                    this.logs.clear();
                    this.log_expanded.clear();
                    this._log_task = Self::follow_logs(cx);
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
            logs: HashMap::new(),
            log_expanded: HashSet::new(),
            _log_task: Self::follow_logs(cx),
            _subscriptions: subscriptions,
        }
    }

    /// Rereads the selected PR's session logs every second, so running
    /// sessions can be followed.
    // ponytail: every log is read each second; read only running ones if a PR
    // gathers many questions.
    fn follow_logs(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(paths) = this.update(cx, |this, cx| {
                    let s = this.state.read(cx);
                    let Some(key) = s.selected.as_ref() else {
                        return Vec::new();
                    };
                    let questions = s.records.get(key).into_iter().flat_map(|r| &r.questions);
                    std::iter::once(LogOwner::Review)
                        .chain(questions.map(|q| LogOwner::Question(q.id)))
                        .filter_map(|o| Some((o, s.store.latest_log_of(key, &o.kind())?)))
                        .collect()
                }) else {
                    return;
                };
                let logs: HashMap<LogOwner, Vec<LogEntry>> = cx
                    .background_spawn(async move {
                        paths
                            .into_iter()
                            .filter_map(|(o, p)| {
                                Some((o, parse_log(&std::fs::read_to_string(p).ok()?)))
                            })
                            .collect()
                    })
                    .await;
                let updated = this.update(cx, |this, cx| {
                    if this.logs != logs {
                        this.logs = logs;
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

    pub fn toggle_log(&mut self, owner: LogOwner, cx: &mut Context<Self>) {
        if !self.log_expanded.remove(&owner) {
            self.log_expanded.insert(owner);
        }
        cx.notify();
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
        // The question just asked is shown at once, at the end.
        find::scroll_handle(find::Pane::Agent).scroll_to_bottom();
    }
}

impl QuestionBox {
    /// The last log line, which expands into the whole log on click.
    fn log_view(&self, owner: LogOwner, p: &Palette, cx: &Context<Self>) -> AnyElement {
        let mono = cx.theme().mono_font_family.clone();
        let entries = self.logs.get(&owner).map_or(&[][..], Vec::as_slice);
        let selector = owner.selector();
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
        let expanded = self.log_expanded.contains(&owner);
        let last = match entries.last() {
            Some(e) => row(e).into_any_element(),
            None => div()
                .text_color(c(p.muted))
                .child(t!("note.log_empty").to_string())
                .into_any_element(),
        };
        v_flex()
            .id(SharedString::from(selector.clone()))
            .debug_selector({
                let s = selector.clone();
                move || s
            })
            .w_full()
            .rounded(px(6.))
            .border_1()
            .border_color(c(p.line))
            .bg(c(p.surface))
            .text_size(px(12.))
            .child(
                h_flex()
                    .id(SharedString::from(format!("{selector}-last")))
                    .debug_selector({
                        let s = format!("{selector}-last");
                        move || s
                    })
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
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_log(owner, cx)))
                    .child(
                        Icon::new(if expanded {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .text_color(c(p.muted)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(last)),
            )
            .when(expanded, |el| {
                el.child(
                    v_flex()
                        .id(SharedString::from(format!("{selector}-entries")))
                        .debug_selector({
                            let s = format!("{selector}-entries");
                            move || s
                        })
                        .max_h(px(240.))
                        .overflow_y_scrollbar()
                        .p_2()
                        .gap_1()
                        .border_t_1()
                        .border_color(c(p.line))
                        .children(entries.iter().map(row)),
                )
            })
            .into_any_element()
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
        let reviewing = matches!(
            state.review_display(&key),
            Some(ReviewDisplay::Waiting | ReviewDisplay::Running)
        );
        let root = root.when(
            reviewing || self.logs.contains_key(&LogOwner::Review),
            |el| el.child(self.log_view(LogOwner::Review, p, cx)),
        );
        let Some(record) = state.records.get(&key) else {
            return root;
        };
        // Questions resume the review's session; a PR without a note has none.
        if record.reviewed_head_sha.is_none() {
            return root;
        }
        let files = match state.bodies.get(&key) {
            Some(PrBody::Loaded { files, .. }) => files.as_slice(),
            _ => &[],
        };
        let in_diff = |path: &str| files.iter().any(|f| f.filename == path);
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
            let owner = LogOwner::Question(q.id);
            let log = (matches!(status, QuestionStatus::Waiting | QuestionStatus::Running)
                || self.logs.contains_key(&owner))
            .then(|| self.log_view(owner, p, cx));
            items.push(question_view(&key, q, status, log, &in_diff, p).into_any_element());
        }
        root.child(
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(p.muted))
                .child(t!("question.title").to_string().to_uppercase()),
        )
        .children(items)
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
    log: Option<AnyElement>,
    in_diff: &dyn Fn(&str) -> bool,
    p: &Palette,
) -> impl IntoElement {
    let id = format!("question-{}-{}", key.file_stem(), q.id);
    let md = |suffix: &str, text: &str| {
        super::markdown(
            super::find::Pane::Agent,
            format!("question-{}-{}-{suffix}", key.file_stem(), q.id),
            link_locations(text, in_diff),
        )
    };
    let answer = match status {
        QuestionStatus::Answered(answer) => md("answer", &answer).into_any_element(),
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
            // Not the accent tint inline code is drawn on, so code in a
            // question stands out.
            div()
                .bg(c(p.surface))
                .border_1()
                .border_color(c(p.accent).opacity(0.45))
                .rounded(px(6.))
                .px_3()
                .py_2()
                .child(md("text", &q.text)),
        )
        .children(log)
        .child(div().pl_3().child(answer))
}
