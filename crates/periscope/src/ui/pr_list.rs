use gpui::AppContext;
use gpui::{
    App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, Disableable, Sizable, h_flex, v_flex};
use periscope_core::note::Severity;
use periscope_core::pr::{Age, CiState, PrKey, PrSummary, ReviewerState, age};
use rust_i18n::t;
use std::time::SystemTime;

use crate::app_state::{AppState, ReviewDisplay};
use crate::theme::{Palette, c, palette, severity_colors};
use crate::ui::root::OpenSettings;

pub struct PrListView {
    state: Entity<AppState>,
    search: Entity<InputState>,
    query: SharedString,
    _subscriptions: Vec<Subscription>,
}

impl PrListView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t!("list.search")));
        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe_in(&search, window, |this, input, event, _, cx| {
                if let InputEvent::Change = event {
                    this.query = input.read(cx).value();
                    cx.notify();
                }
            }),
        ];
        Self {
            state,
            search,
            query: SharedString::default(),
            _subscriptions: subscriptions,
        }
    }
}

/// `HH:MM:SS` in the local time zone.
fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub fn local_time(t: SystemTime) -> String {
    let secs = t
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as libc::time_t;
    // SAFETY: localtime_r only writes into the zeroed `tm` we own.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&secs, &mut tm);
        tm
    };
    format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec)
}

/// The PRs that match the search, grouped by the note's `group` in name order.
/// PRs without a note go to the "Other" group, listed last.
pub fn grouped<'a>(state: &'a AppState, query: &str) -> Vec<(Option<&'a str>, Vec<&'a PrSummary>)> {
    let query = query.to_lowercase();
    let mut groups: Vec<(Option<&str>, Vec<&PrSummary>)> = Vec::new();
    for pr in &state.prs {
        let matches = query.is_empty()
            || pr.title.to_lowercase().contains(&query)
            || pr.author.to_lowercase().contains(&query)
            || pr.key.to_string().to_lowercase().contains(&query);
        if !matches {
            continue;
        }
        let group = state
            .records
            .get(&pr.key)
            .and_then(|r| r.note.as_ref())
            .map(|n| n.group.as_str())
            .filter(|g| !g.is_empty());
        match groups.iter_mut().find(|(g, _)| *g == group) {
            Some((_, prs)) => prs.push(pr),
            None => groups.push((group, vec![pr])),
        }
    }
    groups.sort_by(|a, b| match (a.0, b.0) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, _) => std::cmp::Ordering::Greater,
        (_, None) => std::cmp::Ordering::Less,
        (Some(x), Some(y)) => x.cmp(y),
    });
    groups
}

impl Render for PrListView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let state = self.state.read(cx);
        let status = if state.polling {
            t!("list.refreshing").to_string()
        } else if let Some(t) = state.last_polled {
            t!("list.updated", time = local_time(t)).to_string()
        } else {
            String::new()
        };
        let poll_status = h_flex()
            .id("poll-status")
            .debug_selector(|| "poll-status".into())
            .px_3()
            .pb_1()
            .justify_between()
            .text_xs()
            .text_color(c(p.muted))
            .child(div().child(status))
            .child(
                Button::new("refresh-list")
                    .ghost()
                    .xsmall()
                    .label(t!("menu.refresh").to_string())
                    .tooltip("⇧⌘R")
                    .disabled(!state.has_pat)
                    .on_click(
                        cx.listener(|this, _, _, cx| this.state.update(cx, |s, cx| s.refresh(cx))),
                    ),
            );
        let mut list = v_flex().id("pr-list-rows").flex_1().overflow_y_scrollbar();
        if !state.has_pat {
            list = list.child(
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(c(p.muted))
                    .child(t!("list.no_pat").to_string()),
            );
        } else if state.settings.query.trim().is_empty() {
            list = list.child(
                v_flex()
                    .px_3()
                    .py_2()
                    .gap_1()
                    .items_start()
                    .text_xs()
                    .text_color(c(p.muted))
                    .child(t!("list.no_query").to_string())
                    .child(
                        Button::new("open-settings")
                            .xsmall()
                            .outline()
                            .label(t!("root.settings").to_string())
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(OpenSettings), cx)
                            }),
                    ),
            );
        } else if state.prs.is_empty() && !state.polling && state.last_polled.is_some() {
            list = list.child(
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(c(p.muted))
                    .child(t!("list.no_hits").to_string()),
            );
        }
        if let Some(total) = state.unlisted_total {
            list = list.child(
                div()
                    .debug_selector(|| "list-truncated".into())
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(c(p.muted))
                    .child(
                        t!("list.truncated", shown = state.prs.len(), total = total).to_string(),
                    ),
            );
        }
        if let Some(err) = &state.poll_error {
            list = list.child(
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(c(p.severity[0].0))
                    .child(format!("{}: {err}", t!("list.poll_error"))),
            );
        }
        if let Some(err) = &state.clone_error {
            list = list.child(
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(c(p.severity[0].0))
                    .child(err.clone()),
            );
        }
        if let Some(err) = &state.save_error {
            list = list.child(
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .text_color(c(p.severity[0].0))
                    .child(format!("{}: {err}", t!("list.save_error"))),
            );
        }
        for (group, prs) in grouped(state, &self.query) {
            let name = group
                .map(str::to_string)
                .unwrap_or_else(|| t!("list.other_group").to_string());
            list = list.child(
                div()
                    .px_3()
                    .pt_3()
                    .pb_1()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(p.muted))
                    .child(name.to_uppercase()),
            );
            for pr in prs {
                list = list.child(self.row(pr, cx));
            }
        }
        v_flex()
            .size_full()
            .bg(c(p.bg))
            .child(
                div()
                    .p_2()
                    .child(Input::new(&self.search).small().cleanable(true)),
            )
            .child(poll_status)
            .child(list)
    }
}

