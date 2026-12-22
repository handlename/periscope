//! The command palette (cmd-k): every command with its shortcut, or, after
//! `#`, the PRs in the list.

use std::rc::Rc;

use gpui::{
    Action, AppContext, Context, DismissEvent, Entity, EventEmitter, InteractiveElement,
    IntoElement, ParentElement, Render, Styled, Window, div, px,
};
use gpui_component::command::{Command, CommandItem, CommandState};
use gpui_component::kbd::Kbd;
use gpui_component::{ActiveTheme, h_flex};
use rust_i18n::t;

use crate::app_state::AppState;
use crate::keymap::command_id;
use crate::theme::{c, palette};
use crate::theme::{radius, text};
use crate::ui::root::*;

/// How well `query` matches `text` as a subsequence, ignoring case and the
/// spaces in `query`; `None` when it does not. Runs of consecutive letters and
/// matches at the start of a word count more.
pub fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let mut score = 0;
    let mut from = 0;
    let mut prev: Option<usize> = None;
    for q in query.to_lowercase().chars().filter(|c| !c.is_whitespace()) {
        let i = (from..text.len()).find(|&i| text[i] == q)?;
        score += 1;
        if prev.is_some_and(|p| p + 1 == i) {
            score += 4;
        }
        if i == 0 || !text[i - 1].is_alphanumeric() {
            score += 3;
        }
        prev = Some(i);
        from = i + 1;
    }
    Some(score)
}

/// The indexes of `items` that match `query`, best first. An item is one or
/// more texts and scores as its best-matching one.
/// An empty query keeps the order of `items`.
pub fn rank<'a, T: IntoIterator<Item = &'a str>>(
    query: &str,
    items: impl IntoIterator<Item = T>,
) -> Vec<usize> {
    let items = items.into_iter().enumerate();
    if query.trim().is_empty() {
        return items.map(|(i, _)| i).collect();
    }
    let mut scored: Vec<(i32, usize, usize)> = items
        .filter_map(|(i, texts)| {
            texts
                .into_iter()
                .filter_map(|t| fuzzy_score(query, t).map(|s| (s, t.len())))
                .max_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)))
                .map(|(s, len)| (s, len, i))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    scored.into_iter().map(|(_, _, i)| i).collect()
}

/// The palette's commands: a label and the action it dispatches.
pub fn commands() -> Vec<(String, Box<dyn Action>)> {
    vec![
        (t!("cmd.settings").into(), Box::new(OpenSettings)),
        (t!("cmd.prev_pr").into(), Box::new(SelectPrevPr)),
        (t!("cmd.next_pr").into(), Box::new(SelectNextPr)),
        (t!("cmd.focus_list").into(), Box::new(FocusListPane)),
        (t!("cmd.focus_agents").into(), Box::new(FocusAgentPane)),
        (t!("cmd.focus_note").into(), Box::new(FocusNotePane)),
        (t!("cmd.focus_pr").into(), Box::new(FocusPrPane)),
        (t!("cmd.select_next").into(), Box::new(SelectNext)),
        (t!("cmd.select_previous").into(), Box::new(SelectPrevious)),
        (t!("cmd.comment_on_point").into(), Box::new(CommentOnPoint)),
        (t!("cmd.open_point").into(), Box::new(OpenPoint)),
        (
            t!("cmd.open_point_editor").into(),
            Box::new(OpenPointInEditor),
        ),
        (t!("cmd.review").into(), Box::new(Rereview)),
        (t!("cmd.refresh").into(), Box::new(RefreshList)),
        (t!("cmd.refresh_pr").into(), Box::new(RefreshPr)),
        (t!("cmd.group_by_topic").into(), Box::new(GroupByTopic)),
        (
            t!("cmd.group_by_repository").into(),
            Box::new(GroupByRepository),
        ),
        (
            t!("cmd.group_by_created_oldest").into(),
            Box::new(GroupByCreatedOldest),
        ),
        (
            t!("cmd.group_by_created_newest").into(),
            Box::new(GroupByCreatedNewest),
        ),
        (t!("cmd.open_editor").into(), Box::new(OpenInEditor)),
        (t!("cmd.open_line").into(), Box::new(OpenLineInEditor)),
        (t!("cmd.preview_markdown").into(), Box::new(PreviewMarkdown)),
        (t!("cmd.find").into(), Box::new(FindInPane)),
        (t!("cmd.draft_preview").into(), Box::new(ToggleDraftPreview)),
        (
            t!("cmd.insert_suggestion").into(),
            Box::new(InsertSuggestion),
        ),
        (
            t!("cmd.add_review_comment").into(),
            Box::new(AddReviewComment),
        ),
        (
            t!("cmd.add_single_comment").into(),
            Box::new(AddSingleComment),
        ),
        (
            t!("cmd.add_selection").into(),
            Box::new(AddSelectionToConversation),
        ),
        (
            t!("cmd.quote_review_point").into(),
            Box::new(QuoteReviewPoint),
        ),
        (t!("cmd.focus_question").into(), Box::new(FocusQuestion)),
        (t!("cmd.find_next").into(), Box::new(FindNext)),
        (t!("cmd.find_previous").into(), Box::new(FindPrevious)),
        (t!("cmd.open_github").into(), Box::new(OpenOnGitHub)),
        (t!("cmd.open_review").into(), Box::new(ToggleReviewForm)),
        (
            t!("cmd.review_comment").into(),
            Box::new(SubmitReviewComment),
        ),
        (t!("cmd.review_approve").into(), Box::new(ApproveReview)),
        (
            t!("cmd.review_request_changes").into(),
            Box::new(RequestChanges),
        ),
        (t!("cmd.discard_draft").into(), Box::new(DiscardDraft)),
        (t!("cmd.description").into(), Box::new(ShowDescription)),
        (t!("cmd.diff").into(), Box::new(ShowDiff)),
        (t!("cmd.comments").into(), Box::new(ShowComments)),
        (t!("cmd.commits").into(), Box::new(ShowCommits)),
        (t!("cmd.artifacts").into(), Box::new(ShowArtifacts)),
        (t!("cmd.toggle_files").into(), Box::new(ToggleFileTree)),
        (t!("cmd.toggle_checks").into(), Box::new(ToggleChecks)),
        (
            t!("cmd.toggle_whitespace").into(),
            Box::new(ToggleHideWhitespace),
        ),
        (t!("cmd.prev_step").into(), Box::new(PrevStep)),
        (t!("cmd.next_step").into(), Box::new(NextStep)),
        (t!("cmd.toggle_pr").into(), Box::new(ToggleRightPane)),
        (t!("cmd.toggle_agents").into(), Box::new(ToggleAgentPane)),
        (t!("cmd.toggle_list").into(), Box::new(ToggleListPane)),
        (t!("cmd.toggle_zoom").into(), Box::new(ToggleZoom)),
        (t!("cmd.quit").into(), Box::new(Quit)),
    ]
}

