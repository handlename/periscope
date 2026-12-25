use gpui::{
    App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Rems, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, px, rems,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::menu::DropdownMenu;
use gpui_component::scroll::ScrollableElement;
use gpui_component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use periscope_core::note::Severity;
use periscope_core::pr::{Age, CiState, PrKey, PrSummary, ReviewerState, age};
use periscope_core::settings::PrGrouping;
use periscope_core::stack::order_by_stack;
use rust_i18n::t;
use std::borrow::Cow;
use std::time::SystemTime;

use crate::app_state::{AppState, ReviewDisplay};
use crate::icons::IconName;
use crate::theme::{Palette, c, palette};
use crate::theme::{radius, text};
use crate::ui::kit::{self, Tone};
use crate::ui::root::{
    GroupByCreatedNewest, GroupByCreatedOldest, GroupByRepository, GroupByTopic, OpenSettings,
};

pub struct PrListView {
    state: Entity<AppState>,
    _subscriptions: Vec<Subscription>,
}

impl PrListView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![cx.observe(&state, |_, _, cx| cx.notify())];
        Self {
            state,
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

/// The system time zone's offset east of UTC and its abbreviation at
/// `secs` since the Unix epoch.
pub fn system_zone(secs: i64) -> (i64, String) {
    let t = secs as libc::time_t;
    // SAFETY: localtime_r only writes into the zeroed `tm` we own; tm_zone
    // points at a static string of the C library or is null.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        let zone = if tm.tm_zone.is_null() {
            String::new()
        } else {
            std::ffi::CStr::from_ptr(tm.tm_zone)
                .to_string_lossy()
                .into_owned()
        };
        (tm.tm_gmtoff as i64, zone)
    }
}

/// A GitHub timestamp in the system time zone.
pub fn github_time(t: &str) -> String {
    periscope_core::pr::local_timestamp(t, system_zone)
}

/// A GitHub timestamp as the PR list writes ages ("3h ago"), or as a date
/// past 30 days, with the full local time in its tooltip, as GitHub shows
/// times on comments and commits.
pub fn time_ago(id: impl Into<gpui::ElementId>, t: &str) -> gpui::Stateful<gpui::Div> {
    let full = github_time(t);
    let label = match age(t, now_secs()) {
        Some(Age::Now) => t!("list.age.now").to_string(),
        Some(Age::Minutes(n)) => t!("list.age.minutes", n = n).to_string(),
        Some(Age::Hours(n)) => t!("list.age.hours", n = n).to_string(),
        Some(Age::Days(n)) if n < 30 => t!("list.age.days", n = n).to_string(),
        _ => full.chars().take(10).collect(),
    };
    div()
        .id(id)
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(full.clone()).build(window, cx)
        })
        .child(label)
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

/// A listed PR.
pub struct ListItem<'a> {
    pub pr: &'a PrSummary,
    /// Whether it is in a stack.
    pub stacked: bool,
    /// Whether the rows above and below it are of the same stack.
    pub joined: (bool, bool),
    /// On the first PR of a stack with others listed: how many of them are
    /// folded under it.
    pub folded: Option<usize>,
}