impl PrListView {
    fn row(&self, pr: &PrSummary, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = palette(cx);
        let state = self.state.read(cx);
        let key = pr.key.clone();
        let selected = state.selected.as_ref() == Some(&key);
        let note = state.records.get(&key).and_then(|r| r.note.as_ref());
        let count = |s: Severity| {
            note.map_or(0, |n| {
                n.review_points.iter().filter(|r| r.severity == s).count()
            })
        };
        let mut badges = h_flex().gap_1();
        for s in [Severity::Must, Severity::Should] {
            let n = count(s);
            if n > 0 {
                let (fg, soft) = severity_colors(p, s);
                badges = badges.child(
                    div()
                        .px_1()
                        .rounded(px(4.))
                        .bg(soft)
                        .text_color(fg)
                        .text_size(px(11.))
                        .child(format!("{} {n}", severity_label(s))),
                );
            }
        }
        let status: Option<(SharedString, u32, Option<String>)> =
            state.review_display(&key).map(|d| match d {
                ReviewDisplay::Waiting => {
                    (format!("○ {}", t!("job.waiting")).into(), p.muted, None)
                }
                ReviewDisplay::Running => {
                    (format!("… {}", t!("job.running")).into(), p.accent, None)
                }
                ReviewDisplay::Failed(reason) => (
                    format!("✗ {}", t!("job.failed")).into(),
                    p.severity[0].0,
                    Some(reason),
                ),
                ReviewDisplay::Interrupted => (
                    format!("✗ {}", t!("job.interrupted")).into(),
                    p.severity[0].0,
                    None,
                ),
                ReviewDisplay::Done => (format!("✓ {}", t!("job.done")).into(), p.ok, None),
            });
        let unconfigured = state.is_unconfigured(&key);
        let not_reviewed = status.is_none() && !unconfigured;
        let status = status.or_else(|| {
            not_reviewed.then(|| {
                (
                    format!("– {}", t!("job.not_reviewed")).into(),
                    p.muted,
                    None,
                )
            })
        });
        let can_rereview = !unconfigured
            && state.has_pat
            && !matches!(
                state.review_display(&key),
                Some(ReviewDisplay::Waiting | ReviewDisplay::Running)
            );
        let id = SharedString::from(format!("pr-row-{}", key.file_stem()));
        let entity = self.state.clone();
        let rereview_entity = self.state.clone();
        let rereview_key = key.clone();
        let mut meta = h_flex().gap_2().text_size(px(11.)).text_color(c(p.muted));
        if let Some(a) = age(&pr.updated_at, now_secs()) {
            let stem = key.file_stem();
            let label = match a {
                Age::Now => t!("list.age.now"),
                Age::Minutes(n) => t!("list.age.minutes", n = n),
                Age::Hours(n) => t!("list.age.hours", n = n),
                Age::Days(n) => t!("list.age.days", n = n),
            };
            let tip = t!("list.updated_on", time = pr.updated_at).to_string();
            meta = meta.child(
                div()
                    .id(SharedString::from(format!("age-{stem}")))
                    .debug_selector(move || format!("age-{stem}"))
                    .tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                    })
                    .child(label.to_string()),
            );
        }
        if pr.is_draft {
            let stem = key.file_stem();
            meta = meta.child(
                div()
                    .debug_selector(move || format!("draft-{stem}"))
                    .px_1()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(c(p.line))
                    .child(t!("list.draft").to_string()),
            );
        }
        if let Some((label, color, reason)) = status {
            let mut el = div().id(SharedString::from(format!("status-{}", key.file_stem())));
            if let Some(reason) = reason {
                el = el.tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(reason.clone()).build(window, cx)
                });
            }
            meta = meta.child(el.text_color(c(color)).child(label));
        }
        if unconfigured {
            let entity = self.state.clone();
            let repo = key.repo_full_name();
            meta = meta.child(t!("list.unconfigured").to_string()).child(
                Button::new(SharedString::from(format!("set-clone-{}", key.file_stem())))
                    .outline()
                    .xsmall()
                    .label(t!("list.set_clone").to_string())
                    .on_click(move |_, _, cx: &mut App| {
                        entity.update(cx, |s, cx| s.pick_clone_path(repo.clone(), cx));
                    }),
            );
        }
        if can_rereview {
            let button = Button::new(SharedString::from(format!("rereview-{}", key.file_stem())))
                .xsmall()
                .on_click(move |_, _, cx: &mut App| {
                    rereview_entity.update(cx, |s, cx| s.rereview(&rereview_key, cx));
                });
            meta = meta.child(if not_reviewed {
                button.primary().label(t!("list.review").to_string())
            } else {
                button.ghost().label(t!("list.rereview").to_string())
            });
        }
        div()
            .id(id.clone())
            .debug_selector(move || id.to_string())
            .px_3()
            .py_2()
            .border_l(px(3.))
            .border_color(if selected {
                c(p.accent)
            } else {
                gpui::transparent_black()
            })
            .when(selected, |d| d.bg(c(p.surface)))
            .hover(|d| d.bg(c(p.surface)))
            .cursor_pointer()
            .on_click({
                let key = key.clone();
                move |_, _, cx| entity.update(cx, |s, cx| s.select(key.clone(), cx))
            })
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        h_flex()
                            .gap_2()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_size(px(11.))
                            .text_color(c(p.muted))
                            .child(pr.key.to_string())
                            .children(pr.ci.map(|ci| ci_mark(ci, &key, p)))
                            .when(pr.changed_files > 0, |el| {
                                el.child(
                                    h_flex()
                                        .id(SharedString::from(format!("size-{}", key.file_stem())))
                                        .debug_selector({
                                            let stem = key.file_stem();
                                            move || format!("size-{stem}")
                                        })
                                        .gap_1()
                                        .tooltip({
                                            let tip = t!("list.files", count = pr.changed_files)
                                                .to_string();
                                            move |window, cx| {
                                                gpui_component::tooltip::Tooltip::new(tip.clone())
                                                    .build(window, cx)
                                            }
                                        })
                                        .child(
                                            div()
                                                .text_color(c(p.ok))
                                                .child(format!("+{}", pr.additions)),
                                        )
                                        .child(
                                            div()
                                                .text_color(c(p.severity[0].0))
                                                .child(format!("−{}", pr.deletions)),
                                        ),
                                )
                            }),
                    )
                    .child(badges),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_clamp(2)
                    .text_color(c(if pr.is_draft { p.muted } else { p.fg }))
                    .child(pr.title.clone()),
            )
            .child(meta)
            .when(!pr.reviewers.is_empty(), |el| el.child(reviewers(pr, p)))
    }
}

