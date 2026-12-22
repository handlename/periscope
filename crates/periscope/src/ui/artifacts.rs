//! The PR pane's Artifacts tab: the reports, screenshots and walkthroughs
//! published to the PR's Artifacts tab on GitHub, and one artifact read in
//! the tab. Laid out like the Commits tab (a list that opens one entry).

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::button::Button;
use gpui_component::scroll::ScrollableElement;
use gpui_component::{Sizable, h_flex, v_flex};
use periscope_core::pr::PrKey;
use rust_i18n::t;

use crate::github::{Artifact, ArtifactKind};
use crate::icons::IconName;
use crate::theme::{Palette, c, radius, text};
use crate::ui::kit::{self, Tone};
use crate::ui::{avatar, pr_list};

/// The avatar beside each artifact in the list.
const LIST_AVATAR: f32 = 16.;
/// The avatar in an artifact's header.
const HEADER_AVATAR: f32 = 20.;

pub type OnOpen = Rc<dyn Fn(u64, &mut Window, &mut App)>;

/// Where GitHub shows the PR's artifacts.
pub fn github_url(key: &PrKey) -> String {
    format!("{}/artifacts", key.html_url())
}

/// The PR's artifacts, most recently updated first: each a row with its
/// name, and under it its kind, who published it, when, and the commit it
/// describes. `last` is the artifact last opened, marked as selected.
#[allow(clippy::too_many_arguments)]
pub fn list(
    artifacts: &[Artifact],
    head_sha: &str,
    last: Option<u64>,
    scroll: &ScrollHandle,
    on_open: OnOpen,
    p: &'static Palette,
    mono: SharedString,
) -> AnyElement {
    let root = v_flex()
        .id("pr-artifacts")
        .debug_selector(|| "pr-artifacts".into())
        .size_full()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .vertical_scrollbar(scroll)
        .p_2()
        .gap_0p5();
    if artifacts.is_empty() {
        return root
            .child(
                div()
                    .p_2()
                    .child(kit::hint(p, t!("artifacts.none").to_string())),
            )
            .into_any_element();
    }
    root.children(artifacts.iter().map(|artifact| {
        let number = artifact.number;
        let selected = last == Some(number);
        let id = format!("artifact-{number}");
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
            .hover(|d| d.bg(c(p.bg)).border_color(c(p.line)))
            .cursor_pointer()
            .on_click(move |_, window, cx| on_open(number, window, cx))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .text_size(text::MD)
                            .text_color(c(p.fg))
                            .truncate()
                            .child(artifact.name.clone()),
                    )
                    .child(kind_badge(p, &artifact.kind)),
            )
            .child(facts(artifact, head_sha, LIST_AVATAR, p, mono.clone()).text_size(text::XS))
            .into_any_element()
    }))
    .into_any_element()
}

/// Markdown or HTML (or GitHub's name for a newer type), as a quiet badge.
fn kind_badge(p: &Palette, kind: &ArtifactKind) -> gpui::Div {
    let label = match kind {
        ArtifactKind::Markdown => t!("artifacts.markdown").to_string(),
        ArtifactKind::Html => t!("artifacts.html").to_string(),
        ArtifactKind::Other(name) => name.clone(),
    };
    kit::badge(p, Tone::Neutral, label)
}

