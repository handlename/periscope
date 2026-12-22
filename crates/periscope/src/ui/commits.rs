//! The PR pane's Commits tab: the PR's commits, and one commit with its
//! changes. Modeled on Zed's git history list and commit view.

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::clipboard::Clipboard;
use gpui_component::diff::{Diff, DiffState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{h_flex, v_flex};
use periscope_core::commit_links::CommitRef;
use periscope_core::pr::PrKey;
use periscope_core::prompt::CommitInfo;
use rust_i18n::t;

use crate::app_state::CommitBody;
use crate::icons::IconName;
use crate::theme::{Palette, c, radius, text};
use crate::ui::{CommitLinks, avatar, find, kit, pr_list};

/// The most a commit's message takes above its diff before it scrolls, as
/// Zed's commit view caps it.
const MESSAGE_MAX_HEIGHT: f32 = 200.;
/// The avatar beside each commit in the list.
const LIST_AVATAR: f32 = 16.;
/// The avatar in a commit's header.
const HEADER_AVATAR: f32 = 20.;

pub type OnOpen = Rc<dyn Fn(CommitRef, &mut Window, &mut App)>;

/// The PR's commits, oldest first as on GitHub: each a row with its
/// subject, and under it the author, when, and the short SHA. `last` is
/// the commit last opened, marked as selected.
pub fn list(
    key: &PrKey,
    commits: &[CommitInfo],
    last: Option<&CommitRef>,
    scroll: &ScrollHandle,
    on_open: OnOpen,
    p: &'static Palette,
    mono: SharedString,
) -> AnyElement {
    let root = v_flex()
        .id("pr-commits")
        .debug_selector(|| "pr-commits".into())
        .size_full()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .vertical_scrollbar(scroll)
        .p_2()
        .gap_0p5();
    if commits.is_empty() {
        return root
            .child(
                div()
                    .p_2()
                    .child(kit::hint(p, t!("pr.no_commits").to_string())),
            )
            .into_any_element();
    }
    root.children(commits.iter().map(|commit| {
        let target = CommitRef::new(&key.owner, &key.repo, &commit.sha);
        let selected = last.is_some_and(|l| l.sha == commit.sha);
        let id = format!("commit-{}", commit.sha);
        let on_open = on_open.clone();
        v_flex()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id.clone())
            .px_3()
            .py_1p5()
            .gap_0p5()
            .rounded(radius::MD)
            .border_1()
            .border_color(if selected {
                c(p.line)
            } else {
                gpui::transparent_black()
            })
            .when(selected, |d| d.bg(c(p.bg)))
            .when(!selected, |d| {
                d.hover(|d| d.bg(c(crate::theme::hover_fill(p))))
            })
            .cursor_pointer()
            .on_click(move |_, window, cx| on_open(target.clone(), window, cx))
            .child(
                div()
                    .text_size(text::MD)
                    .text_color(c(p.fg))
                    .truncate()
                    .child(commit.subject().to_string()),
            )
            .child(
                h_flex()
                    .gap_1p5()
                    .text_size(text::XS)
                    .text_color(c(p.muted))
                    .child(avatar::avatar(&commit.author, false, LIST_AVATAR, p))
                    .child(commit.author.clone())
                    .child("·")
                    .child(pr_list::time_ago(
                        SharedString::from(format!("commit-time-{}", commit.sha)),
                        &commit.date,
                    ))
                    .child("·")
                    .child(
                        div()
                            .font_family(mono.clone())
                            .child(short(&commit.sha).to_string()),
                    ),
            )
            .into_any_element()
    }))
    .into_any_element()
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// One commit: a bar back to the list, a header with the message, author,
/// time and SHA (copyable), then its diff. `in_pr` says whether it is one
/// of the PR's commits; one opened from a link may not be.
#[allow(clippy::too_many_arguments)]
pub fn view(
    commit: &CommitRef,
    body: Option<&CommitBody>,
    in_pr: bool,
    diff: Option<Entity<DiffState>>,
    links: &CommitLinks,
    on_back: impl Fn(&mut Window, &mut App) + 'static,
    p: &'static Palette,
    mono: SharedString,
) -> AnyElement {
    let bar = h_flex()
        .px_2()
        .py_1()
        .gap_2()
        .border_b_1()
        .border_color(c(p.line))
        .child(
            div().debug_selector(|| "commit-back".into()).child(
                kit::icon_button(
                    "commit-back",
                    IconName::ChevronLeft,
                    t!("pr.back_to_commits").to_string(),
                )
                .on_click(move |_, window, cx| on_back(window, cx)),
            ),
        )
        .when(!in_pr, |el| {
            el.child(kit::hint(p, t!("pr.commit_not_in_pr").to_string()))
        });
    let root = v_flex()
        .id("pr-commit")
        .debug_selector(|| "pr-commit".into())
        .size_full()
        .child(bar);
    let detail = match body {
        None | Some(CommitBody::Loading) => {
            return root
                .child(
                    div()
                        .p_4()
                        .child(kit::hint(p, t!("pr.commit_loading").to_string())),
                )
                .into_any_element();
        }
        Some(CommitBody::Failed(reason)) => {
            return root
                .child(div().p_4().child(kit::error_line(
                    p,
                    t!("pr.commit_load_failed", reason = reason).to_string(),
                )))
                .into_any_element();
        }
        Some(CommitBody::Loaded(detail)) => detail,
    };
    let info = &detail.info;
    let message = info.body();
    let header = v_flex()
        .px_4()
        .py_3()
        .gap_2()
        .border_b_1()
        .border_color(c(p.line))
        .child(
            div()
                .debug_selector(|| "commit-subject".into())
                .text_size(text::BASE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(p.fg))
                .child(info.subject().to_string()),
        )
        .child(
            h_flex()
                .gap_2()
                .text_size(text::SM)
                .text_color(c(p.muted))
                .child(avatar::avatar(&info.author, false, HEADER_AVATAR, p))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(p.fg))
                        .child(info.author.clone()),
                )
                .child(pr_list::time_ago(
                    SharedString::from(format!("commit-view-time-{}", info.sha)),
                    &info.date,
                ))
                .child(
                    h_flex()
                        .gap_1()
                        .child(
                            div()
                                .debug_selector(|| "commit-sha".into())
                                .font_family(mono)
                                .child(short(&info.sha).to_string()),
                        )
                        .child(
                            div().debug_selector(|| "copy-sha".into()).child(
                                Clipboard::new("copy-sha")
                                    .value(SharedString::from(info.sha.clone()))
                                    .tooltip(t!("pr.copy_sha").to_string()),
                            ),
                        ),
                )
                .child({
                    let url = commit.html_url();
                    kit::icon_button(
                        "commit-open-github",
                        IconName::ExternalLink,
                        t!("pr.commit_open_github").to_string(),
                    )
                    .on_click(move |_, _, cx| cx.open_url(&url))
                }),
        )
        .when(!message.is_empty(), |el| {
            el.child(
                div()
                    .id("commit-message")
                    .max_h(px(MESSAGE_MAX_HEIGHT))
                    .overflow_y_scroll()
                    .text_size(text::MD)
                    .child(super::markdown(
                        find::Pane::Pr,
                        format!("commit-message-{}", info.sha),
                        periscope_core::line_breaks::hard_breaks(&links.apply(message)),
                    )),
            )
        });
    let changes = match diff {
        Some(diff) if !detail.files.is_empty() => div()
            .flex_1()
            .min_h_0()
            .child(Diff::new(&diff))
            .into_any_element(),
        _ => div()
            .p_4()
            .child(kit::hint(p, t!("pr.commit_no_files").to_string()))
            .into_any_element(),
    };
    root.child(header).child(changes).into_any_element()
}
