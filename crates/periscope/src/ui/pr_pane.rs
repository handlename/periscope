use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Context, ElementId, Entity, FontWeight, InteractiveElement,
    IntoElement, MouseDownEvent, ParentElement, Pixels, Render, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px, relative,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::diff::{
    Diff, DiffAnnotation, DiffChangeIndicator, DiffDecoration, DiffFileStatus, DiffGutterMarker,
    DiffLinePosition, DiffLineRange, DiffSide, DiffSpanHighlight, DiffState,
};
use gpui_component::input::{InputEvent, InputState, Textarea, TextareaState};
use gpui_component::link::Link;
use gpui_component::menu::DropdownMenu;
use gpui_component::scroll::ScrollableElement;
use gpui_component::tab::{Tab, TabBar};
use gpui_component::{ActiveTheme, Disableable, Icon, Selectable, Sizable, h_flex, v_flex};
use periscope_core::checks::{CheckState, Tally, group};
use periscope_core::commit_links::CommitRef;
use periscope_core::diff::{DiffLine, Side, lines_between, range_includes};
use periscope_core::emoji::Completion;
use periscope_core::find::DiffMatch;
use periscope_core::note::{Effort, PointTarget, Severity};
use periscope_core::pr::{CiState, PrKey, PrSummary};
use periscope_core::prompt::{CommitInfo, FileChange};
use periscope_core::suggestion;
use rust_i18n::t;

use crate::app_state::{AppState, CommitBody, Draft, FileAt, PrBody, ThreadsBody, UnsentTarget};
use crate::github::{Artifact, ArtifactKind, DraftComment, ReviewEvent};
use crate::icons::IconName;
use crate::theme::{Palette, c, palette};
use crate::theme::{alpha, radius, text};
use crate::ui::find::{self, FindBar, FindOp, Findable};
use crate::ui::review_form::{Dismissed, ReviewForm, Submitted};
use crate::ui::threads::{self, JumpToThread, ThreadsView};
use crate::ui::{artifacts, commits, details, diff_view, emoji, kit, markdown_preview, suggest};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrTab {
    Description,
    Diff,
    Comments,
    Commits,
    Artifacts,
}

/// The diff of a PR, with what is worked out from its files once.
struct BuiltDiff {
    state: Entity<DiffState>,
    /// The added lines, whose sign the gutter draws.
    added: Rc<HashSet<DiffLinePosition>>,
    markers: diff_view::LineMarkers,
}

pub struct PrPane {
    state: Entity<AppState>,
    pub tab: PrTab,
    /// The PR `tab` was opened for. Another PR starts on its description.
    tab_pr: Option<PrKey>,
    pub(crate) show_files: bool,
    /// Whether the CI checks are listed under their bar.
    pub(crate) show_checks: bool,
    /// The stacks opened under the PR's header, by their bottom PR.
    open_stacks: HashSet<PrKey>,
    /// Folders folded shut in the diff's file tree.
    pub(crate) collapsed_dirs: HashSet<String>,
    /// Narrows the diff's file tree to the paths containing its text.
    pub(crate) files_filter: Entity<InputState>,
    diffs: HashMap<PrKey, BuiltDiff>,
    /// Whether the diffs were built without whitespace changes.
    diffs_hide_whitespace: bool,
    /// The `Settings::collapsed_files` the diffs were built with.
    diffs_collapsed_files: Vec<String>,
    /// The `AppState::refreshes` count each diff was built at.
    diff_refreshes: HashMap<PrKey, u64>,
    /// The lines of the review point last opened in the diff.
    pub(crate) highlight: Option<(PrKey, DiffLineRange)>,
    /// Where the diff scrolls to once it is drawn.
    scroll_to: Option<(PrKey, DiffLinePosition)>,
    /// The last new line of the range `scroll_to` starts, when the range is
    /// to sit in the middle of the view rather than at its top.
    center_end: Option<usize>,
    /// The diff's height in its last frame, which centering divides.
    diff_height: Rc<std::cell::Cell<Pixels>>,
    /// The width the tabs have, measured as they are drawn.
    tab_room: Rc<std::cell::Cell<Pixels>>,
    /// Tracks a copy of all the tabs, drawn with no height, for their widths.
    tab_measure: gpui::ScrollHandle,
    /// The diff line last clicked, which opens in the editor.
    pub(crate) line: Option<(PrKey, DiffLinePosition)>,
    /// The diff line the pointer is on, or was last on while in the diff.
    pub(crate) hovered: Option<(PrKey, DiffLinePosition)>,
    /// The lines under the pointer when the last drag in the diff started
    /// and ended, which a text selection gives no location for.
    pub(crate) dragged: Option<(PrKey, DiffLinePosition, Option<DiffLinePosition>)>,
    /// The lines selected in the diff as last drawn.
    shown_selection: Option<DiffLineRange>,
    /// The lines that were selected when the mouse was last pressed in the
    /// diff. The press itself clears the selection, also on the "+" button
    /// that comments on it.
    pressed_selection: Option<DiffLineRange>,
    /// The line a draft is being written on.
    pub editor: Option<DraftEditor>,
    pub review_form: Option<Entity<ReviewForm>>,
    pub threads: Entity<ThreadsView>,
    /// Folded sections of descriptions the user opened or closed.
    details: details::Toggled,
    /// Review threads in the diff the user folded or unfolded; a resolved
    /// thread starts folded, others open.
    pub(crate) thread_folds: HashSet<u64>,
    pub find: FindBar,
    /// The commit the Commits tab shows instead of its list, with the PR it
    /// was opened from.
    pub(crate) open_commit: Option<(PrKey, CommitRef)>,
    /// The commit last opened from each PR, marked in its list.
    last_commit: HashMap<PrKey, CommitRef>,
    commit_diffs: HashMap<CommitRef, Entity<DiffState>>,
    /// The Markdown file the Diff tab shows rendered instead of the diff.
    pub(crate) open_preview: Option<FileAt>,
    /// The artifact (by its number) the Artifacts tab shows instead of its
    /// list, with the PR it is on.
    pub(crate) open_artifact: Option<(PrKey, u64)>,
    /// The artifact last opened on each PR, marked in its list.
    last_artifact: HashMap<PrKey, u64>,
    _subscriptions: Vec<Subscription>,
}

pub struct DraftEditor {
    pub key: PrKey,
    /// The lines the comment is on; it is shown under the last.
    pub range: DiffLineRange,
    pub position: DiffLinePosition,
    pub input: Entity<TextareaState>,
    /// Whether the comment is shown rendered instead of being edited.
    pub preview: bool,
    /// Holds the keyboard while the comment is previewed, so the editor's
    /// keys still reach it: its input is not drawn then.
    preview_focus: gpui::FocusHandle,
    /// The emoji offered for the `:name` being typed.
    pub emoji: Option<Completion>,
    /// The draft or draft reply being edited, which the comment replaces
    /// when saved.
    pub editing: Option<u64>,
    /// The draft the comment is a reply to. The editor is then shown in
    /// that draft's box, and `range` is the draft's.
    pub reply_to: Option<u64>,
    /// Whether the comment is on the whole file of `range`'s path, shown
    /// under its header, rather than on the lines.
    pub on_file: bool,
    _subscription: Subscription,
}

impl DraftEditor {
    /// What the comment is written on, which its text is kept under when
    /// the editor closes unsent.
    pub fn target(&self) -> UnsentTarget {
        if let Some(id) = self.editing {
            UnsentTarget::Draft(id)
        } else if let Some(id) = self.reply_to {
            UnsentTarget::DraftReply(id)
        } else if self.on_file {
            UnsentTarget::File(self.range.path().to_string())
        } else {
            UnsentTarget::Lines {
                path: self.range.path().to_string(),
                start: (side_of(self.range.side()), self.range.start() as u32),
                end: (side_of(self.range.end_side()), self.range.end() as u32),
            }
        }
    }

    /// The fill on the lines a draft of several lines is being written on:
    /// they stay selected until it is saved or cancelled, as on GitHub.
    pub fn decoration(&self, cx: &App) -> Option<DiffDecoration> {
        let range = &self.range;
        (self.reply_to.is_none()
            && !self.on_file
            && (range.start() != range.end() || range.side() != range.end_side()))
        .then(|| {
            DiffDecoration::new(range.clone())
                .with_background(c(palette(cx).accent).opacity(alpha::SELECTED))
        })
    }
}

const EDITOR_ID: &str = "draft-editor";
/// The prefix of the annotation ids of comments closed unsent.
const UNSENT_ID: &str = "unsent";
pub(crate) const LINE_EDITOR_ID: &str = "diff-open-line";
const LINE_COMMENT_ID: &str = "diff-comment-line";
const FILE_COMMENT_ID: &str = "diff-comment-file";
const PREVIEW_ID: &str = "diff-preview-file";
const INLINE_THREAD: &str = "inline-thread-";
const POINT_MARKER: &str = "review-point-";

/// Asks for the review point at this index among all of the note's to be
/// focused in the note, from its marker in the diff's gutter.
pub struct FocusPoint(pub usize);

impl gpui::EventEmitter<FocusPoint> for PrPane {}

/// The lines `text` was selected on by dragging from `from` to `to`, in the
/// file with `patch`.
pub(crate) fn dragged_lines(
    patch: Option<&str>,
    from: &DiffLinePosition,
    to: &DiffLinePosition,
    text: &str,
) -> Option<DiffLineRange> {
    if from.path() != to.path() {
        return None;
    }
    let (start, end) = if from.side() == to.side() {
        (from.line().min(to.line()), from.line().max(to.line()))
    } else {
        // The text selection stays on the side it started on.
        let at = |p: &DiffLinePosition| (side_of(p.side()), p.line() as u32);
        let (start, end) = lines_between(patch?, at(from), at(to))?;
        (start as usize, end as usize)
    };
    // A drag that stops before the first character of a line selects nothing
    // on it.
    let end = if text.ends_with('\n') && start < end {
        end - 1
    } else {
        end
    };
    Some(DiffLineRange::new(
        from.path().clone(),
        from.side(),
        start,
        end,
    ))
}

fn side_of(side: DiffSide) -> Side {
    match side {
        DiffSide::Original => Side::Left,
        DiffSide::Modified => Side::Right,
    }
}

fn diff_side(side: Side) -> DiffSide {
    match side {
        Side::Left => DiffSide::Original,
        Side::Right => DiffSide::Modified,
    }
}

fn position_of(comment: &DraftComment) -> DiffLinePosition {
    DiffLinePosition::new(
        comment.path.clone(),
        diff_side(comment.side),
        comment.line as usize,
    )
}

/// The range a comment on the whole file at `path` is kept under.
fn file_range(path: &str) -> DiffLineRange {
    DiffLineRange::new(path.to_string(), DiffSide::Modified, 0, 0)
}

/// The lines a comment kept unsent on `target` is on, or None when it is
/// not on lines.
fn range_of_target(target: &UnsentTarget) -> Option<DiffLineRange> {
    match target {
        UnsentTarget::Lines { path, start, end } => Some(
            DiffLineRange::new(
                path.clone(),
                diff_side(start.0),
                start.1 as usize,
                end.1 as usize,
            )
            .with_end_side(diff_side(end.0)),
        ),
        _ => None,
    }
}

/// The range the editor of a draft with `comment` is opened on.
fn range_of_draft(comment: &DraftComment) -> DiffLineRange {
    if comment.on_file {
        return file_range(&comment.path);
    }
    range_of(comment).unwrap_or_else(|| {
        let at = position_of(comment);
        DiffLineRange::new(at.path().clone(), at.side(), at.line(), at.line())
    })
}

/// The lines a multi-line draft covers, to mark in the diff.
fn range_of(comment: &DraftComment) -> Option<DiffLineRange> {
    let start = comment.start_line?;
    Some(
        DiffLineRange::new(
            comment.path.clone(),
            diff_side(comment.start_side.unwrap_or(comment.side)),
            start as usize,
            comment.line as usize,
        )
        .with_end_side(diff_side(comment.side)),
    )
}