/// Who wrote the artifact, when, and the commit it describes, marked when
/// that is not the PR's head.
fn facts(
    artifact: &Artifact,
    head_sha: &str,
    avatar_size: f32,
    p: &'static Palette,
    mono: SharedString,
) -> gpui::Div {
    h_flex()
        .gap_1p5()
        .text_color(c(p.muted))
        .when(!artifact.author.is_empty(), |el| {
            el.child(avatar::avatar(&artifact.author, false, avatar_size, p))
                .child(artifact.author.clone())
                .child("·")
        })
        .child(pr_list::github_time(&artifact.updated_at))
        .when_some(artifact.commit.as_deref(), |el, sha| {
            el.child("·")
                .child(div().font_family(mono).child(short(sha).to_string()))
                .when(!is_head(sha, head_sha), |el| {
                    el.child(kit::badge(
                        p,
                        Tone::Neutral,
                        t!("artifacts.older_commit").to_string(),
                    ))
                })
        })
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// Whether `sha` (full or abbreviated) is the PR's head commit.
fn is_head(sha: &str, head_sha: &str) -> bool {
    !sha.is_empty()
        && !head_sha.is_empty()
        && (head_sha.starts_with(sha) || sha.starts_with(head_sha))
}

/// One artifact: a bar back to the list, a header with its name, kind,
/// author, time and commit, then its content. `markdown` is the rendered
/// body of a Markdown artifact; GitHub renders an HTML artifact itself, so
/// one opens there.
#[allow(clippy::too_many_arguments)]
pub fn view(
    key: &PrKey,
    artifact: &Artifact,
    head_sha: &str,
    markdown: Option<AnyElement>,
    scroll: &ScrollHandle,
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
            div().debug_selector(|| "artifact-back".into()).child(
                kit::icon_button(
                    "artifact-back",
                    IconName::ChevronLeft,
                    t!("artifacts.back").to_string(),
                )
                .on_click(move |_, window, cx| on_back(window, cx)),
            ),
        );
    let header = v_flex()
        .px_4()
        .py_3()
        .gap_2()
        .border_b_1()
        .border_color(c(p.line))
        .child(
            h_flex()
                .gap_2()
                .child(
                    div()
                        .debug_selector(|| "artifact-name".into())
                        .min_w_0()
                        .text_size(text::BASE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(p.fg))
                        .child(artifact.name.clone()),
                )
                .child(kind_badge(p, &artifact.kind)),
        )
        .child(
            h_flex()
                .gap_2()
                .text_size(text::SM)
                .child(facts(artifact, head_sha, HEADER_AVATAR, p, mono.clone()))
                // An HTML artifact has its own button for this below.
                .when(artifact.kind != ArtifactKind::Html, |el| {
                    let url = github_url(key);
                    el.child(
                        kit::icon_button(
                            "artifact-open-github",
                            IconName::ExternalLink,
                            t!("artifacts.open_github").to_string(),
                        )
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                    )
                }),
        );
    let content = match (&artifact.kind, markdown) {
        (ArtifactKind::Markdown, Some(markdown)) => markdown,
        (ArtifactKind::Html, _) => v_flex()
            .debug_selector(|| "artifact-html".into())
            .gap_2()
            .items_start()
            .child(kit::hint(p, t!("artifacts.html_on_github").to_string()))
            .child({
                let url = github_url(key);
                Button::new("artifact-html-open")
                    .outline()
                    .small()
                    .icon(IconName::ExternalLink)
                    .label(t!("artifacts.open_github").to_string())
                    .on_click(move |_, _, cx| cx.open_url(&url))
            })
            .into_any_element(),
        // A type periscope does not know: its source as GitHub sent it.
        _ => kit::block(p)
            .p_3()
            .font_family(mono)
            .text_size(text::SM)
            .text_color(c(p.fg))
            .child(artifact.body.clone())
            .into_any_element(),
    };
    v_flex()
        .id("pr-artifact")
        .debug_selector(|| "pr-artifact".into())
        .size_full()
        .child(bar)
        .child(
            div()
                .id("pr-artifact-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .vertical_scrollbar(scroll)
                .child(header)
                .child(div().p_4().child(content)),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::is_head;

    #[test]
    fn head_matches_full_or_short_sha() {
        assert!(is_head("abc1234", "abc1234def"));
        assert!(is_head("abc1234def", "abc1234def"));
        assert!(!is_head("abc9999", "abc1234def"));
        assert!(!is_head("", "abc1234def"));
    }
}