/// The listed PRs in groups as the settings ask, marked when
/// in a stack: by the note's `group` or by repository, in name order, or
/// by the local day the PR was created, in time order. PRs with no group
/// (no note, or no creation time) go to the "Other" group, listed last. A
/// stack stays together, in the group of its first PR in the list, and is
/// ordered by that PR's creation time. Unless opened, a stack shows only its
/// first PR, and the selected one.
pub fn grouped(state: &AppState) -> Vec<(Option<String>, Vec<ListItem<'_>>)> {
    let prs: Vec<&PrSummary> = state.prs.iter().collect();
    let by = state.settings.pr_grouping;
    let mut units = order_by_stack(&prs, &state.stack_pool());
    match by {
        PrGrouping::CreatedOldest => {
            units.sort_by(|a, b| a.prs[0].created_at.cmp(&b.prs[0].created_at))
        }
        PrGrouping::CreatedNewest => {
            units.sort_by(|a, b| b.prs[0].created_at.cmp(&a.prs[0].created_at))
        }
        PrGrouping::Topic | PrGrouping::Repository => {}
    }
    let mut groups: Vec<(Option<String>, Vec<ListItem>)> = Vec::new();
    for unit in units {
        let first = unit.prs[0];
        let open = state.open_stacks.contains(&first.key);
        let listed = unit.prs.len();
        let stacked = unit.stacked;
        let mut unit: Vec<ListItem> = unit
            .prs
            .into_iter()
            .enumerate()
            .filter(|(i, pr)| *i == 0 || open || state.selected.as_ref() == Some(&pr.key))
            .map(|(_, pr)| ListItem {
                pr,
                stacked,
                joined: (false, false),
                folded: None,
            })
            .collect();
        let shown = unit.len();
        if listed > 1 {
            unit[0].folded = Some(listed - shown);
        }
        for (i, item) in unit.iter_mut().enumerate() {
            item.joined = (i > 0, i + 1 < shown);
        }
        let group = match by {
            PrGrouping::Topic => state
                .records
                .get(&first.key)
                .and_then(|r| r.note.as_ref())
                .map(|n| n.group.clone())
                .filter(|g| !g.is_empty()),
            PrGrouping::Repository => Some(format!("{}/{}", first.key.owner, first.key.repo)),
            PrGrouping::CreatedOldest | PrGrouping::CreatedNewest => Some(&first.created_at)
                .filter(|t| !t.is_empty())
                .map(|t| github_time(t).chars().take(10).collect()),
        };
        match groups.iter_mut().find(|(g, _)| *g == group) {
            Some((_, prs)) => prs.extend(unit),
            None => groups.push((group, unit)),
        }
    }
    match by {
        PrGrouping::Topic | PrGrouping::Repository => {
            groups.sort_by(|a, b| (a.0.is_none(), &a.0).cmp(&(b.0.is_none(), &b.0)))
        }
        PrGrouping::CreatedOldest | PrGrouping::CreatedNewest => {
            groups.sort_by_key(|(g, _)| g.is_none())
        }
    }
    groups
}

pub const GROUPINGS: [PrGrouping; 4] = [
    PrGrouping::Topic,
    PrGrouping::Repository,
    PrGrouping::CreatedOldest,
    PrGrouping::CreatedNewest,
];

pub fn grouping_name(g: PrGrouping) -> String {
    match g {
        PrGrouping::Topic => t!("list.grouping.topic"),
        PrGrouping::Repository => t!("list.grouping.repository"),
        PrGrouping::CreatedOldest => t!("list.grouping.created_oldest"),
        PrGrouping::CreatedNewest => t!("list.grouping.created_newest"),
    }
    .to_string()
}

pub fn grouping_action(g: PrGrouping) -> Box<dyn gpui::Action> {
    match g {
        PrGrouping::Topic => Box::new(GroupByTopic),
        PrGrouping::Repository => Box::new(GroupByRepository),
        PrGrouping::CreatedOldest => Box::new(GroupByCreatedOldest),
        PrGrouping::CreatedNewest => Box::new(GroupByCreatedNewest),
    }
}

/// The control above the list that picks how it is grouped.
fn grouping_menu(by: PrGrouping, p: &Palette) -> impl IntoElement + use<> {
    h_flex()
        .px_3()
        .pt_2()
        .gap_1()
        .text_size(text::XS)
        .text_color(c(p.muted))
        .child(t!("list.group_by").to_string())
        .child(
            div().debug_selector(|| "pr-grouping".into()).child(
                Button::new("pr-grouping")
                    .ghost()
                    .xsmall()
                    .label(grouping_name(by))
                    .icon(IconName::ChevronDown)
                    .dropdown_menu(move |menu, _, _| {
                        GROUPINGS.iter().fold(menu, |menu, g| {
                            let g = *g;
                            menu.menu_element_with_check(
                                g == by,
                                grouping_action(g),
                                move |window, cx| {
                                    h_flex()
                                        .flex_1()
                                        .justify_between()
                                        .gap_4()
                                        .child(grouping_name(g))
                                        .children(kit::action_keys(
                                            grouping_action(g).as_ref(),
                                            window,
                                            cx,
                                        ))
                                },
                            )
                        })
                    }),
            ),
        )
}