fn ci_mark(ci: CiState, key: &PrKey, p: &Palette) -> impl IntoElement + use<> {
    let (mark, color, label) = match ci {
        CiState::Passed => ("✓", p.ok, t!("ci.passed")),
        CiState::Failed => ("✗", p.severity[0].0, t!("ci.failed")),
        CiState::Running => ("●", p.severity[1].0, t!("ci.running")),
    };
    let tip = label.to_string();
    let stem = key.file_stem();
    div()
        .id(SharedString::from(format!("ci-{stem}")))
        .debug_selector(move || format!("ci-{stem}"))
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
        })
        .text_color(c(color))
        .child(mark)
}

fn reviewers(pr: &PrSummary, p: &Palette) -> impl IntoElement + use<> {
    let stem = pr.key.file_stem();
    h_flex()
        .debug_selector({
            let stem = stem.clone();
            move || format!("reviewers-{stem}")
        })
        .flex_wrap()
        .gap_x_2()
        .text_size(px(11.))
        .children(pr.reviewers.iter().map(|r| {
            let (mark, color, label) = match r.state {
                ReviewerState::Pending => ("○", p.muted, t!("reviewer.pending")),
                ReviewerState::Commented => ("✎", p.muted, t!("reviewer.commented")),
                ReviewerState::ChangesRequested => {
                    ("±", p.severity[0].0, t!("reviewer.changes_requested"))
                }
                ReviewerState::Approved => ("✓", p.ok, t!("reviewer.approved")),
            };
            let tip = format!("{}: {label}", r.login);
            h_flex()
                .id(SharedString::from(format!("reviewer-{stem}-{}", r.login)))
                .gap_1()
                .tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                })
                .child(div().text_color(c(color)).child(mark))
                .child(div().text_color(c(p.muted)).child(r.login.clone()))
        }))
}

pub fn severity_label(s: Severity) -> &'static str {
    match s {
        Severity::Must => "must",
        Severity::Should => "should",
        Severity::Question => "question",
        Severity::Nit => "nit",
    }
}

use gpui::prelude::FluentBuilder;