impl PrPane {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let threads = cx.new(|cx| ThreadsView::new(state.clone(), window, cx));
        let find = FindBar::new(find::Pane::Pr, window, cx);
        let files_filter = cx
            .new(|cx| InputState::new(window, cx).placeholder(t!("diff.filter_files").to_string()));
        let subscriptions = vec![
            cx.subscribe(&files_filter, |_, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    cx.notify()
                }
            }),
            find::subscribe(&find.input, window, cx),
            cx.subscribe(&threads, |this, _, e: &JumpToThread, cx| {
                this.jump_to_thread(e.0, cx)
            }),
            // A reply box opened or closed in a thread shown in the diff.
            cx.observe(&threads, |_, _, cx| cx.notify()),
            cx.observe(&state, |this, state, cx| {
                // Drop diffs whose PR body was refetched or dropped.
                let state = state.read(cx);
                let built = &this.diff_refreshes;
                this.diffs.retain(|k, _| {
                    matches!(state.bodies.get(k), Some(PrBody::Loaded { .. }))
                        && state.refreshes.get(k) == built.get(k)
                });
                if state.selected != this.tab_pr {
                    this.set_tab(PrTab::Description, cx);
                }
                cx.notify();
            }),
        ];
        let tab_pr = state.read(cx).selected.clone();
        Self {
            state,
            tab: PrTab::Description,
            tab_pr,
            show_files: true,
            show_checks: false,
            open_stacks: HashSet::new(),
            collapsed_dirs: HashSet::new(),
            files_filter,
            diffs: HashMap::new(),
            diffs_hide_whitespace: false,
            diffs_collapsed_files: Vec::new(),
            diff_refreshes: HashMap::new(),
            highlight: None,
            scroll_to: None,
            center_end: None,
            diff_height: Rc::default(),
            tab_room: Rc::default(),
            tab_measure: gpui::ScrollHandle::new(),
            line: None,
            hovered: None,
            dragged: None,
            shown_selection: None,
            pressed_selection: None,
            editor: None,
            review_form: None,
            threads,
            details: details::Toggled::new(),
            thread_folds: HashSet::new(),
            find,
            open_commit: None,
            last_commit: HashMap::new(),
            commit_diffs: HashMap::new(),
            open_preview: None,
            open_artifact: None,
            last_artifact: HashMap::new(),
            _subscriptions: subscriptions,
        }
    }

    /// Shows `commit` in the Commits tab, fetching it if it is not loaded.
    pub fn open_commit(&mut self, commit: CommitRef, cx: &mut Context<Self>) {
        let Some(key) = self.state.read(cx).selected.clone() else {
            return;
        };
        self.state
            .update(cx, |s, cx| s.load_commit(commit.clone(), cx));
        self.last_commit.insert(key.clone(), commit.clone());
        self.open_commit = Some((key, commit));
        self.set_tab(PrTab::Commits, cx);
    }

    /// Shows the artifact numbered `number` on the selected PR in the
    /// Artifacts tab.
    pub fn open_artifact(&mut self, number: u64, cx: &mut Context<Self>) {
        let Some(key) = self.state.read(cx).selected.clone() else {
            return;
        };
        self.last_artifact.insert(key.clone(), number);
        self.open_artifact = Some((key, number));
        self.set_tab(PrTab::Artifacts, cx);
    }

    /// Goes back from an artifact to the PR's list of artifacts.
    pub fn close_artifact(&mut self, cx: &mut Context<Self>) {
        self.open_artifact = None;
        cx.notify();
    }

    /// The Artifacts tab: the open artifact, or the list.
    fn artifacts_tab(
        &mut self,
        key: &PrKey,
        artifacts: &[Artifact],
        head_sha: &str,
        scroll: &gpui::ScrollHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let open = self
            .open_artifact
            .as_ref()
            .filter(|(k, _)| k == key)
            .and_then(|(_, n)| artifacts.iter().find(|a| a.number == *n));
        let Some(artifact) = open else {
            let pane = cx.entity().downgrade();
            return artifacts::list(
                artifacts,
                head_sha,
                self.last_artifact.get(key).copied(),
                scroll,
                Rc::new(move |number, _, cx| {
                    pane.update(cx, |this, cx| this.open_artifact(number, cx))
                        .ok();
                }),
                p,
                mono,
            );
        };
        let markdown = (artifact.kind == ArtifactKind::Markdown).then(|| {
            let pane = cx.entity().downgrade();
            let on_toggle: details::OnToggle = Rc::new(move |id, cx| {
                pane.update(cx, |this, cx| {
                    details::flip(&mut this.details, id);
                    cx.notify();
                })
                .ok();
            });
            let body = super::CommitLinks::of(self.state.read(cx), key).apply(&artifact.body);
            details::render(
                &format!("artifact-{}-{}", key.file_stem(), artifact.number),
                &body,
                &self.details,
                &on_toggle,
                &|id, text| {
                    super::find::view(
                        super::find::Pane::Pr,
                        SharedString::from(id),
                        threads::linked(&text, key),
                    )
                    .image_source(crate::images::source)
                    .selectable(true)
                },
                p,
            )
        });
        let pane = cx.entity().downgrade();
        artifacts::view(
            key,
            artifact,
            head_sha,
            markdown,
            scroll,
            move |_, cx| {
                pane.update(cx, |this, cx| this.close_artifact(cx)).ok();
            },
            p,
            mono,
        )
    }

    /// Goes back from a commit to the PR's list of commits.
    pub fn close_commit(&mut self, cx: &mut Context<Self>) {
        self.open_commit = None;
        cx.notify();
    }

    /// Shows the Markdown file at `path` rendered as it is at the PR's head,
    /// in the Diff tab, fetching it if it is not loaded.
    pub fn open_preview(&mut self, path: &str, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let Some(key) = state.selected.clone() else {
            return;
        };
        let rev = match state.bodies.get(&key) {
            Some(PrBody::Loaded { meta, .. }) => meta.head_sha.clone(),
            _ => return,
        };
        let file = FileAt {
            key,
            path: path.to_string(),
            rev,
        };
        self.state.update(cx, |s, cx| s.load_file(file.clone(), cx));
        self.open_preview = Some(file);
        self.set_tab(PrTab::Diff, cx);
    }

    /// Goes back to the diff from a Markdown preview, or else previews the
    /// Markdown file of the diff line under the pointer, the line last
    /// clicked, or the diff's first Markdown file.
    pub fn toggle_markdown_preview(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let Some(key) = state.selected.clone() else {
            return;
        };
        if self.tab == PrTab::Diff && self.shown_preview(&key).is_some() {
            self.close_preview(cx);
            return;
        }
        let Some(PrBody::Loaded { files, .. }) = state.bodies.get(&key) else {
            return;
        };
        let previewable = |path: &str| {
            files.iter().any(|f| {
                f.filename == path
                    && f.status != "removed"
                    && markdown_preview::is_markdown(&f.filename)
            })
        };
        let at_line = [&self.hovered, &self.line]
            .into_iter()
            .flatten()
            .filter(|(k, _)| k == &key)
            .map(|(_, at)| at.path().to_string())
            .find(|path| previewable(path));
        let first = || {
            files
                .iter()
                .map(|f| f.filename.clone())
                .find(|path| previewable(path))
        };
        if let Some(path) = at_line.or_else(first) {
            self.open_preview(&path, cx);
        }
    }

    /// Goes back from a Markdown preview to the diff.
    pub fn close_preview(&mut self, cx: &mut Context<Self>) {
        self.open_preview = None;
        cx.notify();
    }

    /// The Markdown file the Diff tab shows rendered for `key`, if one is open.
    fn shown_preview(&self, key: &PrKey) -> Option<&FileAt> {
        self.open_preview.as_ref().filter(|f| &f.key == key)
    }

    fn commit_list(
        &self,
        key: &PrKey,
        commits: &[CommitInfo],
        scroll: &gpui::ScrollHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pane = cx.entity().downgrade();
        commits::list(
            key,
            commits,
            self.last_commit.get(key),
            scroll,
            Rc::new(move |commit, _, cx| {
                pane.update(cx, |this, cx| this.open_commit(commit, cx))
                    .ok();
            }),
            palette(cx),
            cx.theme().mono_font_family.clone(),
        )
    }

    fn commit_view(
        &mut self,
        key: &PrKey,
        commit: &CommitRef,
        commits: &[CommitInfo],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.state.read(cx);
        let body = state.commit_bodies.get(commit).cloned();
        let hide = state.settings.hide_whitespace;
        let links = super::CommitLinks::of(state, key);
        let in_pr = commit.owner.eq_ignore_ascii_case(&key.owner)
            && commit.repo.eq_ignore_ascii_case(&key.repo)
            && commits.iter().any(|c| c.sha.starts_with(&commit.sha));
        let diff = match &body {
            Some(CommitBody::Loaded(detail)) => Some(
                self.commit_diffs
                    .entry(commit.clone())
                    .or_insert_with(|| {
                        let files = diff_view::shown_files(&detail.files, hide);
                        diff_view::new_state(&files, &HashSet::new(), cx)
                    })
                    .clone(),
            ),
            _ => None,
        };
        let pane = cx.entity().downgrade();
        commits::view(
            commit,
            body.as_ref(),
            in_pr,
            diff,
            &links,
            move |_, cx| {
                pane.update(cx, |this, cx| this.close_commit(cx)).ok();
            },
            palette(cx),
            cx.theme().mono_font_family.clone(),
        )
    }

    /// The commit the Commits tab shows for `key`, if one is open.
    fn shown_commit(&self, key: &PrKey) -> Option<&CommitRef> {
        self.open_commit
            .as_ref()
            .filter(|(k, _)| k == key)
            .map(|(_, c)| c)
    }

    /// Shows the diff at a review point's lines on the new side, in the
    /// middle of the view, and marks them.
    pub fn reveal(&mut self, target: &PointTarget, cx: &mut Context<Self>) {
        let Some(key) = self.state.read(cx).selected.clone() else {
            return;
        };
        let (start, end) = (target.start as usize, target.end as usize);
        self.highlight = Some((
            key.clone(),
            DiffLineRange::new(target.path.clone(), DiffSide::Modified, start, end),
        ));
        self.scroll_to = Some((
            key,
            DiffLinePosition::new(target.path.clone(), DiffSide::Modified, start),
        ));
        self.center_end = Some(end);
        self.tab = PrTab::Diff;
        cx.notify();
    }

    /// Marks a review point's lines on the new side without scrolling, as
    /// clicking its marker in the gutter does.
    pub fn mark(&mut self, target: &PointTarget, cx: &mut Context<Self>) {
        let Some(key) = self.state.read(cx).selected.clone() else {
            return;
        };
        self.highlight = Some((
            key,
            DiffLineRange::new(
                target.path.clone(),
                DiffSide::Modified,
                target.start as usize,
                target.end as usize,
            ),
        ));
        cx.notify();
    }

    /// Shows the review thread with root comment `id` in the diff: its lines
    /// marked and scrolled to, and the thread unfolded.
    pub fn jump_to_thread(&mut self, id: u64, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let Some(key) = state.selected.clone() else {
            return;
        };
        let Some(ThreadsBody::Loaded {
            review, resolved, ..
        }) = state.threads.get(&key)
        else {
            return;
        };
        let Some(root) = review.iter().map(|t| &t.root).find(|c| c.id == id) else {
            return;
        };
        let Some(end) = root.line.map(|l| l as usize) else {
            return;
        };
        let side = diff_side(root.side.unwrap_or(Side::Right));
        let start = root.start_line.map_or(end, |l| l as usize);
        let path = root.path.clone();
        // Folded is resolved XOR in `thread_folds`.
        if resolved.contains(&id) {
            self.thread_folds.insert(id);
        } else {
            self.thread_folds.remove(&id);
        }
        self.highlight = Some((
            key.clone(),
            DiffLineRange::new(path.clone(), side, start, end),
        ));
        self.scroll_to = Some((key, DiffLinePosition::new(path, side, end)));
        self.center_end = None;
        self.set_tab(PrTab::Diff, cx);
    }

    /// A gutter marker for each review point of the note on `key` whose
    /// lines the diff shows, at the first of them it shows, and each
    /// point's severity by its index among the note's points.
    fn point_markers(
        &self,
        diff: &Entity<DiffState>,
        key: &PrKey,
        cx: &App,
    ) -> (Vec<DiffGutterMarker>, HashMap<usize, Severity>) {
        let Some(note) = self
            .state
            .read(cx)
            .records
            .get(key)
            .and_then(|r| r.note.as_ref())
        else {
            return Default::default();
        };
        let diff = diff.read(cx);
        let mut points: Vec<(usize, &periscope_core::note::ReviewPoint, DiffLinePosition)> = note
            .review_points
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.withdrawn)
            .filter_map(|(ix, r)| {
                let t = r.target()?;
                let at = (t.start..=t.end.max(t.start))
                    .map(|l| DiffLinePosition::new(t.path.clone(), DiffSide::Modified, l as usize))
                    .find(|at| diff.has_line(at))?;
                Some((ix, r, at))
            })
            .collect();
        points.sort_by_key(|(_, r, _)| r.severity);
        let severities = points.iter().map(|(ix, r, _)| (*ix, r.severity)).collect();
        let markers = points
            .into_iter()
            .map(|(ix, r, at)| {
                DiffGutterMarker::new(SharedString::from(format!("{POINT_MARKER}{ix}")), at)
                    .with_label(r.title.clone())
            })
            .collect();
        (markers, severities)
    }

    /// How many code rows the diff shows below its pinned file header: its
    /// height in the last frame, or the window's before it was first drawn,
    /// over the row height the diff lays its lines out at.
    fn visible_rows(&self, window: &Window, cx: &App) -> usize {
        let height = match self.diff_height.get() {
            h if h > px(0.) => h,
            _ => window.viewport_size().height,
        };
        let font = window.rem_size() * (f32::from(cx.theme().mono_font_size) / 16.);
        let row = font * 1.6;
        // The pinned file header takes about two rows.
        ((height / row).floor() as usize).saturating_sub(2)
    }

    pub fn set_tab(&mut self, tab: PrTab, cx: &mut Context<Self>) {
        self.tab = tab;
        // Kept here so a tab opened along with another PR (the comments, from
        // a toast) is not reset once the selection's change is observed.
        self.tab_pr = self.state.read(cx).selected.clone();
        let files = self.diff_files(cx);
        self.find.search(files.as_deref(), cx);
        cx.notify();
    }

    #[cfg(test)]
    pub fn diffs_for_test(&self, key: &PrKey) -> Option<Entity<DiffState>> {
        self.diffs.get(key).map(|d| d.state.clone())
    }

    /// The id and label of each line's button that opens it in the editor.
    #[cfg(test)]
    pub fn line_markers_for_test(&self, key: &PrKey, cx: &App) -> Vec<(String, String)> {
        let built = &self.diffs[key];
        let markers = built.markers.shown(built.state.read(cx));
        markers
            .iter()
            .map(|m| (m.id().to_string(), m.label().to_string()))
            .collect()
    }

    /// The text selected in the diff, with its lines: those selected by
    /// line, or else those a text selection was dragged across, when known.
    pub fn selected_lines(&self, cx: &App) -> Option<(Option<DiffLineRange>, String)> {
        if self.tab != PrTab::Diff {
            return None;
        }
        let key = self.state.read(cx).selected.as_ref()?;
        let diff = self.diffs.get(key)?.state.read(cx);
        let text = diff.selected_text(cx);
        if text.trim().is_empty() {
            return None;
        }
        Some((self.selected_range(key, cx), text))
    }

    /// The lines selected in the diff of `key`: by line number, or else those
    /// a text selection was dragged across, when known.
    fn selected_range(&self, key: &PrKey, cx: &App) -> Option<DiffLineRange> {
        let diff = self.diffs.get(key)?.state.read(cx);
        if let Some(range) = diff.selected_lines() {
            return Some(range);
        }
        let text = diff.selected_text(cx);
        if text.is_empty() {
            return None;
        }
        let (_, from, to) = self.dragged.as_ref().filter(|(k, _, _)| k == key)?;
        let to = to.as_ref()?;
        dragged_lines(self.patch(key, from.path(), cx), from, to, &text)
    }

    /// The patch of the file at `path` in the PR `key`.
    fn patch<'a>(&self, key: &PrKey, path: &str, cx: &'a App) -> Option<&'a str> {
        match self.state.read(cx).bodies.get(key)? {
            PrBody::Loaded { files, .. } => {
                files.iter().find(|f| f.filename == path)?.patch.as_deref()
            }
            _ => None,
        }
    }

    /// The lines to comment on when the "+" button at `range` is clicked: the
    /// lines selected when it was pressed, if the button is on one of them.
    fn range_to_comment(&mut self, key: &PrKey, range: &DiffLineRange, cx: &App) -> DiffLineRange {
        let pressed = self.pressed_selection.take();
        let at = (side_of(range.side()), range.start() as u32);
        pressed
            .filter(|_| (range.side(), range.start()) == (range.end_side(), range.end()))
            .filter(|p| {
                p.path() == range.path()
                    && self.patch(key, p.path(), cx).is_some_and(|patch| {
                        range_includes(
                            patch,
                            (side_of(p.side()), p.start() as u32),
                            (side_of(p.end_side()), p.end() as u32),
                            at,
                        )
                    })
            })
            .unwrap_or_else(|| range.clone())
    }

    /// The selected PR's files while the diff is shown.
    fn diff_files(&self, cx: &App) -> Option<Vec<FileChange>> {
        if self.tab != PrTab::Diff {
            return None;
        }
        let state = self.state.read(cx);
        match state.bodies.get(state.selected.as_ref()?)? {
            PrBody::Loaded { files, .. } => Some(files.clone()),
            _ => None,
        }
    }

    /// Starts a draft on the selected lines. A selection of several lines
    /// becomes a comment on that range, shown under its last line.
    pub fn open_editor(
        &mut self,
        range: &DiffLineRange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_editor(range, false, None, None, window, cx);
    }

    /// Starts a draft on the whole file at `path`, shown under its header.
    pub fn open_file_editor(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.start_editor(&file_range(path), true, None, None, window, cx);
    }

    /// Starts a reply to draft `id` of the selected PR, in the draft's box.
    pub fn reply_to_draft(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.selected_draft(id, cx) else {
            return;
        };
        let comment = draft.comment.clone();
        self.start_editor(
            &range_of_draft(&comment),
            comment.on_file,
            None,
            Some(id),
            window,
            cx,
        );
    }

    /// Draft `id` of the selected PR.
    fn selected_draft(&self, id: u64, cx: &App) -> Option<Draft> {
        let state = self.state.read(cx);
        state
            .selected
            .as_ref()
            .and_then(|k| state.drafts.get(k))
            .and_then(|ds| ds.iter().find(|d| d.id == id))
            .cloned()
    }

    /// Opens the editor on `range` (or its file), or on draft `editing`
    /// with its comment `.1`, as a reply to draft `reply_to` when given.
    /// What was written there and closed unsent comes back in it; an editor
    /// already open closes and keeps its text.
    fn start_editor(
        &mut self,
        range: &DiffLineRange,
        on_file: bool,
        editing: Option<(u64, String)>,
        reply_to: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = self.state.read(cx).selected.clone() else {
            return;
        };
        self.close_editor(cx);
        let position = DiffLinePosition::new(range.path().clone(), range.end_side(), range.end());
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, super::GROWN_ROWS)
                .placeholder(if reply_to.is_some() {
                    t!("threads.reply_placeholder").to_string()
                } else if on_file {
                    t!("draft.file_placeholder").to_string()
                } else {
                    t!("draft.placeholder").to_string()
                })
        });
        // Cmd-Shift-Enter is bound to the single comment; the input keeps
        // Cmd-Enter, and says so with this event.
        let subscription = cx.subscribe(&input, |this, _, event: &InputEvent, cx| match event {
            InputEvent::PressEnter {
                secondary: true,
                shift: false,
            } => this.save_draft(cx),
            InputEvent::Change => {
                this.emoji(true, cx);
                cx.notify();
            }
            _ => {}
        });
        let (editing, body) = editing.unzip();
        let editor = DraftEditor {
            key,
            range: range.clone(),
            position,
            input: input.clone(),
            preview: false,
            preview_focus: cx.focus_handle(),
            emoji: None,
            editing,
            reply_to,
            on_file,
            _subscription: subscription,
        };
        let target = editor.target();
        let text = self
            .state
            .update(cx, |s, _| s.take_unsent(&editor.key, &target))
            .or(body);
        input.update(cx, |s, cx| {
            if let Some(text) = text {
                super::fill(s, text, window, cx);
            }
            s.focus(window, cx);
        });
        self.editor = Some(editor);
        cx.notify();
    }

    /// The emoji offered for the `:name` at the draft's cursor, brought up to
    /// date with the text (see `emoji::refresh`).
    fn emoji(&mut self, changed: bool, cx: &App) -> Option<&mut Completion> {
        let editor = self.editor.as_mut()?;
        let input = editor.input.read(cx);
        emoji::refresh(&mut editor.emoji, input, changed)
    }

    /// Handles a key of the emoji choices; false when none are offered.
    pub fn emoji_key(
        &mut self,
        key: emoji::Key,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(editor) = self.editor.as_mut() else {
            return false;
        };
        let input = editor.input.read(cx);
        let Some(accepted) = emoji::apply(&mut editor.emoji, input, key) else {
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
        let Some(editor) = &self.editor else {
            return;
        };
        emoji::insert(&editor.input, range, chosen, window, cx);
        self.emoji(true, cx);
    }

    /// The code a suggestion in the comment being written starts from. None
    /// where GitHub takes no suggestion: on a whole file or deleted lines.
    fn suggested_code(&self, cx: &App) -> Option<String> {
        let editor = self.editor.as_ref()?;
        let range = &editor.range;
        if editor.on_file
            || range.side() != DiffSide::Modified
            || range.end_side() != DiffSide::Modified
        {
            return None;
        }
        let (start, end) = (range.start(), range.end());
        let lines = lines_of_new_file(
            self.state.read(cx),
            &editor.key,
            range.path(),
            start as u32,
            end as u32,
        );
        suggestion::code(&lines, (end + 1).saturating_sub(start))
    }

    /// Inserts a suggestion block with the lines the comment being written
    /// is on.
    pub fn insert_suggestion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(code) = self.suggested_code(cx) else {
            return;
        };
        if let Some(editor) = self.editor.as_ref().filter(|e| !e.preview) {
            suggest::insert(&editor.input, &code, window, cx);
        }
    }

    /// Switches the text being written between writing and its preview: the
    /// review summary when the keyboard is in the review form or no draft
    /// editor is open, or else the draft comment.
    pub fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = self
            .open_form(cx)
            .filter(|f| self.editor.is_none() || f.read(cx).has_focus(window, cx));
        match form {
            Some(form) => form.update(cx, |f, cx| f.toggle_preview(window, cx)),
            None => self.toggle_editor_preview(window, cx),
        }
    }

    /// Switches the draft editor between writing and the rendered comment.
    fn toggle_editor_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        editor.preview = !editor.preview;
        if editor.preview {
            window.focus(&editor.preview_focus, cx);
        } else {
            editor.input.update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    /// Opens draft `id` of the selected PR in the editor, its comment
    /// written in; saving replaces the draft. `id` may also be a draft
    /// reply, which is edited in its draft's box.
    pub fn edit_draft(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let Some(drafts) = state.selected.as_ref().and_then(|k| state.drafts.get(k)) else {
            return;
        };
        let (comment, reply_to, body) = if let Some(d) = drafts.iter().find(|d| d.id == id) {
            (d.comment.clone(), None, d.comment.body.clone())
        } else if let Some((d, r)) = drafts
            .iter()
            .find_map(|d| Some((d, d.replies.iter().find(|r| r.id == id)?)))
        {
            (d.comment.clone(), Some(d.id), r.body.clone())
        } else {
            return;
        };
        self.start_editor(
            &range_of_draft(&comment),
            comment.on_file,
            Some((id, body)),
            reply_to,
            window,
            cx,
        );
    }

    /// Reopens the editor on the comment kept unsent on `target`.
    pub fn resume_unsent(
        &mut self,
        target: &UnsentTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target {
            UnsentTarget::Lines { .. } => {
                if let Some(range) = range_of_target(target) {
                    self.open_editor(&range, window, cx);
                }
            }
            UnsentTarget::File(path) => self.open_file_editor(path, window, cx),
            UnsentTarget::Draft(id) => self.edit_draft(*id, window, cx),
            UnsentTarget::DraftReply(id) => self.reply_to_draft(*id, window, cx),
            UnsentTarget::Review => self.open_review_form(window, cx),
            // A reply goes on in its thread's own box.
            UnsentTarget::Reply(_) => {}
        }
    }

    /// Forgets the comment kept unsent on `target` of the selected PR.
    pub fn discard_unsent(&mut self, target: &UnsentTarget, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| {
            if let Some(key) = s.selected.clone() {
                s.take_unsent(&key, target);
                cx.notify();
            }
        });
    }

    /// Adds the comment being written to the pending review, or puts it in
    /// the draft (or draft reply) being edited.
    pub fn save_draft(&mut self, cx: &mut Context<Self>) {
        let (editing, reply_to) = match &self.editor {
            Some(e) => (e.editing, e.reply_to),
            None => return,
        };
        if let Some((key, comment, head)) = self.take_comment(cx) {
            self.state.update(cx, |s, cx| match (reply_to, editing) {
                (Some(_), Some(id)) => s.update_draft_reply(&key, id, comment.body, cx),
                (Some(draft), None) => s.add_draft_reply(&key, draft, comment.body, cx),
                (None, Some(id)) => s.update_draft(&key, id, comment, cx),
                (None, None) => s.add_draft(key, comment, head, cx),
            });
        }
    }

    /// Whether the comment being written can be posted on its own: a reply
    /// to a draft, or a draft with replies, waits for the review.
    pub fn can_post(&self, cx: &App) -> bool {
        let Some(editor) = &self.editor else {
            return false;
        };
        if editor.reply_to.is_some() {
            return false;
        }
        editor
            .editing
            .and_then(|id| self.selected_draft(id, cx))
            .is_none_or(|d| d.replies.is_empty())
    }

    /// Posts the comment being written now, on its own; a draft being
    /// edited goes with it.
    pub fn post_comment(&mut self, cx: &mut Context<Self>) {
        if !self.can_post(cx) {
            return;
        }
        let editing = self.editor.as_ref().and_then(|e| e.editing);
        if let Some((key, comment, head)) = self.take_comment(cx) {
            self.state.update(cx, |s, cx| {
                if let Some(id) = editing {
                    s.remove_draft(&key, id, cx);
                }
                s.post_comment(key, comment, head, cx)
            });
        }
    }

    /// Closes the editor and returns its comment with the head it was
    /// written on, unless it is empty.
    fn take_comment(&mut self, cx: &mut Context<Self>) -> Option<(PrKey, DraftComment, String)> {
        let editor = self.editor.as_ref()?;
        let body = editor.input.read(cx).value().trim().to_string();
        let Some(PrBody::Loaded { meta, .. }) = self.state.read(cx).bodies.get(&editor.key) else {
            return None;
        };
        if body.is_empty() {
            return None;
        }
        let head = meta.head_sha.clone();
        let DraftEditor {
            key,
            range,
            on_file,
            ..
        } = self.editor.take()?;
        cx.notify();
        let comment = if on_file {
            DraftComment::on_file(range.path().to_string(), body)
        } else {
            DraftComment::on_lines(
                range.path().to_string(),
                (side_of(range.side()), range.start() as u32),
                (side_of(range.end_side()), range.end() as u32),
                body,
            )
        };
        Some((key, comment, head))
    }

    /// The PRs of the stack `key` is in, bottom first, `key` marked. Those
    /// the search lists select that PR; the others are only shown.
    fn stack_line(&self, key: &PrKey, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let p = palette(cx);
        let state = self.state.read(cx);
        let pool = state.stack_pool();
        let stack = periscope_core::stack::stack_of(key, &pool);
        if stack.is_empty() {
            return None;
        }
        let bottom = stack[0].key.clone();
        let open = self.open_stacks.contains(&bottom);
        let count = stack.len();
        let rows = stack
            .into_iter()
            .enumerate()
            .filter(|_| open)
            .map(|(i, pr)| {
                let id = format!("stack-{}", pr.key.file_stem());
                let current = &pr.key == key;
                let listed = state.summary(&pr.key).is_some();
                let row = h_flex()
                    .id(SharedString::from(id.clone()))
                    .debug_selector(move || id)
                    // Room between the icons for the line that joins them.
                    .h_8()
                    .gap_2()
                    .px_1()
                    .rounded(radius::SM)
                    .text_color(c(if current {
                        p.fg
                    } else if listed {
                        p.accent
                    } else {
                        p.muted
                    }))
                    .when(current, |el| {
                        el.bg(c(p.surface)).font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(kit::stack_rail(
                        p,
                        div()
                            .p_0p5()
                            .child(Icon::new(IconName::GitPullRequest).size_3p5()),
                        (i > 0, i + 1 < count),
                        None,
                    ))
                    .child(format!("#{}", pr.key.number))
                    .child(div().flex_1().truncate().child(pr.title.clone()))
                    .when(pr.is_draft, |el| {
                        el.child(
                            div()
                                .text_color(c(p.muted))
                                .child(t!("list.draft").to_string()),
                        )
                    })
                    .when(!listed, |el| {
                        el.child(
                            div()
                                .text_color(c(p.muted))
                                .child(t!("pr.stack_not_listed").to_string()),
                        )
                    })
                    .child({
                        let url = pr.key.html_url();
                        let id = format!("stack-github-{}", pr.key.file_stem());
                        div()
                            .debug_selector({
                                let id = id.clone();
                                move || id
                            })
                            .child(
                                Button::new(SharedString::from(id))
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Github))
                                    .tooltip(t!("pr.open_github").to_string())
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        cx.open_url(&url);
                                    }),
                            )
                    });
                if current || !listed {
                    return row.into_any_element();
                }
                let state = self.state.clone();
                let target = pr.key.clone();
                row.cursor_pointer()
                    .hover(|el| el.bg(c(p.surface)))
                    .on_click(move |_, _, cx| {
                        state.update(cx, |s, cx| s.select(target.clone(), cx));
                    })
                    .into_any_element()
            });
        Some(
            v_flex()
                .id("pr-stack")
                .debug_selector(|| "pr-stack".into())
                .py_1()
                .gap_0p5()
                .text_size(text::SM)
                .child(
                    h_flex()
                        .id("pr-stack-toggle")
                        .debug_selector(|| "pr-stack-toggle".into())
                        .gap_1()
                        .text_color(c(p.muted))
                        .cursor_pointer()
                        .hover(|el| el.text_color(c(p.fg)))
                        .child(
                            Icon::new(if open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size_3(),
                        )
                        .child(Icon::new(IconName::Layers).size_3())
                        .child(t!("pr.stack_count", count = count).to_string())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.open_stacks.remove(&bottom) {
                                this.open_stacks.insert(bottom.clone());
                            }
                            cx.notify();
                        })),
                )
                .children(rows),
        )
    }

    pub fn toggle_checks(&mut self, cx: &mut Context<Self>) {
        self.show_checks = !self.show_checks;
        cx.notify();
    }

    /// The CI line: a bar of the checks' states and their counts, which
    /// unfolds the workflows and their jobs, each linking to its page. None
    /// for a PR without checks.
    fn checks_view(&self, key: &PrKey, cx: &mut Context<Self>) -> Option<AnyElement> {
        let checks = self.state.read(cx).checks.get(key)?;
        if checks.is_empty() {
            return None;
        }
        let p = palette(cx);
        let tally = Tally::of(checks);
        let total = tally.total() as f32;
        let bar = h_flex()
            .debug_selector(|| "ci-bar".into())
            .flex_none()
            .w(px(CI_BAR_WIDTH))
            .h(px(CI_BAR_HEIGHT))
            .gap_0p5()
            .children(tally.segments().into_iter().map(|(state, n)| {
                div()
                    .h_full()
                    .w(relative(n as f32 / total))
                    .rounded_full()
                    .bg(c(check_color(state, p)))
            }));
        let counts: Vec<String> = tally
            .segments()
            .into_iter()
            .map(|(state, n)| match state {
                CheckState::Failed => t!("ci.n_failed", n = n),
                CheckState::Running => t!("ci.n_running", n = n),
                CheckState::Passed => t!("ci.n_passed", n = n),
                CheckState::Skipped => t!("ci.n_skipped", n = n),
            })
            .map(|s| s.to_string())
            .collect();
        let open = self.show_checks;
        let summary = h_flex()
            .id("ci-summary")
            .debug_selector(|| "ci-summary".into())
            .gap_2()
            .py_0p5()
            .cursor_pointer()
            .text_size(text::SM)
            .text_color(c(p.muted))
            .hover(|el| el.text_color(c(p.fg)))
            .child(
                Icon::new(if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .size_3(),
            )
            .child(t!("ci.checks").to_string())
            .child(bar)
            .child(counts.join(" · "))
            .tooltip(|window, cx| {
                gpui_component::tooltip::Tooltip::new(t!("ci.toggle_tip").to_string())
                    .action(&crate::ui::root::ToggleChecks, None)
                    .build(window, cx)
            })
            .on_click(cx.listener(|this, _, _, cx| this.toggle_checks(cx)));
        let list = open.then(|| {
            let row = |id: String, state: CheckState, name: String, url: Option<String>| {
                h_flex()
                    .gap_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex_none()
                            .text_color(c(check_color(state, p)))
                            .child(Icon::new(check_icon(state)).size_3()),
                    )
                    .child(match url {
                        Some(url) => Link::new(SharedString::from(id))
                            .href(url)
                            .child(name)
                            .into_any_element(),
                        None => div().text_color(c(p.fg)).child(name).into_any_element(),
                    })
            };
            kit::block(p)
                .id("ci-checks")
                .debug_selector(|| "ci-checks".into())
                .max_h(px(CI_LIST_HEIGHT))
                .overflow_y_scroll()
                .p_2()
                .gap_1()
                .text_size(text::SM)
                .children(group(checks).into_iter().enumerate().map(|(gi, g)| {
                    let jobs = (g.checks.len() > 1 || g.checks[0].workflow.is_some()).then(|| {
                        v_flex()
                            .pl_4()
                            .gap_0p5()
                            .children(g.checks.iter().enumerate().map(|(ci, check)| {
                                row(
                                    format!("ci-check-{gi}-{ci}"),
                                    check.state,
                                    check.name.clone(),
                                    check.url.clone(),
                                )
                            }))
                    });
                    v_flex()
                        .gap_0p5()
                        .child(row(format!("ci-group-{gi}"), g.state, g.name, g.url))
                        .children(jobs)
                }))
        });
        Some(
            v_flex()
                .gap_1()
                .pb_2()
                .child(summary)
                .children(list)
                .into_any_element(),
        )
    }

    pub fn toggle_files(&mut self, cx: &mut Context<Self>) {
        self.show_files = !self.show_files;
        cx.notify();
    }

    /// The review form of the selected PR, if it is open.
    fn open_form(&self, cx: &App) -> Option<Entity<ReviewForm>> {
        let selected = self.state.read(cx).selected.as_ref()?;
        self.review_form
            .clone()
            .filter(|f| f.read(cx).key() == selected)
    }

    /// Closes the review form, keeping the summary written in it for when
    /// the form of its PR opens again.
    fn close_review_form(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.review_form.take() else {
            return;
        };
        let form = form.read(cx);
        let key = form.key().clone();
        let text = form.body.read(cx).value().to_string();
        self.state
            .update(cx, |s, _| s.keep_unsent(&key, UnsentTarget::Review, text));
        cx.notify();
    }

    /// Opens the selected PR's review form, or closes it when it is open.
    /// Opening it puts the keyboard in its summary, as Zed's commit modal
    /// does; closing it gives the keyboard back to the panes.
    pub fn toggle_review_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_form(cx).is_some() {
            self.close_review_form(cx);
            crate::ui::root::focus_panes(window, cx);
        } else {
            self.open_review_form(window, cx);
            if let Some(form) = self.open_form(cx) {
                let body = form.read(cx).body.clone();
                body.update(cx, |b, cx| b.focus(window, cx));
            }
        }
    }

    /// Submits the selected PR's review as `event`, with the summary written
    /// in its form. Opens the form first, so the outcome shows.
    pub fn submit_review(
        &mut self,
        event: ReviewEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open_form(cx).is_none() {
            self.open_review_form(window, cx);
        }
        if let Some(form) = self.open_form(cx) {
            form.update(cx, |f, cx| f.submit(event, cx));
        }
    }

    /// Closes the draft comment editor, keeping what was written in it for
    /// when the editor opens there again.
    pub fn close_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.take() else {
            return;
        };
        let text = editor.input.read(cx).value().to_string();
        let target = editor.target();
        self.state
            .update(cx, |s, _| s.keep_unsent(&editor.key, target, text));
        cx.notify();
    }

    /// Closes the draft comment editor, dropping what was written in it.
    pub fn discard_editor(&mut self, cx: &mut Context<Self>) {
        if self.editor.take().is_some() {
            cx.notify();
        }
    }

    pub fn open_review_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.state.read(cx).selected.clone() else {
            return;
        };
        // The form of another PR closes, keeping its summary.
        self.close_review_form(cx);
        let state = self.state.clone();
        let form = cx.new(|cx| ReviewForm::new(state, key, window, cx));
        // Once sent, the form is done: it closes and a toast says so.
        cx.subscribe_in(&form, window, |this, form, _: &Submitted, window, cx| {
            if this.review_form.as_ref() == Some(form) {
                this.review_form = None;
                crate::ui::root::focus_panes(window, cx);
                cx.notify();
            }
        })
        .detach();
        cx.subscribe_in(&form, window, |this, form, _: &Dismissed, window, cx| {
            if this.review_form.as_ref() == Some(form) {
                this.close_review_form(cx);
                crate::ui::root::focus_panes(window, cx);
            }
        })
        .detach();
        self.review_form = Some(form);
        cx.notify();
    }

    fn diff_element(&self, diff: &Entity<DiffState>, key: &PrKey, cx: &mut Context<Self>) -> Diff {
        let commit_links = super::CommitLinks::of(self.state.read(cx), key);
        let drafts = self
            .state
            .read(cx)
            .drafts
            .get(key)
            .cloned()
            .unwrap_or_default();
        let editing = self
            .editor
            .as_ref()
            .filter(|e| &e.key == key)
            .and_then(|e| e.editing);
        // A draft being edited gives way to the editor, unless it has
        // replies: then the editor takes its place in its box.
        let drafts: Vec<Draft> = drafts
            .into_iter()
            .filter(|d| Some(d.id) != editing || !d.replies.is_empty())
            .collect();
        let mut annotations: Vec<DiffAnnotation> = drafts
            .iter()
            .map(|d| {
                let id = SharedString::from(format!("draft-{}", d.id));
                if d.comment.on_file {
                    DiffAnnotation::file(id, d.comment.path.clone())
                } else {
                    DiffAnnotation::line(id, position_of(&d.comment))
                }
            })
            .collect();
        let inline = match self.state.read(cx).threads.get(key) {
            Some(ThreadsBody::Loaded {
                review,
                resolved,
                reactions,
                ..
            }) => Some((review.clone(), resolved.clone(), reactions.clone())),
            _ => None,
        };
        if let Some((review, _, _)) = &inline {
            annotations.extend(review.iter().map(|t| {
                let id = SharedString::from(format!("{INLINE_THREAD}{}", t.root.id));
                match (t.root.line, t.root.side) {
                    (Some(line), side) => DiffAnnotation::line(
                        id,
                        DiffLinePosition::new(
                            t.root.path.clone(),
                            diff_side(side.unwrap_or(Side::Right)),
                            line as usize,
                        ),
                    ),
                    // Outdated: its line is gone from the diff.
                    (None, _) => DiffAnnotation::file(id, t.root.path.clone()),
                }
            }));
        }
        let folds = self.thread_folds.clone();
        let editor = self.editor.as_ref().filter(|e| &e.key == key);
        // A reply, or a draft with replies, is written in the draft's box.
        let nested_in = editor.and_then(|e| {
            e.reply_to.or(e
                .editing
                .filter(|id| drafts.iter().any(|d| d.id == *id && !d.replies.is_empty())))
        });
        if let Some(e) = editor.filter(|_| nested_in.is_none()) {
            annotations.push(if e.on_file {
                DiffAnnotation::file(EDITOR_ID, e.range.path().clone())
            } else {
                DiffAnnotation::line(EDITOR_ID, e.position.clone())
            });
        }
        // Comments closed unsent stay under their lines (or file header),
        // ready to go on with.
        let unsent = unsent_in_diff(self.state.read(cx), key);
        annotations.extend(unsent.iter().map(|(id, target, _)| match target {
            UnsentTarget::File(path) => DiffAnnotation::file(id.clone(), path.clone()),
            _ => {
                let range = range_of_target(target).expect("on lines");
                DiffAnnotation::line(
                    id.clone(),
                    DiffLinePosition::new(range.path().clone(), range.end_side(), range.end()),
                )
            }
        }));
        let decorations: Vec<DiffDecoration> = drafts
            .iter()
            .filter_map(|d| range_of(&d.comment))
            .map(|r| DiffDecoration::new(r).with_background(c(palette(cx).severity[1].1)))
            .chain(
                self.highlight
                    .as_ref()
                    .filter(|(k, _)| k == key)
                    .map(|(_, r)| {
                        DiffDecoration::new(r.clone())
                            .with_background(c(palette(cx).accent).opacity(alpha::SELECTED))
                    }),
            )
            .chain(self.line.as_ref().filter(|(k, _)| k == key).map(|(_, at)| {
                DiffDecoration::new(DiffLineRange::new(
                    at.path().clone(),
                    at.side(),
                    at.line(),
                    at.line(),
                ))
                .with_background(c(palette(cx).surface))
            }))
            // Supplied last so it wins over drafts and the cursor line.
            .chain(editor.and_then(|e| e.decoration(cx)))
            .collect();
        let editor = editor.map(|e| {
            let original = if !e.on_file && e.range.side() == DiffSide::Modified {
                lines_of_new_file(
                    self.state.read(cx),
                    key,
                    e.range.path(),
                    e.range.start() as u32,
                    e.range.end() as u32,
                )
            } else {
                Vec::new()
            };
            let offers = (self.can_post(cx), self.suggested_code(cx).is_some());
            let preview = e.preview.then(|| e.preview_focus.clone());
            let editor = (e.input.clone(), preview, e.emoji.clone(), original);
            (editor, offers, e.editing)
        });
        let pane = cx.entity();
        let replies = self.threads.clone();
        let details = self.details.clone();
        let on_toggle: details::OnToggle = {
            let pane = pane.downgrade();
            Rc::new(move |id, cx| {
                pane.update(cx, |this, cx| {
                    details::flip(&mut this.details, id);
                    cx.notify();
                })
                .ok();
            })
        };
        let state = self.state.clone();
        let key = key.clone();
        let (on_click, on_hover, click_key) = (pane.clone(), pane.clone(), key.clone());
        let hover_key = key.clone();
        let (soft, strong) = find::colors(palette(cx));
        let found: Vec<_> = self
            .find
            .diff_matches()
            .map(|(m, current)| {
                DiffSpanHighlight::new(
                    DiffLinePosition::new(m.path.clone(), side_of_match(m), m.line as usize),
                    m.span.clone(),
                )
                .with_background(if current { strong } else { soft })
            })
            .collect();
        // Each review point the diff shows is marked at its first shown line,
        // the most severe first where points share a line. A lane holds one
        // marker per line, so these go before the editor buttons.
        let (point_markers, severities) = self.point_markers(diff, &key, cx);
        let severities = Rc::new(severities);
        // Every line carries a button that opens it in the editor, shown
        // while the pointer is on the line's row.
        let (added, open_markers) = match self.diffs.get(&key) {
            Some(built) => (built.added.clone(), built.markers.shown(diff.read(cx))),
            None => Default::default(),
        };
        // The "+" button stays in view on the last selected line.
        let selection_end = diff
            .read(cx)
            .selected_lines()
            .map(|r| DiffLinePosition::new(r.path().clone(), r.end_side(), r.end()));
        let open_pane = pane.clone();
        let open_key = key.clone();
        let file_pane = pane.clone();
        Diff::new(diff)
            .render_header_suffix(move |file, _, _| {
                let path = file.path().clone();
                let id = SharedString::from(format!("{FILE_COMMENT_ID}-{path}"));
                let pane = file_pane.clone();
                // Zed's Eye button for its Markdown preview; a deleted file
                // has nothing at the head to show.
                let preview = (markdown_preview::is_markdown(&path)
                    && file.status() != DiffFileStatus::Deleted)
                    .then(|| {
                        let id = SharedString::from(format!("{PREVIEW_ID}-{path}"));
                        let (pane, path) = (pane.clone(), path.clone());
                        div()
                            .debug_selector({
                                let id = id.clone();
                                move || id.to_string()
                            })
                            .child(
                                Button::new(id)
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Eye))
                                    .tooltip_with_action(
                                        t!("diff.preview_markdown").to_string(),
                                        &crate::ui::root::PreviewMarkdown,
                                        Some("Panes"),
                                    )
                                    .on_click(move |_, _, cx| {
                                        pane.update(cx, |this, cx| this.open_preview(&path, cx));
                                    }),
                            )
                    });
                h_flex().children(preview).child(
                    div()
                        .debug_selector({
                            let id = id.clone();
                            move || id.to_string()
                        })
                        .child(
                            Button::new(id)
                                .ghost()
                                .xsmall()
                                .icon(Icon::new(IconName::MessageSquarePlus))
                                .tooltip(t!("diff.comment_on_file").to_string())
                                .on_click(move |_, window, cx| {
                                    pane.update(cx, |this, cx| {
                                        this.open_file_editor(&path, window, cx)
                                    });
                                }),
                        ),
                )
            })
            .gutter_markers(point_markers.into_iter().chain(open_markers))
            // The gutter marker draws the change sign itself, under the "+"
            // button: the diff's own button is wider than its sign column and
            // covers the start of the code.
            .change_indicator(DiffChangeIndicator::None)
            .render_gutter_marker(move |marker, _, cx| {
                let at = marker.position().clone();
                let (pane, key) = (open_pane.clone(), open_key.clone());
                let ElementId::Name(id) = marker.id().clone() else {
                    unreachable!("markers are named")
                };
                let selection_ends_here = selection_end.as_ref() == Some(&at);
                let sign = sign_column(&at, &added, selection_ends_here, &pane, palette(cx));
                let lane = div()
                    .relative()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center();
                if let Some(ix) = id
                    .strip_prefix(POINT_MARKER)
                    .and_then(|ix| ix.parse::<usize>().ok())
                {
                    let severity = severities.get(&ix).copied().unwrap_or(Severity::Nit);
                    let marker = point_marker(marker, ix, severity, palette(cx), move |cx| {
                        pane.update(cx, |_, cx| cx.emit(FocusPoint(ix)))
                    });
                    return lane.child(marker).child(sign).into_any_element();
                }
                let open = div()
                    .relative()
                    .right_2()
                    .debug_selector(move || id.to_string())
                    .opacity(0.)
                    .group_hover("diff-line", |s| s.opacity(1.))
                    .child(
                        kit::icon_button(
                            marker.id().clone(),
                            IconName::CodeXml,
                            marker.label().clone(),
                        )
                        .on_click(move |_, _, cx| {
                            pane.update(cx, |this, cx| {
                                this.line = Some((key.clone(), at.clone()));
                                this.hovered = None;
                                this.open_line(cx);
                            })
                        }),
                    );
                lane.child(open).child(sign).into_any_element()
            })
            .span_highlights(found)
            .annotations(annotations)
            .decorations(decorations)
            .render_annotation(move |a, _, cx| {
                let p = palette(cx);
                let ElementId::Name(name) = a.id() else {
                    return div().into_any_element();
                };
                if let Some(id) = name
                    .strip_prefix(INLINE_THREAD)
                    .and_then(|id| id.parse::<u64>().ok())
                {
                    let Some((review, resolved, reactions)) = &inline else {
                        return div().into_any_element();
                    };
                    let Some(thread) = review.iter().find(|t| t.root.id == id) else {
                        return div().into_any_element();
                    };
                    let is_resolved = resolved.contains(&id);
                    let pane = pane.clone();
                    let reply = replies.update(cx, |t, cx| t.thread_reply_box(thread, cx));
                    return threads::inline_thread(
                        thread,
                        is_resolved,
                        is_resolved != folds.contains(&id),
                        move |cx| {
                            pane.update(cx, |this, cx| {
                                if !this.thread_folds.remove(&id) {
                                    this.thread_folds.insert(id);
                                }
                                cx.notify();
                            })
                        },
                        &key,
                        reactions,
                        &state,
                        &threads::Folding {
                            toggled: &details,
                            on_toggle: &on_toggle,
                            code: crate::theme::code_font(cx),
                            commits: commit_links.clone(),
                            key: &key,
                        },
                        reply,
                        p,
                    );
                }
                if let Some((_, target, text)) = unsent.iter().find(|(id, ..)| id == name) {
                    return unsent_view(name, target, text, &pane, p);
                }
                let editor_view = |nested: bool, cx: &App| {
                    let ((input, preview, completion, original), (postable, suggests), _) =
                        editor.as_ref()?;
                    let preview = preview.as_ref().map(|focus| {
                        comment_preview(
                            "draft-preview-body",
                            input,
                            original,
                            &threads::Folding {
                                toggled: &details,
                                on_toggle: &on_toggle,
                                code: crate::theme::code_font(cx),
                                commits: super::CommitLinks::default(),
                                key: &key,
                            },
                            p,
                            cx,
                        )
                        .track_focus(focus)
                        .into_any_element()
                    });
                    Some(draft_editor(
                        input,
                        preview,
                        completion.as_ref(),
                        &pane,
                        EditorFrame {
                            nested,
                            postable: *postable,
                            suggests: *suggests,
                        },
                        p,
                    ))
                };
                if name.as_ref() == EDITOR_ID {
                    return editor_view(false, cx).unwrap_or_else(|| div().into_any_element());
                }
                match drafts
                    .iter()
                    .find(|d| format!("draft-{}", d.id) == name.as_ref())
                {
                    Some(d) => draft_view(
                        d,
                        editor
                            .as_ref()
                            .filter(|_| nested_in == Some(d.id))
                            .and_then(|(_, _, editing)| Some((*editing, editor_view(true, cx)?))),
                        &key,
                        &state,
                        &pane,
                        &threads::Folding {
                            toggled: &details,
                            on_toggle: &on_toggle,
                            code: crate::theme::code_font(cx),
                            commits: commit_links.clone(),
                            key: &key,
                        },
                        p,
                        cx,
                    ),
                    None => div().into_any_element(),
                }
            })
            .on_line_click(move |position, _, _, cx| {
                on_click.update(cx, |this, cx| {
                    this.line = Some((click_key.clone(), position.clone()));
                    cx.notify();
                });
            })
            // Leaving one row and coming onto the next are heard in either
            // order, so only leaving the diff forgets the line. Nothing drawn
            // depends on it, so it does not redraw the pane.
            .on_line_hover(move |position, _, cx| {
                if let Some(at) = position {
                    on_hover.update(cx, |this, _| {
                        this.hovered = Some((hover_key.clone(), at.clone()));
                    });
                }
            })
    }

    /// Opens the diff line under the pointer in the editor, or else the one
    /// last clicked.
    pub fn open_line(&mut self, cx: &mut Context<Self>) {
        let hovered = self
            .hovered
            .as_ref()
            .map(|(key, at)| (key.clone(), at.clone()));
        let Some((key, at)) = hovered.or_else(|| self.line.clone()) else {
            return;
        };
        self.state.update(cx, |s, cx| {
            s.open_line_in_editor(
                &key,
                at.path(),
                at.line() as u32,
                at.side() == DiffSide::Original,
                cx,
            )
        });
    }
}