/// The stack icon of the row that heads a stack: clicking it opens or folds
/// the rest of the stack, without opening the PR. A badge on it counts the
/// PRs folded under the row.
fn stack_toggle(
    key: &PrKey,
    open: bool,
    folded: usize,
    state: &Entity<AppState>,
    p: &Palette,
) -> impl IntoElement + use<> {
    let id = format!("stack-toggle-{}", key.file_stem());
    let badge = format!("stack-hidden-{}", key.file_stem());
    let tip = match (open, folded) {
        (true, _) => t!("list.stack_fold"),
        (false, 0) => t!("list.stack_open"),
        (false, n) => t!("list.stack_open_hidden", count = n),
    }
    .to_string();
    let (key, state) = (key.clone(), state.clone());
    div()
        .id(SharedString::from(id.clone()))
        .debug_selector(move || id)
        .relative()
        .flex_none()
        // As wide without the badge, so opening a stack does not move the title.
        .w(px(STACK_ICON))
        .p_0p5()
        .rounded(radius::SM)
        .text_color(c(if open { p.accent } else { p.muted }))
        .hover(|d| d.bg(c(p.bg)).text_color(c(p.fg)))
        .child(Icon::new(IconName::Layers).size_3p5())
        .when(folded > 0, |el| {
            el.child(kit::count_badge(p, folded).debug_selector(move || badge))
        })
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
        })
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            state.update(cx, |s, cx| {
                if !s.open_stacks.remove(&key) {
                    s.open_stacks.insert(key.clone());
                }
                cx.notify();
            });
        })
}

impl Render for PrListView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let state = self.state.read(cx);
        let mut list = v_flex().id("pr-list-rows").flex_1().overflow_y_scrollbar();
        if !state.has_pat {
            list = list.child(setup_hint(p, t!("list.no_pat").to_string()));
        } else if state.settings.query.trim().is_empty() {
            list = list.child(setup_hint(p, t!("list.no_query").to_string()));
        } else if state.prs.is_empty() && !state.polling && state.last_polled.is_some() {
            list = list.child(kit::hint(p, t!("list.no_hits").to_string()).px_3().py_2());
        }
        if let Some(total) = state.unlisted_total {
            list = list.child(
                div()
                    .debug_selector(|| "list-truncated".into())
                    .px_3()
                    .py_2()
                    .text_size(text::XS)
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
                    .text_size(text::XS)
                    .text_color(c(p.severity[0].0))
                    .child(format!("{}: {err}", t!("list.poll_error"))),
            );
        }
        if let Some(err) = &state.clone_error {
            list = list.child(
                div()
                    .px_3()
                    .py_2()
                    .text_size(text::XS)
                    .text_color(c(p.severity[0].0))
                    .child(err.clone()),
            );
        }
        if !state.keymap_errors.is_empty() {
            list = list.child(
                div()
                    .px_3()
                    .py_2()
                    .text_size(text::XS)
                    .text_color(c(p.severity[0].0))
                    .child(format!(
                        "{}: {}",
                        t!("list.keymap_error"),
                        state.keymap_errors.join("; ")
                    )),
            );
        }
        if let Some(err) = &state.save_error {
            list = list.child(
                div()
                    .px_3()
                    .py_2()
                    .text_size(text::XS)
                    .text_color(c(p.severity[0].0))
                    .child(format!("{}: {err}", t!("list.save_error"))),
            );
        }
        for (group, prs) in grouped(state) {
            let name = group.unwrap_or_else(|| t!("list.other_group").to_string());
            list = list.child(super::kit::group_heading(p, name).px_3().pt_3().pb_1());
            for item in prs {
                list = list.child(self.row(item, cx));
            }
        }
        v_flex()
            .size_full()
            .bg(c(p.bg))
            .child(grouping_menu(state.settings.pr_grouping, p))
            .child(list)
    }
}

/// What the list needs before it can show PRs (a token, a query), with a
/// button that opens Settings: the empty state of a first start.
fn setup_hint(p: &'static Palette, message: String) -> impl IntoElement {
    v_flex()
        .px_3()
        .py_2()
        .gap_2()
        .items_start()
        .child(kit::hint(p, message))
        .child(
            Button::new("open-settings")
                .xsmall()
                .outline()
                .label(t!("list.open_settings").to_string())
                .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx)),
        )
}