pub struct CommandPalette {
    state: Entity<AppState>,
    command: Entity<CommandState>,
}

impl EventEmitter<DismissEvent> for CommandPalette {}

impl CommandPalette {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let command = cx.new(|cx| CommandState::new(window, cx));
        command.update(cx, |c, cx| c.focus(window, cx));
        cx.observe(&command, |_, _, cx| cx.notify()).detach();
        Self { state, command }
    }
}

impl Render for CommandPalette {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let query = self.command.read(cx).query(cx).to_string();
        let dismiss = {
            let this = cx.entity().downgrade();
            move |cx: &mut gpui::App| {
                this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
            }
        };
        let mut palette_view = Command::new(&self.command)
            .filterable(false)
            .bordered(false)
            .max_h(px(420.))
            .on_cancel({
                let dismiss = dismiss.clone();
                move |_, cx| dismiss(cx)
            });
        if let Some(pr_query) = query.strip_prefix('#') {
            let state = self.state.read(cx);
            let texts: Vec<String> = state
                .prs
                .iter()
                .map(|pr| format!("{} {} {}", pr.key.number, pr.title, pr.key))
                .collect();
            let order = rank(pr_query, texts.iter().map(|t| [t.as_str()]));
            let keys: Rc<Vec<_>> =
                Rc::new(order.iter().map(|&i| state.prs[i].key.clone()).collect());
            palette_view = palette_view
                .placeholder(t!("palette.pr_placeholder").to_string())
                .items(order.iter().map(|&i| {
                    let pr = &state.prs[i];
                    CommandItem::new().label(format!(
                        "#{}  {}  ·  {}/{}",
                        pr.key.number, pr.title, pr.key.owner, pr.key.repo
                    ))
                }))
                .on_confirm({
                    let state = self.state.clone();
                    let dismiss = dismiss.clone();
                    move |ix, _, cx| {
                        if let Some(key) = keys.get(ix.row).cloned() {
                            state.update(cx, |s, cx| s.select(key, cx));
                        }
                        dismiss(cx)
                    }
                });
        } else {
            let commands = commands();
            let order = rank(
                &query,
                commands.iter().map(|(label, action)| {
                    [label.as_str(), command_id(action.name()).unwrap_or("")]
                }),
            );
            let mut commands: Vec<_> = commands.into_iter().map(Some).collect();
            let mono = cx.theme().mono_font_family.clone();
            palette_view =
                palette_view
                    .placeholder(t!("palette.placeholder").to_string())
                    .items(order.into_iter().filter_map(|i| {
                        let (label, action) = commands[i].take()?;
                        let id = command_id(action.name()).unwrap_or_default();
                        let row_action = action.boxed_clone();
                        let mono = mono.clone();
                        let muted = c(p.muted);
                        let row_label = label.clone();
                        Some(CommandItem::new().label(label).action(action).child(
                            move |window, _| {
                                h_flex()
                                    .w_full()
                                    .gap_2()
                                    .child(div().flex_none().child(row_label.clone()))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .font_family(mono.clone())
                                            .text_size(text::XS)
                                            .text_color(muted)
                                            .child(id),
                                    )
                                    .children(Kbd::binding_for_action(
                                        row_action.as_ref(),
                                        None,
                                        window,
                                    ))
                            },
                        ))
                    }))
                    .on_confirm(move |_, _, cx| dismiss(cx));
        }
        div()
            .debug_selector(|| "command-palette".into())
            .w(px(560.))
            .bg(c(p.bg))
            .border_1()
            .border_color(c(p.line))
            .rounded(radius::LG)
            .shadow_lg()
            .overflow_hidden()
            .child(palette_view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subsequences_match_and_word_starts_rank_first() {
        assert!(fuzzy_score("opgh", "Open on GitHub").is_some());
        assert!(fuzzy_score("xyz", "Open on GitHub").is_none());
        let texts = ["Show diff", "Toggle file list", "Diff"].map(|t| [t]);
        assert_eq!(rank("dif", texts), vec![2, 0]);
        assert_eq!(rank("", texts), vec![0, 1, 2]);
        assert_eq!(rank("tfl", texts), vec![1]);
    }

    #[test]
    fn either_the_title_or_the_command_id_matches() {
        let items = [
            ["Open settings", "periscope.settings.open"],
            ["Show diff", "periscope.pr.showDiff"],
        ];
        assert_eq!(rank("pr.show", items), vec![1]);
        assert_eq!(rank("settings", items), vec![0]);
    }
}