/// The comments of `key` closed unsent on lines or files, each with the id
/// of its annotation in the diff, in a steady order.
fn unsent_in_diff(state: &AppState, key: &PrKey) -> Vec<(SharedString, UnsentTarget, String)> {
    let mut unsent: Vec<_> = state
        .unsent
        .get(key)
        .into_iter()
        .flatten()
        .filter(|(t, _)| matches!(t, UnsentTarget::Lines { .. } | UnsentTarget::File(_)))
        .map(|(t, text)| {
            let id = match t {
                UnsentTarget::Lines { path, start, end } => format!(
                    "{UNSENT_ID}-{path}-{:?}{}-{:?}{}",
                    start.0, start.1, end.0, end.1
                ),
                UnsentTarget::File(path) => format!("{UNSENT_ID}-{path}"),
                _ => unreachable!(),
            };
            (SharedString::from(id), t.clone(), text.clone())
        })
        .collect();
    unsent.sort_by(|a, b| a.0.cmp(&b.0));
    unsent
}

/// A comment closed unsent: its first line, with buttons to go on writing
/// it or to drop it.
fn unsent_view(
    id: &SharedString,
    target: &UnsentTarget,
    text: &str,
    pane: &Entity<PrPane>,
    p: &'static Palette,
) -> AnyElement {
    let first = text.trim().lines().next().unwrap_or_default().to_string();
    let (resume, discard) = (pane.clone(), pane.clone());
    let (resume_target, discard_target) = (target.clone(), target.clone());
    annotation_box(p)
        .id(id.clone())
        .debug_selector({
            let id = id.clone();
            move || id.to_string()
        })
        .border_color(c(p.line))
        .child(
            h_flex()
                .gap_2()
                .child(
                    div()
                        .flex_none()
                        .text_size(text::XS)
                        .text_color(c(p.muted))
                        .child(t!("draft.unsent").to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(c(p.muted))
                        .child(first),
                )
                .child(
                    div()
                        .debug_selector({
                            let id = format!("{id}-resume");
                            move || id
                        })
                        .child(
                            Button::new(SharedString::from(format!("{id}-resume")))
                                .ghost()
                                .xsmall()
                                .label(t!("draft.resume").to_string())
                                .on_click(move |_, window, cx: &mut App| {
                                    resume.update(cx, |this, cx| {
                                        this.resume_unsent(&resume_target, window, cx)
                                    });
                                }),
                        ),
                )
                .child(
                    div()
                        .debug_selector({
                            let id = format!("{id}-discard");
                            move || id
                        })
                        .child(
                            Button::new(SharedString::from(format!("{id}-discard")))
                                .ghost()
                                .xsmall()
                                .label(t!("draft.discard").to_string())
                                .on_click(move |_, _, cx: &mut App| {
                                    discard.update(cx, |this, cx| {
                                        this.discard_unsent(&discard_target, cx)
                                    });
                                }),
                        ),
                ),
        )
        .into_any_element()
}

fn annotation_box(p: &Palette) -> gpui::Div {
    v_flex()
        .gap_1()
        .mx_2()
        .my_1()
        .p_2()
        .rounded(radius::MD)
        .border_1()
        .border_dashed()
        .border_color(c(p.severity[1].0))
        .bg(c(p.surface))
        .text_size(text::MD)
}

/// Where the draft editor is drawn and what it offers.
struct EditorFrame {
    /// Whether it sits in a draft's box, as a reply, rather than in its own.
    nested: bool,
    /// Whether it offers to post the comment on its own.
    postable: bool,
    /// Whether it offers to insert a suggestion block.
    suggests: bool,
}

fn draft_editor(
    input: &Entity<TextareaState>,
    preview: Option<AnyElement>,
    completion: Option<&Completion>,
    pane: &Entity<PrPane>,
    frame: EditorFrame,
    p: &Palette,
) -> AnyElement {
    let save = pane.clone();
    let post = pane.clone();
    let cancel = pane.clone();
    let discard = pane.clone();
    let previewing = preview.is_some();
    let on_mode = {
        let pane = pane.clone();
        move |window: &mut Window, cx: &mut App| {
            pane.update(cx, |this, cx| this.toggle_editor_preview(window, cx))
        }
    };
    // While emoji are offered, these keys choose among them instead of
    // reaching the input.
    let on_key: emoji::OnKey = {
        let pane = pane.clone();
        Rc::new(move |key, window, cx| pane.update(cx, |this, cx| this.emoji_key(key, window, cx)))
    };
    let frame_box = if frame.nested {
        v_flex().gap_1()
    } else {
        annotation_box(p)
    };
    emoji::capture_keys(
        frame_box
            .id(EDITOR_ID)
            .key_context("DraftEditor")
            .debug_selector(|| EDITOR_ID.into()),
        on_key,
    )
    .child(
        kit::write_preview("draft", "DraftEditor", previewing, on_mode).when(
            frame.suggests && !previewing,
            |el| {
                let pane = pane.clone();
                el.child(div().flex_1()).child(suggest::button(
                    "draft-suggest",
                    input,
                    move |window, cx| {
                        pane.update(cx, |this, cx| this.insert_suggestion(window, cx))
                    },
                ))
            },
        ),
    )
    .child(match preview {
        Some(preview) => preview,
        None => Textarea::new(input).into_any_element(),
    })
    .when_some(completion.filter(|_| !previewing), |el, completion| {
        let pane = pane.clone();
        let on_pick: emoji::OnPick = Rc::new(move |range, chosen, window, cx| {
            pane.update(cx, |this, cx| {
                this.insert_emoji(range, chosen, window, cx);
                cx.notify();
            })
        });
        el.child(emoji::choices("emoji", completion, on_pick, p))
    })
    .child(
        h_flex()
            .gap_2()
            .child(
                Button::new("draft-save")
                    .primary()
                    .xsmall()
                    .label(t!("draft.save").to_string())
                    .tooltip_with_action(
                        t!("draft.save_tip").to_string(),
                        &crate::ui::root::AddReviewComment,
                        Some("DraftEditor"),
                    )
                    .on_click(move |_, _, cx: &mut App| {
                        save.update(cx, |this, cx| this.save_draft(cx));
                    }),
            )
            .when(frame.postable, |el| {
                el.child(
                    Button::new("draft-post")
                        .outline()
                        .xsmall()
                        .label(t!("draft.post").to_string())
                        .tooltip_with_action(
                            t!("draft.post_tip").to_string(),
                            &crate::ui::root::AddSingleComment,
                            Some("DraftEditor"),
                        )
                        .on_click(move |_, _, cx: &mut App| {
                            post.update(cx, |this, cx| this.post_comment(cx));
                        }),
                )
            })
            .child(
                Button::new("draft-cancel")
                    .ghost()
                    .xsmall()
                    .label(t!("draft.close").to_string())
                    .tooltip(t!("draft.close_tip").to_string())
                    .on_click(move |_, _, cx: &mut App| {
                        cancel.update(cx, |this, cx| this.close_editor(cx));
                    }),
            )
            .child(
                Button::new("draft-discard")
                    .ghost()
                    .xsmall()
                    .label(t!("draft.discard").to_string())
                    .tooltip_with_action(
                        t!("draft.discard_tip").to_string(),
                        &crate::ui::root::DiscardDraft,
                        Some("DraftEditor"),
                    )
                    .on_click(move |_, _, cx: &mut App| {
                        discard.update(cx, |this, cx| this.discard_editor(cx));
                    }),
            ),
    )
    .into_any_element()
}

/// The text of a comment being written, rendered as GitHub would show it.
/// `id` names its elements.
pub(crate) fn comment_preview(
    id: &'static str,
    input: &Entity<TextareaState>,
    original: &[DiffLine],
    folding: &threads::Folding,
    p: &Palette,
    cx: &App,
) -> gpui::Div {
    let text = input.read(cx).value().to_string();
    let body = if text.trim().is_empty() {
        div()
            .text_color(c(p.muted))
            .child(t!("draft.nothing_to_preview").to_string())
            .into_any_element()
    } else {
        threads::body_view(
            id,
            &text,
            original,
            folding,
            &|id, text| {
                gpui_component::text::TextView::markdown(SharedString::from(id), text)
                    .image_source(crate::images::source)
                    .selectable(true)
            },
            p,
        )
    };
    div()
        .debug_selector(move || id.into())
        .min_h(PREVIEW_MIN_HEIGHT)
        .child(body)
}

/// The least height a comment's preview takes.
const PREVIEW_MIN_HEIGHT: gpui::Pixels = px(64.);

/// The lines from `start` to `end` of the new file `path` in the PR's diff.
pub(crate) fn lines_of_new_file(
    state: &AppState,
    key: &PrKey,
    path: &str,
    start: u32,
    end: u32,
) -> Vec<DiffLine> {
    match state.bodies.get(key) {
        Some(PrBody::Loaded { files, .. }) => files
            .iter()
            .find(|f| f.filename == path)
            .and_then(|f| f.patch.as_deref())
            .map(|patch| suggestion::lines_on(patch, start, end))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// A draft comment and the draft replies under it, their bodies rendered
/// as GitHub will show them. `editor` is the editor open in it, with the
/// draft or reply it edits (none for a new reply).
#[allow(clippy::too_many_arguments)]
fn draft_view(
    d: &Draft,
    editor: Option<(Option<u64>, AnyElement)>,
    key: &PrKey,
    state: &Entity<AppState>,
    pane: &Entity<PrPane>,
    folding: &threads::Folding,
    p: &'static Palette,
    cx: &App,
) -> AnyElement {
    let id = d.id;
    let original = if !d.comment.on_file && d.comment.side == Side::Right {
        lines_of_new_file(
            state.read(cx),
            key,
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
            folding,
            &|id, text| {
                super::find::view(super::find::Pane::Pr, SharedString::from(id), text)
                    .image_source(crate::images::source)
                    .selectable(true)
            },
            p,
        )
    };
    let label = match d.comment.start_line {
        _ if d.comment.on_file => t!("draft.label_file").to_string(),
        Some(start) => t!("draft.label_lines", start = start, end = d.comment.line).to_string(),
        None => t!("draft.label").to_string(),
    };
    let (editing, mut editor) = match editor {
        Some((editing, el)) => (editing, Some(el)),
        None => (None, None),
    };
    let selector = format!("draft-{id}");
    let card = annotation_box(p)
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector);
    let mut card = if editing == Some(id) {
        card.children(editor.take())
    } else {
        card.child(draft_header(id, label, key, state, pane, p, cx))
            .child(
                div()
                    .text_color(c(p.fg))
                    .child(body(format!("draft-body-{id}"), &d.comment.body)),
            )
    };
    for r in &d.replies {
        let rid = r.id;
        let reply = v_flex()
            .id(SharedString::from(format!("draft-reply-{rid}")))
            .debug_selector(move || format!("draft-reply-{rid}"))
            .gap_1()
            .mt_1()
            .pt_2()
            .border_t_1()
            .border_color(c(p.line));
        card = card.child(if editing == Some(rid) {
            reply.children(editor.take())
        } else {
            reply
                .child(draft_header(
                    rid,
                    t!("draft.label_reply").to_string(),
                    key,
                    state,
                    pane,
                    p,
                    cx,
                ))
                .child(
                    div()
                        .text_color(c(p.fg))
                        .child(body(format!("draft-body-{rid}"), &r.body)),
                )
        });
    }
    // A new reply is written at the foot of the box, where its button is.
    let foot = v_flex()
        .gap_1()
        .mt_1()
        .pt_2()
        .border_t_1()
        .border_color(c(p.line));
    card = card.child(match editor {
        Some(el) => foot.child(el).into_any_element(),
        _ => {
            let unsent = state
                .read(cx)
                .unsent(key, &UnsentTarget::DraftReply(id))
                .is_some();
            let pane = pane.clone();
            h_flex()
                .child(
                    div()
                        .debug_selector(move || format!("draft-reply-to-{id}"))
                        .child(
                            Button::new(SharedString::from(format!("draft-reply-to-{id}")))
                                .ghost()
                                .xsmall()
                                .label(if unsent {
                                    t!("threads.reply_unsent").to_string()
                                } else {
                                    t!("threads.reply").to_string()
                                })
                                .tooltip(t!("draft.reply_tip").to_string())
                                .on_click(move |_, window, cx: &mut App| {
                                    pane.update(cx, |this, cx| this.reply_to_draft(id, window, cx));
                                }),
                        ),
                )
                .into_any_element()
        }
    });
    card.into_any_element()
}

/// The label of draft (or draft reply) `id`, with its Edit and Remove
/// buttons.
fn draft_header(
    id: u64,
    label: String,
    key: &PrKey,
    state: &Entity<AppState>,
    pane: &Entity<PrPane>,
    p: &'static Palette,
    cx: &App,
) -> impl IntoElement {
    let (key, state, pane) = (key.clone(), state.clone(), pane.clone());
    h_flex()
        .justify_between()
        .child(
            div()
                .text_size(text::XS)
                .text_color(c(p.severity[1].0))
                .child(label)
                // An edit closed unsaved comes back with Edit.
                .when(
                    state
                        .read(cx)
                        .unsent(&key, &UnsentTarget::Draft(id))
                        .is_some(),
                    |el| el.child(format!(" · {}", t!("draft.unsaved_edit"))),
                ),
        )
        .child(
            h_flex()
                .gap_1()
                .child(
                    div()
                        .debug_selector(move || format!("draft-edit-{id}"))
                        .child(
                            kit::icon_button(
                                SharedString::from(format!("draft-edit-{id}")),
                                IconName::Pencil,
                                t!("draft.edit").to_string(),
                            )
                            .on_click(
                                move |_, window, cx: &mut App| {
                                    pane.update(cx, |this, cx| this.edit_draft(id, window, cx));
                                },
                            ),
                        ),
                )
                .child(
                    div()
                        .debug_selector(move || format!("draft-remove-{id}"))
                        .child(
                            kit::icon_button(
                                SharedString::from(format!("draft-remove-{id}")),
                                IconName::Trash,
                                t!("draft.remove").to_string(),
                            )
                            .on_click(move |_, _, cx: &mut App| {
                                state.update(cx, |s, cx| s.remove_draft(&key, id, cx));
                            }),
                        ),
                ),
        )
}

impl Findable for PrPane {
    fn find(&mut self, op: FindOp, window: &mut Window, cx: &mut Context<Self>) {
        let files = self.diff_files(cx);
        self.find.run(op, files.as_deref(), window, cx);
        let key = self.state.read(cx).selected.clone();
        if let (Some(m), Some(diff)) = (
            self.find.current_diff(),
            key.and_then(|k| self.diffs.get(&k)).map(|d| &d.state),
        ) {
            let position = DiffLinePosition::new(m.path.clone(), side_of_match(m), m.line as usize);
            diff.update(cx, |d, cx| d.scroll_to_line(position, cx));
        }
        cx.notify();
    }
}

/// A PR tab whose label is followed by how many items it holds
/// (`kit::tab_count`), when that is known and not zero. `selector` names the
/// count for tests; the measuring copy of the tabs leaves it out.
fn counted_tab(
    label: String,
    count: Option<usize>,
    selected: bool,
    selector: Option<String>,
    p: &Palette,
) -> Tab {
    Tab::new()
        .label(label)
        .when_some(count.filter(|n| *n > 0), |tab, n| {
            let badge = kit::tab_count(p, n, selected);
            tab.suffix(match selector {
                Some(selector) => badge.debug_selector(move || selector),
                None => badge,
            })
        })
}

/// The action that shows a tab, which the menu of hidden tabs runs.
fn tab_action(tab: PrTab) -> Box<dyn gpui::Action> {
    use crate::ui::root::{ShowArtifacts, ShowComments, ShowCommits, ShowDescription, ShowDiff};
    match tab {
        PrTab::Description => Box::new(ShowDescription),
        PrTab::Diff => Box::new(ShowDiff),
        PrTab::Comments => Box::new(ShowComments),
        PrTab::Commits => Box::new(ShowCommits),
        PrTab::Artifacts => Box::new(ShowArtifacts),
    }
}

/// The room each of `n` tabs, tracked by `handle`, takes in its strip: from
/// its start to the next tab's, and for the last its width, the space
/// between tabs, and the strip's padding at both ends. `None` for a tab not laid out yet.
fn tab_advances(handle: &gpui::ScrollHandle, n: usize) -> Vec<Option<Pixels>> {
    let starts: Vec<Option<Pixels>> = (0..n)
        .map(|ix| handle.bounds_for_item(ix).map(|b| b.left()))
        .collect();
    let lead = starts[0].map(|first| first - handle.bounds().left());
    // The space between two tabs, kept after the last one too.
    let gap = match (starts.first(), starts.get(1)) {
        (Some(Some(first)), Some(Some(second))) => handle
            .bounds_for_item(0)
            .map(|b| *second - *first - b.size.width),
        _ => Some(px(0.)),
    };
    (0..n)
        .map(|ix| match starts.get(ix + 1) {
            Some(next) => Some((*next)? - starts[ix]?),
            None => Some(handle.bounds_for_item(ix)?.size.width + gap? + lead? * 2.),
        })
        .collect()
}

/// The width kept for the menu of the tabs that do not fit.
const MORE_TABS_WIDTH: f32 = 32.;

/// Which tabs fit in `room`, given each tab's width: all of them when they
/// fit, otherwise the selected tab and those before the first that does not
/// fit, leaving room for the menu that lists the rest. All of them before
/// the tabs are measured.
fn fitting_tabs(widths: &[Option<Pixels>], room: Pixels, selected: usize) -> Vec<usize> {
    let all: Vec<usize> = (0..widths.len()).collect();
    let Some(widths) = widths.iter().copied().collect::<Option<Vec<Pixels>>>() else {
        return all;
    };
    if room <= px(0.) || widths.iter().fold(px(0.), |sum, w| sum + *w) <= room {
        return all;
    }
    let mut budget = room - px(MORE_TABS_WIDTH) - widths[selected];
    let mut shown = vec![selected];
    for (ix, width) in widths.iter().enumerate() {
        if ix == selected {
            continue;
        }
        if *width > budget {
            break;
        }
        budget -= *width;
        shown.push(ix);
    }
    shown.sort_unstable();
    shown
}

impl PrPane {
    /// The PR's tabs. Those that do not fit the pane move, in order, to a
    /// menu at the end of the strip (`fitting_tabs`), which also lists their
    /// counts. A copy of all the tabs, drawn with no height, measures them.
    fn tab_strip(
        &mut self,
        comments: Option<usize>,
        commits: Option<usize>,
        artifacts: Option<usize>,
        p: &'static Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const TABS: [PrTab; 5] = [
            PrTab::Description,
            PrTab::Diff,
            PrTab::Comments,
            PrTab::Commits,
            PrTab::Artifacts,
        ];
        let spec = |tab: PrTab| -> (String, Option<usize>, &'static str) {
            match tab {
                PrTab::Description => (t!("pr.description").to_string(), None, "description"),
                PrTab::Diff => (t!("pr.diff").to_string(), None, "diff"),
                PrTab::Comments => (t!("pr.comments").to_string(), comments, "comments"),
                PrTab::Commits => (t!("pr.commits").to_string(), commits, "commits"),
                PrTab::Artifacts => (t!("artifacts.tab").to_string(), artifacts, "artifacts"),
            }
        };
        let selected = TABS.iter().position(|t| *t == self.tab).unwrap_or(0);
        let widths = tab_advances(&self.tab_measure, TABS.len());
        let shown = fitting_tabs(&widths, self.tab_room.get(), selected);
        let hidden: Vec<PrTab> = (0..TABS.len())
            .filter(|ix| !shown.contains(ix))
            .map(|ix| TABS[ix])
            .collect();
        let shown_tabs: Vec<PrTab> = shown.iter().map(|ix| TABS[*ix]).collect();

        let measure = TabBar::new("pr-tabs-measure")
            .underline()
            .track_scroll(&self.tab_measure)
            .children(TABS.iter().map(|tab| {
                let (label, count, _) = spec(*tab);
                counted_tab(label, count, false, None, p)
            }));
        let clicked = shown_tabs.clone();
        let bar = TabBar::new("pr-tabs")
            .underline()
            .selected_index(shown_tabs.iter().position(|t| *t == self.tab).unwrap_or(0))
            .children(shown_tabs.iter().map(|tab| {
                let (label, count, name) = spec(*tab);
                counted_tab(
                    label,
                    count,
                    *tab == self.tab,
                    Some(format!("pr-tab-count-{name}")),
                    p,
                )
            }))
            .on_click(cx.listener(move |this, ix: &usize, _, cx| {
                let Some(tab) = clicked.get(*ix).copied() else {
                    return;
                };
                // A tab clicked again goes back from what it opened: the
                // diff from a preview, the list from a commit or artifact.
                if this.tab == tab {
                    match tab {
                        PrTab::Diff => this.open_preview = None,
                        PrTab::Commits => this.open_commit = None,
                        PrTab::Artifacts => this.open_artifact = None,
                        PrTab::Description | PrTab::Comments => {}
                    }
                }
                this.set_tab(tab, cx)
            }));
        let more = (!hidden.is_empty()).then(|| {
            let items: Vec<(String, Option<usize>, PrTab)> = hidden
                .iter()
                .map(|tab| {
                    let (label, count, _) = spec(*tab);
                    (label, count, *tab)
                })
                .collect();
            div()
                .flex_none()
                .debug_selector(|| "pr-tabs-more".into())
                .child(
                    Button::new("pr-tabs-more")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Ellipsis)
                        .tooltip(t!("pr.more_tabs").to_string())
                        .dropdown_menu(move |menu, _, _| {
                            items.iter().fold(menu, |menu, (label, count, tab)| {
                                let (label, count) = (label.clone(), *count);
                                menu.menu_element(tab_action(*tab), move |_, _| {
                                    h_flex()
                                        .gap_1p5()
                                        .child(label.clone())
                                        .when_some(count.filter(|n| *n > 0), |el, n| {
                                            el.child(kit::tab_count(p, n, false))
                                        })
                                })
                            })
                        }),
                )
        });
        // Measured after the tabs are laid out: when the room or a tab's
        // width differs from what this render split the tabs by, split again.
        let used = (self.tab_room.get(), widths);
        let (room, handle, view) = (
            self.tab_room.clone(),
            self.tab_measure.clone(),
            cx.entity_id(),
        );
        let probe = gpui::canvas(
            move |bounds, window, _| {
                let widths = tab_advances(&handle, TABS.len());
                if (bounds.size.width, widths) != used {
                    room.set(bounds.size.width);
                    window.on_next_frame(move |_, cx| cx.notify(view));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        h_flex()
            .flex_1()
            .min_w_0()
            .relative()
            .child(div().flex_1().min_w_0().child(bar))
            .children(more)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h_0()
                    .overflow_hidden()
                    .invisible()
                    .child(measure),
            )
            .child(probe)
            .into_any_element()
    }
}

fn side_of_match(m: &DiffMatch) -> DiffSide {
    if m.old {
        DiffSide::Original
    } else {
        DiffSide::Modified
    }
}

impl Render for PrPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scroll = find::begin(find::Pane::Pr, window, cx);
        let p = palette(cx);
        let mono = cx.theme().mono_font_family.clone();
        let state = self.state.read(cx);
        let root = v_flex()
            .id("pr-pane")
            .debug_selector(|| "pr-pane".into())
            .size_full()
            .bg(c(p.surface));
        let Some(pr) = state.selected_summary().cloned() else {
            return root;
        };
        let key = pr.key.clone();
        let body = state.bodies.get(&key).cloned();
        let has_pat = state.has_pat;
        let drafts = state.drafts.get(&key).map_or(0, Vec::len);
        let state_editor_error = state.editor_error.clone();
        let comment_error = state.comment_errors.get(&key).cloned();
        let refreshing = state.refreshing.contains(&key);
        let refresh_error = state.refresh_errors.get(&key).cloned();
        let url = key.html_url();
        let meta = meta_line(state, &pr, p);
        let facts = facts(state, &key, p);
        // Each count shows once its list has loaded, and not at zero.
        let comment_count = state.threads.get(&key).and_then(ThreadsBody::count);
        let (commit_count, artifact_count) = match &body {
            Some(PrBody::Loaded {
                commits, artifacts, ..
            }) => (
                commits.as_ref().ok().map(Vec::len),
                artifacts.as_ref().ok().map(Vec::len),
            ),
            _ => (None, None),
        };
        let form_open = self.open_form(cx).is_some();
        // The form of another PR is not drawn: if the keyboard was in it, it
        // goes back to the panes, where the actions still reach.
        if !form_open
            && let Some(form) = &self.review_form
            && form.read(cx).has_focus(window, cx)
        {
            crate::ui::root::focus_panes(window, cx);
        }
        let tabs = self.tab_strip(comment_count, commit_count, artifact_count, p, cx);
        let header = v_flex()
            .px_4()
            .pt_3()
            .border_b_1()
            .border_color(c(p.line))
            .child(
                div()
                    .id(SharedString::from(format!("pr-title-{}", key.file_stem())))
                    .debug_selector({
                        let id = format!("pr-title-{}", key.file_stem());
                        move || id
                    })
                    .text_size(text::LG)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(p.fg))
                    .child(pr.title.clone()),
            )
            .child(meta)
            .child(
                h_flex()
                    .gap_3()
                    .py_1()
                    .text_size(text::SM)
                    .text_color(c(p.muted))
                    .child(div().flex_1().min_w_0().children(facts))
                    .child(
                        Button::new("refresh-pr")
                            .ghost()
                            .xsmall()
                            .icon(IconName::RefreshCw)
                            .loading(refreshing)
                            .disabled(refreshing || !has_pat)
                            .tooltip_with_action(
                                t!("pr.refresh").to_string(),
                                &crate::ui::root::RefreshPr,
                                None,
                            )
                            .on_click({
                                let state = self.state.clone();
                                let key = key.clone();
                                move |_, _, cx| {
                                    state.update(cx, |s, cx| s.refresh_pr(key.clone(), cx))
                                }
                            }),
                    )
                    .child(
                        kit::icon_button(
                            "open-github",
                            IconName::Github,
                            t!("pr.open_github").to_string(),
                        )
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                    )
                    .child(
                        Button::new("open-editor")
                            .ghost()
                            .xsmall()
                            .icon(IconName::CodeXml)
                            .tooltip_with_action(
                                t!("pr.open_editor").to_string(),
                                &crate::ui::root::OpenInEditor,
                                None,
                            )
                            .on_click({
                                let state = self.state.clone();
                                let key = key.clone();
                                move |_, _, cx| state.update(cx, |s, cx| s.open_in_editor(&key, cx))
                            }),
                    )
                    .when_some(state_editor_error.clone(), |el, e| {
                        el.child(div().text_color(c(p.severity[0].0)).child(e))
                    })
                    .when_some(refresh_error, |el, e| {
                        el.child(
                            div()
                                .debug_selector(|| "refresh-error".into())
                                .text_color(c(p.severity[0].0))
                                .child(t!("pr.refresh_failed", reason = e).to_string()),
                        )
                    })
                    .when_some(comment_error, |el, e| {
                        el.child(
                            div()
                                .debug_selector(|| "comment-error".into())
                                .text_color(c(p.severity[0].0))
                                .child(t!("draft.post_failed", reason = e).to_string()),
                        )
                    }),
            )
            .when_some(self.checks_view(&key, cx), |el, checks| el.child(checks))
            .when_some(self.stack_line(&key, cx), |el, line| el.child(line))
            .child(
                // The tabs give way to the actions in a narrow pane: they
                // scroll under them rather than run under the buttons.
                h_flex().justify_between().gap_2().child(tabs).child(
                    h_flex()
                        .flex_none()
                        .gap_2()
                        // A Markdown preview has no file list to toggle.
                        .when(
                            self.tab == PrTab::Diff && self.shown_preview(&key).is_none(),
                            |el| {
                                el.child(
                                    Button::new("toggle-files")
                                        .ghost()
                                        .xsmall()
                                        // `accent` while shown: the selected fill alone is
                                        // the header's own color in some themes.
                                        .icon(
                                            Icon::new(IconName::ListTree)
                                                .when(self.show_files, |icon| {
                                                    icon.text_color(c(p.accent))
                                                }),
                                        )
                                        .selected(self.show_files)
                                        .toggled(self.show_files)
                                        .tooltip_with_action(
                                            if self.show_files {
                                                t!("pr.hide_files").to_string()
                                            } else {
                                                t!("pr.show_files").to_string()
                                            },
                                            &crate::ui::root::ToggleFileTree,
                                            None,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.show_files = !this.show_files;
                                            cx.notify();
                                        })),
                                )
                            },
                        )
                        .child(
                            div().debug_selector(|| "open-review".into()).child(
                                Button::new("open-review")
                                    .outline()
                                    .xsmall()
                                    .label(t!("review.open", n = drafts).to_string())
                                    .icon(if form_open {
                                        IconName::ChevronUp
                                    } else {
                                        IconName::ChevronDown
                                    })
                                    // On: the accent outline and fill, as Zed tints a
                                    // toggled button.
                                    .when(form_open, |b| b.primary())
                                    .selected(form_open)
                                    .toggled(form_open)
                                    .tooltip_with_action(
                                        t!("review.toggle_tip").to_string(),
                                        &crate::ui::root::ToggleReviewForm,
                                        None,
                                    )
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_review_form(window, cx)
                                    })),
                            ),
                        ),
                ),
            );
        let content = match body {
            _ if self.tab == PrTab::Comments => self.threads.clone().into_any_element(),
            None if !has_pat => div()
                .p_4()
                .text_color(c(p.muted))
                .child(t!("list.no_pat").to_string())
                .into_any_element(),
            None | Some(PrBody::Loading) => div()
                .p_4()
                .text_color(c(p.muted))
                .child(t!("pr.loading").to_string())
                .into_any_element(),
            Some(PrBody::Failed(reason)) => div()
                .p_4()
                .text_color(c(p.severity[0].0))
                .child(format!("{}: {reason}", t!("pr.load_failed")))
                .into_any_element(),
            Some(PrBody::Loaded {
                meta,
                files,
                generated,
                commits,
                artifacts,
            }) => match self.tab {
                PrTab::Comments => unreachable!("handled above"),
                PrTab::Artifacts => match &artifacts {
                    Ok(artifacts) => {
                        self.artifacts_tab(&key, artifacts, &meta.head_sha, &scroll, cx)
                    }
                    Err(reason) => div()
                        .p_4()
                        .child(kit::error_line(
                            p,
                            t!("artifacts.load_failed", reason = reason).to_string(),
                        ))
                        .into_any_element(),
                },
                PrTab::Commits => match (self.shown_commit(&key).cloned(), &commits) {
                    (Some(commit), _) => {
                        let listed = commits.as_deref().unwrap_or_default();
                        self.commit_view(&key, &commit, listed, cx)
                    }
                    (None, Ok(commits)) => self.commit_list(&key, commits, &scroll, cx),
                    (None, Err(reason)) => div()
                        .p_4()
                        .child(kit::error_line(
                            p,
                            t!("pr.commits_load_failed", reason = reason).to_string(),
                        ))
                        .into_any_element(),
                },
                PrTab::Description => div()
                    .id("pr-description")
                    .debug_selector(|| "pr-description".into())
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .vertical_scrollbar(&scroll)
                    .p_4()
                    .child({
                        let pane = cx.entity().downgrade();
                        let on_toggle: details::OnToggle = Rc::new(move |id, cx| {
                            pane.update(cx, |this, cx| {
                                details::flip(&mut this.details, id);
                                cx.notify();
                            })
                            .ok();
                        });
                        let body = if meta.body.trim().is_empty() {
                            t!("pr.no_description").to_string()
                        } else {
                            super::CommitLinks::of(self.state.read(cx), &key).apply(&meta.body)
                        };
                        details::render(
                            &format!("md-{}", key.file_stem()),
                            &body,
                            &self.details,
                            &on_toggle,
                            &|id, text| {
                                super::find::view(
                                    super::find::Pane::Pr,
                                    SharedString::from(id),
                                    threads::linked(&text, &key),
                                )
                                .image_source(crate::images::source)
                                .selectable(true)
                            },
                            p,
                        )
                    })
                    .into_any_element(),
                PrTab::Diff if self.shown_preview(&key).is_some() => {
                    let file = self.shown_preview(&key).cloned().expect("checked");
                    let body = self.state.read(cx).file_bodies.get(&file).cloned();
                    let pane = cx.entity().downgrade();
                    markdown_preview::view(
                        &file,
                        body.as_ref(),
                        &scroll,
                        move |_, cx| {
                            pane.update(cx, |this, cx| this.close_preview(cx)).ok();
                        },
                        p,
                        mono.clone(),
                    )
                }
                PrTab::Diff => {
                    let refreshes = self.state.read(cx).refreshes.get(&key).copied();
                    let settings = &self.state.read(cx).settings;
                    let hide = settings.hide_whitespace;
                    let patterns = settings.collapsed_files.clone();
                    if hide != self.diffs_hide_whitespace || patterns != self.diffs_collapsed_files
                    {
                        self.diffs.clear();
                        self.diffs_hide_whitespace = hide;
                        self.diffs_collapsed_files = patterns.clone();
                    }
                    let built = self.diffs.entry(key.clone()).or_insert_with(|| {
                        let collapsed = diff_view::starts_collapsed(&files, &generated, &patterns);
                        let shown = diff_view::shown_files(&files, hide);
                        BuiltDiff {
                            state: diff_view::new_state(&shown, &collapsed, cx),
                            added: Rc::new(diff_view::added_lines(&shown)),
                            markers: diff_view::LineMarkers::new(&files),
                        }
                    });
                    if !built.markers.is_current() {
                        built.markers = diff_view::LineMarkers::new(&files);
                    }
                    let diff = built.state.clone();
                    self.shown_selection = self.selected_range(&key, cx);
                    match refreshes {
                        Some(n) => self.diff_refreshes.insert(key.clone(), n),
                        None => self.diff_refreshes.remove(&key),
                    };
                    if let Some((_, position)) = self.scroll_to.take_if(|(k, _)| k == &key) {
                        let position = match self.center_end.take() {
                            Some(end) if position.side() == DiffSide::Modified => {
                                let rows = self.visible_rows(window, cx);
                                centered(&files, hide, position, end, rows)
                            }
                            _ => position,
                        };
                        diff.update(cx, |d, cx| {
                            if d.has_line(&position) {
                                d.scroll_to_line(position, cx)
                            } else {
                                d.scroll_to_file(position.path(), cx)
                            }
                        });
                    }
                    div()
                        .id("pr-diff")
                        .capture_any_mouse_down(cx.listener(|this, e: &MouseDownEvent, _, _| {
                            this.pressed_selection = this.shown_selection.clone();
                            // Shift extends the text selection from where it
                            // started.
                            let start = this.dragged.take().filter(|_| e.modifiers.shift);
                            this.dragged = this.hovered.as_ref().map(|(k, at)| match start {
                                Some((key, from, _)) if key == *k => (key, from, None),
                                _ => (k.clone(), at.clone(), None),
                            });
                        }))
                        .capture_any_mouse_up(cx.listener(|this, _, _, cx| {
                            let end = this.hovered.as_ref().map(|(_, at)| at.clone());
                            if let Some((_, _, to)) = &mut this.dragged {
                                *to = end;
                                cx.notify();
                            }
                        }))
                        .on_hover(cx.listener(|this, hovered: &bool, _, _| {
                            if !hovered {
                                this.hovered = None;
                            }
                        }))
                        .debug_selector(|| "pr-diff".into())
                        .relative()
                        .size_full()
                        .child({
                            let height = self.diff_height.clone();
                            gpui::canvas(
                                move |bounds, _, _| height.set(bounds.size.height),
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                        })
                        .child(diff_view::render(
                            self.diff_element(&diff, &key, cx),
                            &diff,
                            &files,
                            &generated,
                            self.show_files.then_some(&self.collapsed_dirs),
                            &self.files_filter,
                            &self.files_filter.read(cx).value(),
                            cx.listener(|this, path: &SharedString, _, cx| {
                                if !this.collapsed_dirs.remove(path.as_ref()) {
                                    this.collapsed_dirs.insert(path.to_string());
                                }
                                cx.notify();
                            }),
                            p,
                            mono,
                        ))
                        .into_any_element()
                }
            },
        };
        let form = self
            .review_form
            .clone()
            .filter(|f| f.read(cx).key() == &key);
        let bar = self.find.render(p, find::handler(cx), cx);
        root.child(header)
            .children(form)
            .children(bar)
            .child(div().flex_1().min_h_0().child(content))
    }
}