impl PrListView {
    fn row(&self, item: ListItem, cx: &Context<Self>) -> impl IntoElement + use<> {
        let ListItem {
            pr,
            stacked,
            joined,
            folded,
        } = item;
        let p = palette(cx);
        let state = self.state.read(cx);
        let key = pr.key.clone();
        let selected = state.selected.as_ref() == Some(&key);
        let note = state.records.get(&key).and_then(|r| r.note.as_ref());
        let count = |s: Severity| {
            note.map_or(0, |n| {
                periscope_core::point_edits::standing(&n.review_points)
                    .filter(|r| r.severity == s)
                    .count()
            })
        };
        let mut badges = h_flex().gap_1p5();
        for s in [Severity::Must, Severity::Should] {
            let n = count(s);
            if n > 0 {
                let id = format!("count-{}-{}", key.file_stem(), severity_label(s));
                badges = badges.child(kit::count_tag(p, s, n).debug_selector(move || id));
            }
        }
        // Not CI's check and cross: the two marks sit side by side.
        let status: Option<(IconName, SharedString, u32, Option<String>)> =
            state.review_display(&key).map(|d| match d {
                ReviewDisplay::Waiting => {
                    (IconName::Circle, t!("job.waiting").into(), p.muted, None)
                }
                ReviewDisplay::Running => (
                    IconName::LoaderCircle,
                    t!("job.running").into(),
                    p.accent,
                    None,
                ),
                ReviewDisplay::Failed(reason) => (
                    IconName::ClipboardX,
                    t!("job.failed").into(),
                    p.severity[0].0,
                    Some(reason),
                ),
                ReviewDisplay::Interrupted => (
                    IconName::ClipboardX,
                    t!("job.interrupted").into(),
                    p.severity[0].0,
                    None,
                ),
                ReviewDisplay::Done => {
                    (IconName::ClipboardCheck, t!("job.done").into(), p.ok, None)
                }
            });
        let unconfigured = state.is_unconfigured(&key);
        let not_reviewed = status.is_none() && !unconfigured;
        let status = status.or_else(|| {
            not_reviewed.then(|| {
                (
                    IconName::Minus,
                    t!("job.not_reviewed").into(),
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
        let full_key = pr.key.to_string();
        let mut meta = h_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .items_center()
            .gap_1p5()
            .text_size(text::XS)
            .text_color(c(p.muted))
            .child(
                div()
                    .id(SharedString::from(format!("key-{}", key.file_stem())))
                    .flex_none()
                    .font_family(cx.theme().mono_font_family.clone())
                    .tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new(full_key.clone()).build(window, cx)
                    })
                    .child(format!("{}#{}", key.repo, key.number)),
            )
            .children(pr.ci.map(|ci| ci_mark(ci, &key, p)));
        let age_label = age(&pr.updated_at, now_secs()).map(|a| {
            let stem = key.file_stem();
            let label = match a {
                Age::Now => t!("list.age.now"),
                Age::Minutes(n) => t!("list.age.minutes", n = n),
                Age::Hours(n) => t!("list.age.hours", n = n),
                Age::Days(n) => t!("list.age.days", n = n),
            };
            let tip = t!("list.updated_on", time = github_time(&pr.updated_at)).to_string();
            div()
                .id(SharedString::from(format!("age-{stem}")))
                .debug_selector(move || format!("age-{stem}"))
                .flex_none()
                .pt_0p5()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(text::XS)
                .text_color(c(p.muted))
                .tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                })
                .child(label.to_string())
        });
        // The job's state is an icon; its words are in the tooltip, with the
        // reason when the review failed.
        if let Some((icon, label, color, reason)) = status {
            let label = t!("list.review_state", state = label);
            let tip = match reason {
                Some(reason) => format!("{label}: {reason}"),
                None => label.to_string(),
            };
            let stem = key.file_stem();
            meta = meta.child(
                div()
                    .id(SharedString::from(format!("status-{stem}")))
                    .debug_selector(move || format!("status-{stem}"))
                    .flex_none()
                    .text_color(c(color))
                    .tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                    })
                    .child(Icon::new(icon).size_3p5()),
            );
        }
        meta = meta.child(badges.flex_none());
        let draft = pr.is_draft.then(|| {
            let stem = key.file_stem();
            kit::badge(p, Tone::Neutral, t!("list.draft").to_string())
                .flex_none()
                .debug_selector(move || format!("draft-{stem}"))
        });
        // Actions sit at the right end with the reviewers: setting the clone is
        // always there, a first review too, and a re-review on the selected row.
        let mut actions = h_flex().flex_none().items_center().gap_1p5();
        if unconfigured {
            let entity = self.state.clone();
            let repo = key.repo_full_name();
            actions = actions.child(
                Button::new(SharedString::from(format!("set-clone-{}", key.file_stem())))
                    .outline()
                    .xsmall()
                    .icon(IconName::FolderOpen)
                    .tooltip(format!(
                        "{} · {}",
                        t!("list.unconfigured"),
                        t!("list.set_clone")
                    ))
                    .on_click(move |_, _, cx: &mut App| {
                        entity.update(cx, |s, cx| s.pick_clone_path(repo.clone(), cx));
                    }),
            );
        }
        if can_rereview && (not_reviewed || selected) {
            let button = Button::new(SharedString::from(format!("rereview-{}", key.file_stem())))
                .xsmall()
                .on_click(move |_, _, cx: &mut App| {
                    rereview_entity.update(cx, |s, cx| s.rereview(&rereview_key, cx));
                });
            let stem = key.file_stem();
            actions = actions.child(
                div()
                    .debug_selector(move || format!("rereview-{stem}"))
                    .child(if not_reviewed {
                        button.primary().label(t!("list.review").to_string())
                    } else {
                        button
                            .ghost()
                            .icon(IconName::RefreshCw)
                            .tooltip(t!("list.rereview").to_string())
                    }),
            );
        }
        if !pr.reviewers.is_empty() {
            actions = actions.child(reviewers(pr, selected, p));
        }
        let rail = stacked.then(|| {
            let icon = match folded {
                Some(folded) => stack_toggle(
                    &key,
                    state.open_stacks.contains(&key),
                    folded,
                    &self.state,
                    p,
                )
                .into_any_element(),
                None => {
                    let id = format!("stacked-{}", key.file_stem());
                    div()
                        .id(SharedString::from(id.clone()))
                        .debug_selector(move || id)
                        .flex_none()
                        .w(px(STACK_ICON))
                        .p_0p5()
                        .child(Icon::new(IconName::GitPullRequest).size_3p5())
                        .text_color(c(p.muted))
                        .tooltip(|window, cx| {
                            gpui_component::tooltip::Tooltip::new(t!("list.stacked").to_string())
                                .build(window, cx)
                        })
                        .into_any_element()
                }
            };
            kit::stack_rail(p, icon, joined, Some(ROW_PADDING))
        });
        h_flex()
            .id(id.clone())
            .debug_selector(move || id.to_string())
            .relative()
            .gap_2()
            .mx_1p5()
            .pr_2()
            .pl(px(UNREAD_GUTTER))
            .rounded(radius::MD)
            .border_1()
            .border_color(if selected {
                c(p.line)
            } else {
                gpui::transparent_black()
            })
            .group(ROW_GROUP)
            .when(selected, |d| d.bg(c(p.surface)))
            .when(!selected, |d| {
                d.hover(|d| d.bg(c(crate::theme::hover_fill(p))))
            })
            .cursor_pointer()
            .on_click({
                let key = key.clone();
                move |_, _, cx| entity.update(cx, |s, cx| s.select(key.clone(), cx))
            })
            .when(state.is_unread(pr), |el| {
                let id = format!("unread-{}", key.file_stem());
                el.child(
                    div()
                        .id(SharedString::from(id.clone()))
                        .debug_selector(move || id)
                        .absolute()
                        .left(px(UNREAD_LEFT))
                        .top_2()
                        .mt_1p5()
                        .size(px(7.))
                        .rounded_full()
                        .bg(c(p.accent))
                        .tooltip(|window, cx| {
                            gpui_component::tooltip::Tooltip::new(t!("list.unread").to_string())
                                .build(window, cx)
                        }),
                )
            })
            .children(rail)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .py(ROW_PADDING)
                    .child(
                        h_flex()
                            .items_start()
                            .gap_2()
                            .children(draft)
                            .child(
                                div()
                                    .debug_selector({
                                        let stem = key.file_stem();
                                        move || format!("title-{stem}")
                                    })
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(text::MD)
                                    .truncate()
                                    .text_color(c(if pr.is_draft { p.muted } else { p.fg }))
                                    .child(pr.title.clone()),
                            )
                            .children(age_label),
                    )
                    .child(
                        h_flex()
                            .mt_1()
                            .h(px(META_HEIGHT))
                            .items_center()
                            .gap_2()
                            .child(meta)
                            .child(actions),
                    ),
            )
    }
}

