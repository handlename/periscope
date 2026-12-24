use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Bounds, Context, DismissEvent, DispatchPhase, Entity, FocusHandle,
    Focusable, InteractiveElement, IntoElement, MouseDownEvent, ParentElement, Pixels, Render,
    StatefulInteractiveElement, Styled, Subscription, Window, actions, canvas, div, px, relative,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::kbd::Kbd;
use gpui_component::resizable::{ResizableState, h_resizable, resizable_panel};
use gpui_component::status_bar::StatusBar;
use gpui_component::{
    ActiveTheme, Disableable, Icon, IconName, Selectable, Sizable, TitleBar, h_flex, v_flex,
};
use rust_i18n::t;

use crate::app_state::AppState;
use crate::github::ReviewEvent;
use crate::theme::text;
use crate::theme::{c, palette};
use crate::ui::agent_pane::AgentPane;
use crate::ui::diagram_viewer::DiagramViewer;
use crate::ui::find::{self, FindOp, Findable};
use crate::ui::kit;
use crate::ui::note_pane::{NotePane, RevealPoint};
use crate::ui::palette::CommandPalette;
use crate::ui::pr_list::{PrListView, grouped, local_time};
use crate::ui::pr_pane::FocusPoint;
use crate::ui::pr_pane::{PrPane, PrTab};
use crate::ui::settings_view::SettingsView;
use gpui_component::diff::{DiffLineRange, DiffSide};
use periscope_core::quote::{Source, quote};
use periscope_core::settings::PrGrouping;
use periscope_core::usage::Tripped;

/// Shows lines of the selected PR in the Diff tab, from a link in Markdown.
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = periscope, no_json)]
pub struct RevealLines(pub periscope_core::note::PointTarget);

/// Opens a commit in the PR pane's Commits tab, from a link in Markdown.
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = periscope, no_json)]
pub struct OpenCommit(pub periscope_core::commit_links::CommitRef);

/// Opens a diagram drawn in Markdown enlarged over the window: the block's
/// `source`, fenced as `lang` (`mermaid` or `svg`).
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = periscope, no_json)]
pub struct ViewDiagram {
    pub lang: String,
    pub source: String,
}

/// Submits the review from the menu. It stands apart from the commands with
/// keys because macOS runs a menu item's key wherever the keyboard is, and
/// theirs must act in the review form alone.
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = periscope, no_json)]
pub struct SubmitReviewFromMenu(pub ReviewEvent);

actions!(
    periscope,
    [
        OpenSettings,
        ToggleRightPane,
        ToggleAgentPane,
        ToggleListPane,
        ToggleZoom,
        OpenInEditor,
        OpenLineInEditor,
        PreviewMarkdown,
        FindInPane,
        ToggleDraftPreview,
        InsertSuggestion,
        AddReviewComment,
        AddSingleComment,
        AddSelectionToConversation,
        QuoteReviewPoint,
        FocusQuestion,
        CommentOnPoint,
        OpenPoint,
        OpenPointInEditor,
        FocusListPane,
        FocusAgentPane,
        FocusNotePane,
        FocusPrPane,
        SelectNext,
        SelectPrevious,
        FindNext,
        FindPrevious,
        SelectPrevPr,
        SelectNextPr,
        Rereview,
        RefreshList,
        RefreshPr,
        GroupByTopic,
        GroupByRepository,
        GroupByCreatedOldest,
        GroupByCreatedNewest,
        ShowDescription,
        ShowDiff,
        ShowComments,
        ShowCommits,
        ShowArtifacts,
        PrevStep,
        NextStep,
        CloseSettings,
        Quit,
        ToggleCommandPalette,
        OpenOnGitHub,
        ToggleReviewForm,
        SubmitReviewComment,
        ApproveReview,
        RequestChanges,
        DiscardDraft,
        ToggleFileTree,
        ToggleChecks,
        ToggleHideWhitespace,
        Minimize,
        Zoom,
        Hide,
        HideOthers,
        ShowAll,
        OpenHelp,
    ]
);