/// The CI bar's size, and the most the unfolded check list takes before it
/// scrolls.
const CI_BAR_WIDTH: f32 = 120.;
const CI_BAR_HEIGHT: f32 = 6.;
const CI_LIST_HEIGHT: f32 = 240.;

/// The line under the header's title: `owner/repo#n · author → base ·
/// head`, mono and `muted`, with the author's avatar.
fn meta_line(state: &AppState, pr: &PrSummary, p: &'static Palette) -> AnyElement {
    let base = match state.bodies.get(&pr.key) {
        Some(PrBody::Loaded { meta, .. }) => Some(meta.base_ref.clone()),
        _ => Some(pr.base_ref.clone()).filter(|b| !b.is_empty()),
    };
    let line = h_flex()
        .debug_selector(|| "pr-meta".into())
        .mt_0p5()
        .flex_wrap()
        .gap_1p5()
        .text_size(text::XS)
        .text_color(c(p.muted))
        .child(pr.key.to_string())
        .child("·")
        .child(crate::ui::avatar::avatar(&pr.author, false, 14., p))
        .child(match &base {
            Some(base) => format!("{} → {base}", pr.author),
            None => pr.author.clone(),
        })
        .child("·")
        .child(pr.head_sha.chars().take(7).collect::<String>());
    match crate::theme::mono_family() {
        Some(mono) => line.font_family(mono),
        None => line,
    }
    .into_any_element()
}