fn ci_mark(ci: CiState, key: &PrKey, p: &Palette) -> impl IntoElement + use<> {
    let (mark, color, label) = match ci {
        CiState::Passed => (IconName::Check, p.ok, t!("ci.passed")),
        CiState::Failed => (IconName::X, p.severity[0].0, t!("ci.failed")),
        CiState::Running => (IconName::CircleDot, p.severity[1].0, t!("ci.running")),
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
        .child(Icon::new(mark).size_3())
}

/// The hover group of a PR row, so badges can follow its background.
const ROW_GROUP: &str = "pr-row";

/// GitHub's reviewer marks: a green check for an approval, a red diff for
/// changes requested, a grey comment, an amber dot while a review is awaited.
/// No icon means a plain dot: Lucide's `dot` is too faint at badge size.
fn reviewer_mark(state: ReviewerState, p: &Palette) -> (Option<IconName>, u32, Cow<'static, str>) {
    match state {
        ReviewerState::Pending => (None, p.severity[1].0, t!("reviewer.pending")),
        ReviewerState::Commented => (
            Some(IconName::MessageSquare),
            p.muted,
            t!("reviewer.commented"),
        ),
        ReviewerState::ChangesRequested => (
            Some(IconName::FileDiff),
            p.severity[0].0,
            t!("reviewer.changes_requested"),
        ),
        ReviewerState::Approved => (Some(IconName::Check), p.ok, t!("reviewer.approved")),
    }
}

/// The column at a row's left edge that the unread dot has to itself, read or
/// not, so a title stays put when its dot goes.
const UNREAD_GUTTER: f32 = 16.;
/// Where the dot starts in it.
const UNREAD_LEFT: f32 = 4.;

/// The width of a stack icon: the icon and the room its badge takes.
const STACK_ICON: f32 = 22.;
/// Above and below a row's text (`py_2`). The row itself has none, so the
/// line of a stack runs through it.
const ROW_PADDING: Rems = rems(0.5);

const AVATAR: f32 = 18.;
/// The badge's width, its 1.5 px ring included.
const BADGE: f32 = 12.;
/// The height of a row's second line: an extra-small button's, so a row is
/// as tall with its Review / Re-review button as without it.
const META_HEIGHT: f32 = 22.;

fn reviewers(pr: &PrSummary, selected: bool, p: &'static Palette) -> impl IntoElement + use<> {
    let stem = pr.key.file_stem();
    // The badge's ring takes the row's background, so it reads as cut out.
    let ring = if selected { p.surface } else { p.bg };
    h_flex()
        .debug_selector({
            let stem = stem.clone();
            move || format!("reviewers-{stem}")
        })
        .flex_none()
        .gap_1p5()
        .children(pr.reviewers.iter().map(|r| {
            let (mark, color, label) = reviewer_mark(r.state, p);
            let tip = format!("{}: {label}", r.login);
            let badge = format!("reviewer-badge-{stem}-{}", r.login);
            div()
                .id(SharedString::from(format!("reviewer-{stem}-{}", r.login)))
                .relative()
                .flex_none()
                .size(px(AVATAR))
                .tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                })
                .child(crate::ui::avatar::avatar(&r.login, r.team, AVATAR, p))
                .child(
                    div()
                        .debug_selector(move || badge)
                        .absolute()
                        .right(px(-3.))
                        .bottom(px(-2.))
                        .size(px(BADGE))
                        .rounded_full()
                        .border(px(1.5))
                        .border_color(c(ring))
                        .when(!selected, |el| {
                            el.group_hover(ROW_GROUP, |s| {
                                s.border_color(c(crate::theme::hover_fill(p)))
                            })
                        })
                        .bg(c(color))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(match mark {
                            Some(mark) => Icon::new(mark)
                                .with_size(px(BADGE - 5.))
                                .text_color(c(p.surface))
                                .into_any_element(),
                            None => div()
                                .size(px(4.))
                                .rounded_full()
                                .bg(c(p.surface))
                                .into_any_element(),
                        }),
                )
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