/// The menu bar. Called again when the UI language changes.
pub fn set_menus(cx: &mut gpui::App) {
    use gpui::{Menu, MenuItem, OsAction, SystemMenuType};
    use gpui_component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
    let item = |key: &str, action: Box<dyn gpui::Action>| MenuItem::Action {
        name: t!(key).to_string().into(),
        action,
        os_action: None,
        checked: false,
        disabled: false,
    };
    cx.set_menus([
        Menu::new("periscope").items([
            item("menu.settings", Box::new(OpenSettings)),
            MenuItem::separator(),
            MenuItem::os_submenu(t!("menu.services").to_string(), SystemMenuType::Services),
            MenuItem::separator(),
            item("menu.hide", Box::new(Hide)),
            item("menu.hide_others", Box::new(HideOthers)),
            item("menu.show_all", Box::new(ShowAll)),
            MenuItem::separator(),
            item("menu.quit", Box::new(Quit)),
        ]),
        Menu::new(t!("menu.edit").to_string()).items([
            MenuItem::os_action(t!("menu.undo").to_string(), Undo, OsAction::Undo),
            MenuItem::os_action(t!("menu.redo").to_string(), Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action(t!("menu.cut").to_string(), Cut, OsAction::Cut),
            MenuItem::os_action(t!("menu.copy").to_string(), Copy, OsAction::Copy),
            MenuItem::os_action(t!("menu.paste").to_string(), Paste, OsAction::Paste),
            MenuItem::os_action(
                t!("menu.select_all").to_string(),
                SelectAll,
                OsAction::SelectAll,
            ),
        ]),
        Menu::new(t!("menu.view").to_string()).items([
            item("menu.palette", Box::new(ToggleCommandPalette)),
            MenuItem::separator(),
            item("menu.toggle_list", Box::new(ToggleListPane)),
            item("menu.toggle_pr", Box::new(ToggleRightPane)),
            item("menu.toggle_agents", Box::new(ToggleAgentPane)),
            item("menu.toggle_files", Box::new(ToggleFileTree)),
            item("menu.toggle_checks", Box::new(ToggleChecks)),
            item("menu.toggle_zoom", Box::new(ToggleZoom)),
            MenuItem::separator(),
            item("pr.description", Box::new(ShowDescription)),
            item("pr.diff", Box::new(ShowDiff)),
            item("pr.comments", Box::new(ShowComments)),
            item("pr.commits", Box::new(ShowCommits)),
            item("artifacts.tab", Box::new(ShowArtifacts)),
        ]),
        Menu::new(t!("menu.go").to_string()).items([
            item("menu.prev_pr", Box::new(SelectPrevPr)),
            item("menu.next_pr", Box::new(SelectNextPr)),
            MenuItem::separator(),
            item("menu.focus_list", Box::new(FocusListPane)),
            item("menu.focus_pr", Box::new(FocusPrPane)),
            item("menu.focus_note", Box::new(FocusNotePane)),
            item("menu.focus_agents", Box::new(FocusAgentPane)),
            item("menu.focus_question", Box::new(FocusQuestion)),
            MenuItem::separator(),
            item("menu.prev_step", Box::new(PrevStep)),
            item("menu.next_step", Box::new(NextStep)),
        ]),
        Menu::new(t!("menu.pr").to_string()).items([
            item("menu.review", Box::new(Rereview)),
            item("menu.open_review", Box::new(ToggleReviewForm)),
            item(
                "menu.review_comment",
                Box::new(SubmitReviewFromMenu(ReviewEvent::Comment)),
            ),
            item(
                "menu.review_approve",
                Box::new(SubmitReviewFromMenu(ReviewEvent::Approve)),
            ),
            item(
                "menu.review_request_changes",
                Box::new(SubmitReviewFromMenu(ReviewEvent::RequestChanges)),
            ),
            MenuItem::separator(),
            item("menu.open_editor", Box::new(OpenInEditor)),
            item("menu.open_github", Box::new(OpenOnGitHub)),
            MenuItem::separator(),
            item("menu.refresh_pr", Box::new(RefreshPr)),
            item("menu.refresh", Box::new(RefreshList)),
        ]),
        Menu::new(t!("menu.window").to_string()).items([
            item("menu.minimize", Box::new(Minimize)),
            item("menu.zoom", Box::new(Zoom)),
        ]),
        Menu::new(t!("menu.help").to_string())
            .items([item("menu.help_readme", Box::new(OpenHelp))]),
    ]);
}

/// The default width of each pane, left to right: the PR list, the PR pane,
/// the note and the agent conversations, from the coarsest information to
/// the finest. Double-clicking a divider restores the pane beside it that is
/// not the note pane.
pub const PANE_WIDTHS: [f32; 4] = [340., 560., 480., 280.];
const LIST_PANE: usize = 0;
const PR_PANE: usize = 1;
const AGENT_PANE: usize = 3;
/// The width of the floating settings panel.
const SETTINGS_WIDTH: f32 = 960.;
/// The width of the command field in the title bar.
const COMMAND_FIELD_WIDTH: f32 = 360.;
/// The narrowest the command field gets in a narrow window.
const COMMAND_FIELD_MIN_WIDTH: f32 = 200.;
const NOTE_PANE: usize = 2;
/// The height of the status bar.
const STATUS_BAR_HEIGHT: f32 = 28.;
/// How far from a divider a double click still counts as on it: the width of
/// the band that drags it.
const DIVIDER_SLOP: f32 = 5.;

/// The divider within reach of `x`, counted from the left. Panels are
/// `sizes` wide and laid out from `left`.
pub fn divider_at(x: f32, left: f32, sizes: &[f32]) -> Option<usize> {
    let mut edge = left;
    sizes[..sizes.len().saturating_sub(1)].iter().position(|w| {
        edge += w;
        (x - edge).abs() <= DIVIDER_SLOP
    })
}

/// Whether a window `width` wide is too narrow for the panes as columns at
/// their default widths: the PR list, the PR pane when `pr` is open, the
/// note, and the agent conversations when `agents` is on. Then the PR list
/// and the agent conversations open as drawers from the left and the right
/// edges.
pub fn is_compact(width: f32, agents: bool, pr: bool) -> bool {
    let needed = PANE_WIDTHS[LIST_PANE]
        + if pr { PANE_WIDTHS[PR_PANE] } else { 0. }
        + PANE_WIDTHS[NOTE_PANE]
        + if agents { PANE_WIDTHS[AGENT_PANE] } else { 0. };
    width < needed
}

/// The pane a divider's double click restores, with its default width.
fn reset_target(divider: usize) -> (usize, f32) {
    let pane = if divider < NOTE_PANE {
        divider
    } else {
        divider + 1
    };
    (pane, PANE_WIDTHS[pane])
}

/// Binds the keys, defaults overridden by `keymap` (the text of keymap.json),
/// and returns what in it could not be used.
pub fn bind_keys(keymap: Option<&str>, cx: &mut gpui::App) -> Vec<String> {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &OpenHelp, cx| cx.open_url("https://github.com/handlename/periscope#readme"));
    crate::keymap::apply(keymap, cx)
}

/// The focus of the panes, where the window's key bindings apply.
struct PanesFocus(FocusHandle);

impl gpui::Global for PanesFocus {}

/// The key bound to `action` where the panes have the keyboard, so a hint
/// shows it whichever field has focus now.
pub fn panes_binding(action: &dyn gpui::Action, window: &Window, cx: &gpui::App) -> Option<Kbd> {
    match cx.try_global::<PanesFocus>() {
        Some(PanesFocus(focus)) => Kbd::binding_for_action_in(action, focus, window),
        None => Kbd::binding_for_action(action, None, window),
    }
}

/// Like [`panes_binding`], with every stroke of the binding.
pub fn panes_key_binding(
    action: &dyn gpui::Action,
    window: &Window,
    cx: &gpui::App,
) -> Option<gpui::KeyBinding> {
    match cx.try_global::<PanesFocus>() {
        Some(PanesFocus(focus)) => window.highest_precedence_binding_for_action_in(action, focus),
        None => window.highest_precedence_binding_for_action(action),
    }
}

/// Gives the focus back to the panes, as when an input that had it is
/// closed: with no focus, actions reach no view.
pub fn focus_panes(window: &mut Window, cx: &mut gpui::App) {
    if let Some(PanesFocus(focus)) = cx.try_global::<PanesFocus>() {
        window.focus(&focus.clone(), cx);
    }
}

/// The pane the keyboard works in: ⌘1–⌘4 pick it, and a click in a pane
/// moves it there. Up / down (J / K) move within it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneFocus {
    List,
    Pr,
    Note,
    Agent,
}

pub struct RootView {
    pub pane_focus: PaneFocus,
    pub state: Entity<AppState>,
    pub pr_list: Entity<PrListView>,
    pub agents: Entity<AgentPane>,
    pub note: Entity<NotePane>,
    pub pr_pane: Entity<PrPane>,
    pub settings: Option<Entity<SettingsView>>,
    pub pr_open: bool,
    /// Whether the PR list is a column (when the window is wide enough).
    pub list_open: bool,
    /// The pane drawn over the whole window, as Zed's zoom.
    pub zoomed: Option<PaneFocus>,
    /// The PR list or agent conversations drawn as a drawer over the
    /// columns, from the left or the right edge, when the window is too
    /// narrow for them as columns.
    pub drawer: Option<PaneFocus>,
    /// Whether the window was too narrow for the panes as columns when it
    /// was last drawn (see `is_compact`).
    pub compact: bool,
    /// The window's width when it was last drawn.
    width: f32,
    pub panes: Entity<ResizableState>,
    pub palette: Option<Entity<CommandPalette>>,
    /// A diagram enlarged over the window, and the focus to return to.
    pub diagram: Option<(Entity<DiagramViewer>, Option<FocusHandle>)>,
    _diagram_subscription: Option<Subscription>,
    /// The pane find works in: the one last clicked.
    pub find_pane: find::Pane,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
    _palette_subscription: Option<Subscription>,
}