/// The note's review state in the UI's words when it is one of GitHub's
/// review decisions (as the agent copies them from the PR's status), and as
/// the agent wrote it otherwise.
fn review_state_label(state: &str) -> String {
    let normal = state.trim().to_lowercase().replace(['_', '-'], " ");
    match normal.as_str() {
        "review requested" | "review required" | "no review yet" => t!("reviewer.pending"),
        "changes requested" => t!("reviewer.changes_requested"),
        "approved" => t!("reviewer.approved"),
        "commented" => t!("reviewer.commented"),
        _ => return state.to_string(),
    }
    .to_string()
}

/// The PR's facts as quiet chips, left of the header's actions: the diff's
/// size with its additions and deletions colored, CI in its state's color
/// when no checks are listed under it, and from the note the review state
/// and the effort. None while there is nothing to show.
fn facts(state: &AppState, key: &PrKey, p: &'static Palette) -> Option<AnyElement> {
    let pr = state.summary(key);
    let note = state.records.get(key).and_then(|r| r.note.as_ref());
    let mut chips: Vec<gpui::Div> = Vec::new();
    if let Some(PrBody::Loaded { files, .. }) = state.bodies.get(key) {
        let (add, del) = files
            .iter()
            .fold((0, 0), |(a, d), f| (a + f.additions, d + f.deletions));
        chips.push(
            kit::fact_chip(p)
                .debug_selector(|| "fact-files".into())
                .child(crate::counted("facts.file_count", files.len()))
                .child(div().text_color(c(p.ok)).child(format!("+{add}")))
                .child(
                    div()
                        .text_color(c(p.severity[0].0))
                        .child(format!("−{del}")),
                ),
        );
    }
    // The checks line already shows CI when the PR has checks.
    let has_checks = state.checks.get(key).is_some_and(|c| !c.is_empty());
    if !has_checks {
        let ci = pr.and_then(|pr| pr.ci).map(|ci| match ci {
            CiState::Passed => (p.ok, t!("ci.passed")),
            CiState::Failed => (p.severity[0].0, t!("ci.failed")),
            CiState::Running => (p.severity[1].0, t!("ci.running")),
        });
        if let Some((color, label)) = ci {
            chips.push(
                kit::fact_chip(p)
                    .debug_selector(|| "fact-ci".into())
                    .text_color(c(color))
                    .child("●")
                    .child(label.to_string()),
            );
        } else if let Some(n) = note.filter(|n| !n.ci.is_empty()) {
            chips.push(kit::fact_chip(p).child(format!("CI {}", n.ci)));
        }
    }
    if let Some(n) = note {
        if !n.review_state.is_empty() {
            chips.push(kit::fact_chip(p).child(review_state_label(&n.review_state)));
        }
        let effort = match n.effort {
            Effort::S => "S",
            Effort::M => "M",
            Effort::L => "L",
        };
        chips.push(
            kit::fact_chip(p)
                .debug_selector(|| "fact-effort".into())
                .child(t!("facts.effort").to_string())
                .child(div().text_color(c(p.fg)).child(effort)),
        );
    }
    (!chips.is_empty()).then(|| {
        h_flex()
            .debug_selector(|| "pr-facts".into())
            .flex_wrap()
            .gap_1p5()
            .children(chips)
            .into_any_element()
    })
}

fn check_color(state: CheckState, p: &Palette) -> u32 {
    match state {
        CheckState::Failed => p.severity[0].0,
        CheckState::Running => p.severity[1].0,
        CheckState::Passed => p.ok,
        CheckState::Skipped => p.muted,
    }
}

fn check_icon(state: CheckState) -> IconName {
    match state {
        CheckState::Failed => IconName::X,
        CheckState::Running => IconName::CircleDot,
        CheckState::Passed => IconName::Check,
        CheckState::Skipped => IconName::Circle,
    }
}

/// The line to scroll to so that new lines from `position` to `end` sit in
/// the middle of a view `rows` rows tall, read from the file's patch as the
/// diff shows it.
fn centered(
    files: &[FileChange],
    hide_whitespace: bool,
    position: DiffLinePosition,
    end: usize,
    rows: usize,
) -> DiffLinePosition {
    let Some(patch) = files
        .iter()
        .find(|f| f.filename == position.path().as_ref())
        .and_then(|f| f.patch.clone())
    else {
        return position;
    };
    let patch = if hide_whitespace {
        periscope_core::diff::ignore_whitespace(&patch)
    } else {
        patch
    };
    let top = periscope_core::diff::centered_top(&patch, position.line() as u32, end as u32, rows);
    DiffLinePosition::new(position.path().clone(), DiffSide::Modified, top as usize)
}