impl RootView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pr_list = cx.new(|cx| PrListView::new(state.clone(), cx));
        let agents = cx.new(|cx| AgentPane::new(state.clone(), window, cx));
        let note = cx.new(|cx| NotePane::new(state.clone(), window, cx));
        let pr_pane = cx.new(|cx| PrPane::new(state.clone(), window, cx));
        // PERISCOPE_PREVIEW_TAB=diff|comments|commits|artifacts opens that tab of the PR pane in
        // the fixture preview (debug builds only), for screenshots.
        #[cfg(debug_assertions)]
        if std::env::var_os("PERISCOPE_PREVIEW").is_some() {
            let tab = match std::env::var("PERISCOPE_PREVIEW_TAB").as_deref() {
                Ok("diff") => Some(PrTab::Diff),
                Ok("comments") => Some(PrTab::Comments),
                Ok("commits") => Some(PrTab::Commits),
                Ok("artifacts") => Some(PrTab::Artifacts),
                _ => None,
            };
            if let Some(tab) = tab {
                pr_pane.update(cx, |p, _| p.tab = tab);
            }
        }
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.set_global(PanesFocus(focus.clone()));
        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe_in(&pr_pane, window, |this, _, FocusPoint(ix), window, cx| {
                let ix = *ix;
                this.note.update(cx, |n, cx| n.focus_point(ix, cx));
                this.focus_pane(PaneFocus::Note, window, cx);
                if let Some(target) = this.note.read(cx).focused_target(cx) {
                    this.pr_pane.update(cx, |p, cx| p.mark(&target, cx));
                }
                cx.notify();
            }),
            cx.subscribe(&note, |this, _, RevealPoint(target), cx| {
                this.pr_open = true;
                this.pr_pane.update(cx, |p, cx| p.reveal(target, cx));
                cx.notify();
            }),
        ];
        let mut this = Self {
            state,
            pr_list,
            agents,
            note,
            pr_pane,
            settings: None,
            pr_open: true,
            list_open: true,
            zoomed: None,
            drawer: None,
            compact: false,
            width: 0.,
            panes: cx.new(|_| ResizableState::default()),
            palette: None,
            diagram: None,
            _diagram_subscription: None,
            find_pane: find::Pane::Note,
            pane_focus: PaneFocus::List,
            focus,
            _subscriptions: subscriptions,
            _palette_subscription: None,
        };
        // PERISCOPE_PREVIEW_LAYOUT=drawer|zoom opens the PR list's drawer
        // (in a narrow window) or zooms the PR pane in the fixture preview,
        // for screenshots.
        #[cfg(debug_assertions)]
        if std::env::var_os("PERISCOPE_PREVIEW").is_some() {
            match std::env::var("PERISCOPE_PREVIEW_LAYOUT").as_deref() {
                Ok("drawer") => this.drawer = Some(PaneFocus::List),
                Ok("agents-drawer") => this.drawer = Some(PaneFocus::Agent),
                Ok("zoom") => {
                    this.pane_focus = PaneFocus::Pr;
                    this.zoomed = Some(PaneFocus::Pr);
                }
                _ => {}
            }
        }
        this
    }

    /// Quotes what is selected in the pane last clicked into the question to
    /// the agent, opening the agent conversations pane.
    pub fn add_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pr = self.pr_pane.read(cx);
        let quoted = match self.find_pane {
            find::Pane::Pr if pr.tab == PrTab::Diff => {
                pr.selected_lines(cx).map(|(range, text)| match range {
                    Some(r) => quote(
                        &Source::Lines {
                            path: r.path(),
                            start: r.start() as u32,
                            end: r.end() as u32,
                            old: r.side() == DiffSide::Original,
                        },
                        &text,
                    ),
                    None => quote(&Source::Pane("PR diff"), &text),
                })
            }
            pane => {
                let name = match pane {
                    find::Pane::Note => "review note",
                    find::Pane::Agent => "agent conversation",
                    find::Pane::Pr if pr.tab == PrTab::Comments => "PR comments",
                    find::Pane::Pr if pr.tab == PrTab::Artifacts => "PR artifact",
                    find::Pane::Pr => "PR description",
                };
                find::selected_text(pane, window, cx).map(|t| quote(&Source::Pane(name), &t))
            }
        };
        if let Some(quoted) = quoted {
            self.insert_quote(&quoted, window, cx);
        }
    }

    /// Moves the keyboard to `pane`: it is shown if hidden, and its label
    /// is marked. The note's focus starts on its first point.
    pub fn focus_pane(&mut self, pane: PaneFocus, window: &mut Window, cx: &mut Context<Self>) {
        if self.zoomed.is_some_and(|z| z != pane) {
            self.zoomed = None;
        }
        match pane {
            PaneFocus::Agent => self.show_agents(cx),
            PaneFocus::List if self.compact => self.drawer = Some(PaneFocus::List),
            PaneFocus::List => self.list_open = true,
            PaneFocus::Pr => {
                self.pr_open = true;
                self.drawer = None;
            }
            PaneFocus::Note => self.drawer = None,
        }
        self.mark_pane(pane, cx);
        if pane == PaneFocus::Note {
            self.note.update(cx, |n, cx| n.step_point(0, cx));
        }
        focus_panes(window, cx);
    }

    /// Records `pane` as the one the keyboard works in, as a click does.
    fn mark_pane(&mut self, pane: PaneFocus, cx: &mut Context<Self>) {
        if self.pane_focus == pane {
            return;
        }
        self.pane_focus = pane;
        match pane {
            PaneFocus::Agent => self.find_pane = find::Pane::Agent,
            PaneFocus::Note => self.find_pane = find::Pane::Note,
            PaneFocus::Pr => self.find_pane = find::Pane::Pr,
            PaneFocus::List => {}
        }
        self.note.update(cx, |n, cx| {
            n.pane_focused = pane == PaneFocus::Note;
            cx.notify();
        });
        cx.notify();
    }

    /// Up / down act on the active pane alone: the next PR in the PR list,
    /// the next review point in the note, and nothing in the other panes
    /// (the PR list's own commands select a PR from anywhere).
    pub fn select_next(&mut self, delta: isize, cx: &mut Context<Self>) {
        match self.pane_focus {
            PaneFocus::List => self.select_relative(delta, cx),
            PaneFocus::Note => self.note.update(cx, |n, cx| n.step_point(delta, cx)),
            PaneFocus::Agent | PaneFocus::Pr => {}
        }
    }

    /// Opens the focused review point's lines in the diff; from the PR list,
    /// moves the keyboard to the note.
    pub fn open_point(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.pane_focus {
            PaneFocus::List => self.focus_pane(PaneFocus::Note, window, cx),
            PaneFocus::Note => {
                let note = self.note.read(cx);
                // A file the diff does not show has no place to open.
                if note.focused_in_diff(cx).is_some_and(|d| !d.file) {
                    return;
                }
                if let Some(target) = note.focused_target(cx) {
                    self.pr_open = true;
                    self.pr_pane.update(cx, |p, cx| p.reveal(&target, cx));
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    /// Opens the focused review point's file at its first line in the
    /// editor. The file need not be in the diff: the PR's worktree has it.
    pub fn open_point_in_editor(&mut self, cx: &mut Context<Self>) {
        if self.pane_focus != PaneFocus::Note {
            return;
        }
        let Some(target) = self.note.read(cx).focused_target(cx) else {
            return;
        };
        let Some(key) = self.state.read(cx).selected.clone() else {
            return;
        };
        self.state.update(cx, |s, cx| {
            s.open_line_in_editor(&key, &target.path, target.start, false, cx)
        });
    }

    /// Starts a draft review comment on the focused review point's lines,
    /// written in with the point's title and detail.
    pub fn comment_on_point(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane_focus != PaneFocus::Note {
            return;
        }
        let note = self.note.read(cx);
        // GitHub refuses a review comment on lines outside the diff.
        if note.focused_in_diff(cx).is_some_and(|d| !d.lines) {
            return;
        }
        let (Some(target), Some(body)) = (note.focused_target(cx), note.focused_comment(cx)) else {
            return;
        };
        self.pr_open = true;
        self.pr_pane.update(cx, |p, cx| {
            p.reveal(&target, cx);
            p.open_editor(
                &DiffLineRange::new(
                    target.path.clone(),
                    DiffSide::Modified,
                    target.start as usize,
                    target.end as usize,
                ),
                window,
                cx,
            );
            if let Some(editor) = &p.editor {
                editor
                    .input
                    .update(cx, |s, cx| crate::ui::fill(s, body, window, cx));
            }
        });
        cx.notify();
    }

    /// Quotes the review point last clicked, or else the first shown.
    pub fn quote_point(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.note.read(cx);
        if let Some(quoted) = note.point_quote(note.last_point.unwrap_or(0), cx) {
            self.insert_quote(&quoted, window, cx);
        }
    }

    /// Moves the keyboard to the question to the agent, after what is
    /// already typed, opening the agent conversations pane.
    pub fn focus_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_agents(cx);
        let input = self.agents.read(cx).question.read(cx).input.clone();
        input.update(cx, |s, cx| {
            let end = s.value().len();
            s.set_selected_range(end..end, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    /// Adds `quoted` to the question to the agent, opening the agent
    /// conversations pane.
    fn insert_quote(&mut self, quoted: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.show_agents(cx);
        let input = self.agents.read(cx).question.read(cx).input.clone();
        input.update(cx, |s, cx| {
            let mut value = s.value().to_string();
            if !value.is_empty() && !value.ends_with("\n\n") {
                value.push_str(if value.ends_with('\n') { "\n" } else { "\n\n" });
            }
            value.push_str(quoted);
            let end = value.len();
            s.set_value(value, window, cx);
            // Typing goes on after the quote rather than before it.
            s.set_selected_range(end..end, cx);
            s.focus(window, cx);
        });
    }

    /// Finds in the pane last clicked, or the note when that pane is hidden.
    pub fn find(&mut self, op: FindOp, window: &mut Window, cx: &mut Context<Self>) {
        let pane = match self.find_pane {
            find::Pane::Agent if !self.agents_shown(cx) => find::Pane::Note,
            find::Pane::Pr if !self.pr_open => find::Pane::Note,
            pane => pane,
        };
        match pane {
            find::Pane::Note => self.note.update(cx, |v, cx| v.find(op, window, cx)),
            find::Pane::Pr => self.pr_pane.update(cx, |v, cx| v.find(op, window, cx)),
            find::Pane::Agent => self.agents.update(cx, |v, cx| v.find(op, window, cx)),
        }
    }

    pub fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_some() {
            window.focus(&self.focus, cx);
        } else {
            let palette = cx.new(|cx| CommandPalette::new(self.state.clone(), window, cx));
            self._palette_subscription =
                Some(
                    cx.subscribe_in(&palette, window, |this, _, _: &DismissEvent, window, cx| {
                        this.palette = None;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }),
                );
            self.palette = Some(palette);
        }
        cx.notify();
    }

    /// Enlarges the diagram drawn from `source` over the window.
    pub fn view_diagram(
        &mut self,
        lang: &str,
        source: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(drawing) = super::mermaid::drawing(lang, source) else {
            return;
        };
        self.close_diagram(window, cx);
        let viewer = cx.new(|cx| DiagramViewer::new(drawing, cx));
        self._diagram_subscription = Some(cx.subscribe_in(
            &viewer,
            window,
            |this, _, _: &DismissEvent, window, cx| this.close_diagram(window, cx),
        ));
        let back = window.focused(cx);
        window.focus(&viewer.focus_handle(cx), cx);
        self.diagram = Some((viewer, back));
        cx.notify();
    }

    fn close_diagram(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((viewer, back)) = self.diagram.take() else {
            return;
        };
        viewer.update(cx, |v, _| v.release(window));
        self._diagram_subscription = None;
        window.focus(back.as_ref().unwrap_or(&self.focus), cx);
        cx.notify();
    }

    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_none() {
            let settings = cx.new(|cx| SettingsView::new(self.state.clone(), window, cx));
            window.focus(&gpui::Focusable::focus_handle(settings.read(cx), cx), cx);
            self.settings = Some(settings);
            cx.notify();
        }
    }

    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(settings) = self.settings.take() {
            settings.update(cx, |s, cx| s.save(window, cx));
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Shows or hides the agent conversations: as a column, remembered in
    /// the settings, or as a drawer when the window is too narrow.
    pub fn toggle_agent_pane(&mut self, cx: &mut Context<Self>) {
        if self.compact {
            self.toggle_drawer(PaneFocus::Agent, cx);
            return;
        }
        let on = !self.state.read(cx).settings.agent_pane;
        self.state.update(cx, |s, cx| {
            let mut settings = s.settings.clone();
            settings.agent_pane = on;
            s.save_error = s.save_settings(settings, cx).err();
        });
        // Turning the column on can leave the window too narrow for it; it
        // then opens as a drawer.
        if on && is_compact(self.width, true, self.pr_open) {
            self.drawer = Some(PaneFocus::Agent);
        }
        cx.notify();
    }

    /// Shows the agent conversations, if hidden.
    fn show_agents(&mut self, cx: &mut Context<Self>) {
        if self.compact {
            self.drawer = Some(PaneFocus::Agent);
            cx.notify();
        } else if !self.state.read(cx).settings.agent_pane {
            self.toggle_agent_pane(cx);
        }
    }

    /// Whether the agent conversations are shown, as a column or a drawer.
    fn agents_shown(&self, cx: &gpui::App) -> bool {
        if self.compact {
            self.drawer == Some(PaneFocus::Agent) || self.zoomed == Some(PaneFocus::Agent)
        } else {
            self.state.read(cx).settings.agent_pane
        }
    }

    /// Shows or hides the PR list: as a column, or as a drawer when the
    /// window is too narrow.
    pub fn toggle_list_pane(&mut self, cx: &mut Context<Self>) {
        if self.compact {
            self.toggle_drawer(PaneFocus::List, cx);
        } else {
            self.list_open = !self.list_open;
            cx.notify();
        }
    }

    /// Opens `pane`'s drawer, the keyboard moving to it, or closes it.
    fn toggle_drawer(&mut self, pane: PaneFocus, cx: &mut Context<Self>) {
        if self.drawer == Some(pane) {
            self.drawer = None;
        } else {
            self.drawer = Some(pane);
            self.mark_pane(pane, cx);
        }
        cx.notify();
    }

    /// Shows or hides the PR pane.
    fn toggle_pr_pane(&mut self) {
        self.pr_open = !self.pr_open;
        if !self.pr_open && self.zoomed == Some(PaneFocus::Pr) {
            self.zoomed = None;
        }
    }

    /// Draws the pane the keyboard works in over the whole window, or puts
    /// it back, as Zed's zoom.
    pub fn toggle_zoom(&mut self, cx: &mut Context<Self>) {
        let pane = self.pane_focus;
        if self.zoomed == Some(pane) {
            self.zoomed = None;
        } else {
            self.zoomed = Some(pane);
            self.drawer = None;
            if pane == PaneFocus::Pr {
                self.pr_open = true;
            }
        }
        cx.notify();
    }

    pub fn toggle_hide_whitespace(&mut self, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| {
            let mut settings = s.settings.clone();
            settings.hide_whitespace = !settings.hide_whitespace;
            s.save_error = s.save_settings(settings, cx).err();
        });
    }

    fn set_grouping(&mut self, by: PrGrouping, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| {
            let mut settings = s.settings.clone();
            settings.pr_grouping = by;
            s.save_error = s.save_settings(settings, cx).err();
        });
    }

    /// Moves the selection through the PRs in the order the list shows them.
    pub fn select_relative(&mut self, delta: isize, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let order: Vec<_> = grouped(state)
            .into_iter()
            .flat_map(|(_, prs)| prs.into_iter().map(|i| i.pr.key.clone()))
            .collect();
        if order.is_empty() {
            return;
        }
        let current = state
            .selected
            .as_ref()
            .and_then(|k| order.iter().position(|o| o == k));
        let next = match current {
            None => 0,
            Some(i) => (i as isize + delta).clamp(0, order.len() as isize - 1) as usize,
        };
        let key = order[next].clone();
        self.state.update(cx, |s, cx| s.select(key, cx));
    }
}

impl RootView {
    /// A pane's column: its label above its view. The same element is drawn
    /// in a drawer or zoomed over the window.
    fn pane_view(&self, pane: PaneFocus, cx: &mut Context<Self>) -> gpui::AnyElement {
        let p = palette(cx);
        let (selector, name, view): (&'static str, _, AnyElement) = match pane {
            // Drawn again only when it changes, not with every other pane: it
            // has a row for each PR.
            PaneFocus::List => (
                "pane-list",
                t!("pane.list"),
                gpui::AnyView::from(self.pr_list.clone())
                    .cached(gpui::StyleRefinement::default().size_full())
                    .into_any_element(),
            ),
            PaneFocus::Agent => (
                "pane-agents",
                t!("pane.agents"),
                self.agents.clone().into_any_element(),
            ),
            PaneFocus::Note => (
                "pane-note",
                t!("pane.note"),
                self.note.clone().into_any_element(),
            ),
            PaneFocus::Pr => (
                "pane-pr",
                t!("pane.pr"),
                self.pr_pane.clone().into_any_element(),
            ),
        };
        div()
            .debug_selector(move || selector.into())
            .capture_any_mouse_down(cx.listener(move |this, _, _, cx| this.mark_pane(pane, cx)))
            .size_full()
            .when(matches!(pane, PaneFocus::List | PaneFocus::Pr), |el| {
                el.border_r_1()
            })
            .when(pane == PaneFocus::Agent, |el| el.border_l_1())
            // The PR pane sits on `surface`: its label row does too, so the
            // column has one background.
            .when(pane == PaneFocus::Pr, |el| el.bg(c(p.surface)))
            .border_color(c(p.line))
            .flex()
            .flex_col()
            .child(kit::pane_label(p, name, self.pane_focus == pane))
            .child(div().flex_1().min_h_0().child(view))
            .into_any_element()
    }
}

/// Listens for double clicks on the dividers. The group draws its own
/// dividers and takes no listeners for them, and a divider's band hides it
/// from the elements behind, so this listens to the window's mouse events.
fn divider_reset(panes: Entity<ResizableState>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble
                    || e.click_count != 2
                    || !bounds.contains(&e.position)
                {
                    return;
                }
                let sizes: Vec<f32> = panes
                    .read(cx)
                    .sizes()
                    .iter()
                    .map(|w| f32::from(*w))
                    .collect();
                let Some(divider) = divider_at(e.position.x.into(), bounds.left().into(), &sizes)
                else {
                    return;
                };
                let (pane, width) = reset_target(divider);
                panes.update(cx, |s, cx| s.resize_panel(pane, px(width), window, cx));
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

impl Focusable for RootView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl RootView {
    /// The toast, centered over the bottom of the panes, just above the
    /// status bar. The pointer on it keeps it shown.
    fn toast_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let toast = self.state.read(cx).toast.clone()?;
        let p = palette(cx);
        let hover = self.state.clone();
        let dismiss = self.state.clone();
        let show = toast.pr.clone().map(|key| {
            div().debug_selector(|| "toast-show".into()).child(
                Button::new("toast-show")
                    .ghost()
                    .xsmall()
                    .label(t!("toast.show_comments").to_string())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let key = key.clone();
                        this.state.update(cx, |s, cx| {
                            if s.selected.as_ref() != Some(&key) {
                                s.select(key, cx);
                            }
                            s.dismiss_toast(cx);
                        });
                        this.pr_open = true;
                        this.drawer = None;
                        this.pr_pane
                            .update(cx, |p, cx| p.set_tab(PrTab::Comments, cx));
                        cx.notify();
                    })),
            )
        });
        Some(
            h_flex()
                .absolute()
                .left_0()
                .w_full()
                .bottom(px(STATUS_BAR_HEIGHT))
                .pb_3()
                .justify_center()
                .child(
                    kit::toast(p)
                        .id("toast")
                        .debug_selector(|| "toast".into())
                        .occlude()
                        .on_hover(move |hovered, _, cx| {
                            hover.update(cx, |s, cx| {
                                if *hovered {
                                    s.pause_toast();
                                } else {
                                    s.resume_toast(cx);
                                }
                            });
                        })
                        .child(Icon::new(IconName::CircleCheck).small().text_color(c(p.ok)))
                        .child(toast.text)
                        .children(show)
                        .child(
                            Button::new("toast-dismiss")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .tooltip(t!("toast.dismiss").to_string())
                                .on_click(move |_, _, cx| {
                                    dismiss.update(cx, |s, cx| s.dismiss_toast(cx));
                                }),
                        ),
                )
                .into_any_element(),
        )
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Permalinks met while drawing are fetched once the frame is drawn,
        // and any left over at the next draw of the window.
        super::mermaid::set_palette(palette(cx));
        super::permalink::fetch_wanted(&self.state, cx);
        let state = self.state.clone();
        window.on_next_frame(move |_, cx| super::permalink::fetch_wanted(&state, cx));
        let p = palette(cx);
        let in_settings = self.settings.is_some();
        let agents_open = self.state.read(cx).settings.agent_pane;
        self.width = f32::from(window.viewport_size().width);
        let compact = is_compact(self.width, agents_open, self.pr_open);
        if compact != self.compact {
            self.compact = compact;
            if !compact {
                self.drawer = None;
            } else if matches!(self.pane_focus, PaneFocus::List | PaneFocus::Agent)
                && self.drawer != Some(self.pane_focus)
            {
                // The pane the keyboard was in left the columns: the keyboard
                // moves to a pane still shown, so one label stays marked.
                let pane = if self.pr_open {
                    PaneFocus::Pr
                } else {
                    PaneFocus::Note
                };
                self.mark_pane(pane, cx);
            }
        }
        let agents_shown = self.agents_shown(cx);
        let list_shown = if compact {
            self.drawer == Some(PaneFocus::List)
        } else {
            self.list_open
        };
        let state = self.state.read(cx);
        let title = state
            .selected
            .as_ref()
            .and_then(|k| state.prs.iter().find(|p| &p.key == k))
            .map(|pr| format!("{}  ·  {}", pr.key, pr.title));
        let title_bar = TitleBar::new()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .text_size(text::MD)
                    .child(div().text_color(c(p.fg)).child("periscope"))
                    .when_some(title, |el, title| {
                        el.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(c(p.muted))
                                .child(title),
                        )
                    }),
            )
            .child(
                Button::new("open-palette")
                    .outline()
                    .small()
                    .flex_none()
                    // A quarter of the window up to its full width, so a narrow
                    // window keeps room for the PR's title beside it.
                    .w(px(
                        (self.width / 4.).clamp(COMMAND_FIELD_MIN_WIDTH, COMMAND_FIELD_WIDTH)
                    ))
                    .icon(IconName::Search)
                    .tooltip_with_action(
                        t!("menu.palette").to_string(),
                        &ToggleCommandPalette,
                        None,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_palette(window, cx)))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_between()
                            .text_color(c(p.muted))
                            .child(
                                div()
                                    .truncate()
                                    .child(t!("root.command_placeholder").to_string()),
                            )
                            .children(Kbd::binding_for_action(&ToggleCommandPalette, None, window)),
                    ),
            )
            .child(
                // As wide as the left side, so the command field sits centered.
                h_flex().flex_1().justify_end().pr_2().gap_1().child(
                    Button::new("open-settings")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Settings)
                        .selected(in_settings)
                        .tooltip_with_action(
                            if in_settings {
                                t!("root.close_settings").to_string()
                            } else {
                                t!("root.settings").to_string()
                            },
                            &OpenSettings,
                            None,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            if this.settings.is_some() {
                                this.close_settings(window, cx);
                            } else {
                                this.open_settings(window, cx);
                            }
                        })),
                ),
            );
        let poll_status = if state.polling {
            t!("list.refreshing").to_string()
        } else if let Some(t) = state.last_polled {
            t!("list.updated", time = local_time(t)).to_string()
        } else {
            String::new()
        };
        let has_pat = state.has_pat;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let usage = [
            (t!("status.five_hour"), state.quota.five_hour),
            (t!("status.seven_day"), state.quota.seven_day),
        ]
        .into_iter()
        .filter_map(|(name, w)| Some(format!("{name} {:.0}%", w?.percent(now))))
        .collect::<Vec<_>>()
        .join("  ");
        let paused = state.auto_paused().map(|tripped| match tripped {
            Tripped::FiveHour { percent, limit } => t!(
                "status.paused_five_hour",
                percent = format!("{percent:.0}"),
                limit = limit
            ),
            Tripped::SevenDay { percent, limit } => t!(
                "status.paused_seven_day",
                percent = format!("{percent:.0}"),
                limit = limit
            ),
        });
        let hints = [
            (&SelectNext as &dyn gpui::Action, t!("status.hint_next_pr")),
            (&Rereview, t!("status.hint_review")),
            (&ShowDiff, t!("status.hint_diff")),
            (&OpenInEditor, t!("status.hint_editor")),
        ]
        .into_iter()
        .filter_map(|(action, label)| {
            panes_binding(action, window, cx).map(|kbd| kit::key_hint(p, kbd, label.to_string()))
        })
        .collect::<Vec<_>>();
        let status_bar = StatusBar::new()
            .h(px(STATUS_BAR_HEIGHT))
            .px_1()
            .border_t_1()
            .border_color(c(p.line))
            .bg(c(p.bg))
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(text::XS)
            .text_color(c(p.muted))
            .left(
                Button::new("toggle-list")
                    .ghost()
                    .xsmall()
                    .icon(IconName::PanelLeft)
                    .selected(list_shown && !in_settings)
                    .disabled(in_settings)
                    .tooltip_with_action(
                        if list_shown {
                            t!("root.hide_list").to_string()
                        } else {
                            t!("root.show_list").to_string()
                        },
                        &ToggleListPane,
                        None,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_list_pane(cx))),
            )
            .left(
                Button::new("toggle-pr")
                    .ghost()
                    .xsmall()
                    .icon(crate::icons::IconName::FileDiff)
                    .selected(self.pr_open && !in_settings)
                    .disabled(in_settings)
                    .tooltip_with_action(
                        if self.pr_open {
                            t!("root.hide_pr").to_string()
                        } else {
                            t!("root.show_pr").to_string()
                        },
                        &ToggleRightPane,
                        None,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_pr_pane();
                        cx.notify();
                    })),
            )
            .left(
                h_flex()
                    .id("poll-status")
                    .debug_selector(|| "poll-status".into())
                    .gap_1()
                    .child(
                        Button::new("refresh-list")
                            .ghost()
                            .xsmall()
                            .icon(IconName::RefreshCw)
                            .loading(state.polling)
                            .disabled(!has_pat)
                            .tooltip_with_action(t!("menu.refresh").to_string(), &RefreshList, None)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, cx| s.refresh(cx))
                            })),
                    )
                    .child(poll_status),
            )
            .when_some(paused, |bar, paused| {
                bar.right(
                    div()
                        .debug_selector(|| "usage-paused".into())
                        .text_color(c(p.severity[1].0))
                        .child(paused.to_string()),
                )
            })
            .when(!usage.is_empty(), |bar| {
                bar.right(
                    div()
                        .debug_selector(|| "usage".into())
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(usage),
                )
            })
            .when(!in_settings && !hints.is_empty(), |bar| {
                bar.right(
                    h_flex()
                        .debug_selector(|| "key-hints".into())
                        .gap_3()
                        .pr_2()
                        .children(hints),
                )
            })
            .right(
                Button::new("toggle-zoom")
                    .ghost()
                    .xsmall()
                    .icon(if self.zoomed.is_some() {
                        IconName::Minimize
                    } else {
                        IconName::Maximize
                    })
                    .selected(self.zoomed.is_some() && !in_settings)
                    .disabled(in_settings)
                    .tooltip_with_action(
                        if self.zoomed.is_some() {
                            t!("root.unzoom").to_string()
                        } else {
                            t!("root.zoom").to_string()
                        },
                        &ToggleZoom,
                        None,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_zoom(cx))),
            )
            .right(
                Button::new("toggle-agents")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Bot)
                    .selected(agents_shown && !in_settings)
                    .disabled(in_settings)
                    .tooltip_with_action(
                        if agents_shown {
                            t!("root.hide_agents").to_string()
                        } else {
                            t!("root.show_agents").to_string()
                        },
                        &ToggleAgentPane,
                        None,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_agent_pane(cx))),
            );
        let floating = |pane: PaneFocus| {
            self.zoomed == Some(pane) || (self.compact && self.drawer == Some(pane))
        };
        let column = |this: &Self, pane: PaneFocus, cx: &mut Context<Self>| {
            if floating(pane) {
                div().size_full().into_any_element()
            } else {
                this.pane_view(pane, cx)
            }
        };
        let list_column = column(self, PaneFocus::List, cx);
        let agents_column = column(self, PaneFocus::Agent, cx);
        let note_column = column(self, PaneFocus::Note, cx);
        let pr_column = column(self, PaneFocus::Pr, cx);
        let drawer = self
            .drawer
            .filter(|d| self.compact && self.zoomed != Some(*d))
            .map(|d| {
                // The PR list slides in from the left edge and the agent
                // conversations from the right, each at its column's side.
                let (width, right) = match d {
                    PaneFocus::Agent => (PANE_WIDTHS[AGENT_PANE], true),
                    _ => (PANE_WIDTHS[LIST_PANE], false),
                };
                div()
                    .id("drawer")
                    .debug_selector(|| "drawer".into())
                    .occlude()
                    .absolute()
                    .top_0()
                    .when(right, |el| el.right_0())
                    .when(!right, |el| el.left_0())
                    .h_full()
                    .w(px(width))
                    .bg(c(p.bg))
                    // A shadow alone vanishes in dark themes: the open edge
                    // also gets a hairline, as Zed's docks do.
                    .border_color(c(p.line))
                    .when(right, |el| el.border_l_1())
                    .when(!right, |el| el.border_r_1())
                    .shadow_lg()
                    .on_mouse_down_out(cx.listener(|this, e: &MouseDownEvent, window, cx| {
                        // A click in the status bar leaves it to the bar's
                        // buttons, which toggle the drawers themselves.
                        let bar = window.viewport_size().height - px(STATUS_BAR_HEIGHT);
                        if e.position.y < bar && this.drawer.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .child(self.pane_view(d, cx))
            });
        let zoomed = self.zoomed.map(|z| {
            div()
                .id("zoomed")
                .debug_selector(|| "zoomed".into())
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(c(p.bg))
                .child(self.pane_view(z, cx))
        });
        let body = div()
            .relative()
            .size_full()
            .child(
                h_resizable("panes")
                    .with_state(&self.panes)
                    .child(
                        resizable_panel()
                            .visible(self.list_open && !self.compact)
                            .size(px(PANE_WIDTHS[LIST_PANE]))
                            .size_range(px(240.)..px(480.))
                            .child(list_column),
                    )
                    .child(
                        resizable_panel()
                            .visible(self.pr_open)
                            .size(px(PANE_WIDTHS[PR_PANE]))
                            .child(pr_column),
                    )
                    .child(
                        resizable_panel()
                            .size(px(PANE_WIDTHS[NOTE_PANE]))
                            .child(note_column),
                    )
                    .child(
                        resizable_panel()
                            .visible(agents_open && !self.compact)
                            .size(px(PANE_WIDTHS[AGENT_PANE]))
                            .child(agents_column),
                    ),
            )
            .child(divider_reset(self.panes.clone()))
            .children(drawer)
            .children(zoomed);
        v_flex()
            .key_context("Panes")
            .track_focus(&self.focus)
            .size_full()
            .bg(c(p.bg))
            .text_color(c(p.fg))
            .on_action(
                cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &CloseSettings, window, cx| this.close_settings(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleRightPane, _, cx| {
                this.toggle_pr_pane();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleAgentPane, _, cx| this.toggle_agent_pane(cx)))
            .on_action(cx.listener(|this, _: &ToggleListPane, _, cx| this.toggle_list_pane(cx)))
            .on_action(cx.listener(|this, _: &ToggleZoom, _, cx| this.toggle_zoom(cx)))
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.select_next(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.select_next(1, cx)))
            .on_action(cx.listener(|this, _: &FocusListPane, window, cx| {
                this.focus_pane(PaneFocus::List, window, cx)
            }))
            .on_action(cx.listener(|this, _: &FocusAgentPane, window, cx| {
                this.focus_pane(PaneFocus::Agent, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &FocusQuestion, window, cx| this.focus_question(window, cx)),
            )
            .on_action(cx.listener(|this, _: &FocusNotePane, window, cx| {
                this.focus_pane(PaneFocus::Note, window, cx)
            }))
            .on_action(cx.listener(|this, _: &FocusPrPane, window, cx| {
                this.focus_pane(PaneFocus::Pr, window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenPoint, window, cx| this.open_point(window, cx)))
            .on_action(
                cx.listener(|this, _: &OpenPointInEditor, _, cx| this.open_point_in_editor(cx)),
            )
            .on_action(
                cx.listener(|this, _: &CommentOnPoint, window, cx| {
                    this.comment_on_point(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &SelectPrevPr, _, cx| this.select_relative(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNextPr, _, cx| this.select_relative(1, cx)))
            .on_action(cx.listener(|this, _: &RefreshList, _, cx| {
                this.state.update(cx, |s, cx| s.refresh(cx))
            }))
            .on_action(cx.listener(|this, _: &AddReviewComment, _, cx| {
                this.pr_pane.update(cx, |p, cx| p.save_draft(cx))
            }))
            .on_action(cx.listener(|this, _: &AddSingleComment, _, cx| {
                this.pr_pane.update(cx, |p, cx| p.post_comment(cx))
            }))
            .on_action(cx.listener(|this, _: &InsertSuggestion, window, cx| {
                this.pr_pane
                    .update(cx, |p, cx| p.insert_suggestion(window, cx))
            }))
            .on_action(cx.listener(|this, _: &ToggleDraftPreview, window, cx| {
                this.pr_pane
                    .update(cx, |p, cx| p.toggle_preview(window, cx))
            }))
            .on_action(
                cx.listener(|this, _: &QuoteReviewPoint, window, cx| this.quote_point(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &AddSelectionToConversation, window, cx| {
                    this.add_selection(window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &FindInPane, window, cx| this.find(FindOp::Open, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &FindNext, window, cx| this.find(FindOp::Next, window, cx)),
            )
            .on_action(cx.listener(|this, _: &FindPrevious, window, cx| {
                this.find(FindOp::Previous, window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenLineInEditor, _, cx| {
                this.pr_pane.update(cx, |p, cx| p.open_line(cx));
            }))
            .on_action(cx.listener(|this, _: &PreviewMarkdown, _, cx| {
                this.pr_pane
                    .update(cx, |p, cx| p.toggle_markdown_preview(cx));
            }))
            .on_action(cx.listener(|this, _: &OpenInEditor, _, cx| {
                if let Some(key) = this.state.read(cx).selected.clone() {
                    this.state.update(cx, |s, cx| s.open_in_editor(&key, cx));
                }
            }))
            .on_action(
                cx.listener(|this, _: &GroupByTopic, _, cx| {
                    this.set_grouping(PrGrouping::Topic, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &GroupByRepository, _, cx| {
                this.set_grouping(PrGrouping::Repository, cx)
            }))
            .on_action(cx.listener(|this, _: &GroupByCreatedOldest, _, cx| {
                this.set_grouping(PrGrouping::CreatedOldest, cx)
            }))
            .on_action(cx.listener(|this, _: &GroupByCreatedNewest, _, cx| {
                this.set_grouping(PrGrouping::CreatedNewest, cx)
            }))
            .on_action(
                cx.listener(|this, RevealLines(target): &RevealLines, _, cx| {
                    this.pr_open = true;
                    this.pr_pane.update(cx, |p, cx| p.reveal(target, cx));
                    cx.notify();
                }),
            )
            .on_action(cx.listener(|this, _: &RefreshPr, _, cx| {
                if let Some(key) = this.state.read(cx).selected.clone() {
                    this.state.update(cx, |s, cx| s.refresh_pr(key, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &Rereview, _, cx| {
                if let Some(key) = this.state.read(cx).selected.clone() {
                    this.state.update(cx, |s, cx| s.rereview(&key, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &ShowDescription, _, cx| {
                this.pr_pane
                    .update(cx, |p, cx| p.set_tab(PrTab::Description, cx))
            }))
            .on_action(cx.listener(|this, _: &ShowDiff, _, cx| {
                this.pr_pane.update(cx, |p, cx| p.set_tab(PrTab::Diff, cx))
            }))
            .on_action(cx.listener(|this, _: &ShowComments, _, cx| {
                this.pr_pane
                    .update(cx, |p, cx| p.set_tab(PrTab::Comments, cx))
            }))
            .on_action(cx.listener(|this, _: &ShowCommits, _, cx| {
                this.pr_pane
                    .update(cx, |p, cx| p.set_tab(PrTab::Commits, cx))
            }))
            .on_action(cx.listener(|this, _: &ShowArtifacts, _, cx| {
                this.pr_pane
                    .update(cx, |p, cx| p.set_tab(PrTab::Artifacts, cx))
            }))
            .on_action(cx.listener(|this, d: &ViewDiagram, window, cx| {
                this.view_diagram(&d.lang, &d.source, window, cx)
            }))
            .on_action(cx.listener(|this, OpenCommit(commit): &OpenCommit, _, cx| {
                this.pr_open = true;
                this.pr_pane
                    .update(cx, |p, cx| p.open_commit(commit.clone(), cx));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PrevStep, _, cx| {
                this.note.update(cx, |n, cx| n.step_by(-1, cx))
            }))
            .on_action(cx.listener(|this, _: &NextStep, _, cx| {
                this.note.update(cx, |n, cx| n.step_by(1, cx))
            }))
            .on_action(cx.listener(|this, _: &ToggleCommandPalette, window, cx| {
                this.toggle_palette(window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenOnGitHub, _, cx| {
                if let Some(key) = &this.state.read(cx).selected {
                    cx.open_url(&key.html_url());
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleReviewForm, window, cx| {
                this.pr_pane
                    .update(cx, |p, cx| p.toggle_review_form(window, cx))
            }))
            .on_action(cx.listener(|this, _: &SubmitReviewComment, window, cx| {
                this.pr_pane.update(cx, |p, cx| {
                    p.submit_review(ReviewEvent::Comment, window, cx)
                })
            }))
            .on_action(cx.listener(|this, _: &ApproveReview, window, cx| {
                this.pr_pane.update(cx, |p, cx| {
                    p.submit_review(ReviewEvent::Approve, window, cx)
                })
            }))
            .on_action(cx.listener(|this, _: &RequestChanges, window, cx| {
                this.pr_pane.update(cx, |p, cx| {
                    p.submit_review(ReviewEvent::RequestChanges, window, cx)
                })
            }))
            .on_action(cx.listener(
                |this, SubmitReviewFromMenu(event): &SubmitReviewFromMenu, window, cx| {
                    let event = *event;
                    this.pr_pane
                        .update(cx, |p, cx| p.submit_review(event, window, cx))
                },
            ))
            .on_action(cx.listener(|this, _: &DiscardDraft, window, cx| {
                this.pr_pane.update(cx, |p, cx| p.discard_editor(cx));
                focus_panes(window, cx);
            }))
            .on_action(
                cx.listener(|this, _: &ToggleHideWhitespace, _, cx| {
                    this.toggle_hide_whitespace(cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ToggleFileTree, _, cx| {
                this.pr_pane.update(cx, |p, cx| p.toggle_files(cx))
            }))
            .on_action(cx.listener(|this, _: &ToggleChecks, _, cx| {
                this.pr_pane.update(cx, |p, cx| p.toggle_checks(cx))
            }))
            .on_action(|_: &Minimize, window, _| window.minimize_window())
            .on_action(|_: &Zoom, window, _| window.zoom_window())
            .child(title_bar)
            .child(div().flex_1().min_h_0().child(body))
            .child(status_bar)
            .when_some(self.toast_view(cx), |el, toast| el.child(toast))
            .when_some(self.settings.clone(), |el, settings| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(super::kit::scrim())
                        .id("settings-backdrop")
                        .occlude()
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(|this, _, window, cx| this.close_settings(window, cx)),
                        )
                        .child(
                            kit::modal(p)
                                .id("settings-floating")
                                .debug_selector(|| "settings-floating".into())
                                .key_context("Settings")
                                .w(px(SETTINGS_WIDTH))
                                .max_w(relative(0.92))
                                .h(relative(0.85))
                                .child(settings),
                        ),
                )
            })
            .when_some(self.diagram.clone(), |el, (viewer, _)| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(super::kit::scrim())
                        .id("diagram-backdrop")
                        .occlude()
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(|this, _, window, cx| this.close_diagram(window, cx)),
                        )
                        .child(
                            kit::modal(p)
                                .id("diagram-floating")
                                .debug_selector(|| "diagram-floating".into())
                                .w(relative(0.92))
                                .h(relative(0.9))
                                .child(viewer),
                        ),
                )
            })
            .when_some(self.palette.clone(), |el, palette| {
                el.child(
                    div()
                        .absolute()
                        .top(px(48.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .occlude()
                                .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                                    if this.palette.is_some() {
                                        this.toggle_palette(window, cx)
                                    }
                                }))
                                .child(palette),
                        ),
                )
            })
    }
}