/// The change sign of the diff line at `at`, right before its code, and over
/// it, while the pointer is on the line or `keep_button`, the "+" button that
/// comments on the line. Placed in the gutter lane and as wide as the sign
/// column, it reaches past the lane up to the code but never over it.
fn sign_column(
    at: &DiffLinePosition,
    added: &HashSet<DiffLinePosition>,
    keep_button: bool,
    pane: &Entity<PrPane>,
    p: &Palette,
) -> gpui::Div {
    let sign = match at.side() {
        DiffSide::Original => Some(("−", p.severity[0].0)),
        DiffSide::Modified => added.contains(at).then_some(("+", p.ok)),
    };
    let id = SharedString::from(format!(
        "{LINE_COMMENT_ID}-{:?}-{}-{}",
        at.side(),
        at.line(),
        at.path()
    ));
    let line = DiffLineRange::new(at.path().clone(), at.side(), at.line(), at.line());
    let pane = pane.clone();
    div()
        .absolute()
        .top_0()
        .right_neg_2()
        .w_4()
        .h_full()
        .children(sign.map(|(sign, color)| div().text_color(c(color)).child(sign)))
        .child(
            div()
                .debug_selector({
                    let id = id.clone();
                    move || id.to_string()
                })
                .absolute()
                .inset_0()
                .right_0p5()
                .when(!keep_button, |this| {
                    this.opacity(0.).group_hover("diff-line", |s| s.opacity(1.))
                })
                // Keeps the press from clearing the selection to comment on.
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new(id)
                        .primary()
                        .xsmall()
                        .size_full()
                        .rounded(radius::SM)
                        .icon(IconName::Plus)
                        .tooltip(t!("diff.comment_on_line").to_string())
                        .on_click(move |_, window, cx| {
                            pane.update(cx, |this, cx| {
                                let Some(key) = this.state.read(cx).selected.clone() else {
                                    return;
                                };
                                let range = this.range_to_comment(&key, &line, cx);
                                this.open_editor(&range, window, cx)
                            });
                        }),
                ),
        )
}

/// The marker of a review point in the diff's gutter: its severity's icon in
/// its color, always shown. Clicking it runs `on_click`, which focuses the
/// point in the note.
fn point_marker(
    marker: &DiffGutterMarker,
    ix: usize,
    severity: Severity,
    p: &Palette,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let (fg, _) = crate::theme::severity_colors(p, severity);
    let icon = match severity {
        Severity::Must => IconName::CircleAlert,
        Severity::Should => IconName::TriangleAlert,
        Severity::Question => IconName::CircleQuestionMark,
        Severity::Nit => IconName::Info,
    };
    let id = format!("{POINT_MARKER}{ix}");
    div()
        .debug_selector(move || id.clone())
        .relative()
        .right_2()
        .child(
            Button::new(marker.id().clone())
                .ghost()
                .xsmall()
                .icon(Icon::new(icon).text_color(fg))
                .tooltip(marker.label().clone())
                .on_click(move |_, _, cx| on_click(cx)),
        )
}

#[cfg(test)]
mod tab_fit_tests {
    use super::*;

    fn w(widths: &[f32]) -> Vec<Option<Pixels>> {
        widths.iter().map(|w| Some(px(*w))).collect()
    }

    #[test]
    fn all_tabs_show_when_they_fit_or_are_not_measured() {
        assert_eq!(fitting_tabs(&w(&[50., 50., 50.]), px(150.), 0), [0, 1, 2]);
        assert_eq!(fitting_tabs(&[None, Some(px(500.))], px(100.), 0), [0, 1]);
        assert_eq!(fitting_tabs(&w(&[50., 50.]), px(0.), 0), [0, 1]);
    }

    #[test]
    fn tabs_that_do_not_fit_leave_room_for_the_menu() {
        // 200 - 32 for the menu: the first three fit, the rest go.
        assert_eq!(
            fitting_tabs(&w(&[50., 50., 50., 50., 50.]), px(200.), 0),
            [0, 1, 2]
        );
    }

    #[test]
    fn the_selected_tab_always_shows() {
        assert_eq!(
            fitting_tabs(&w(&[50., 50., 50., 50., 90.]), px(200.), 4),
            [0, 4]
        );
    }
}
