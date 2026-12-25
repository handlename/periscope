//! UI tests (plan ch.6): AppState built from fixture notes, with no poll task.

use std::collections::HashMap;
use std::ffi::OsString;

use gpui::{
    AppContext, Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, point, px,
    size,
};
use gpui_component::Root;
use gpui_component::diff::{DiffLinePosition, DiffLineRange, DiffSide};
use periscope_core::commit_links::CommitRef;
use periscope_core::diff::Side;
use periscope_core::note::{ReviewNote, Severity, parse_note};
use periscope_core::pr::{PrKey, PrSummary};
use periscope_core::prompt::{CommitInfo, FileChange, PrMeta};
use periscope_core::record::PrRecord;
use periscope_core::settings::{PrGrouping, Settings};

use crate::app_state::{
    AppState, PrBody, ReplyTarget, ReviewDisplay, SubmitState, ThreadsBody, UnsentTarget,
};
use crate::claude::ClaudeCodeRunner;
use crate::env::Tools;
use crate::git::Git;
use crate::github::{Artifact, ArtifactKind, GitHubClient, Reaction, ReactionTarget, ReviewEvent};
use crate::poller::Jobs;
use crate::store::Store;
use crate::ui::pr_pane::{PrPane, PrTab};
use crate::ui::question::{LogOwner, QuestionStatus, question_status};
use crate::ui::root::{
    ApproveReview, GroupByCreatedNewest, GroupByCreatedOldest, GroupByRepository, OpenCommit,
    RefreshList, RefreshPr, RequestChanges, RootView, ShowArtifacts, ShowComments, ShowCommits,
    ShowDiff, ToggleChecks, ToggleReviewForm,
};

const FIRST_COMMIT: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
const SECOND_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

const NOTE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../periscope-core/fixtures/review_note.json"
));

fn note(group: &str, only: Option<Severity>) -> ReviewNote {
    let mut note = parse_note(&serde_json::from_str(NOTE).unwrap()).unwrap();
    note.group = group.into();
    if let Some(s) = only {
        note.review_points.retain(|r| r.severity == s);
    }
    note
}

fn key(n: u64) -> PrKey {
    PrKey::new("acme", "app", n)
}

/// A store directory of its own: tests run in parallel and save settings and
/// records. Kept after the test, like the files a real run leaves.
fn test_dir() -> std::path::PathBuf {
    tempfile::tempdir().unwrap().keep()
}

/// `s` with src/config.rs in PR 1's diff, lines 28 to 48 (the review
/// points of the sample note at 30, 42 and 44), so that they can be
/// commented on.
fn with_config_in_diff(mut s: AppState) -> AppState {
    if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
        let mut f = files[0].clone();
        f.filename = "src/config.rs".into();
        let lines: String = (28..=48).map(|n| format!(" line {n}\n")).collect();
        f.patch = Some(format!("@@ -28,21 +28,21 @@\n{lines}"));
        files.push(f);
    }
    s
}

fn state() -> AppState {
    let mut records = HashMap::new();
    let mut prs = Vec::new();
    for (n, group, only) in [
        (1, "Performance", None),
        (2, "Docs", Some(Severity::Should)),
    ] {
        records.insert(
            key(n),
            PrRecord {
                note: Some(note(group, only)),
                reviewed_head_sha: Some(format!("{n:040}")),
                attempted_head_sha: Some(format!("{n:040}")),
                ..Default::default()
            },
        );
        prs.push(PrSummary {
            key: key(n),
            head_sha: format!("{n:040}"),
            title: format!("PR number {n}"),
            author: "octocat".into(),
            updated_at: "2026-12-08T00:00:00Z".into(),
            created_at: String::new(),
            reviewers: vec![],
            ci: None,
            is_draft: false,
            base_ref: String::new(),
            head_ref: String::new(),
            cross_repo: false,
        });
    }
    let tools = Tools {
        claude: None,
        git: None,
        path: OsString::new(),
    };
    let mut state = AppState::new(
        Settings::default(),
        records,
        Store::new(test_dir()),
        tools,
        None,
    );
    for pr in &prs {
        state.bodies.insert(
            pr.key.clone(),
            PrBody::Loaded {
                meta: Box::new(PrMeta {
                    key: pr.key.clone(),
                    title: pr.title.clone(),
                    body: format!("Body of {}", pr.title),
                    author: pr.author.clone(),
                    base_ref: "main".into(),
                    head_sha: pr.head_sha.clone(),
                }),
                files: vec![FileChange {
                    filename: "src/lib.rs".into(),
                    status: "modified".into(),
                    additions: 1,
                    deletions: 1,
                    patch: Some("@@ -1 +1 @@\n-old\n+new".into()),
                }],
                generated: std::collections::HashSet::new(),
                commits: Ok(vec![
                    CommitInfo {
                        sha: FIRST_COMMIT.into(),
                        message: "Add the cache\n\nKeeps the parsed config.".into(),
                        author: "octocat".into(),
                        date: "2026-12-01T00:00:00Z".into(),
                    },
                    CommitInfo {
                        sha: SECOND_COMMIT.into(),
                        message: "Use the cache".into(),
                        author: "hubot".into(),
                        date: "2026-12-02T00:00:00Z".into(),
                    },
                ]),
                artifacts: Ok(vec![
                    Artifact {
                        number: 2,
                        name: "Test report".into(),
                        kind: ArtifactKind::Markdown,
                        body: "All 12 tests passed.".into(),
                        commit: Some(pr.head_sha.clone()),
                        author: "ci-bot".into(),
                        updated_at: "2026-12-02T00:00:00Z".into(),
                    },
                    Artifact {
                        number: 1,
                        name: "Walkthrough".into(),
                        kind: ArtifactKind::Html,
                        body: "<h1>Walkthrough</h1>".into(),
                        commit: Some(FIRST_COMMIT.into()),
                        author: "octocat".into(),
                        updated_at: "2026-12-01T00:00:00Z".into(),
                    },
                ]),
            },
        );
    }
    state.prs = prs;
    state
}

fn setup(cx: &mut TestAppContext) -> (Entity<RootView>, &mut VisualTestContext) {
    setup_with(cx, state())
}

fn setup_with(
    cx: &mut TestAppContext,
    app_state: AppState,
) -> (Entity<RootView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::ui::root::bind_keys(None, cx);
    });
    let app_state = cx.new(|_| app_state);
    let (root, vcx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| RootView::new(app_state, window, cx));
        Root::new(view, window, cx)
    });
    vcx.simulate_resize(size(px(1800.), px(900.)));
    let view = vcx.update(|_, cx| root.read(cx).view().clone().downcast::<RootView>().unwrap());
    vcx.update(|window, cx| window.draw(cx).clear(cx));
    vcx.run_until_parked();
    (view, vcx)
}

fn bounds(cx: &mut VisualTestContext, selector: String) -> Option<Bounds<Pixels>> {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds(Box::leak(selector.into_boxed_str()))
}

#[gpui::test]
fn the_panes_render_from_the_pr_list_to_the_agent_conversations(cx: &mut TestAppContext) {
    let (_, cx) = setup(cx);
    let order: Vec<_> = ["pane-list", "pane-pr", "pane-note", "pane-agents"]
        .into_iter()
        .map(|pane| bounds(cx, pane.into()).unwrap_or_else(|| panic!("{pane} is missing")))
        .collect();
    for pair in order.windows(2) {
        assert!(pair[0].right() <= pair[1].left(), "left to right");
    }
}

#[gpui::test]
fn settings_float_above_the_panes(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    cx.update(|window, cx| root.update(cx, |r, cx| r.open_settings(window, cx)));
    let panel = bounds(cx, "settings-floating".into()).expect("floating settings");
    assert!(bounds(cx, "settings-view".into()).is_some());
    assert!(
        bounds(cx, "pane-note".into()).is_some(),
        "panes stay behind"
    );
    let window = bounds(cx, "pane-list".into()).unwrap();
    assert!(panel.left() > window.left());

    cx.simulate_click(panel.center(), Modifiers::default());
    assert!(
        bounds(cx, "settings-floating".into()).is_some(),
        "a click inside keeps it"
    );
    cx.simulate_click(
        point(window.left() + px(5.), window.top() + px(5.)),
        Modifiers::default(),
    );
    assert!(
        bounds(cx, "settings-floating".into()).is_none(),
        "a click outside closes it"
    );
}

#[gpui::test]
fn the_knowledge_profile_is_turned_off_without_touching_it(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    cx.simulate_resize(size(px(1800.), px(2000.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.read(cx).store.save_knowledge("- Knows Rust").unwrap());
    cx.update(|window, cx| root.update(cx, |r, cx| r.open_settings(window, cx)));
    let open = bounds(cx, "settings-floating".into()).unwrap();
    let claude = bounds(cx, "settings-cat-claude".into()).expect("Claude category");
    cx.simulate_click(claude.center(), Modifiers::default());
    let toggle = bounds(cx, "knowledge-profile".into()).expect("knowledge toggle");
    assert!(open.contains(&toggle.center()));
    cx.simulate_click(toggle.center(), Modifiers::default());
    cx.run_until_parked();
    let store = cx.update(|_, cx| state.read(cx).store.clone());
    assert!(!store.load_settings().unwrap().knowledge_profile);
    assert_eq!(store.load_knowledge().unwrap(), "- Knows Rust");
}

#[gpui::test]
fn models_are_picked_from_a_menu_and_saved(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    cx.simulate_resize(size(px(1800.), px(2000.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|window, cx| root.update(cx, |r, cx| r.open_settings(window, cx)));
    let open = bounds(cx, "settings-floating".into()).unwrap();
    let claude = bounds(cx, "settings-cat-claude".into()).expect("Claude category");
    cx.simulate_click(claude.center(), Modifiers::default());
    let menu = bounds(cx, "review-model-menu".into()).expect("model menu button");
    assert!(open.contains(&menu.center()));
    cx.simulate_click(menu.center(), Modifiers::default());
    cx.run_until_parked();
    let sonnet = bounds(cx, "model-choice-review-model-sonnet".into()).expect("menu item");
    cx.simulate_click(sonnet.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "settings-floating".into()).is_some());
    let saved = cx.update(|_, cx| state.read(cx).store.load_settings().unwrap());
    assert_eq!(saved.review_model.as_deref(), Some("sonnet"));
    assert_eq!(saved.ask_model, None);
}

#[gpui::test]
fn a_review_point_opens_the_diff_at_its_lines(cx: &mut TestAppContext) {
    let mut s = state();
    let note = s.records.get_mut(&key(1)).unwrap().note.as_mut().unwrap();
    for r in &mut note.review_points {
        r.location = "src/lib.rs:1".into();
    }
    note.review_points[0].location = "the overall design".into();
    note.review_points[0].code = None;
    let (root, cx) = setup_with(cx, s);
    cx.simulate_resize(size(px(1800.), px(2400.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(
        bounds(cx, "point-open-0".into()).is_none(),
        "no place, no link"
    );

    let link = bounds(cx, "point-open-1".into()).expect("link to the diff");
    cx.simulate_click(link.center(), Modifiers::default());
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let (tab, highlight) = cx.update(|_, cx| {
        let p = pane.read(cx);
        (p.tab, p.highlight.clone())
    });
    assert_eq!(tab, PrTab::Diff);
    let (k, range) = highlight.expect("marked lines");
    assert_eq!(k, key(1));
    assert_eq!(range.path().as_ref(), "src/lib.rs");
    assert_eq!((range.start(), range.end()), (1, 1));
    assert_eq!(range.side(), DiffSide::Modified);
    assert!(bounds(cx, "pr-diff".into()).is_some());
}

#[gpui::test]
fn a_call_tree_function_opens_the_diff(cx: &mut TestAppContext) {
    let mut s = state();
    let note = s.records.get_mut(&key(1)).unwrap().note.as_mut().unwrap();
    note.call_tree[1].location = Some("src/lib.rs:1".into());
    let (root, cx) = setup_with(cx, s);
    cx.simulate_resize(size(px(1800.), px(2400.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(
        bounds(cx, "call-open-h".into()).is_none(),
        "a file outside the diff has no link to it"
    );
    assert!(
        bounds(cx, "call-not-in-diff-h".into()).is_some(),
        "and is marked"
    );
    assert!(bounds(cx, "call-not-in-diff-c".into()).is_none());

    let link = bounds(cx, "call-open-c".into()).expect("link to the diff");
    cx.simulate_click(link.center(), Modifiers::default());
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let (tab, highlight) = cx.update(|_, cx| {
        let p = pane.read(cx);
        (p.tab, p.highlight.clone())
    });
    assert_eq!(tab, PrTab::Diff);
    let (_, range) = highlight.expect("marked lines");
    assert_eq!(range.path().as_ref(), "src/lib.rs");
    assert_eq!((range.start(), range.end()), (1, 1));
}

#[gpui::test]
fn a_call_tree_function_outside_the_diff_opens_in_the_editor(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("args");
    let editor = dir.path().join("fake-editor");
    std::fs::write(
        &editor,
        format!("#!/bin/sh\necho \"$@\" > '{}'\n", out.display()),
    )
    .unwrap();
    std::fs::set_permissions(&editor, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut s = state();
    s.settings.editor = format!("{} {{file}}:{{line}}", editor.display());
    let worktree = s.store.worktree_path(&key(1));
    std::fs::create_dir_all(&worktree).unwrap();
    let (root, cx) = setup_with(cx, s);
    cx.simulate_resize(size(px(1800.), px(2400.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    // src/handler.rs is not in the PR's diff; the worktree still has it.
    let button = bounds(cx, "call-editor-h".into()).expect("open in editor");
    cx.simulate_click(button.center(), Modifiers::default());
    cx.run_until_parked();
    for _ in 0..100 {
        if std::fs::read_to_string(&out).is_ok_and(|a| a.ends_with('\n')) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let args = std::fs::read_to_string(&out).expect("the editor ran");
    assert_eq!(
        args.trim(),
        format!("{}:12", worktree.join("src/handler.rs").display())
    );
}

#[gpui::test]
fn a_diff_line_opens_in_the_editor(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("args");
    let editor = dir.path().join("fake-editor");
    std::fs::write(
        &editor,
        format!("#!/bin/sh\necho \"$@\" > '{}'\n", out.display()),
    )
    .unwrap();
    std::fs::set_permissions(&editor, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut s = state();
    s.settings.editor = format!("{} {{file}}:{{line}}", editor.display());
    let worktree = s.store.worktree_path(&key(1));
    std::fs::create_dir_all(&worktree).unwrap();
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    // The pointer goes down the diff until it is on the removed line.
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let diff = bounds(cx, "pr-diff".into()).unwrap();
    let removed = DiffLinePosition::new("src/lib.rs", DiffSide::Original, 1);
    let mut y = diff.top();
    while y < diff.bottom() {
        cx.simulate_mouse_move(point(diff.center().x, y), None, Modifiers::default());
        cx.run_until_parked();
        let on = cx.update(|_, cx| pane.read(cx).hovered.clone());
        if on.is_some_and(|(_, at)| at == removed) {
            break;
        }
        y += px(2.);
    }
    let button = bounds(cx, "diff-open-line-Original-1-src/lib.rs".into())
        .expect("open button in the line's row");
    // The pointer came onto the row at its top edge, at most 2px in.
    assert!(
        button.top() >= y - px(2.) && button.top() - y < px(8.),
        "in the row: {button:?} at {y:?}"
    );
    let file = bounds(cx, "file-src/lib.rs".into()).expect("the file list");
    assert!(
        button.right() < file.left() && diff.contains(&button.center()),
        "in the diff, clear of the file list"
    );
    cx.simulate_mouse_move(button.center(), None, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_click(button.center(), Modifiers::default());
    cx.run_until_parked();
    // The editor runs detached; PATH is empty in tests, so the script only
    // uses the shell's builtins.
    for _ in 0..100 {
        if std::fs::read_to_string(&out).is_ok_and(|a| a.ends_with('\n')) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let args = std::fs::read_to_string(&out).expect("the editor ran");
    assert_eq!(
        args.trim(),
        format!("{}:1", worktree.join("src/lib.rs").display())
    );
    let error = cx.update(|_, cx| state.read(cx).editor_error.clone());
    assert_eq!(error, None);
}

#[gpui::test]
fn select_pr_switches_panes(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let row = bounds(cx, format!("pr-row-{}", key(2).file_stem())).expect("row of PR 2");
    cx.simulate_click(row.center(), Modifiers::default());
    cx.run_until_parked();

    let selected = cx.update(|_, cx| root.read(cx).state.read(cx).selected.clone());
    assert_eq!(selected, Some(key(2)));
    assert!(bounds(cx, format!("note-{}", key(2).file_stem())).is_some());
    assert!(bounds(cx, format!("pr-title-{}", key(2).file_stem())).is_some());
    assert!(bounds(cx, format!("note-{}", key(1).file_stem())).is_none());
}

#[gpui::test]
fn another_pr_starts_on_its_description(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, pane) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.pr_pane.clone())
    });
    let click = |cx: &mut VisualTestContext, n| {
        let row = bounds(cx, format!("pr-row-{}", key(n).file_stem())).expect("row");
        cx.simulate_click(row.center(), Modifiers::default());
        cx.run_until_parked();
    };
    let tab = |cx: &mut VisualTestContext| cx.update(|_, cx| pane.read(cx).tab);
    click(cx, 1);
    for other in [
        PrTab::Diff,
        PrTab::Comments,
        PrTab::Commits,
        PrTab::Artifacts,
    ] {
        cx.update(|_, cx| pane.update(cx, |p, cx| p.set_tab(other, cx)));
        cx.run_until_parked();
        // Neither other changes of the state nor the same PR change the tab.
        cx.update(|_, cx| state.update(cx, |_, cx| cx.notify()));
        click(cx, 1);
        assert_eq!(tab(cx), other);
        click(cx, 2);
        assert_eq!(tab(cx), PrTab::Description);
        // Going back does not bring the PR's old tab back either.
        click(cx, 1);
        assert_eq!(tab(cx), PrTab::Description);
    }
}

#[gpui::test]
fn a_tab_opened_along_with_another_pr_is_kept(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, pane) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.pr_pane.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(2), cx)));
    cx.run_until_parked();
    cx.update(|_, cx| state.update(cx, |s, cx| s.show_toast("Sent".into(), Some(key(1)), cx)));
    cx.run_until_parked();
    let show = bounds(cx, "toast-show".into()).expect("show comments");
    cx.simulate_click(show.center(), Modifiers::default());
    cx.run_until_parked();
    let selected = cx.update(|_, cx| state.read(cx).selected.clone());
    assert_eq!(selected, Some(key(1)));
    assert_eq!(cx.update(|_, cx| pane.read(cx).tab), PrTab::Comments);
}

#[gpui::test]
fn the_facts_are_in_the_pr_pane_header(cx: &mut TestAppContext) {
    let (_root, cx) = setup(cx);
    let row = bounds(cx, format!("pr-row-{}", key(1).file_stem())).expect("row of PR 1");
    cx.simulate_click(row.center(), Modifiers::default());
    cx.run_until_parked();
    let pr = bounds(cx, "pr-pane".into()).expect("the PR pane");
    let note = bounds(cx, "note-pane".into()).expect("the note pane");
    for id in ["pr-meta", "pr-facts", "fact-files", "fact-effort"] {
        let b = bounds(cx, id.into()).unwrap_or_else(|| panic!("{id} is shown"));
        assert!(pr.contains(&b.center()), "{id} is in the PR pane");
        assert!(!note.contains(&b.center()), "{id} is not in the note pane");
    }
    let title = bounds(cx, format!("pr-title-{}", key(1).file_stem())).unwrap();
    let facts = bounds(cx, "pr-facts".into()).unwrap();
    assert!(
        title.bottom() <= facts.top(),
        "the facts sit under the title"
    );
}

#[gpui::test]
fn details_in_a_description_start_folded_and_open_on_click(cx: &mut TestAppContext) {
    let mut s = state();
    if let Some(PrBody::Loaded { meta, .. }) = s.bodies.get_mut(&key(1)) {
        meta.body = "Intro\n\n<details>\n<summary>Logs</summary>\n\nlong log\n</details>\n\n<details open><summary>Shown</summary>kept open</details>".into();
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let id = format!("md-{}", key(1).file_stem());
    let row = bounds(cx, format!("details-{id}-1")).expect("summary row");
    assert!(
        bounds(cx, format!("details-body-{id}-1")).is_none(),
        "folded"
    );
    assert!(
        bounds(cx, format!("details-body-{id}-2")).is_some(),
        "open attribute"
    );

    cx.simulate_click(row.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(
        bounds(cx, format!("details-body-{id}-1")).is_some(),
        "opened"
    );

    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    cx.dispatch_action(crate::ui::root::ShowDescription);
    cx.run_until_parked();
    assert!(
        bounds(cx, format!("details-body-{id}-1")).is_some(),
        "still open"
    );
}

#[gpui::test]
fn tab_switch_description_diff(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "pr-description".into()).is_some());

    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let tab = cx.update(|_, cx| root.read(cx).pr_pane.read(cx).tab);
    assert_eq!(tab, PrTab::Diff);
    assert!(bounds(cx, "pr-diff".into()).is_some());
    assert!(bounds(cx, "pr-description".into()).is_none());
}

#[gpui::test]
fn a_severity_in_the_heading_toggles_its_points(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    // Tall enough that the heading below the call tree and diagram is on screen.
    cx.simulate_resize(size(px(1800.), px(2000.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let heading = bounds(cx, "points-heading".into()).expect("heading");
    let should = bounds(cx, "filter-should".into()).expect("should filter");
    assert!(
        (should.center().y - heading.center().y).abs() < px(12.),
        "the filter sits in the heading's line"
    );
    cx.simulate_click(should.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "point-should".into()).is_none());
    let should = bounds(cx, "filter-should".into()).unwrap();
    cx.simulate_click(should.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "point-should".into()).is_some());
}

#[gpui::test]
fn severity_filter(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, note) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.note.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "point-should".into()).is_some());

    cx.update(|_, cx| {
        note.update(cx, |n, cx| {
            for s in [Severity::Should, Severity::Question, Severity::Nit] {
                n.set_shown(s, false, cx);
            }
        })
    });
    cx.run_until_parked();
    let shown: Vec<Severity> = cx.update(|_, cx| {
        let record = &state.read(cx).records[&key(1)];
        note.read(cx)
            .visible_points(record.note.as_ref().unwrap())
            .iter()
            .map(|p| p.severity)
            .collect()
    });
    assert_eq!(shown, [Severity::Must]);
    assert!(bounds(cx, "point-must".into()).is_some());
    assert!(bounds(cx, "point-should".into()).is_none());
}

/// The fixture state with a GitHub client pointed at `url`. Nothing is queued,
/// so the runner and git are never called.
fn state_with_github(url: String) -> AppState {
    let mut s = state();
    let dir = test_dir();
    let jobs = Jobs {
        github: GitHubClient::new(url, "t"),
        git: Git::new("git", OsString::new()),
        runner: std::sync::Arc::new(ClaudeCodeRunner::new(None, OsString::new())),
        store: Store::new(dir.clone()),
    };
    let mut fresh = AppState::new(
        s.settings.clone(),
        std::mem::take(&mut s.records),
        Store::new(dir),
        s.tools.clone(),
        Some(jobs),
    );
    fresh.prs = s.prs;
    fresh.bodies = s.bodies;
    fresh
}

fn write_draft(root: &Entity<RootView>, cx: &mut VisualTestContext, line: usize, body: &str) {
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.open_editor(
                &DiffLineRange::new("src/lib.rs", DiffSide::Modified, line, line),
                window,
                cx,
            );
            let input = p.editor.as_ref().unwrap().input.clone();
            input.update(cx, |s, cx| s.set_value(body.to_string(), window, cx));
        })
    });
    cx.run_until_parked();
    assert!(bounds(cx, "draft-editor".into()).is_some());
    cx.update(|_, cx| pane.update(cx, |p, cx| p.save_draft(cx)));
    cx.run_until_parked();
}

fn pr_detail_mock(server: &mut mockito::Server) -> mockito::Mock {
    server
        .mock("GET", "/repos/acme/app/pulls/1")
        .with_body(format!(
            r#"{{"state":"open","head":{{"sha":"{:040}"}}}}"#,
            1
        ))
        .create()
}

#[gpui::test]
fn draft_shown_in_diff_and_submitted(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _detail = pr_detail_mock(&mut server);
    let review = server
        .mock("POST", "/repos/acme/app/pulls/1/reviews")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({
            "commit_id": format!("{:040}", 1),
            "event": "COMMENT",
            "comments": [{ "path": "src/lib.rs", "line": 1, "side": "RIGHT", "body": "Why new?" }]
        })))
        .with_body(r#"{ "id": 5, "user": { "login": "me" }, "state": "COMMENTED" }"#)
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();

    write_draft(&root, cx, 1, "Why new?");
    let draft = cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].clone());
    assert_eq!((draft.comment.line, draft.comment.side), (1, Side::Right));
    assert!(bounds(cx, format!("draft-{}", draft.id)).is_some());
    assert!(bounds(cx, "draft-editor".into()).is_none());

    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|window, cx| pane.update(cx, |p, cx| p.open_review_form(window, cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "review-form".into()).is_some());
    let form = cx.update(|_, cx| pane.read(cx).review_form.clone().unwrap());
    let body = cx.update(|_, cx| form.read(cx).body.clone());
    cx.update(|window, cx| body.update(cx, |b, cx| b.set_value("Looks fine", window, cx)));
    // The review's comment, as GitHub lists it once the review is in.
    let _threads = thread_mocks(&mut server);
    cx.update(|_, cx| form.update(cx, |f, cx| f.submit(ReviewEvent::Comment, cx)));
    cx.run_until_parked();

    review.assert();
    cx.update(|_, cx| {
        let s = state.read(cx);
        assert_eq!(s.submits.get(&key(1)), Some(&SubmitState::Sent));
        assert!(s.drafts[&key(1)].is_empty());
        assert!(
            matches!(s.threads.get(&key(1)), Some(ThreadsBody::Loaded { review, .. }) if !review.is_empty()),
            "threads reloaded"
        );
        // The list shows the review at once, before the next search.
        let reviewers: Vec<_> = s.prs[0]
            .reviewers
            .iter()
            .map(|r| (r.login.as_str(), r.state))
            .collect();
        assert_eq!(reviewers, [("me", periscope_core::pr::ReviewerState::Commented)]);
    });
    assert!(bounds(cx, format!("reviewer-badge-{}-me", key(1).file_stem())).is_some());
    assert_eq!(cx.update(|_, cx| body.read(cx).value().to_string()), "");
    // Sent, the form closes and a toast says so in its place.
    assert!(cx.update(|_, cx| pane.read(cx).review_form.is_none()));
    assert!(bounds(cx, "review-form".into()).is_none());
    assert!(bounds(cx, "toast".into()).is_some());
    let toast = cx.update(|_, cx| state.read(cx).toast.clone().expect("toast"));
    assert_eq!(toast.pr, Some(key(1)));
    assert!(toast.text.contains("acme/app#1"), "{}", toast.text);

    // Its button shows the PR's comments, where the review now is.
    let show = bounds(cx, "toast-show".into()).expect("show comments");
    cx.simulate_click(show.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| pane.read(cx).tab), PrTab::Comments);
    assert!(bounds(cx, "toast".into()).is_none());
}

#[gpui::test]
fn a_toast_goes_away_by_itself_unless_hovered(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.show_toast("Done".into(), None, cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "toast".into()).is_some());
    assert!(
        bounds(cx, "toast-show".into()).is_none(),
        "no PR, no button"
    );

    cx.update(|_, cx| state.update(cx, |s, _| s.pause_toast()));
    cx.executor()
        .advance_clock(crate::app_state::TOAST_DURATION * 2);
    cx.run_until_parked();
    assert!(bounds(cx, "toast".into()).is_some(), "kept while hovered");

    cx.update(|_, cx| state.update(cx, |s, cx| s.resume_toast(cx)));
    cx.executor()
        .advance_clock(crate::app_state::TOAST_DURATION);
    cx.run_until_parked();
    assert!(bounds(cx, "toast".into()).is_none());
}

#[gpui::test]
fn emoji_are_completed_in_the_review_summary(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|window, cx| pane.update(cx, |p, cx| p.open_review_form(window, cx)));
    cx.run_until_parked();
    let form = cx.update(|_, cx| pane.read(cx).review_form.clone().unwrap());
    let body = cx.update(|_, cx| form.read(cx).body.clone());
    cx.update(|window, cx| body.update(cx, |b, cx| b.focus(window, cx)));
    let text = |cx: &mut VisualTestContext| cx.update(|_, cx| body.read(cx).value().to_string());

    cx.simulate_input("Ship it :rocke");
    cx.run_until_parked();
    assert!(bounds(cx, "review-emoji-choices".into()).is_some());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(text(cx), "Ship it 🚀");
    assert!(bounds(cx, "review-emoji-choices".into()).is_none());
    assert!(bounds(cx, "review-form".into()).is_some(), "the form stays");

    cx.simulate_input(" :tad");
    cx.run_until_parked();
    let tada = bounds(cx, "review-emoji-tada".into()).unwrap();
    cx.simulate_click(tada.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(text(cx), "Ship it 🚀 🎉");
}

#[gpui::test]
fn the_review_summary_can_be_previewed(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, pane) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.pr_pane.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let editor_previews = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| pane.read(cx).editor.as_ref().unwrap().preview)
    };
    let form_focused = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let form = pane.read(cx).review_form.clone().unwrap();
            form.read(cx).has_focus(window, cx)
        })
    };
    // A draft editor open beside the form keeps its own preview.
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            let range = DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 1);
            p.open_editor(&range, window, cx)
        })
    });
    cx.dispatch_action(ToggleReviewForm);
    cx.run_until_parked();
    cx.simulate_input("**Nice** work");
    cx.run_until_parked();
    assert!(bounds(cx, "review-preview-body".into()).is_none());

    cx.simulate_keystrokes("shift-cmd-v");
    cx.run_until_parked();
    assert!(bounds(cx, "review-preview-body".into()).is_some());
    assert!(form_focused(cx), "the keyboard stays in the form");
    assert!(!editor_previews(cx));

    // Back to writing, the text is kept and typing goes on.
    cx.simulate_keystrokes("shift-cmd-v");
    cx.run_until_parked();
    assert!(bounds(cx, "review-preview-body".into()).is_none());
    cx.simulate_input("!");
    let text = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let form = pane.read(cx).review_form.clone().unwrap();
            form.read(cx).body.read(cx).value().to_string()
        })
    };
    assert_eq!(text(cx), "**Nice** work!");

    // The button does the same.
    let button = bounds(cx, "review-preview".into()).expect("preview button");
    cx.simulate_click(button.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "review-preview-body".into()).is_some());

    // A long summary scrolls; the buttons stay in view.
    cx.update(|window, cx| {
        let form = pane.read(cx).review_form.clone().unwrap();
        let body = form.read(cx).body.clone();
        body.update(cx, |b, cx| {
            b.set_value("A line.\n\n".repeat(80), window, cx)
        });
    });
    cx.run_until_parked();
    let form = bounds(cx, "review-form".into()).unwrap();
    let actions = bounds(cx, "review-actions".into()).unwrap();
    let preview = bounds(cx, "review-preview-body".into()).unwrap();
    assert!(actions.bottom() <= form.bottom(), "{actions:?} in {form:?}");
    assert!(preview.size.height > form.size.height, "{preview:?}");

    // Escape closes the form from the preview too, keeping the summary.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(bounds(cx, "review-form".into()).is_none());
    cx.dispatch_action(ToggleReviewForm);
    cx.run_until_parked();
    assert!(text(cx).starts_with("A line."));
    assert!(
        bounds(cx, "review-preview-body".into()).is_none(),
        "opens to write"
    );

    // With the keyboard in the draft editor, the shortcut is the draft's.
    cx.update(|window, cx| {
        let input = pane.read(cx).editor.as_ref().unwrap().input.clone();
        input.update(cx, |s, cx| s.focus(window, cx));
    });
    cx.simulate_keystrokes("shift-cmd-v");
    cx.run_until_parked();
    assert!(editor_previews(cx));
    assert!(bounds(cx, "review-preview-body".into()).is_none());
}

#[gpui::test]
fn the_review_button_toggles_the_form_and_commands_submit(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _detail = pr_detail_mock(&mut server);
    let approve = server
        .mock("POST", "/repos/acme/app/pulls/1/reviews")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({
            "event": "APPROVE",
            "body": "LGTM"
        })))
        .with_body("{}")
        .create();
    let _threads = thread_mocks(&mut server);
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();

    let click = |cx: &mut VisualTestContext| {
        let button = bounds(cx, "open-review".into()).expect("review button");
        cx.simulate_click(button.center(), Modifiers::default());
        cx.run_until_parked();
    };
    click(cx);
    assert!(bounds(cx, "review-form".into()).is_some());
    click(cx);
    assert!(
        bounds(cx, "review-form".into()).is_none(),
        "pressed again, it closes"
    );

    cx.dispatch_action(ToggleReviewForm);
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let form = cx.update(|_, cx| pane.read(cx).review_form.clone().unwrap());
    let body = cx.update(|_, cx| form.read(cx).body.clone());
    cx.update(|window, cx| body.update(cx, |b, cx| b.set_value("LGTM", window, cx)));
    cx.dispatch_action(ApproveReview);
    cx.run_until_parked();
    // The note still has a must point, so approving asks once more.
    assert!(bounds(cx, "review-confirm".into()).is_some());
    assert!(bounds(cx, "review-actions".into()).is_none());
    cx.simulate_keystrokes("cmd-enter");
    cx.run_until_parked();
    approve.assert();
    assert_eq!(
        cx.update(|_, cx| state.read(cx).submits.get(&key(1)).cloned()),
        Some(SubmitState::Sent)
    );
    assert!(
        bounds(cx, "review-form".into()).is_none(),
        "sent, it closes"
    );
    assert!(bounds(cx, "toast".into()).is_some());
}

/// Selects PR 1 and opens its review form with "LGTM" written in it.
fn open_review_form(root: &Entity<RootView>, cx: &mut VisualTestContext) {
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-shift-g");
    cx.run_until_parked();
    cx.simulate_input("LGTM");
}

#[gpui::test]
fn keys_in_the_review_form_ask_before_a_verdict(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _detail = pr_detail_mock(&mut server);
    let request = server
        .mock("POST", "/repos/acme/app/pulls/1/reviews")
        .match_body(mockito::Matcher::PartialJson(
            serde_json::json!({ "event": "REQUEST_CHANGES", "body": "LGTM" }),
        ))
        .with_body("{}")
        .expect(1)
        .create();
    let _threads = thread_mocks(&mut server);
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    // Outside the form the keys send nothing and open nothing.
    cx.simulate_keystrokes("cmd-y alt-cmd-z cmd-enter");
    cx.run_until_parked();
    assert!(bounds(cx, "review-form".into()).is_none());

    open_review_form(&root, cx);
    // Pressing the key again, or holding it, does not confirm.
    cx.simulate_keystrokes("cmd-y cmd-y");
    cx.run_until_parked();
    assert!(bounds(cx, "review-confirm".into()).is_some());
    // Escape goes back to the form, from the preview too, and only then
    // closes it.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(bounds(cx, "review-confirm".into()).is_none());
    assert!(bounds(cx, "review-form".into()).is_some());
    cx.simulate_keystrokes("shift-cmd-v alt-cmd-z");
    cx.run_until_parked();
    assert!(bounds(cx, "review-confirm".into()).is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(bounds(cx, "review-confirm".into()).is_none());
    assert!(bounds(cx, "review-form".into()).is_some());

    cx.simulate_keystrokes("alt-cmd-z cmd-enter");
    cx.run_until_parked();
    request.assert();
    assert!(bounds(cx, "review-form".into()).is_none());
}

#[gpui::test]
fn cmd_enter_in_the_review_form_sends_a_comment(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _detail = pr_detail_mock(&mut server);
    let comment = server
        .mock("POST", "/repos/acme/app/pulls/1/reviews")
        .match_body(mockito::Matcher::PartialJson(
            serde_json::json!({ "event": "COMMENT", "body": "LGTM" }),
        ))
        .with_body("{}")
        .expect(1)
        .create();
    let _threads = thread_mocks(&mut server);
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    open_review_form(&root, cx);
    cx.simulate_keystrokes("cmd-enter");
    cx.run_until_parked();
    comment.assert();
}

#[gpui::test]
fn sequences_and_view_keys_run_their_commands(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let grouping = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| root.read(cx).state.read(cx).settings.pr_grouping)
    };
    cx.simulate_keystrokes("cmd-k 2");
    cx.run_until_parked();
    assert_eq!(grouping(cx), PrGrouping::Repository);
    cx.simulate_keystrokes("cmd-k 1");
    cx.run_until_parked();
    assert_eq!(grouping(cx), PrGrouping::Topic);
    let shown = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let p = root.read(cx).pr_pane.read(cx);
            (p.show_files, p.show_checks)
        })
    };
    let (files, checks) = shown(cx);
    cx.simulate_keystrokes("shift-cmd-e shift-cmd-m");
    cx.run_until_parked();
    assert_eq!(shown(cx), (!files, !checks));
}

#[gpui::test]
fn a_draft_is_discarded_with_its_key(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            let range = DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 1);
            p.open_editor(&range, window, cx)
        })
    });
    cx.run_until_parked();
    cx.simulate_input("never mind");
    // From the preview too, where the editor keeps the keyboard.
    cx.simulate_keystrokes("shift-cmd-v shift-cmd-backspace");
    cx.run_until_parked();
    assert!(cx.update(|_, cx| pane.read(cx).editor.is_none()));
    // The keyboard is back in the panes.
    cx.simulate_keystrokes("shift-cmd-p");
    cx.run_until_parked();
    assert!(bounds(cx, "command-palette".into()).is_some());
}

#[gpui::test]
fn a_review_command_opens_the_form_to_show_its_outcome(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _detail = pr_detail_mock(&mut server);
    let request = server
        .mock("POST", "/repos/acme/app/pulls/1/reviews")
        .match_body(mockito::Matcher::PartialJson(
            serde_json::json!({ "event": "REQUEST_CHANGES" }),
        ))
        .with_status(422)
        .with_body(r#"{"message":"Body is required"}"#)
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "review-form".into()).is_none());

    cx.dispatch_action(RequestChanges);
    cx.run_until_parked();
    request.assert();
    assert!(bounds(cx, "review-form".into()).is_some());
    assert!(matches!(
        cx.update(|_, cx| state.read(cx).submits.get(&key(1)).cloned()),
        Some(SubmitState::Failed(_))
    ));
}

#[gpui::test]
fn file_comment_written_from_the_header_and_submitted(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _detail = pr_detail_mock(&mut server);
    let pending = server
        .mock("POST", "/repos/acme/app/pulls/1/reviews")
        .match_body(mockito::Matcher::Json(serde_json::json!({
            "commit_id": format!("{:040}", 1),
            "comments": []
        })))
        .with_body(r#"{ "id": 5, "node_id": "PRR_5" }"#)
        .create();
    let thread = server
        .mock("POST", "/graphql")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({
            "variables": { "review": "PRR_5", "path": "src/lib.rs", "body": "Split this up" }
        })))
        .with_body(r#"{ "data": { "addPullRequestReviewThread": { "thread": { "id": "T" } } } }"#)
        .create();
    let submit = server
        .mock("POST", "/repos/acme/app/pulls/1/reviews/5/events")
        .match_body(mockito::Matcher::Json(
            serde_json::json!({ "event": "COMMENT", "body": "" }),
        ))
        .with_body("{}")
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();

    let button = bounds(cx, "diff-comment-file-src/lib.rs".into()).expect("header button");
    cx.simulate_click(button.center(), Modifiers::default());
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let input = cx.update(|_, cx| {
        let editor = pane.read(cx).editor.as_ref().expect("file editor");
        assert!(editor.on_file);
        editor.input.clone()
    });
    assert!(bounds(cx, "draft-editor".into()).is_some());
    cx.update(|window, cx| input.update(cx, |s, cx| s.set_value("Split this up", window, cx)));
    cx.update(|_, cx| pane.update(cx, |p, cx| p.save_draft(cx)));
    cx.run_until_parked();

    let draft = cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].clone());
    assert!(draft.comment.on_file);
    assert_eq!(draft.comment.path, "src/lib.rs");
    assert!(bounds(cx, format!("draft-{}", draft.id)).is_some());

    let _threads = thread_mocks(&mut server);
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.submit_review(key(1), ReviewEvent::Comment, String::new(), cx)
        })
    });
    cx.run_until_parked();
    pending.assert();
    thread.assert();
    submit.assert();
    cx.update(|_, cx| {
        let s = state.read(cx);
        assert_eq!(s.submits.get(&key(1)), Some(&SubmitState::Sent));
        assert!(s.drafts[&key(1)].is_empty());
    });
}

#[gpui::test]
fn refused_review_keeps_drafts(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _detail = pr_detail_mock(&mut server);
    server
        .mock("POST", "/repos/acme/app/pulls/1/reviews")
        .with_status(422)
        .with_body(
            r#"{"message":"Unprocessable Entity","errors":["line must be part of the diff"]}"#,
        )
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    write_draft(&root, cx, 1, "Why new?");

    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.submit_review(key(1), ReviewEvent::Approve, String::new(), cx)
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        let s = state.read(cx);
        assert!(
            matches!(s.submits.get(&key(1)), Some(SubmitState::Failed(m)) if m.contains("part of the diff")),
            "{:?}",
            s.submits.get(&key(1))
        );
        assert_eq!(s.drafts[&key(1)].len(), 1);
    });
}

#[gpui::test]
fn outdated_drafts_counted(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    write_draft(&root, cx, 1, "a");
    assert_eq!(
        cx.update(|_, cx| state.read(cx).outdated_drafts(&key(1))),
        0
    );
    cx.update(|_, cx| state.update(cx, |s, _| s.prs[0].head_sha = "f".repeat(40)));
    assert_eq!(
        cx.update(|_, cx| state.read(cx).outdated_drafts(&key(1))),
        1
    );
}

#[gpui::test]
fn question_waits_in_queue(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, note) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.agents.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "question-input".into()).is_some());
    let input = cx.update(|_, cx| note.read(cx).question.read(cx).input.clone());
    let question = cx.update(|_, cx| note.read(cx).question.clone());
    cx.update(|window, cx| {
        input.update(cx, |s, cx| s.set_value("Why a mutex?", window, cx));
        question.update(cx, |q, cx| q.ask(window, cx));
    });
    cx.run_until_parked();

    let (q, status) = cx.update(|_, cx| {
        let s = state.read(cx);
        let q = s.records[&key(1)].questions[0].clone();
        let status = question_status(s, &key(1), &q);
        (q, status)
    });
    assert_eq!(q.text, "Why a mutex?");
    assert_eq!(q.head_sha, Some(format!("{:040}", 1)));
    assert_eq!(status, QuestionStatus::Waiting);
    assert!(cx.update(|_, cx| input.read(cx).value().is_empty()));
    assert!(bounds(cx, format!("question-{}-{}", key(1).file_stem(), q.id)).is_some());

    cx.update(|_, cx| state.update(cx, |s, _| s.queue.start_next()));
    let status = cx.update(|_, cx| question_status(state.read(cx), &key(1), &q));
    assert_eq!(status, QuestionStatus::Running);
}

#[gpui::test]
fn draft_comments_in_an_answer_become_drafts(cx: &mut TestAppContext) {
    use periscope_core::agent::Answer;
    use periscope_core::agent_comments::{SuggestedComment, Unplaced};

    use crate::github::DraftComment;
    use crate::poller::{AskOutcome, JobOutcome};

    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.select(key(1), cx);
            s.ask(key(1), "Comment on line 1".into(), cx);
        })
    });
    let job = cx
        .update(|_, cx| state.update(cx, |s, _| s.queue.start_next()))
        .unwrap();
    let comment = DraftComment::on_lines(
        "src/lib.rs".into(),
        (Side::Right, 1),
        (Side::Right, 2),
        "Why?".into(),
    );
    let far = SuggestedComment {
        path: "src/lib.rs".into(),
        line: 90,
        start_line: None,
        side: Side::Right,
        start_side: None,
        body: "Far".into(),
    };
    let outcome = AskOutcome {
        answer: Answer {
            markdown: "Added.".into(),
            session_id: "s2".into(),
        },
        comments: vec![comment.clone()],
        unplaced: vec![(far, Unplaced::LineNotInDiff)],
        comments_error: None,
        point_edits: vec![],
        points_error: None,
    };
    cx.update(|_, cx| {
        state.update(cx, |s, _| {
            s.apply_result(job, Ok(JobOutcome::Answered(outcome)), (None, None))
        })
    });
    let (drafts, answer) = cx.update(|_, cx| {
        let s = state.read(cx);
        (
            s.drafts[&key(1)].clone(),
            s.records[&key(1)].questions[0].answer.clone().unwrap(),
        )
    });
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].comment, comment);
    assert_eq!(drafts[0].head_sha, format!("{:040}", 1));
    assert!(answer.starts_with("Added.\n\n---"), "{answer}");
    assert!(answer.contains("- `src/lib.rs` lines 1–2"), "{answer}");
    assert!(
        answer.contains("- `src/lib.rs` line 90: the line is not in the PR's diff\n  > Far"),
        "{answer}"
    );
}

#[gpui::test]
fn an_answer_can_change_review_points(cx: &mut TestAppContext) {
    use periscope_core::agent::Answer;
    use periscope_core::point_edits::PointEdit;

    use crate::poller::{AskOutcome, JobOutcome};

    let (root, cx) = setup(cx);
    cx.simulate_resize(size(px(1400.), px(2400.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.select(key(1), cx);
            s.ask(key(1), "Is the nit needed?".into(), cx);
        })
    });
    let job = cx
        .update(|_, cx| state.update(cx, |s, _| s.queue.start_next()))
        .unwrap();
    let edit = |point| PointEdit {
        point,
        severity: None,
        title: None,
        detail: None,
        withdrawn: None,
        reason: "Settled in the conversation".into(),
    };
    let outcome = AskOutcome {
        answer: Answer {
            markdown: "No.".into(),
            session_id: "s2".into(),
        },
        comments: vec![],
        unplaced: vec![],
        comments_error: None,
        point_edits: vec![
            PointEdit {
                severity: Some(Severity::Nit),
                ..edit(1)
            },
            PointEdit {
                withdrawn: Some(true),
                ..edit(4)
            },
            edit(9),
        ],
        points_error: None,
    };
    cx.update(|_, cx| {
        state.update(cx, |s, _| {
            s.apply_result(job, Ok(JobOutcome::Answered(outcome)), (None, None))
        })
    });
    cx.run_until_parked();
    let (points, answer) = cx.update(|_, cx| {
        let r = &state.read(cx).records[&key(1)];
        (
            r.note.as_ref().unwrap().review_points.clone(),
            r.questions[0].answer.clone().unwrap(),
        )
    });
    assert_eq!(points[0].severity, Severity::Nit);
    assert_eq!(points[0].revisions[0].before.severity, Severity::Must);
    assert!(points[3].withdrawn);
    assert!(answer.starts_with("No.\n\n---"), "{answer}");
    assert!(
        answer.contains("must → nit — Settled in the conversation"),
        "{answer}"
    );
    assert!(
        answer.contains("- #9: there is no such review point"),
        "{answer}"
    );
    // Saved with the record.
    let saved = cx.update(|_, cx| {
        state
            .read(cx)
            .store
            .load_records()
            .0
            .remove(&key(1))
            .unwrap()
    });
    assert_eq!(saved.note.unwrap().review_points[0].revisions.len(), 1);

    // The note marks the changed points; the history opens on a click.
    assert!(bounds(cx, "point-withdrawn-3".into()).is_some());
    assert!(bounds(cx, "point-history-0".into()).is_none());
    let edited = bounds(cx, "point-edited-0".into()).expect("edited mark");
    cx.simulate_click(edited.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "point-history-0".into()).is_some());

    // Restoring puts the point back and keeps the restore in the history.
    let restore = bounds(cx, "point-restore-0-0".into()).expect("restore button");
    cx.simulate_click(restore.center(), Modifiers::default());
    cx.run_until_parked();
    let point = cx.update(|_, cx| {
        state.read(cx).records[&key(1)]
            .note
            .as_ref()
            .unwrap()
            .review_points[0]
            .clone()
    });
    assert_eq!(point.severity, Severity::Must);
    assert_eq!(point.revisions.len(), 2);
    assert!(bounds(cx, "point-restore-0-1".into()).is_some());
}

#[gpui::test]
fn withdrawn_points_are_left_out_of_the_counts(cx: &mut TestAppContext) {
    let mut s = state();
    let note = s.records.get_mut(&key(1)).unwrap().note.as_mut().unwrap();
    for r in &mut note.review_points {
        r.withdrawn = r.severity == Severity::Must;
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let stem = key(1).file_stem();
    assert!(bounds(cx, format!("count-{stem}-must")).is_none());
    assert!(bounds(cx, format!("count-{stem}-should")).is_some());
    // The withdrawn must point is still in the note, marked.
    assert!(bounds(cx, "point-must".into()).is_some());
    assert!(bounds(cx, "point-withdrawn-0".into()).is_some());
}

#[gpui::test]
fn no_question_box_without_note(cx: &mut TestAppContext) {
    let mut s = state();
    s.records.get_mut(&key(1)).unwrap().reviewed_head_sha = None;
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "question-input".into()).is_none());
}

fn thread_mocks(server: &mut mockito::Server) -> Vec<mockito::Mock> {
    let comment = |id: u64, reply: Option<u64>, body: &str| {
        serde_json::json!({
            "id": id, "in_reply_to_id": reply, "path": "src/lib.rs", "line": 1, "side": "RIGHT",
            "user": { "login": "dev" }, "body": body, "created_at": "2026-12-08T00:00:00Z",
            "diff_hunk": if id == 12 { "@@ -1 +1 @@\n-old\n+new" } else { "" }
        })
    };
    vec![
        server
            .mock("GET", "/repos/acme/app/pulls/1/comments")
            .match_query(mockito::Matcher::Any)
            .with_body(
                serde_json::json!([
                    comment(11, None, "Resolved one"),
                    comment(12, None, "Open one"),
                    comment(13, Some(12), "A reply\n\n```suggestion\nnewer\n```")
                ])
                .to_string(),
            )
            .create(),
        server
            .mock("POST", "/graphql")
            .match_body(mockito::Matcher::Regex("isResolved".into()))
            .with_body(
                serde_json::json!({ "data": { "repository": { "pullRequest": { "reviewThreads": { "nodes": [
                    { "isResolved": true, "comments": { "nodes": [{ "databaseId": 11 }] } },
                    { "isResolved": false, "comments": { "nodes": [{ "databaseId": 12 }] } }
                ] } } } } })
                .to_string(),
            )
            .create(),
        server
            .mock("POST", "/graphql")
            .match_body(mockito::Matcher::Regex("reactionGroups".into()))
            .with_body(
                serde_json::json!({ "data": { "repository": { "pullRequest": {
                    "comments": { "nodes": [{ "id": "IC_21", "databaseId": 21, "reactionGroups": [
                        { "content": "THUMBS_UP", "viewerHasReacted": false,
                          "reactors": { "totalCount": 1, "nodes": [{ "login": "dev" }] } },
                        { "content": "EYES", "viewerHasReacted": false,
                          "reactors": { "totalCount": 0, "nodes": [] } }
                    ] }] },
                    "reviewThreads": { "nodes": [{ "comments": { "nodes": [
                        { "id": "RC_13", "databaseId": 13, "reactionGroups": [
                            { "content": "HEART", "viewerHasReacted": true,
                              "reactors": { "totalCount": 2, "nodes": [{ "login": "me" }, { "login": "lead" }] } }
                        ] }
                    ] } }] }
                } } } })
                .to_string(),
            )
            .create(),
        server
            .mock("GET", "/repos/acme/app/issues/1/comments")
            .match_query(mockito::Matcher::Any)
            .with_body(
                serde_json::json!([{ "id": 21, "user": { "login": "lead" }, "body": "Ship it?\nSoon.", "created_at": "2026-12-08T01:00:00Z" }])
                    .to_string(),
            )
            .create(),
        server
            .mock("GET", "/repos/acme/app/pulls/1/reviews")
            .match_query(mockito::Matcher::Any)
            .with_body(
                serde_json::json!([
                    { "id": 51, "user": { "login": "lead" }, "state": "CHANGES_REQUESTED",
                      "body": "Needs a test.", "submitted_at": "2026-12-08T00:30:00Z" },
                    // Only carries line comments: left to the threads.
                    { "id": 52, "user": { "login": "dev" }, "state": "COMMENTED",
                      "body": "", "submitted_at": "2026-12-08T00:40:00Z" },
                    { "id": 53, "user": { "login": "lead" }, "state": "APPROVED",
                      "body": "", "submitted_at": "2026-12-08T02:00:00Z" }
                ])
                .to_string(),
            )
            .create(),
    ]
}

#[gpui::test]
fn comments_tab_shows_resolved_and_replies(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _mocks = thread_mocks(&mut server);
    let thread_reply = server
        .mock("POST", "/repos/acme/app/pulls/1/comments/12/replies")
        .match_body(mockito::Matcher::Json(
            serde_json::json!({ "body": "Fixed." }),
        ))
        .with_status(201)
        .with_body("{}")
        .create();
    let issue_reply = server
        .mock("POST", "/repos/acme/app/issues/1/comments")
        .match_body(mockito::Matcher::Json(serde_json::json!({
            "body": "@lead wrote:\n\n> Ship it?\n> Soon.\n\nYes."
        })))
        .with_status(201)
        .with_body("{}")
        .create();
    let reaction = server
        .mock("POST", "/repos/acme/app/pulls/comments/13/reactions")
        .match_body(mockito::Matcher::Json(
            serde_json::json!({ "content": "+1" }),
        ))
        .with_status(201)
        .with_body("{}")
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowComments);
    cx.run_until_parked();

    assert!(bounds(cx, "threads".into()).is_some());
    assert!(bounds(cx, "thread-11-resolved".into()).is_some());
    assert!(bounds(cx, "thread-12".into()).is_some());
    assert!(bounds(cx, "thread-code-12".into()).is_some(), "its code");
    assert!(
        bounds(cx, "suggestion-comment-13-1".into()).is_some(),
        "a reply's suggestion is shown as a change"
    );
    assert!(
        bounds(cx, "thread-code-11".into()).is_none(),
        "no hunk, no code"
    );
    let open = bounds(cx, "thread-12".into()).unwrap();
    let done = bounds(cx, "thread-11-resolved".into()).unwrap();
    assert!(open.top() < done.top(), "unresolved threads come first");

    // Reviews with a verdict sit in the conversation in the order written.
    let changes = bounds(cx, "review-51".into()).expect("a change request");
    let comment = bounds(cx, "issue-21".into()).expect("a comment");
    let approval = bounds(cx, "review-53".into()).expect("an approval");
    assert!(
        bounds(cx, "review-52".into()).is_none(),
        "only line comments"
    );
    assert!(changes.top() < comment.top() && comment.top() < approval.top());

    let threads = cx.update(|_, cx| root.read(cx).pr_pane.read(cx).threads.clone());
    let send = |cx: &mut VisualTestContext, target: ReplyTarget, text: &'static str| {
        cx.update(|window, cx| {
            threads.update(cx, |t, cx| {
                t.start_reply(target, window, cx);
                t.input.update(cx, |s, cx| s.set_value(text, window, cx));
            })
        });
        cx.run_until_parked();
        assert!(bounds(cx, "reply-box".into()).is_some());
        cx.update(|window, cx| threads.update(cx, |t, cx| t.send_reply(window, cx)));
        cx.run_until_parked();
    };
    send(cx, ReplyTarget::Thread(12), "Fixed.");
    let issue = match cx.update(|_, cx| state.read(cx).threads[&key(1)].clone()) {
        ThreadsBody::Loaded { issue, .. } => issue[0].clone(),
        other => panic!("{other:?}"),
    };
    send(cx, ReplyTarget::Issue(issue), "Yes.");
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.toggle_reaction(
                key(1),
                ReactionTarget::ReviewComment(13),
                Reaction::ThumbsUp,
                cx,
            )
        })
    });
    cx.run_until_parked();

    thread_reply.assert();
    issue_reply.assert();
    reaction.assert();
    assert!(cx.update(|_, cx| state.read(cx).thread_errors.is_empty()));
}

#[gpui::test]
fn the_ci_bar_unfolds_the_workflows_and_their_jobs(cx: &mut TestAppContext) {
    use periscope_core::checks::{Check, CheckState};
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(
        bounds(cx, "ci-summary".into()).is_none(),
        "no checks, no line"
    );

    let job = |name: &str, state| Check {
        name: name.into(),
        state,
        url: Some(format!("https://example.com/{name}")),
        workflow: Some("CI".into()),
        workflow_url: Some("https://example.com/run".into()),
    };
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.checks.insert(
                key(1),
                vec![
                    job("build", CheckState::Passed),
                    job("test", CheckState::Failed),
                ],
            );
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(bounds(cx, "ci-bar".into()).is_some());
    assert!(bounds(cx, "ci-checks".into()).is_none(), "folded at first");

    let summary = bounds(cx, "ci-summary".into()).expect("the CI line");
    cx.simulate_click(summary.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "ci-checks".into()).is_some());

    cx.dispatch_action(ToggleChecks);
    cx.run_until_parked();
    assert!(
        bounds(cx, "ci-checks".into()).is_none(),
        "the command folds it"
    );
}

#[gpui::test]
fn draft_editor_stays_with_its_pr(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, pane) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.pr_pane.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.open_editor(
                &DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 1),
                window,
                cx,
            );
            let input = p.editor.as_ref().unwrap().input.clone();
            input.update(cx, |s, cx| s.set_value("For PR 1", window, cx));
        })
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(2), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "draft-editor".into()).is_none());

    cx.update(|_, cx| pane.update(cx, |p, cx| p.save_draft(cx)));
    cx.run_until_parked();
    cx.update(|_, cx| {
        let s = state.read(cx);
        assert_eq!(s.drafts[&key(1)][0].comment.body, "For PR 1");
        assert!(!s.drafts.contains_key(&key(2)));
    });

    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.update(|window, cx| pane.update(cx, |p, cx| p.open_review_form(window, cx)));
    cx.run_until_parked();
    let id = cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].id);
    assert!(bounds(cx, "review-form".into()).is_some());
    cx.update(|_, cx| state.update(cx, |s, cx| s.remove_draft(&key(1), id, cx)));
    assert!(cx.update(|_, cx| state.read(cx).drafts[&key(1)].is_empty()));
}

/// A search the mock refuses still counts as a poll; the list stays empty.
fn search_mock(server: &mut mockito::Server, hits: usize) -> mockito::Mock {
    server
        .mock("POST", "/graphql")
        .match_body(mockito::Matcher::Regex("search".into()))
        .with_body(r#"{"data":null,"errors":[{"message":"refused"}]}"#)
        .expect(hits)
        .create()
}

#[gpui::test]
fn changed_query_polls_again(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let search = search_mock(&mut server, 3);
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.start(cx)));
    cx.run_until_parked();

    let save = |cx: &mut VisualTestContext, query: &str, interval: u64| {
        cx.update(|_, cx| {
            state.update(cx, |s, cx| {
                let mut settings = s.settings.clone();
                settings.query = query.into();
                settings.set_poll_interval_secs(interval);
                s.save_settings(settings, cx).unwrap();
            })
        });
        cx.run_until_parked();
    };
    let query = cx.update(|_, cx| state.read(cx).settings.query.clone());
    save(cx, &query, 300);
    save(cx, "is:open author:@me", 300);
    save(cx, "is:open author:@me", 600);
    search.assert();
}

#[gpui::test]
fn refresh_list_polls_now(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let search = search_mock(&mut server, 4);
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.start(cx)));
    cx.run_until_parked();
    // The loop now waits for the next interval; a refresh must not wait with it.
    cx.dispatch_action(RefreshList);
    cx.run_until_parked();
    // A refresh during a search runs one more search right after it, not two.
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.refresh(cx);
            assert!(s.polling);
            s.refresh(cx);
            s.refresh(cx);
        })
    });
    cx.run_until_parked();
    search.assert();
    assert!(!cx.update(|_, cx| state.read(cx).polling));
}

#[gpui::test]
fn poll_status_shows_refreshing_and_errors(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _search = search_mock(&mut server, 1);
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.refresh(cx)));
    assert!(cx.update(|_, cx| state.read(cx).polling));
    cx.run_until_parked();
    assert!(bounds(cx, "poll-status".into()).is_some());
    let err = cx.update(|_, cx| state.read(cx).poll_error.clone());
    assert!(err.is_some_and(|e| e.contains("refused")));
}

#[gpui::test]
fn refresh_key_reaches_root_after_clicks(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let search = search_mock(&mut server, 3);
    let (_root, cx) = setup_with(cx, state_with_github(server.url()));
    cx.simulate_keystrokes("cmd-shift-r");
    cx.run_until_parked();
    let row = bounds(cx, format!("pr-row-{}", key(2).file_stem())).unwrap();
    cx.simulate_click(row.center(), Modifiers::default());
    cx.run_until_parked();
    cx.simulate_keystrokes("cmd-shift-r");
    cx.run_until_parked();
    let pane = bounds(cx, "pane-pr".into()).unwrap();
    cx.simulate_click(pane.center(), Modifiers::default());
    cx.run_until_parked();
    cx.simulate_keystrokes("cmd-shift-r");
    cx.run_until_parked();
    search.assert();
}

#[gpui::test]
fn first_search_page_is_listed_before_the_last(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let page = |number: u64, cursor: Option<&str>| {
        serde_json::json!({ "data": { "search": {
            "issueCount": 2,
            "pageInfo": { "hasNextPage": cursor.is_some(), "endCursor": cursor },
            "nodes": [{
                "number": number, "title": format!("PR {number}"),
                "updatedAt": "2026-12-08T00:00:00Z", "headRefOid": "sha",
                "author": { "login": "a" },
                "repository": { "name": "elsewhere", "owner": { "login": "other" } }
            }]
        } } })
        .to_string()
    };
    server
        .mock("POST", "/graphql")
        .match_body(mockito::Matcher::PartialJson(
            serde_json::json!({ "variables": { "after": null } }),
        ))
        .with_body(page(1, Some("c1")))
        .create();
    server
        .mock("POST", "/graphql")
        .match_body(mockito::Matcher::PartialJson(
            serde_json::json!({ "variables": { "after": "c1" } }),
        ))
        .with_body(page(2, None))
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let _watch = cx.update(|_, cx| {
        let seen = seen.clone();
        cx.observe(&state, move |s, cx| {
            let s = s.read(cx);
            seen.borrow_mut().push((s.polling, s.prs.len()));
        })
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.start(cx)));
    cx.run_until_parked();
    assert!(seen.borrow().contains(&(true, 1)), "{:?}", seen.borrow());
    assert_eq!(seen.borrow().last(), Some(&(false, 2)));
}

#[gpui::test]
fn empty_query_does_not_search(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let search = search_mock(&mut server, 0);
    let mut s = state_with_github(server.url());
    s.settings.query = " ".into();
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.refresh(cx)));
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| state.read(cx).polling));
    search.assert();
}

#[gpui::test]
fn auto_reviews_are_capped_and_rest_start_by_hand(cx: &mut TestAppContext) {
    let mut s = state();
    for n in 3..=5 {
        s.prs.push(PrSummary {
            key: key(n),
            head_sha: format!("{n:040}"),
            title: format!("PR number {n}"),
            author: "octocat".into(),
            updated_at: format!("2026-12-0{n}T00:00:00Z"),
            created_at: String::new(),
            reviewers: vec![],
            ci: None,
            is_draft: false,
            base_ref: String::new(),
            head_ref: String::new(),
            cross_repo: false,
        });
    }
    s.settings.repos = vec![periscope_core::settings::RepoSetting {
        repo: "acme/app".into(),
        clone_path: "/src/app".into(),
    }];
    s.settings.max_auto_reviews = 1;
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let displays = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let s = state.read(cx);
            (3..=5)
                .map(|n| s.review_display(&key(n)))
                .collect::<Vec<_>>()
        })
    };
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            let settings = s.settings.clone();
            s.save_settings(settings, cx).unwrap();
        })
    });
    cx.run_until_parked();
    // The most recently updated PR goes first; the others wait for a hand.
    assert_eq!(displays(cx), vec![None, None, Some(ReviewDisplay::Waiting)]);
    cx.update(|_, cx| state.update(cx, |s, cx| s.rereview(&key(3), cx)));
    assert_eq!(
        displays(cx),
        vec![
            Some(ReviewDisplay::Waiting),
            None,
            Some(ReviewDisplay::Waiting)
        ]
    );
}

fn with_unreviewed(mut s: AppState, n: u64) -> AppState {
    s.prs.push(PrSummary {
        key: key(n),
        head_sha: format!("{n:040}"),
        title: format!("PR number {n}"),
        author: "octocat".into(),
        updated_at: "2026-12-08T00:00:00Z".into(),
        created_at: String::new(),
        reviewers: vec![],
        ci: None,
        is_draft: false,
        base_ref: String::new(),
        head_ref: String::new(),
        cross_repo: false,
    });
    s.has_pat = true;
    s
}

#[gpui::test]
fn a_pr_row_stays_two_lines_and_offers_re_review_when_selected(cx: &mut TestAppContext) {
    let mut s = with_unreviewed(state(), 3);
    s.settings.repos = vec![periscope_core::settings::RepoSetting {
        repo: "acme/app".into(),
        clone_path: "/src/app".into(),
    }];
    s.settings.max_auto_reviews = 0;
    s.prs[1].title =
        "A very long title that would wrap onto several lines in a narrow list ".repeat(3);
    s.prs[1].reviewers = ["alice", "bob", "carol"]
        .map(|login| periscope_core::pr::Reviewer {
            login: login.into(),
            state: periscope_core::pr::ReviewerState::Pending,
            team: false,
        })
        .to_vec();
    s.selected = Some(key(1));
    let (_root, cx) = setup_with(cx, s);
    let row = |cx: &mut VisualTestContext, n| {
        bounds(cx, format!("pr-row-{}", key(n).file_stem())).expect("row")
    };
    assert_eq!(
        row(cx, 1).size.height,
        row(cx, 2).size.height,
        "a long title and reviewers do not make a row taller"
    );
    let button = |cx: &mut VisualTestContext, n| {
        bounds(cx, format!("rereview-{}", key(n).file_stem())).is_some()
    };
    assert!(button(cx, 1), "the selected row offers a re-review");
    assert!(!button(cx, 2), "other reviewed rows do not");
    assert!(button(cx, 3), "a PR never reviewed always offers a review");
}

#[gpui::test]
fn the_keyboard_moves_between_panes_and_review_points(cx: &mut TestAppContext) {
    use crate::ui::root::PaneFocus;
    let (root, cx) = setup_with(cx, with_config_in_diff(state()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let pane = |cx: &mut VisualTestContext| cx.update(|_, cx| root.read(cx).pane_focus);
    let point =
        |cx: &mut VisualTestContext| cx.update(|_, cx| root.read(cx).note.read(cx).last_point);

    // ⌘3 moves to the note, on its first point, which shows its keys.
    cx.simulate_keystrokes("cmd-3");
    assert_eq!(pane(cx), PaneFocus::Note);
    assert_eq!(point(cx), Some(0));
    assert!(bounds(cx, "point-keys".into()).is_some());

    // J and ↓ move down the points; K back up. Past the last, it stays.
    cx.simulate_keystrokes("j down");
    assert_eq!(point(cx), Some(2));
    cx.simulate_keystrokes("k");
    assert_eq!(point(cx), Some(1));
    cx.simulate_keystrokes("j j j");
    assert_eq!(point(cx), Some(3));
    cx.simulate_keystrokes("k k");

    // O opens the point's lines in the diff.
    cx.simulate_keystrokes("o");
    let highlight = cx.update(|_, cx| root.read(cx).pr_pane.read(cx).highlight.clone());
    let (_, range) = highlight.expect("the point's lines are marked");
    assert_eq!(
        (range.path().as_str(), range.start()),
        ("src/config.rs", 30)
    );

    // ⌘1 goes back to the list, where ↑ selects the PR above (the Docs
    // group comes first) and the note shows no focused point.
    cx.simulate_keystrokes("cmd-1");
    assert_eq!(pane(cx), PaneFocus::List);
    assert!(bounds(cx, "point-keys".into()).is_none());
    cx.simulate_keystrokes("up");
    let selected = cx.update(|_, cx| state.read(cx).selected.clone());
    assert_eq!(selected, Some(key(2)));
    cx.simulate_keystrokes("down cmd-3 j");
    assert_eq!(point(cx), Some(1));

    // C starts a draft comment there, written in with the point.
    cx.simulate_keystrokes("c");
    let draft = cx.update(|_, cx| {
        let pr = root.read(cx).pr_pane.read(cx);
        pr.editor
            .as_ref()
            .map(|e| e.input.read(cx).value().to_string())
    });
    assert!(
        draft
            .as_deref()
            .is_some_and(|d| d.starts_with("**Lock is held during disk I/O**")),
        "{draft:?}"
    );

    // Letters go to the text field being typed in, not to the panes.
    cx.simulate_keystrokes("j");
    assert_eq!(point(cx), Some(1));
}

#[gpui::test]
fn note_pane_starts_a_first_review(cx: &mut TestAppContext) {
    let mut s = with_unreviewed(state(), 3);
    s.settings.repos = vec![periscope_core::settings::RepoSetting {
        repo: "acme/app".into(),
        clone_path: "/src/app".into(),
    }];
    s.settings.max_auto_reviews = 0;
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(3), cx)));
    cx.run_until_parked();
    let button = bounds(cx, "note-start-review".into()).expect("start button");
    cx.simulate_click(button.center(), Modifiers::default());
    cx.run_until_parked();
    let display = cx.update(|_, cx| state.read(cx).review_display(&key(3)));
    assert_eq!(display, Some(ReviewDisplay::Waiting));
}

#[gpui::test]
fn clone_path_set_from_a_matching_clone_only(cx: &mut TestAppContext) {
    let (root, cx) = setup_with(cx, with_unreviewed(state(), 3));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.run_until_parked();
    assert!(bounds(cx, "note-set-clone".into()).is_none());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(3), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "note-set-clone".into()).is_some());

    let clone = tempfile::tempdir().unwrap();
    std::fs::create_dir(clone.path().join(".git")).unwrap();
    std::fs::write(
        clone.path().join(".git/config"),
        "[remote \"origin\"]\n\turl = https://github.com/acme/other.git\n",
    )
    .unwrap();
    let set = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            state.update(cx, |s, cx| {
                s.set_clone_path("acme/app", clone.path().to_path_buf(), cx)
            })
        });
        cx.run_until_parked();
    };
    set(cx);
    let (unconfigured, err) = cx.update(|_, cx| {
        let s = state.read(cx);
        (s.is_unconfigured(&key(3)), s.clone_error.clone())
    });
    assert!(unconfigured);
    assert!(err.is_some_and(|e| e.contains("acme/other")));

    std::fs::write(
        clone.path().join(".git/config"),
        "[remote \"origin\"]\n\turl = git@github.com:acme/app.git\n",
    )
    .unwrap();
    set(cx);
    let (unconfigured, err) = cx.update(|_, cx| {
        let s = state.read(cx);
        (s.is_unconfigured(&key(3)), s.clone_error.clone())
    });
    assert!(!unconfigured && err.is_none());
}

#[test]
fn icon_assets_serve_the_diff_add_button() {
    use gpui::AssetSource;
    use gpui_component::{IconName, IconNamed};
    let plus = gpui_kit_assets::Assets
        .load(&IconName::Plus.path())
        .unwrap();
    assert!(plus.is_some_and(|svg| svg.starts_with(b"<svg")));
}

#[test]
fn every_icon_the_ui_draws_is_served() {
    use crate::github::Reaction;
    use crate::icons::{Assets, IconName};
    use gpui::AssetSource;
    let reactions = [
        Reaction::ThumbsUp,
        Reaction::ThumbsDown,
        Reaction::Laugh,
        Reaction::Hooray,
        Reaction::Confused,
        Reaction::Heart,
        Reaction::Rocket,
        Reaction::Eyes,
    ]
    .map(|r| crate::ui::threads::reaction_icon(r).0);
    let marks = [
        IconName::Circle,
        IconName::CircleDot,
        IconName::Check,
        IconName::Diff,
        IconName::FileDiff,
        IconName::LoaderCircle,
        IconName::MessageSquare,
        IconName::Minus,
        IconName::Pencil,
        IconName::Keyboard,
        IconName::Trash,
        IconName::Plus,
        IconName::Undo2,
        IconName::TriangleAlert,
        IconName::CircleAlert,
        IconName::Eye,
        IconName::EyeOff,
        IconName::X,
        IconName::ChevronLeft,
        IconName::ChevronRight,
        IconName::Code,
        IconName::CodeXml,
        IconName::Github,
        IconName::Image,
        IconName::ListTree,
    ];
    for icon in reactions.into_iter().chain(marks) {
        let path = icon.path();
        let svg = Assets.load(&path).unwrap();
        assert!(svg.is_some_and(|svg| svg.starts_with(b"<svg")), "{path}");
    }
}

#[gpui::test]
fn session_log_is_shown_and_followed(cx: &mut TestAppContext) {
    let mut s = state();
    let log = s.store.new_log_path(&key(1), "review");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    std::fs::write(
        &log,
        "10\t{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"Read\",\"input\":{\"file_path\":\"src/lib.rs\"}}]}}\n",
    )
    .unwrap();
    s.records
        .get_mut(&key(1))
        .unwrap()
        .questions
        .push(periscope_core::record::Question {
            id: 7,
            asked_at: "2026-12-09T00:00:00Z".into(),
            text: "Why a mutex?".into(),
            head_sha: None,
            answer: Some("Because of the cache.".into()),
            error: None,
        });
    std::fs::write(
        s.store.new_log_path(&key(1), "ask-7"),
        "5\t{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Looking at the cache.\"}]}}\n",
    )
    .unwrap();
    let (root, cx) = setup_with(cx, s);
    let question = cx.update(|_, cx| root.read(cx).agents.read(cx).question.clone());
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "session-log-review-last".into()).is_some());
    assert!(
        bounds(cx, "session-log-review-entries".into()).is_none(),
        "one line"
    );
    let texts = |cx: &mut VisualTestContext, owner| {
        cx.update(|_, cx| {
            question.read(cx).logs.get(&owner).map_or(Vec::new(), |l| {
                l.iter().map(|e| e.text.clone()).collect::<Vec<_>>()
            })
        })
    };
    assert_eq!(texts(cx, LogOwner::Review), vec!["Read src/lib.rs"]);
    assert_eq!(
        texts(cx, LogOwner::Question(7)),
        vec!["Looking at the cache."]
    );

    // A question's log sits between the question and its answer; the input
    // stays at the bottom with nothing above it but the conversation.
    let exchange = bounds(cx, format!("question-{}-7", key(1).file_stem())).unwrap();
    let qlog = bounds(cx, "session-log-q7".into()).unwrap();
    assert!(exchange.top() < qlog.top() && qlog.bottom() < exchange.bottom());
    let messages = bounds(cx, "agent-messages".into()).unwrap();
    let input = bounds(cx, "question-input".into()).unwrap();
    assert!(messages.contains(&qlog.center()));
    assert!(input.top() >= messages.bottom());
    let pane = bounds(cx, "agent-pane".into()).unwrap();
    assert!(pane.bottom() - input.bottom() < px(80.));

    let line = bounds(cx, "session-log-review-last".into()).unwrap();
    cx.simulate_click(line.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(
        bounds(cx, "session-log-review-entries".into()).is_some(),
        "expanded"
    );
    assert!(
        bounds(cx, "session-log-q7-entries".into()).is_none(),
        "each log opens on its own"
    );

    let mut more = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
    std::io::Write::write_all(
        &mut more,
        b"20\t{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Done reading.\"}]}}\n",
    )
    .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(
        texts(cx, LogOwner::Review),
        vec!["Read src/lib.rs", "Done reading."]
    );
}

#[gpui::test]
fn a_stack_is_grouped_and_listed_in_the_pr_pane(cx: &mut TestAppContext) {
    let mut s = state();
    s.prs[0].base_ref = "main".into();
    s.prs[0].head_ref = "a".into();
    s.prs[1].base_ref = "b".into();
    s.prs[1].head_ref = "c".into();
    let mut between = s.prs[0].clone();
    between.key = key(9);
    between.title = "Not in the search".into();
    between.base_ref = "a".into();
    between.head_ref = "b".into();
    s.stacks.insert(key(2), vec![between]);
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let row_of =
        |n: u64, cx: &mut VisualTestContext| bounds(cx, format!("pr-row-{}", key(n).file_stem()));
    assert!(row_of(1, cx).is_some());
    assert!(row_of(2, cx).is_none(), "folded under the first PR");
    let toggle = bounds(cx, format!("stack-toggle-{}", key(1).file_stem())).unwrap();
    let count = bounds(cx, format!("stack-hidden-{}", key(1).file_stem())).unwrap();
    assert!(
        toggle.contains(&count.center()),
        "the count is on the stack icon"
    );
    assert!(
        bounds(cx, format!("stacked-{}", key(1).file_stem())).is_none(),
        "the first PR's stack icon is the toggle"
    );
    cx.simulate_click(toggle.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(
        bounds(cx, format!("stack-toggle-{}", key(1).file_stem()))
            .unwrap()
            .size,
        toggle.size,
        "opening the stack does not move the title"
    );
    let selected = |cx: &mut VisualTestContext| cx.update(|_, cx| state.read(cx).selected.clone());
    assert_eq!(selected(cx), None, "the toggle does not open the PR");
    assert!(bounds(cx, format!("stack-toggle-{}", key(1).file_stem())).is_some());
    assert!(bounds(cx, format!("stacked-{}", key(2).file_stem())).is_some());
    assert!(bounds(cx, format!("stack-hidden-{}", key(1).file_stem())).is_none());
    let y = |n: u64, cx: &mut VisualTestContext| {
        bounds(cx, format!("pr-row-{}", key(n).file_stem()))
            .unwrap()
            .origin
            .y
    };
    assert!(y(1, cx) < y(2, cx));
    let title_x = |n: u64, cx: &mut VisualTestContext| {
        bounds(cx, format!("title-{}", key(n).file_stem()))
            .unwrap()
            .origin
            .x
    };
    assert_eq!(
        title_x(1, cx),
        title_x(2, cx),
        "a stack is joined by its line, not indented"
    );

    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(2), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, format!("stack-{}", key(1).file_stem())).is_none());
    let toggle = bounds(cx, "pr-stack-toggle".into()).unwrap();
    cx.simulate_click(toggle.center(), Modifiers::default());
    cx.run_until_parked();
    let row = |n: u64, cx: &mut VisualTestContext| {
        bounds(cx, format!("stack-{}", key(n).file_stem())).expect("stack row")
    };
    assert!(row(1, cx).origin.y < row(9, cx).origin.y);
    assert!(row(9, cx).origin.y < row(2, cx).origin.y);
    let center = row(9, cx).center();
    cx.simulate_click(center, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(selected(cx), Some(key(2)), "not listed, so not opened");
    let link = bounds(cx, format!("stack-github-{}", key(9).file_stem())).expect("link");
    cx.simulate_click(link.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(cx.opened_url(), Some(key(9).html_url()));
    let link = bounds(cx, format!("stack-github-{}", key(1).file_stem())).expect("link");
    cx.simulate_click(link.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(cx.opened_url(), Some(key(1).html_url()));
    assert_eq!(
        selected(cx),
        Some(key(2)),
        "the link does not open the PR here"
    );
    let center = row(1, cx).center();
    cx.simulate_click(center, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(selected(cx), Some(key(1)));
    assert!(bounds(cx, "pr-stack".into()).is_some());

    let toggle = bounds(cx, format!("stack-toggle-{}", key(1).file_stem())).unwrap();
    cx.simulate_click(toggle.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(row_of(2, cx).is_none(), "folded again");
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(2), cx)));
    cx.run_until_parked();
    assert!(row_of(2, cx).is_some(), "the selected PR stays in sight");
}

#[gpui::test]
fn note_text_is_rendered_as_markdown(cx: &mut TestAppContext) {
    let height = |summary: &str, cx: &mut TestAppContext| {
        let mut s = state();
        let mut n = note("Docs", None);
        n.summary = summary.into();
        s.records.get_mut(&key(1)).unwrap().note = Some(n);
        let (root, cx) = setup_with(cx, s);
        let state = cx.update(|_, cx| root.read(cx).state.clone());
        cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
        cx.run_until_parked();
        bounds(cx, "note-summary".into())
            .expect("summary")
            .size
            .height
    };
    let plain = height("Cache", cx);
    let heading = height("# Cache", cx);
    assert!(heading > plain, "{heading:?} vs {plain:?}");
    let rich = height(
        "**reads** go to `Cache`\n\n- [x] done\n  - nested\n\n> quoted\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nlet x = 1;\n```",
        cx,
    );
    assert!(rich > plain * 6., "{rich:?} vs {plain:?}");
}

#[gpui::test]
fn code_blocks_copy_their_code(cx: &mut TestAppContext) {
    let mut s = state();
    let mut n = note("Docs", None);
    n.summary = "Run:\n\n```sh\ncargo test\n```".into();
    s.records.get_mut(&key(1)).unwrap().note = Some(n);
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let copy = bounds(cx, "copy-code".into()).expect("copy button");
    cx.simulate_click(copy.center(), Modifiers::default());
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("cargo test"));
}

#[gpui::test]
fn reviewers_are_listed_with_their_state(cx: &mut TestAppContext) {
    use periscope_core::pr::{Reviewer, ReviewerState};
    let mut s = state();
    s.prs[0].reviewers = vec![
        Reviewer {
            login: "alice".into(),
            state: ReviewerState::Approved,
            team: false,
        },
        Reviewer {
            login: "core".into(),
            state: ReviewerState::Pending,
            team: true,
        },
    ];
    let (_root, cx) = setup_with(cx, s);
    assert!(bounds(cx, format!("reviewers-{}", key(1).file_stem())).is_some());
    let avatar = bounds(cx, "avatar-alice".into()).unwrap();
    let badge = bounds(cx, format!("reviewer-badge-{}-alice", key(1).file_stem())).unwrap();
    assert!(
        badge.right() > avatar.right() && badge.bottom() > avatar.bottom(),
        "the state badge overlaps the avatar's bottom-right corner"
    );
    assert!(badge.origin.x < avatar.right() && badge.origin.y < avatar.bottom());
    assert!(bounds(cx, format!("reviewer-badge-{}-core", key(1).file_stem())).is_some());
    assert!(
        bounds(cx, "avatar-core".into()).is_none(),
        "a team has no avatar to fetch"
    );
    assert!(bounds(cx, format!("reviewers-{}", key(2).file_stem())).is_none());
}

#[gpui::test]
fn ci_is_listed(cx: &mut TestAppContext) {
    use periscope_core::pr::CiState;
    let mut s = state();
    s.prs[0].ci = Some(CiState::Failed);
    let (_root, cx) = setup_with(cx, s);
    assert!(bounds(cx, format!("ci-{}", key(1).file_stem())).is_some());
    assert!(bounds(cx, format!("ci-{}", key(2).file_stem())).is_none());
}

#[gpui::test]
fn search_past_its_limit_is_reported(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    server
        .mock("POST", "/graphql")
        .with_body(
            serde_json::json!({ "data": { "search": {
                "issueCount": 1500,
                "pageInfo": { "hasNextPage": false, "endCursor": null },
                "nodes": [{
                    "number": 1, "title": "PR 1",
                    "updatedAt": "2026-12-08T00:00:00Z", "headRefOid": "sha",
                    "author": { "login": "a" },
                    "repository": { "name": "elsewhere", "owner": { "login": "other" } }
                }]
            } } })
            .to_string(),
        )
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    assert!(bounds(cx, "list-truncated".into()).is_none());
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.start(cx)));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| state.read(cx).unlisted_total), Some(1500));
    assert!(bounds(cx, "list-truncated".into()).is_some());
}

#[gpui::test]
fn draft_is_marked(cx: &mut TestAppContext) {
    let mut s = state();
    s.prs[0].is_draft = true;
    let (_root, cx) = setup_with(cx, s);
    assert!(bounds(cx, format!("draft-{}", key(1).file_stem())).is_some());
    assert!(bounds(cx, format!("draft-{}", key(2).file_stem())).is_none());
}

#[gpui::test]
fn last_update_is_shown_as_an_age(cx: &mut TestAppContext) {
    let mut s = state();
    s.prs[1].updated_at = "not a time".into();
    let (_root, cx) = setup_with(cx, s);
    assert!(bounds(cx, format!("age-{}", key(1).file_stem())).is_some());
    assert!(bounds(cx, format!("age-{}", key(2).file_stem())).is_none());
}

#[gpui::test]
fn step_buttons_stay_put_while_stepping(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, note) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.note.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let at_start = bounds(cx, "step-next".into()).expect("step controls");
    for _ in 0..3 {
        cx.update(|_, cx| note.update(cx, |n, cx| n.step_by(1, cx)));
        assert_eq!(bounds(cx, "step-next".into()), Some(at_start));
    }
}

#[test]
fn dividers_are_found_within_their_band() {
    use crate::ui::root::divider_at;
    let sizes = [260., 520., 600.];
    assert_eq!(divider_at(262., 0., &sizes), Some(0));
    assert_eq!(divider_at(776., 0., &sizes), Some(1));
    assert_eq!(divider_at(400., 0., &sizes), None);
    assert_eq!(divider_at(1380., 0., &sizes), None);
}

#[gpui::test]
fn double_clicking_a_divider_restores_the_default_width(cx: &mut TestAppContext) {
    use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, point};
    let (root, cx) = setup(cx);
    let panes = cx.update(|_, cx| root.read(cx).panes.clone());
    let widths = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|_, cx| {
            panes
                .read(cx)
                .sizes()
                .iter()
                .map(|w| f32::from(*w))
                .collect::<Vec<_>>()
        })
    };
    cx.update(|window, cx| panes.update(cx, |s, cx| s.resize_panel(0, px(380.), window, cx)));
    let note_before = widths(cx)[2];
    assert_eq!(widths(cx)[0], 380.);

    let at = point(px(381.), px(300.));
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent {
            position: at,
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            position: at,
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count,
        });
    }
    cx.run_until_parked();
    let after = widths(cx);
    assert_eq!(after[0], crate::ui::root::PANE_WIDTHS[0]);
    assert_eq!(after[2], note_before, "only the list's split moves");
}

#[gpui::test]
fn call_tree_draws_boxes_that_fold(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let handler = bounds(cx, "call-h".into()).expect("entry point");
    let cache = bounds(cx, "call-c".into()).expect("callee");
    assert!(
        cache.left() > handler.left(),
        "a callee is indented under its caller"
    );
    assert!(bounds(cx, "call-l".into()).is_some());

    let toggle = bounds(cx, "call-toggle-h".into()).expect("fold control");
    cx.simulate_click(toggle.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "call-h".into()).is_some());
    assert!(bounds(cx, "call-c".into()).is_none());
    assert!(bounds(cx, "call-l".into()).is_none());
}

#[gpui::test]
fn agent_pane_hides_and_remembers(cx: &mut TestAppContext) {
    use crate::ui::root::ToggleAgentPane;
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "question-input".into()).is_some());
    let note = bounds(cx, format!("note-{}", key(1).file_stem())).unwrap();
    let agents = bounds(cx, "pane-agents".into()).unwrap();
    assert!(
        note.right() <= agents.left(),
        "the agent pane sits right of the note"
    );

    cx.dispatch_action(ToggleAgentPane);
    cx.run_until_parked();
    assert!(bounds(cx, "question-input".into()).is_none());
    let saved = cx.update(|_, cx| state.read(cx).store.load_settings().unwrap());
    assert!(!saved.agent_pane);

    cx.dispatch_action(ToggleAgentPane);
    cx.run_until_parked();
    assert!(bounds(cx, "question-input".into()).is_some());
}

#[gpui::test]
fn a_selection_of_lines_becomes_a_range_draft(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, pane) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.pr_pane.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.open_editor(
                &DiffLineRange::new("src/lib.rs", DiffSide::Original, 1, 1)
                    .with_end_side(DiffSide::Modified),
                window,
                cx,
            );
            let input = p.editor.as_ref().unwrap().input.clone();
            input.update(cx, |s, cx| s.set_value("Both sides", window, cx));
            p.save_draft(cx);
        })
    });
    cx.run_until_parked();
    let comment = cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].comment.clone());
    assert_eq!(
        (
            comment.start_line,
            comment.start_side,
            comment.line,
            comment.side
        ),
        (Some(1), Some(Side::Left), 1, Side::Right)
    );
    let id = cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].id);
    assert!(bounds(cx, format!("draft-{id}")).is_some());
}

#[gpui::test]
fn the_lines_a_draft_is_written_on_stay_selected(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, pane) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.pr_pane.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let range = DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 2);
    let decoration = cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.open_editor(&range, window, cx);
            let e = p.editor.as_ref().unwrap();
            e.decoration(cx)
                .map(|d| (d.range().clone(), d.background()))
        })
    });
    let selected = cx.update(|_, cx| {
        crate::theme::c(crate::theme::palette(cx).accent).opacity(crate::theme::alpha::SELECTED)
    });
    assert_eq!(decoration, Some((range, Some(selected))));

    // One line needs no fill: the editor sits right under it.
    let one = cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.open_editor(
                &DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 1),
                window,
                cx,
            );
            p.editor.as_ref().unwrap().decoration(cx).is_none()
        })
    });
    assert!(one);
}

#[gpui::test]
fn palette_runs_commands_and_finds_prs(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    cx.simulate_keystrokes("shift-cmd-p");
    cx.run_until_parked();
    assert!(bounds(cx, "command-palette".into()).is_some());

    cx.simulate_input("show diff");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let tab = cx.update(|_, cx| root.read(cx).pr_pane.read(cx).tab);
    assert_eq!(tab, PrTab::Diff);
    assert!(bounds(cx, "command-palette".into()).is_none());

    cx.simulate_keystrokes("shift-cmd-p");
    cx.run_until_parked();
    cx.simulate_input("periscope.pr.showComments");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let tab = cx.update(|_, cx| root.read(cx).pr_pane.read(cx).tab);
    assert_eq!(tab, PrTab::Comments);

    cx.simulate_keystrokes("shift-cmd-p");
    cx.run_until_parked();
    cx.simulate_input(&format!("#{}", key(2).number));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let selected = cx.update(|_, cx| root.read(cx).state.read(cx).selected.clone());
    assert_eq!(selected, Some(key(2)));
    assert!(bounds(cx, "command-palette".into()).is_none());

    cx.simulate_keystrokes("shift-cmd-p");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(bounds(cx, "command-palette".into()).is_none());
}

#[gpui::test]
fn unread_badge_clears_on_open_and_returns_on_activity(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let dot = |n| format!("unread-{}", key(n).file_stem());
    let title = |n| format!("title-{}", key(n).file_stem());
    assert!(bounds(cx, dot(1)).is_some());
    assert!(bounds(cx, dot(2)).is_some());
    let unread_title = bounds(cx, title(2)).unwrap();
    assert!(bounds(cx, dot(2)).unwrap().right() < unread_title.left());

    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(2), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, dot(2)).is_none());
    assert_eq!(
        bounds(cx, title(2)).unwrap().left(),
        unread_title.left(),
        "the title stays put when its dot goes"
    );
    assert!(bounds(cx, dot(1)).is_some());

    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.prs[1].updated_at = "2026-12-09T00:00:00Z".into();
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(
        bounds(cx, dot(2)).is_some(),
        "a comment after it was opened"
    );
    assert!(bounds(cx, dot(1)).is_none());
}

#[gpui::test]
fn usage_over_a_limit_pauses_automatic_reviews(cx: &mut TestAppContext) {
    use periscope_core::usage::{Quota, QuotaWindow};
    let mut s = state();
    s.quota = Quota {
        five_hour: Some(QuotaWindow {
            utilization: 0.6,
            resets_at: u64::MAX,
        }),
        seven_day: Some(QuotaWindow {
            utilization: 0.2,
            resets_at: u64::MAX,
        }),
    };
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    assert!(bounds(cx, "usage".into()).is_some());
    assert!(bounds(cx, "usage-paused".into()).is_none());

    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.settings.pause_at_five_hour = Some(50);
            cx.notify();
        })
    });
    assert!(cx.update(|_, cx| state.read(cx).auto_paused().is_some()));
    assert!(bounds(cx, "usage-paused".into()).is_some());
}

#[gpui::test]
fn find_in_the_note_pane(cx: &mut TestAppContext) {
    use crate::ui::root::{FindInPane, FindNext, FindPrevious};
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let note = bounds(cx, "pane-note".into()).unwrap();
    cx.simulate_click(note.center(), Modifiers::default());
    cx.dispatch_action(FindInPane);
    cx.run_until_parked();
    assert!(bounds(cx, "find-bar-note".into()).is_some());
    assert!(bounds(cx, "find-bar-pr".into()).is_none());

    // A key change, the focus and two review point details mention mtime.
    cx.simulate_input("MTIME");
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).note.clone());
    let at = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let f = &pane.read(cx).find;
            (f.current, f.matches.len())
        })
    };
    assert_eq!(at(cx), (0, 4));
    cx.dispatch_action(FindNext);
    cx.run_until_parked();
    assert_eq!(at(cx), (1, 4));
    cx.dispatch_action(FindPrevious);
    cx.dispatch_action(FindPrevious);
    cx.run_until_parked();
    assert_eq!(at(cx), (3, 4), "wraps around");

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(bounds(cx, "find-bar-note".into()).is_none());
    assert_eq!(at(cx), (3, 0));
    // The keys work again once the bar is closed.
    cx.simulate_keystrokes("cmd-f");
    cx.run_until_parked();
    assert!(bounds(cx, "find-bar-note".into()).is_some());
}

#[gpui::test]
fn find_in_the_diff(cx: &mut TestAppContext) {
    use crate::ui::root::FindInPane;
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let pr = bounds(cx, "pane-pr".into()).unwrap();
    cx.simulate_click(pr.center(), Modifiers::default());
    cx.dispatch_action(FindInPane);
    cx.run_until_parked();
    assert!(bounds(cx, "find-bar-pr".into()).is_some());
    cx.simulate_input("OLD");
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let found = cx.update(|_, cx| pane.read(cx).find.current_diff().cloned());
    let found = found.expect("a match in the diff");
    assert_eq!(
        (found.path.as_str(), found.old, found.line, found.span),
        ("src/lib.rs", true, 1, 0..3)
    );
    // The Description tab searches its Markdown instead.
    cx.update(|_, cx| pane.update(cx, |p, cx| p.set_tab(PrTab::Description, cx)));
    cx.run_until_parked();
    assert!(cx.update(|_, cx| pane.read(cx).find.matches.is_empty()));
}

#[gpui::test]
fn a_selection_is_quoted_into_the_question(cx: &mut TestAppContext) {
    use crate::ui::root::AddSelectionToConversation;
    let mut s = state();
    s.settings.agent_pane = false;
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let question = cx.update(|_, cx| {
        root.read(cx)
            .agents
            .read(cx)
            .question
            .read(cx)
            .input
            .clone()
    });
    let value =
        |cx: &mut VisualTestContext| cx.update(|_, cx| question.read(cx).value().to_string());

    // Nothing selected: nothing happens.
    let pr = bounds(cx, "pane-pr".into()).unwrap();
    cx.simulate_click(pr.center(), Modifiers::default());
    cx.dispatch_action(AddSelectionToConversation);
    cx.run_until_parked();
    assert_eq!(value(cx), "");

    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|_, cx| {
        let diff = pane.read(cx).diffs_for_test(&key(1)).unwrap();
        diff.update(cx, |d, cx| {
            d.set_selected_lines(
                Some(DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 1)),
                cx,
            )
        })
    });
    cx.run_until_parked();
    cx.dispatch_action(AddSelectionToConversation);
    cx.run_until_parked();
    assert_eq!(value(cx), "`src/lib.rs:1`:\n\n```\nnew\n```\n\n");
    let cursor = |cx: &mut VisualTestContext| cx.update(|_, cx| question.read(cx).cursor());
    assert_eq!(
        cursor(cx),
        value(cx).len(),
        "typing goes on after the quote"
    );
    assert!(
        cx.update(|_, cx| state.read(cx).settings.agent_pane),
        "pane opened"
    );

    // Text selected in the note is quoted after it.
    let note = bounds(cx, "pane-note".into()).unwrap();
    cx.simulate_click(note.center(), Modifiers::default());
    cx.update(|window, cx| {
        crate::ui::find::selected_text(crate::ui::find::Pane::Note, window, cx);
        let summary = crate::ui::find::drawn(crate::ui::find::Pane::Note)[0].clone();
        summary.update(cx, |s, cx| s.select_all(cx));
    });
    cx.dispatch_action(AddSelectionToConversation);
    cx.run_until_parked();
    let v = value(cx);
    assert!(
        v.starts_with("`src/lib.rs:1`:\n\n```\nnew\n```\n\nFrom the review note:\n\n> "),
        "{v}"
    );
    assert_eq!(cursor(cx), v.len());
}

#[gpui::test]
fn a_draft_comment_can_be_previewed(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.open_editor(
                &DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 1),
                window,
                cx,
            );
            let input = p.editor.as_ref().unwrap().input.clone();
            input.update(cx, |s, cx| {
                s.set_value(
                    "**bold**\n\n```rust\nlet a = 1;\n```\n\n```suggestion\nnewer\n```",
                    window,
                    cx,
                )
            });
        })
    });
    cx.run_until_parked();
    assert!(bounds(cx, "draft-preview-body".into()).is_none());
    let writing = bounds(cx, "draft-editor".into()).unwrap();

    cx.simulate_keystrokes("shift-cmd-v");
    cx.run_until_parked();
    assert!(bounds(cx, "draft-preview-body".into()).is_some());
    let change = bounds(cx, "suggestion-draft-preview-body-1".into()).expect("the suggestion");
    assert!(
        change.size.height > px(30.),
        "the line taken out and the one put in"
    );
    assert_ne!(bounds(cx, "draft-editor".into()).unwrap(), writing);

    // Back to writing; the text is kept.
    cx.simulate_keystrokes("shift-cmd-v");
    cx.run_until_parked();
    assert!(bounds(cx, "draft-preview-body".into()).is_none());
    let text = cx.update(|_, cx| {
        pane.read(cx)
            .editor
            .as_ref()
            .unwrap()
            .input
            .read(cx)
            .value()
            .to_string()
    });
    assert!(text.starts_with("**bold**"));
}

#[gpui::test]
fn a_suggestion_of_the_commented_lines_is_inserted(cx: &mut TestAppContext) {
    let mut s = state();
    if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
        files[0].patch = Some("@@ -1,2 +1,3 @@\n-old\n+new\n+  more\n same".into());
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let open = |cx: &mut VisualTestContext, side: DiffSide, start: usize, end: usize| {
        cx.update(|window, cx| {
            pane.update(cx, |p, cx| {
                let range = DiffLineRange::new("src/lib.rs", side, start, end);
                p.open_editor(&range, window, cx)
            })
        });
        cx.run_until_parked();
    };
    let value = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let editor = pane.read(cx).editor.as_ref().unwrap();
            editor.input.read(cx).value().to_string()
        })
    };

    open(cx, DiffSide::Modified, 1, 2);
    cx.simulate_input("How about");
    let button = bounds(cx, "draft-suggest".into()).expect("the button");
    cx.simulate_click(button.center(), Modifiers::default());
    cx.run_until_parked();
    // Typing goes on at the end of the code.
    cx.simulate_input("!");
    cx.run_until_parked();
    assert_eq!(value(cx), "How about\n```suggestion\nnew\n  more!\n```\n");
    // Nothing to insert into while the comment is shown rendered.
    cx.simulate_keystrokes("shift-cmd-v");
    cx.run_until_parked();
    assert!(bounds(cx, "draft-suggest".into()).is_none());

    open(cx, DiffSide::Modified, 3, 3);
    cx.simulate_keystrokes("cmd-g");
    cx.run_until_parked();
    assert_eq!(value(cx), "```suggestion\nsame\n```\n");

    // In a comment closed unsent, the block goes after what was written.
    open(cx, DiffSide::Modified, 1, 1);
    cx.simulate_input("Rename it");
    open(cx, DiffSide::Modified, 3, 3);
    open(cx, DiffSide::Modified, 1, 1);
    cx.simulate_keystrokes("cmd-g");
    cx.run_until_parked();
    assert_eq!(value(cx), "Rename it\n```suggestion\nnew\n```\n");

    // GitHub takes no suggestion on a deleted line or a whole file.
    open(cx, DiffSide::Original, 1, 1);
    assert!(bounds(cx, "draft-suggest".into()).is_none());
    cx.simulate_keystrokes("cmd-g");
    cx.run_until_parked();
    assert_eq!(value(cx), "");
    cx.update(|window, cx| pane.update(cx, |p, cx| p.open_file_editor("src/lib.rs", window, cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "draft-suggest".into()).is_none());
}

#[gpui::test]
fn a_reply_to_a_thread_takes_a_suggestion(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _mocks = thread_mocks(&mut server);
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let threads = cx.update(|_, cx| root.read(cx).pr_pane.read(cx).threads.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    cx.update(|window, cx| {
        threads.update(cx, |t, cx| {
            t.start_reply(ReplyTarget::Thread(12), window, cx)
        })
    });
    cx.run_until_parked();
    let value = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| threads.read(cx).input.read(cx).value().to_string())
    };
    cx.simulate_keystrokes("cmd-g");
    cx.run_until_parked();
    assert_eq!(value(cx), "```suggestion\nnew\n```\n");

    cx.update(|window, cx| {
        let input = threads.read(cx).input.clone();
        input.update(cx, |s, cx| s.set_value("", window, cx))
    });
    let button = bounds(cx, "reply-suggest".into()).expect("the button");
    cx.simulate_click(button.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(value(cx), "```suggestion\nnew\n```\n");
}

/// Opens the draft editor on line 1 of the new file with `body` typed in.
fn type_comment(root: &Entity<RootView>, cx: &mut VisualTestContext, body: &str) {
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.open_editor(
                &DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 1),
                window,
                cx,
            );
            let input = p.editor.as_ref().unwrap().input.clone();
            input.update(cx, |s, cx| s.set_value(body.to_string(), window, cx));
        })
    });
    cx.run_until_parked();
}

#[gpui::test]
fn comments_go_to_the_review_or_out_on_their_own(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _detail = pr_detail_mock(&mut server);
    let single = server
        .mock("POST", "/repos/acme/app/pulls/1/comments")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({
            "commit_id": format!("{:040}", 1),
            "path": "src/lib.rs",
            "line": 1,
            "side": "RIGHT",
            "body": "Right now",
        })))
        .with_status(201)
        .with_body("{}")
        .expect(1)
        .create();
    let review = server
        .mock("POST", "/repos/acme/app/pulls/1/reviews")
        .expect(0)
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let drafts = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            state
                .read(cx)
                .drafts
                .get(&key(1))
                .map(|d| d.iter().map(|d| d.comment.body.clone()).collect::<Vec<_>>())
                .unwrap_or_default()
        })
    };

    // Cmd-Enter keeps it for the review.
    type_comment(&root, cx, "Later");
    cx.simulate_keystrokes("cmd-enter");
    cx.run_until_parked();
    assert_eq!(drafts(cx), vec!["Later"]);
    assert!(bounds(cx, "draft-editor".into()).is_none());

    // Shift-Cmd-Enter posts it alone.
    type_comment(&root, cx, "Right now");
    cx.simulate_keystrokes("shift-cmd-enter");
    cx.run_until_parked();
    single.assert();
    review.assert();
    assert_eq!(drafts(cx), vec!["Later"]);
    assert!(bounds(cx, "draft-editor".into()).is_none());
    assert!(cx.update(|_, cx| state.read(cx).comment_errors.is_empty()));
}

#[gpui::test]
fn a_refused_single_comment_is_kept_as_a_draft(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _detail = pr_detail_mock(&mut server);
    let single = server
        .mock("POST", "/repos/acme/app/pulls/1/comments")
        .with_status(422)
        .with_body(r#"{"message":"line must be part of the diff"}"#)
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    type_comment(&root, cx, "Refused");
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|_, cx| pane.update(cx, |p, cx| p.post_comment(cx)));
    cx.run_until_parked();
    single.assert();
    cx.update(|_, cx| {
        let s = state.read(cx);
        assert_eq!(s.drafts[&key(1)][0].comment.body, "Refused");
        assert!(s.comment_errors[&key(1)].contains("line must be part of the diff"));
    });
    assert!(bounds(cx, "comment-error".into()).is_some());
}

#[gpui::test]
fn reactions_show_who_reacted_and_toggle(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _mocks = thread_mocks(&mut server);
    let remove = server
        .mock("POST", "/graphql")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({
            "variables": { "subject": "RC_13", "content": "HEART" }
        })))
        .with_body(r#"{"data":{"removeReaction":{"clientMutationId":null}}}"#)
        .expect(1)
        .create();
    let add = server
        .mock("POST", "/repos/acme/app/issues/comments/21/reactions")
        .match_body(mockito::Matcher::Json(
            serde_json::json!({ "content": "+1" }),
        ))
        .with_status(500)
        .with_body("{}")
        .expect(1)
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    // Tall enough that the conversation, under the reviews, is in view.
    cx.simulate_resize(size(px(1800.), px(1400.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowComments);
    cx.run_until_parked();

    // Counts for every kind someone used; the viewer's own are marked.
    assert!(bounds(cx, "reaction-r13-heart-mine".into()).is_some());
    assert!(bounds(cx, "reaction-i21-thumbs_up".into()).is_some());
    assert!(
        bounds(cx, "reaction-i21-eyes".into()).is_none(),
        "no one used it"
    );
    let groups = |cx: &mut VisualTestContext, target| {
        cx.update(|_, cx| match &state.read(cx).threads[&key(1)] {
            ThreadsBody::Loaded { reactions, .. } => reactions
                .get(&target)
                .map(|r| {
                    r.groups
                        .iter()
                        .map(|g| (g.reaction, g.count, g.viewer))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default(),
            other => panic!("{other:?}"),
        })
    };
    assert_eq!(
        groups(cx, ReactionTarget::ReviewComment(13)),
        vec![(Reaction::Heart, 2, true)]
    );

    // Clicking the viewer's own takes it back.
    let heart = bounds(cx, "reaction-r13-heart-mine".into()).unwrap();
    cx.simulate_click(heart.center(), Modifiers::default());
    cx.run_until_parked();
    remove.assert();

    // Another's is joined; GitHub refuses, so the count goes back.
    let thumbs = bounds(cx, "reaction-i21-thumbs_up".into()).unwrap();
    cx.simulate_click(thumbs.center(), Modifiers::default());
    cx.run_until_parked();
    add.assert();
    assert_eq!(
        groups(cx, ReactionTarget::IssueComment(21)),
        vec![(Reaction::ThumbsUp, 1, false)]
    );
    assert!(cx.update(|_, cx| state.read(cx).thread_errors.contains_key(&key(1))));
}

#[gpui::test]
fn comment_permalinks_open_and_copy(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _mocks = thread_mocks(&mut server);
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    // Tall enough that the conversation, under the reviews, is in view.
    cx.simulate_resize(size(px(1800.), px(1400.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowComments);
    cx.run_until_parked();

    let click = |cx: &mut VisualTestContext, selector: &str| {
        let b = bounds(cx, selector.into()).expect(selector);
        cx.simulate_click(b.center(), Modifiers::default());
        cx.run_until_parked();
    };
    click(cx, "open-link-comment-13");
    assert_eq!(cx.opened_url(), Some(key(1).review_comment_url(13)));
    click(cx, "open-link-comment-21");
    assert_eq!(cx.opened_url(), Some(key(1).issue_comment_url(21)));
    click(cx, "open-link-review-body-51");
    assert_eq!(cx.opened_url(), Some(key(1).review_url(51)));

    click(cx, "copy-link-comment-21");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(copied, Some(key(1).issue_comment_url(21)));
}

#[gpui::test]
fn emoji_are_completed_after_a_colon(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.open_editor(
                &DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 1),
                window,
                cx,
            )
        })
    });
    cx.run_until_parked();
    let text = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            pane.read(cx)
                .editor
                .as_ref()
                .unwrap()
                .input
                .read(cx)
                .value()
                .to_string()
        })
    };

    cx.simulate_input("Nice :rocke");
    cx.run_until_parked();
    assert!(bounds(cx, "emoji-choices".into()).is_some());
    assert!(bounds(cx, "emoji-rocket".into()).is_some());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(text(cx), "Nice 🚀");
    assert!(bounds(cx, "emoji-choices".into()).is_none());

    // The arrows move the choice; Tab takes it.
    cx.simulate_input(" :eye");
    cx.run_until_parked();
    let second = cx.update(|_, cx| {
        pane.read(cx)
            .editor
            .as_ref()
            .unwrap()
            .emoji
            .as_ref()
            .unwrap()
            .choices[1]
    });
    cx.simulate_keystrokes("down down up tab");
    cx.run_until_parked();
    assert_eq!(text(cx), format!("Nice 🚀 {}", second.emoji));

    // Escape closes the choices and keeps the text; Enter is a new line again.
    cx.simulate_input(" :sm");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(bounds(cx, "emoji-choices".into()).is_none());
    assert!(
        bounds(cx, "draft-editor".into()).is_some(),
        "the draft stays"
    );
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(text(cx).ends_with(":sm\n"), "{:?}", text(cx));

    // A click on a choice takes it.
    cx.simulate_input(":tad");
    cx.run_until_parked();
    let tada = bounds(cx, "emoji-tada".into()).unwrap();
    cx.simulate_click(tada.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(text(cx).ends_with(":sm\n🎉"), "{:?}", text(cx));
}

#[gpui::test]
fn the_open_pr_is_fetched_again(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _threads = thread_mocks(&mut server);
    let detail = server
        .mock("GET", "/repos/acme/app/pulls/1")
        .with_body(format!(
            r#"{{"state":"open","title":"t","body":"Fresh description","head":{{"sha":"{:040}"}}}}"#,
            2
        ))
        .expect(1)
        .create();
    let files = server
        .mock("GET", "/repos/acme/app/pulls/1/files")
        .match_query(mockito::Matcher::Any)
        .with_body(
            serde_json::json!([{ "filename": "src/new.rs", "status": "added",
                "additions": 1, "deletions": 0, "patch": "@@ -0,0 +1 @@\n+fn new() {}" }])
            .to_string(),
        )
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let body = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| match &state.read(cx).bodies[&key(1)] {
            PrBody::Loaded { meta, files, .. } => (meta.body.clone(), files.len()),
            other => panic!("{other:?}"),
        })
    };
    let before = body(cx);
    assert_ne!(before.0, "Fresh description");
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();

    // A second request while the first is out starts nothing.
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.refresh_pr(key(1), cx);
            s.refresh_pr(key(1), cx);
        })
    });
    assert!(cx.update(|_, cx| state.read(cx).refreshing.contains(&key(1))));
    cx.run_until_parked();
    detail.assert();
    files.assert();
    assert_eq!(body(cx), ("Fresh description".to_string(), 1));
    assert!(!cx.update(|_, cx| state.read(cx).refreshing.contains(&key(1))));
    // The diff is built again from the new files.
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let diff = cx.update(|_, cx| pane.read(cx).diffs_for_test(&key(1)).unwrap());
    assert!(cx.update(|_, cx| {
        diff.read(cx)
            .has_line(&DiffLinePosition::new("src/new.rs", DiffSide::Modified, 1))
    }));
    assert!(bounds(cx, "refresh-error".into()).is_none());

    // A failure says so and keeps what is shown.
    detail.remove();
    let _failing = server
        .mock("GET", "/repos/acme/app/pulls/1")
        .with_status(500)
        .with_body("{}")
        .create();
    cx.dispatch_action(RefreshPr);
    cx.run_until_parked();
    assert!(bounds(cx, "refresh-error".into()).is_some());
    assert_eq!(body(cx), ("Fresh description".to_string(), 1));
}

#[gpui::test]
fn review_threads_show_under_their_lines_in_the_diff(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let comment = |id: u64, line: Option<u64>, side: &str, body: &str| {
        serde_json::json!({
            "id": id, "in_reply_to_id": null, "path": "src/lib.rs", "line": line, "side": side,
            "user": { "login": "dev" }, "body": body, "created_at": "2026-12-08T00:00:00Z"
        })
    };
    let _review = server
        .mock("GET", "/repos/acme/app/pulls/1/comments")
        .match_query(mockito::Matcher::Any)
        .with_body(
            serde_json::json!([
                comment(31, Some(1), "RIGHT", "On the new line"),
                comment(32, Some(1), "LEFT", "On the old line"),
                comment(33, None, "RIGHT", "Outdated one"),
                comment(34, Some(1), "RIGHT", "Settled one"),
            ])
            .to_string(),
        )
        .create();
    let _resolved = server
        .mock("POST", "/graphql")
        .match_body(mockito::Matcher::Regex("isResolved".into()))
        .with_body(
            serde_json::json!({ "data": { "repository": { "pullRequest": { "reviewThreads": { "nodes": [
                { "isResolved": true, "comments": { "nodes": [{ "databaseId": 34 }] } }
            ] } } } } })
            .to_string(),
        )
        .create();
    let _issue = server
        .mock("GET", "/repos/acme/app/issues/1/comments")
        .match_query(mockito::Matcher::Any)
        .with_body("[]")
        .create();
    let _reviews = server
        .mock("GET", "/repos/acme/app/pulls/1/reviews")
        .match_query(mockito::Matcher::Any)
        .with_body("[]")
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    // Tall enough that the last thread is in view under the pane labels.
    cx.simulate_resize(size(px(1800.), px(1000.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();

    let outdated = bounds(cx, "inline-thread-33".into()).expect("outdated, at the file's top");
    let left = bounds(cx, "inline-thread-32".into()).expect("under the removed line");
    let right = bounds(cx, "inline-thread-31".into()).expect("under the added line");
    assert!(outdated.top() < left.top(), "{outdated:?} {left:?}");
    assert!(left.top() < right.top(), "{left:?} {right:?}");

    // A resolved thread starts folded; its header unfolds it.
    let folded = bounds(cx, "inline-thread-34-resolved-folded".into()).expect("folded");
    assert!(folded.size.height < right.size.height);
    cx.simulate_click(
        point(folded.left() + px(20.), folded.top() + px(12.)),
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert!(bounds(cx, "inline-thread-34-resolved".into()).is_some());
    assert!(bounds(cx, "inline-thread-34-resolved-folded".into()).is_none());

    // And an open one folds.
    let right = bounds(cx, "inline-thread-31".into()).unwrap();
    cx.simulate_click(
        point(right.left() + px(20.), right.top() + px(12.)),
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert!(bounds(cx, "inline-thread-31-folded".into()).is_some());
}

#[gpui::test]
fn a_thread_in_the_comments_tab_jumps_to_its_lines(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let comment = |id: u64, line: Option<u64>, side: &str| {
        serde_json::json!({
            "id": id, "in_reply_to_id": null, "path": "src/lib.rs", "line": line, "side": side,
            "user": { "login": "dev" }, "body": "Look here", "created_at": "2026-12-08T00:00:00Z"
        })
    };
    let _review = server
        .mock("GET", "/repos/acme/app/pulls/1/comments")
        .match_query(mockito::Matcher::Any)
        .with_body(
            serde_json::json!([comment(41, Some(1), "LEFT"), comment(42, None, "RIGHT")])
                .to_string(),
        )
        .create();
    let _resolved = server
        .mock("POST", "/graphql")
        .match_body(mockito::Matcher::Regex("isResolved".into()))
        .with_body(
            serde_json::json!({ "data": { "repository": { "pullRequest": { "reviewThreads": { "nodes": [
                { "isResolved": true, "comments": { "nodes": [{ "databaseId": 41 }] } }
            ] } } } } })
            .to_string(),
        )
        .create();
    let _issue = server
        .mock("GET", "/repos/acme/app/issues/1/comments")
        .match_query(mockito::Matcher::Any)
        .with_body("[]")
        .create();
    let _reviews = server
        .mock("GET", "/repos/acme/app/pulls/1/reviews")
        .match_query(mockito::Matcher::Any)
        .with_body("[]")
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowComments);
    cx.run_until_parked();

    assert!(
        bounds(cx, "thread-location-42".into()).is_none(),
        "an outdated thread has no line to go to"
    );
    let link = bounds(cx, "thread-location-41".into()).expect("a link to the line");
    cx.simulate_click(link.center(), Modifiers::default());
    cx.run_until_parked();

    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    assert_eq!(cx.update(|_, cx| pane.read(cx).tab), PrTab::Diff);
    assert_eq!(
        cx.update(|_, cx| pane.read(cx).highlight.clone()),
        Some((
            key(1),
            DiffLineRange::new("src/lib.rs", DiffSide::Original, 1, 1)
        ))
    );
    assert!(
        bounds(cx, "inline-thread-41-resolved".into()).is_some(),
        "the resolved thread is unfolded"
    );
}

#[gpui::test]
fn lines_dragged_in_the_diff_are_quoted_into_the_question(cx: &mut TestAppContext) {
    use gpui::MouseButton;
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let question = cx.update(|_, cx| {
        root.read(cx)
            .agents
            .read(cx)
            .question
            .read(cx)
            .input
            .clone()
    });
    // Find the rows of the diff's lines, then drag across them in the new
    // side's code.
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let diff = bounds(cx, "pr-diff".into()).unwrap();
    let x = diff.center().x;
    let mut rows = Vec::new();
    let mut y = diff.top();
    while y < diff.bottom() {
        cx.simulate_mouse_move(point(x, y), None, Modifiers::default());
        cx.run_until_parked();
        let on = cx.update(|_, cx| pane.read(cx).hovered.clone());
        if let Some((_, at)) = on
            && rows.last().is_none_or(|(l, _)| *l != at.line())
        {
            rows.push((at.line(), y + px(4.)));
        }
        y += px(2.);
    }
    // A press and release on the line note where a text selection would be
    // dragged; the test platform makes no text selection itself.
    let at = point(diff.center().x, rows[0].1);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| pane.read(cx).hovered.is_some()),
        "on the line"
    );
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let dragged = cx.update(|_, cx| pane.read(cx).dragged.clone());
    let line = DiffLinePosition::new("src/lib.rs", DiffSide::Original, 1);
    assert_eq!(dragged, Some((key(1), line.clone(), Some(line))));

    cx.update(|_, cx| {
        let diff = pane.read(cx).diffs_for_test(&key(1)).unwrap();
        diff.update(cx, |d, cx| {
            d.set_selected_lines(
                Some(DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 1)),
                cx,
            )
        })
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("cmd->");
    cx.run_until_parked();
    let value = cx.update(|_, cx| question.read(cx).value().to_string());
    assert_eq!(value, "`src/lib.rs:1`:\n\n```\nnew\n```\n\n");
}

#[gpui::test]
fn the_pr_list_is_grouped_as_chosen(cx: &mut TestAppContext) {
    let mut s = state();
    s.prs[0].created_at = "2026-12-03T00:00:00Z".into();
    s.prs[1].created_at = "2026-12-01T00:00:00Z".into();
    let mut other = s.prs[0].clone();
    other.key = PrKey::new("acme", "api", 3);
    other.created_at = "2026-12-02T00:00:00Z".into();
    s.prs.push(other);
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let groups = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            crate::ui::pr_list::grouped(state.read(cx))
                .into_iter()
                .map(|(g, prs)| {
                    let numbers: Vec<u64> = prs.iter().map(|i| i.pr.key.number).collect();
                    (g.unwrap_or_default(), numbers)
                })
                .collect::<Vec<_>>()
        })
    };
    let group = |name: &str, numbers: &[u64]| (name.to_string(), numbers.to_vec());
    assert!(bounds(cx, "pr-grouping".into()).is_some());
    assert_eq!(
        groups(cx),
        vec![
            group("Docs", &[2]),
            group("Performance", &[1]),
            group("", &[3])
        ]
    );

    cx.dispatch_action(GroupByRepository);
    cx.run_until_parked();
    assert_eq!(
        groups(cx),
        vec![group("acme/api", &[3]), group("acme/app", &[1, 2])]
    );
    let saved = cx.update(|_, cx| state.read(cx).store.load_settings().unwrap());
    assert_eq!(saved.pr_grouping, PrGrouping::Repository);

    // Each day in the local time zone; the test's zone may move a PR a day.
    let day = |t: &str| crate::ui::pr_list::github_time(t)[..10].to_string();
    cx.dispatch_action(GroupByCreatedOldest);
    cx.run_until_parked();
    let oldest = groups(cx);
    assert_eq!(
        oldest
            .iter()
            .flat_map(|(_, n)| n.clone())
            .collect::<Vec<_>>(),
        vec![2, 3, 1]
    );
    assert_eq!(oldest[0].0, day("2026-12-01T00:00:00Z"));
    cx.dispatch_action(GroupByCreatedNewest);
    cx.run_until_parked();
    assert_eq!(
        groups(cx)
            .iter()
            .flat_map(|(_, n)| n.clone())
            .collect::<Vec<_>>(),
        vec![1, 3, 2]
    );
}

#[gpui::test]
fn a_draft_can_be_edited(cx: &mut TestAppContext) {
    let (root, cx) = setup_with(cx, state());
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    write_draft(&root, cx, 1, "Why new?");
    let id = cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].id);
    let body = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].comment.body.clone())
    };

    let edit = bounds(cx, format!("draft-edit-{id}")).unwrap();
    cx.simulate_click(edit.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "draft-editor".into()).is_some());
    assert!(
        bounds(cx, format!("draft-{id}")).is_none(),
        "replaced by the editor"
    );
    let input = cx.update(|_, cx| pane.read(cx).editor.as_ref().unwrap().input.clone());
    assert_eq!(cx.update(|_, cx| input.read(cx).value()), "Why new?");

    cx.update(|window, cx| input.update(cx, |s, cx| s.set_value("Why not reuse?", window, cx)));
    // As the cancel button does; the narrow test window clips it.
    cx.update(|_, cx| {
        pane.update(cx, |p, cx| {
            p.editor = None;
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert_eq!(body(cx), "Why new?", "cancel keeps the draft");
    assert!(bounds(cx, format!("draft-{id}")).is_some());

    let edit = bounds(cx, format!("draft-edit-{id}")).unwrap();
    cx.simulate_click(edit.center(), Modifiers::default());
    cx.run_until_parked();
    let input = cx.update(|_, cx| pane.read(cx).editor.as_ref().unwrap().input.clone());
    cx.update(|window, cx| input.update(cx, |s, cx| s.set_value("Why not reuse?", window, cx)));
    cx.update(|_, cx| pane.update(cx, |p, cx| p.save_draft(cx)));
    cx.run_until_parked();
    let drafts = cx.update(|_, cx| state.read(cx).drafts[&key(1)].clone());
    assert_eq!(drafts.len(), 1);
    assert_eq!((drafts[0].id, drafts[0].comment.line), (id, 1));
    assert_eq!(body(cx), "Why not reuse?");
}

#[gpui::test]
fn asking_scrolls_the_conversation_to_the_end(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, agents) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.agents.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let (input, question) = cx.update(|_, cx| {
        let q = agents.read(cx).question.clone();
        (q.read(cx).input.clone(), q)
    });
    let ask = |cx: &mut VisualTestContext, text: &str| {
        cx.update(|window, cx| {
            input.update(cx, |s, cx| s.set_value(text, window, cx));
            question.update(cx, |q, cx| q.ask(window, cx));
        });
        cx.run_until_parked();
    };
    let long = "Why?\n".repeat(8);
    for _ in 0..12 {
        ask(cx, &long);
    }
    let last_shown = |cx: &mut VisualTestContext| {
        let id = cx.update(|_, cx| state.read(cx).records[&key(1)].questions.last().unwrap().id);
        let messages = bounds(cx, "agent-messages".into()).unwrap();
        bounds(cx, format!("question-{}-{id}", key(1).file_stem())).is_some_and(|q| {
            q.bottom() <= messages.bottom() + px(1.) && q.bottom() > messages.top()
        })
    };

    // Scrolled back to the top, the latest question is out of sight.
    crate::ui::find::scroll_handle(crate::ui::find::Pane::Agent).set_offset(point(px(0.), px(0.)));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(!last_shown(cx));

    ask(cx, "And this?");
    assert!(last_shown(cx), "the question just asked is in view");
}

#[gpui::test]
fn cmd_enter_in_the_question_input_asks(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, agents) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.agents.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let input = bounds(cx, "question-input".into()).unwrap();
    cx.simulate_click(input.center(), Modifiers::default());
    cx.simulate_input("Why a mutex?");
    cx.simulate_keystrokes("cmd-enter");
    cx.run_until_parked();
    let asked = cx.update(|_, cx| {
        state.read(cx).records[&key(1)]
            .questions
            .iter()
            .map(|q| q.text.clone())
            .collect::<Vec<_>>()
    });
    assert_eq!(asked, vec!["Why a mutex?"]);
    let text = cx.update(|_, cx| agents.read(cx).question.read(cx).input.read(cx).value());
    assert!(text.is_empty());
}

#[gpui::test]
fn a_thread_in_the_diff_is_replied_to(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _mocks = thread_mocks(&mut server);
    let reply = server
        .mock("POST", "/repos/acme/app/pulls/1/comments/12/replies")
        .match_body(mockito::Matcher::Json(
            serde_json::json!({ "body": "Fixed." }),
        ))
        .with_status(201)
        .with_body("{}")
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let threads = cx.update(|_, cx| root.read(cx).pr_pane.read(cx).threads.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    assert!(bounds(cx, "reply-box".into()).is_none());

    cx.update(|window, cx| {
        threads.update(cx, |t, cx| {
            t.start_reply(ReplyTarget::Thread(12), window, cx)
        })
    });
    cx.run_until_parked();
    let card = bounds(cx, "inline-thread-12".into()).unwrap();
    let reply_box = bounds(cx, "reply-box".into()).expect("in the diff");
    assert!(card.contains(&reply_box.center()));
    cx.simulate_input("Fixed.");
    cx.simulate_keystrokes("cmd-enter");
    cx.run_until_parked();
    reply.assert();
    assert!(bounds(cx, "reply-box".into()).is_none());
}

#[gpui::test]
fn the_diff_files_are_a_folding_tree(cx: &mut TestAppContext) {
    let mut s = state();
    if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
        let mut f = files[0].clone();
        f.filename = "src/ui/a.rs".into();
        files.push(f);
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|_, cx| pane.update(cx, |p, _| p.tab = PrTab::Diff));
    cx.run_until_parked();
    assert!(bounds(cx, "dir-src".into()).is_some());
    let ui = bounds(cx, "dir-src/ui".into()).unwrap();
    assert!(bounds(cx, "file-src/ui/a.rs".into()).is_some());
    cx.simulate_click(ui.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "file-src/ui/a.rs".into()).is_none(), "folded");
    assert!(bounds(cx, "file-src/lib.rs".into()).is_some());
    let ui = bounds(cx, "dir-src/ui".into()).unwrap();
    cx.simulate_click(ui.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "file-src/ui/a.rs".into()).is_some(), "unfolded");
}

#[gpui::test]
fn generated_files_start_collapsed(cx: &mut TestAppContext) {
    let mut s = state();
    if let Some(PrBody::Loaded {
        files, generated, ..
    }) = s.bodies.get_mut(&key(1))
    {
        let mut f = files[0].clone();
        f.filename = "src/gen.rs".into();
        files.push(f);
        generated.insert("src/gen.rs".into());
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|_, cx| pane.update(cx, |p, _| p.tab = PrTab::Diff));
    cx.run_until_parked();
    // The diff is built when the pane is drawn.
    assert!(bounds(cx, "pr-diff".into()).is_some());
    let diff = cx
        .update(|_, cx| pane.read(cx).diffs_for_test(&key(1)))
        .unwrap();
    cx.update(|_, cx| {
        let d = diff.read(cx);
        assert!(d.is_file_collapsed("src/gen.rs"));
        assert!(!d.is_file_collapsed("src/lib.rs"));
    });
}

#[gpui::test]
fn the_diff_files_are_filtered_by_name(cx: &mut TestAppContext) {
    let mut s = state();
    if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
        let mut f = files[0].clone();
        f.filename = "src/ui/a.rs".into();
        files.push(f);
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|_, cx| pane.update(cx, |p, _| p.tab = PrTab::Diff));
    cx.run_until_parked();
    let filter = bounds(cx, "diff-files-filter".into()).unwrap();
    cx.simulate_click(filter.center(), Modifiers::default());
    cx.simulate_input("A.RS");
    cx.run_until_parked();
    assert!(bounds(cx, "file-src/lib.rs".into()).is_none());
    assert!(bounds(cx, "file-src/ui/a.rs".into()).is_some());
    assert!(
        bounds(cx, "dir-src/ui".into()).is_some(),
        "its folder stays"
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(bounds(cx, "file-src/lib.rs".into()).is_some(), "cleared");
}

#[gpui::test]
fn a_review_point_is_quoted_into_the_question(cx: &mut TestAppContext) {
    use crate::ui::root::QuoteReviewPoint;
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let question = cx.update(|_, cx| {
        root.read(cx)
            .agents
            .read(cx)
            .question
            .read(cx)
            .input
            .clone()
    });
    let value =
        |cx: &mut VisualTestContext| cx.update(|_, cx| question.read(cx).value().to_string());

    // The command quotes the first review point when none was clicked.
    cx.dispatch_action(QuoteReviewPoint);
    cx.run_until_parked();
    let v = value(cx);
    assert!(
        v.starts_with("Review point (must) at `src/config.rs:42`:\n\n> **mtime is read after the file**\n>\n> If the file changes"),
        "{v}"
    );
    assert!(cx.update(|window, cx| {
        gpui::Focusable::focus_handle(question.read(cx), cx).is_focused(window)
    }));

    // The command quotes the review point last clicked.
    let scroll = crate::ui::find::scroll_handle(crate::ui::find::Pane::Note);
    let pane = bounds(cx, "pane-note".into()).unwrap();
    let top = bounds(cx, "point-nit".into()).unwrap().top();
    scroll.set_offset(point(px(0.), pane.top() + px(100.) - top));
    cx.run_until_parked();
    let point = bounds(cx, "point-nit".into()).unwrap();
    cx.simulate_click(point.center(), Modifiers::default());
    cx.dispatch_action(QuoteReviewPoint);
    cx.run_until_parked();
    let v = value(cx);
    assert!(
        v.contains("\n\nReview point (nit) at `tests/config.rs:10`:\n\n> **Test name**"),
        "{v}"
    );
}

#[gpui::test]
fn mermaid_blocks_are_drawn(cx: &mut TestAppContext) {
    let mut s = state();
    let note = s.records.get_mut(&key(1)).unwrap().note.as_mut().unwrap();
    note.summary = "Flow:\n\n```mermaid\nflowchart LR\n  A[Write] --> B[Review]\n```\n\nBroken:\n\n```mermaid\nflowchart LR\n  A -->\n```\n".into();
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let id = "note-summary-1";
    let drawn = bounds(cx, format!("mermaid-{id}")).expect("drawn");
    assert!(drawn.size.height > px(40.), "{drawn:?}");
    assert!(bounds(cx, "mermaid-error-note-summary-3".into()).is_some());

    let toggle = bounds(cx, format!("mermaid-toggle-{id}")).unwrap();
    cx.simulate_click(toggle.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(
        bounds(cx, format!("mermaid-{id}")).is_none(),
        "source shown"
    );
    let toggle = bounds(cx, format!("mermaid-toggle-{id}")).unwrap();
    cx.simulate_click(toggle.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(
        bounds(cx, format!("mermaid-{id}")).is_some(),
        "diagram again"
    );
}

#[gpui::test]
fn svg_blocks_in_an_answer_are_drawn(cx: &mut TestAppContext) {
    let mut s = state();
    s.records
        .get_mut(&key(1))
        .unwrap()
        .questions
        .push(periscope_core::record::Question {
            id: 7,
            asked_at: "2026-12-09T00:00:00Z".into(),
            text: "Draw it".into(),
            head_sha: None,
            answer: Some(
                "Layout:\n\n```svg\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"80\" viewBox=\"0 0 200 80\"><rect width=\"200\" height=\"80\" fill=\"#4a90d9\"/></svg>\n```\n\nBroken:\n\n```svg\n<svg\n```\n"
                    .into(),
            ),
            error: None,
        });
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let id = format!("question-{}-7-answer", key(1).file_stem());
    let drawn = bounds(cx, format!("mermaid-{id}-1")).expect("drawn");
    assert!(drawn.size.height > px(40.), "{drawn:?}");
    assert!(bounds(cx, format!("mermaid-error-{id}-3")).is_some());
}

#[gpui::test]
fn a_wide_diagram_keeps_its_proportions_and_opens_enlarged(cx: &mut TestAppContext) {
    let mut s = state();
    s.records
        .get_mut(&key(1))
        .unwrap()
        .questions
        .push(periscope_core::record::Question {
            id: 7,
            asked_at: "2026-12-09T00:00:00Z".into(),
            text: "Draw it".into(),
            head_sha: None,
            answer: Some(
                "```svg\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4000\" height=\"400\"><rect width=\"4000\" height=\"400\" fill=\"#4a90d9\"/></svg>\n```\n"
                    .into(),
            ),
            error: None,
        });
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let id = format!("question-{}-7-answer", key(1).file_stem());
    // Shrunk to the pane's width, it is as tall as its proportions make
    // it, with no empty space under it.
    let drawn = bounds(cx, format!("mermaid-{id}-0")).expect("drawn");
    let ratio = f32::from(drawn.size.width) / f32::from(drawn.size.height);
    assert!(drawn.size.width < px(4000.), "{drawn:?}");
    assert!(ratio > 6., "{drawn:?}");

    let viewer = || {
        let root = root.clone();
        move |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| root.read(cx).diagram.as_ref().map(|(v, _)| v.clone()))
        }
    };
    let enlarge = bounds(cx, format!("mermaid-enlarge-{id}-0")).unwrap();
    cx.simulate_click(enlarge.center(), Modifiers::default());
    cx.run_until_parked();
    let v = viewer()(cx).expect("enlarged");
    let stage = bounds(cx, "diagram-stage".into()).unwrap();
    let fit = cx.update(|_, cx| v.read(cx).zoom).expect("fitted");
    assert!(
        (fit - f32::from(stage.size.width) / 4000.).abs() < 0.01,
        "{fit} {stage:?}"
    );

    cx.simulate_keystrokes("cmd-=");
    let zoomed = cx.update(|_, cx| v.read(cx).zoom).unwrap();
    assert!(zoomed > fit, "{zoomed} {fit}");
    cx.simulate_keystrokes("cmd-0");
    assert_eq!(cx.update(|_, cx| v.read(cx).zoom), Some(1.));
    cx.simulate_keystrokes("shift-cmd-0");
    assert_eq!(cx.update(|_, cx| v.read(cx).zoom), Some(fit));

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(viewer()(cx).is_none(), "closed");

    // A click on the diagram opens it too, and a click outside closes it.
    let drawn = bounds(cx, format!("mermaid-{id}-0")).unwrap();
    cx.simulate_click(drawn.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(viewer()(cx).is_some());
    cx.simulate_click(point(px(2.), px(2.)), Modifiers::default());
    cx.run_until_parked();
    assert!(viewer()(cx).is_none(), "closed by a click outside");
}

#[gpui::test]
fn a_small_diagram_is_framed_at_its_own_height(cx: &mut TestAppContext) {
    let mut s = state();
    s.records
        .get_mut(&key(1))
        .unwrap()
        .questions
        .push(periscope_core::record::Question {
            id: 7,
            asked_at: "2026-12-09T00:00:00Z".into(),
            text: "Draw it".into(),
            head_sha: None,
            answer: Some(
                "```svg\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"120\"><rect width=\"100\" height=\"120\" fill=\"#4a90d9\"/></svg>\n```\n"
                    .into(),
            ),
            error: None,
        });
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let id = format!("question-{}-7-answer", key(1).file_stem());
    // Narrower than the pane, it is drawn at its own size and its frame is
    // only as tall as the drawing and the frame's padding.
    let drawn = bounds(cx, format!("mermaid-{id}-0")).expect("drawn");
    assert!(drawn.size.width > px(200.), "{drawn:?}");
    assert!(drawn.size.height < px(140.), "{drawn:?}");
    let image = bounds(cx, format!("mermaid-image-{id}-0")).expect("image");
    assert_eq!(image.size, gpui::size(px(100.), px(120.)), "{image:?}");
    assert!(
        (f32::from(image.center().x) - f32::from(drawn.center().x)).abs() < 1.,
        "centered: {image:?} {drawn:?}"
    );
}

#[gpui::test]
fn a_code_location_in_an_answer_opens_the_diff(cx: &mut TestAppContext) {
    let mut s = state();
    s.records
        .get_mut(&key(1))
        .unwrap()
        .questions
        .push(periscope_core::record::Question {
            id: 7,
            asked_at: "2026-12-09T00:00:00Z".into(),
            text: "Where?".into(),
            head_sha: None,
            answer: Some("src/lib.rs:1".into()),
            error: None,
        });
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let question = bounds(cx, format!("question-{}-7", key(1).file_stem())).unwrap();
    cx.simulate_click(
        point(question.left() + px(30.), question.bottom() - px(8.)),
        Modifiers::default(),
    );
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let (tab, highlight) = cx.update(|_, cx| {
        let p = pane.read(cx);
        (p.tab, p.highlight.clone())
    });
    assert_eq!(tab, PrTab::Diff);
    let (_, range) = highlight.expect("marked lines");
    assert_eq!(range.path().as_ref(), "src/lib.rs");
    assert_eq!((range.start(), range.end()), (1, 1));
}

#[gpui::test]
fn whitespace_changes_can_be_hidden(cx: &mut TestAppContext) {
    use crate::ui::root::ToggleHideWhitespace;
    let mut s = state();
    if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
        let mut f = files[0].clone();
        f.filename = "src/ws.rs".into();
        f.patch = Some("@@ -1 +1 @@\n-a  b\n+a b".into());
        files.push(f);
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let shown = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            pane.read(cx)
                .diffs_for_test(&key(1))
                .unwrap()
                .read(cx)
                .has_line(&DiffLinePosition::new("src/ws.rs", DiffSide::Modified, 1))
        })
    };
    assert!(shown(cx));
    cx.dispatch_action(ToggleHideWhitespace);
    cx.run_until_parked();
    assert!(cx.update(|_, cx| state.read(cx).settings.hide_whitespace));
    assert!(!shown(cx), "a whitespace-only change is gone");
    cx.dispatch_action(ToggleHideWhitespace);
    cx.run_until_parked();
    assert!(shown(cx));
}

#[gpui::test]
fn a_permalink_shows_its_code(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let file = server
        .mock("GET", "/repos/acme/app/contents/src/x.go")
        .match_query(mockito::Matcher::UrlEncoded("ref".into(), "62ac2e6".into()))
        .match_header("authorization", "Bearer t")
        .with_body("package x\n\nfunc A() {}\nfunc B() {}\n")
        .expect(1)
        .create();
    let missing = server
        .mock("GET", "/repos/acme/app/contents/src/gone.go")
        .match_query(mockito::Matcher::Any)
        .with_status(404)
        .with_body(r#"{"message":"Not Found"}"#)
        .create();
    let mut s = state_with_github(server.url());
    if let Some(PrBody::Loaded { meta, .. }) = s.bodies.get_mut(&key(1)) {
        meta.body = "See https://github.com/acme/app/blob/62ac2e6/src/x.go#L3-L4 and \
                     https://github.com/acme/app/blob/62ac2e6/src/gone.go#L1"
            .into();
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(crate::ui::root::ShowDescription);
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let id = format!("md-{}", key(1).file_stem());
    assert!(
        bounds(cx, format!("permalink-{id}-0")).is_some(),
        "the code is shown"
    );
    assert!(
        bounds(cx, format!("permalink-{id}-1")).is_none(),
        "a missing file stays a link"
    );
    file.assert();
    missing.assert();
}

#[gpui::test]
fn diagram_nodes_grow_to_hold_long_names(cx: &mut TestAppContext) {
    let mut s = state();
    let scene = &mut s
        .records
        .get_mut(&key(1))
        .unwrap()
        .note
        .as_mut()
        .unwrap()
        .diagram
        .as_mut()
        .expect("the fixture has a diagram")
        .scenes[0];
    let (long, short) = (scene.nodes[0].id.clone(), scene.nodes[1].id.clone());
    scene.nodes[0].label = "AlexaFuncs.createResponseWithApplianceProperties".into();
    scene.nodes[0].sub = Some("新規: type==='AC' || LIGHT\n照明 powerState (変更)".into());
    scene.nodes[1].label = "A".into();
    scene.nodes[1].sub = None;
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let grown = bounds(cx, format!("diagram-node-{long}")).expect("the long node");
    let plain = bounds(cx, format!("diagram-node-{short}")).expect("the short node");
    assert!(grown.size.width > plain.size.width, "{grown:?} {plain:?}");
    assert!(
        grown.size.height > plain.size.height,
        "wrapped onto more lines"
    );
    assert!(grown.size.width <= px(260.), "it wraps rather than grow on");
}

#[gpui::test]
fn the_line_under_the_pointer_is_kept_moving_up(cx: &mut TestAppContext) {
    let mut s = state();
    if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
        files[0].patch = Some("@@ -1,3 +1,3 @@\n a\n-old\n+new\n c".into());
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let diff = bounds(cx, "pr-diff".into()).unwrap();
    let hovered = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| pane.read(cx).hovered.clone().map(|(_, at)| at))
    };
    let mut rows = Vec::new();
    let mut y = diff.top();
    while y < diff.bottom() && rows.len() < 2 {
        cx.simulate_mouse_move(point(diff.center().x, y), None, Modifiers::default());
        cx.run_until_parked();
        if let Some(at) = hovered(cx)
            && rows.last().is_none_or(|(l, _)| *l != at)
        {
            rows.push((at, y + px(4.)));
        }
        y += px(2.);
    }
    let [(upper, upper_y), (_, lower_y)] = rows.try_into().expect("two rows");
    cx.simulate_mouse_move(point(diff.center().x, lower_y), None, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(point(diff.center().x, upper_y), None, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(hovered(cx), Some(upper));
    cx.simulate_mouse_move(
        point(diff.left() - px(50.), upper_y),
        None,
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert_eq!(hovered(cx), None, "off the diff");
}

#[gpui::test]
fn a_draft_shows_the_code_of_its_permalink(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _file = server
        .mock("GET", "/repos/acme/app/contents/src/x.go")
        .match_query(mockito::Matcher::Any)
        .with_body("package x\n\nfunc A() {}\n")
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    write_draft(
        &root,
        cx,
        1,
        "Like https://github.com/acme/app/blob/62ac2e6/src/x.go#L3",
    );
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let id = cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].id);
    assert!(
        bounds(cx, format!("permalink-draft-body-{id}-0")).is_some(),
        "the code under the draft"
    );
}

#[gpui::test]
fn ctrl_p_and_ctrl_n_move_between_lines(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let input = cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.open_editor(
                &DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 1),
                window,
                cx,
            );
            let input = p.editor.as_ref().unwrap().input.clone();
            input.update(cx, |s, cx| {
                s.set_value("first\nsecond", window, cx);
                s.focus(window, cx);
            });
            input
        })
    });
    cx.run_until_parked();
    let cursor = |cx: &mut VisualTestContext| cx.update(|_, cx| input.read(cx).cursor());
    assert_eq!(cursor(cx), 0);
    cx.simulate_keystrokes("ctrl-n");
    assert_eq!(cursor(cx), "first\n".len(), "on the second line");
    cx.simulate_keystrokes("ctrl-p");
    assert_eq!(cursor(cx), 0, "back on the first line");
}

#[gpui::test]
fn the_review_form_shows_drafts_rendered(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _file = server
        .mock("GET", "/repos/acme/app/contents/src/x.go")
        .match_query(mockito::Matcher::Any)
        .with_body("package x\n\nfunc A() {}\n")
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    write_draft(
        &root,
        cx,
        1,
        "Like https://github.com/acme/app/blob/62ac2e6/src/x.go#L3",
    );
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|window, cx| pane.update(cx, |p, cx| p.open_review_form(window, cx)));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let id = cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].id);
    assert!(
        bounds(cx, format!("permalink-form-draft-body-{id}-0")).is_some(),
        "the code under the draft in the review form"
    );
}

#[gpui::test]
fn many_drafts_scroll_under_the_review_buttons(cx: &mut TestAppContext) {
    let server = mockito::Server::new();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    let long = "A long draft that wraps.\n\n".repeat(8);
    for _ in 0..12 {
        write_draft(&root, cx, 1, &long);
    }
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|window, cx| pane.update(cx, |p, cx| p.open_review_form(window, cx)));
    cx.run_until_parked();
    let pr = bounds(cx, "pane-pr".into()).expect("PR pane");
    let form = bounds(cx, "review-form".into()).expect("review form");
    let drafts = bounds(cx, "review-drafts".into()).expect("draft list");
    let actions = bounds(cx, "review-actions".into()).expect("review buttons");
    assert!(
        form.size.height <= pr.size.height * 0.61,
        "the form keeps to its share of the pane: {form:?} in {pr:?}"
    );
    assert!(
        actions.bottom() <= form.bottom() && actions.bottom() <= pr.bottom(),
        "the buttons stay in view: {actions:?} in {form:?}"
    );
    // The list's content runs past the form: what is cut off scrolls.
    assert!(
        drafts.size.height > form.size.height,
        "the drafts overflow the form: {drafts:?} in {form:?}"
    );
}

#[gpui::test]
fn the_theme_follows_the_appearance_setting(cx: &mut TestAppContext) {
    use gpui_component::ActiveTheme;
    use periscope_core::settings::Appearance;
    let (root, cx) = setup_with(cx, state());
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    for (appearance, dark) in [(Appearance::Dark, true), (Appearance::Light, false)] {
        cx.update(|_, cx| {
            state.update(cx, |s, cx| {
                let mut settings = s.settings.clone();
                settings.appearance = appearance;
                s.save_settings(settings, cx).ok();
            })
        });
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| cx.theme().is_dark()), dark);
        let expected = if dark {
            crate::theme::DARK.bg
        } else {
            crate::theme::LIGHT.bg
        };
        assert_eq!(cx.update(|_, cx| crate::theme::palette(cx).bg), expected);
    }
}

#[gpui::test]
fn the_light_and_dark_themes_follow_their_settings(cx: &mut TestAppContext) {
    use gpui_component::ActiveTheme;
    use periscope_core::settings::Appearance;
    let (root, cx) = setup_with(cx, state());
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let save = |cx: &mut VisualTestContext, appearance, light: &str, dark: &str| {
        cx.update(|_, cx| {
            state.update(cx, |s, cx| {
                let mut settings = s.settings.clone();
                settings.appearance = appearance;
                settings.light_theme = light.into();
                settings.dark_theme = dark.into();
                s.save_settings(settings, cx).ok();
            })
        });
        cx.run_until_parked();
    };
    let gruvbox = crate::theme::theme_named("Gruvbox Dark", true);
    save(cx, Appearance::Dark, "One Light", "Gruvbox Dark");
    assert_eq!(
        cx.update(|_, cx| crate::theme::palette(cx).name),
        "Gruvbox Dark"
    );
    assert_eq!(
        cx.update(|_, cx| cx.theme().background),
        crate::theme::c(gruvbox.bg)
    );
    save(cx, Appearance::Light, "One Light", "Gruvbox Dark");
    assert_eq!(
        cx.update(|_, cx| crate::theme::palette(cx).name),
        "One Light"
    );
    // A name the app does not bundle falls back to the default theme.
    save(cx, Appearance::Light, "No Such Theme", "Gruvbox Dark");
    assert_eq!(
        cx.update(|_, cx| crate::theme::palette(cx).name),
        crate::theme::LIGHT.name
    );
}

#[gpui::test]
fn settings_list_the_light_and_dark_themes(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    cx.simulate_resize(size(px(1800.), px(2000.)));
    cx.update(|window, cx| root.update(cx, |r, cx| r.open_settings(window, cx)));
    assert!(bounds(cx, "light-theme".into()).is_some());
    assert!(bounds(cx, "dark-theme".into()).is_some());
}

#[gpui::test]
fn the_ui_and_code_fonts_follow_their_settings(cx: &mut TestAppContext) {
    use gpui::px;
    use gpui_component::ActiveTheme;
    let (root, cx) = setup_with(cx, state());
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            let mut settings = s.settings.clone();
            settings.ui_font_size = 18;
            settings.code_font_size = 15;
            s.save_settings(settings, cx).ok();
        })
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    // The window's rem is the UI font size, so the type scale follows it.
    assert_eq!(cx.update(|_, cx| cx.theme().font_size), px(18.));
    assert_eq!(cx.update(|window, _| window.rem_size()), px(18.));
    // Code keeps its own size, in the diff (mono_font_size / 16 rem) too.
    assert_eq!(cx.update(|_, cx| crate::theme::code_font(cx).size), px(15.));
    let diff =
        cx.update(|window, cx| window.rem_size() * (f32::from(cx.theme().mono_font_size) / 16.));
    assert!((f32::from(diff) - 15.).abs() < 0.01, "{diff:?}");
}

#[gpui::test]
fn settings_search_finds_a_setting_in_another_category(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    cx.simulate_resize(size(px(1800.), px(2000.)));
    cx.update(|window, cx| root.update(cx, |r, cx| r.open_settings(window, cx)));
    assert!(
        bounds(cx, "hide-whitespace".into()).is_some(),
        "General opens first"
    );
    assert!(bounds(cx, "knowledge-profile".into()).is_none());
    let view = cx.update(|_, cx| root.read(cx).settings.clone().unwrap());
    cx.update(|window, cx| view.update(cx, |v, cx| v.search_for_test("knowledge", window, cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "knowledge-profile".into()).is_some());
    assert!(bounds(cx, "hide-whitespace".into()).is_none());
}

#[gpui::test]
fn a_theme_choice_applies_without_a_save_button(cx: &mut TestAppContext) {
    use periscope_core::settings::Appearance;
    let (root, cx) = setup(cx);
    cx.simulate_resize(size(px(1800.), px(2000.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|window, cx| root.update(cx, |r, cx| r.open_settings(window, cx)));
    let dark = bounds(cx, "appearance-dark".into()).expect("Dark button");
    cx.simulate_click(dark.center(), Modifiers::default());
    cx.run_until_parked();
    let store = cx.update(|_, cx| state.read(cx).store.clone());
    assert_eq!(store.load_settings().unwrap().appearance, Appearance::Dark);
}

/// Opens Settings on the keyboard shortcuts page.
fn open_keybindings(
    root: &Entity<RootView>,
    cx: &mut VisualTestContext,
) -> Entity<crate::ui::keybindings::KeybindingsView> {
    cx.simulate_resize(size(px(1800.), px(2000.)));
    cx.update(|window, cx| root.update(cx, |r, cx| r.open_settings(window, cx)));
    let category = bounds(cx, "settings-cat-keys".into()).expect("shortcuts category");
    cx.simulate_click(category.center(), Modifiers::default());
    cx.run_until_parked();
    let settings = cx.update(|_, cx| root.read(cx).settings.clone().unwrap());
    cx.update(|_, cx| settings.read(cx).keybindings_for_test())
}

fn bound(cx: &mut VisualTestContext, action: &str, keys: &str) -> bool {
    cx.update(|_, cx| {
        cx.key_bindings().borrow().bindings().any(|b| {
            b.action().name() == action
                && b.keystrokes()
                    .iter()
                    .map(|k| k.unparse(gpui::OperatingSystem::Mac))
                    .collect::<Vec<_>>()
                    .join(" ")
                    == keys
        })
    })
}

#[gpui::test]
fn the_shortcuts_page_lists_every_command(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    open_keybindings(&root, cx);
    assert!(bounds(cx, "keys-table".into()).is_some());
    assert!(bounds(cx, "keys-row-periscope.review.start@@cmd-r".into()).is_some());
    assert!(
        bounds(cx, "keys-row-periscope.app.openHelp".into()).is_some(),
        "a command with no keys still has a row"
    );
    assert!(bounds(cx, "keys-row-periscope.pane.selectNext@Panes@down".into()).is_some());
}

#[gpui::test]
fn recorded_keys_are_saved_and_bound_at_once(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let view = open_keybindings(&root, cx);
    assert!(bound(cx, "periscope::Rereview", "cmd-r"));
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.filter_for_test("review.start", window, cx);
            v.edit_for_test("periscope.review.start", window, cx)
        })
    });
    cx.run_until_parked();
    assert!(bounds(cx, "keys-recorder".into()).is_some());
    cx.simulate_keystrokes("ctrl-y");
    let save = bounds(cx, "keys-save".into()).expect("Save");
    cx.simulate_click(save.center(), Modifiers::default());
    cx.run_until_parked();

    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let text = cx.update(|_, cx| state.read(cx).store.load_keymap().unwrap().unwrap());
    assert!(
        text.contains("\"ctrl-y\": \"periscope.review.start\""),
        "{text}"
    );
    assert!(bound(cx, "periscope::Rereview", "ctrl-y"));
    assert!(
        !bound(cx, "periscope::Rereview", "cmd-r"),
        "the old keys are gone"
    );
    assert!(
        bounds(cx, "settings-floating".into()).is_some(),
        "recording took the keys, so Settings stays open"
    );

    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.reset_for_test("periscope.review.start", window, cx)
        })
    });
    assert!(bound(cx, "periscope::Rereview", "cmd-r"));
    assert!(!bound(cx, "periscope::Rereview", "ctrl-y"));
}

#[gpui::test]
fn keys_shared_by_two_commands_are_flagged(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| {
        state
            .read(cx)
            .store
            .save_keymap(
                r#"[{ "context": "Panes", "bindings": { "cmd-r": "periscope.list.refresh" } }]"#,
            )
            .unwrap()
    });
    open_keybindings(&root, cx);
    let conflicts = bounds(cx, "keys-show-conflicts".into()).expect("Conflicts filter");
    cx.simulate_click(conflicts.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "keys-row-periscope.review.start@@cmd-r".into()).is_some());
    assert!(bounds(cx, "keys-row-periscope.list.refresh@Panes@cmd-r".into()).is_some());
    assert!(
        bounds(cx, "keys-row-periscope.pane.selectNext@Panes@down".into()).is_none(),
        "rows without a conflict are hidden"
    );
}

#[gpui::test]
fn settings_search_finds_the_shortcuts_page(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    cx.simulate_resize(size(px(1800.), px(2000.)));
    cx.update(|window, cx| root.update(cx, |r, cx| r.open_settings(window, cx)));
    let view = cx.update(|_, cx| root.read(cx).settings.clone().unwrap());
    cx.update(|window, cx| view.update(cx, |v, cx| v.search_for_test("shortcut", window, cx)));
    cx.run_until_parked();
    let open = bounds(cx, "settings-keys-open".into()).expect("a link to the page");
    cx.simulate_click(open.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "keys-table".into()).is_some());
}

#[gpui::test]
fn the_focus_question_command_opens_the_pane_and_focuses_the_input(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, agents) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.agents.clone())
    });
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            let mut settings = s.settings.clone();
            settings.agent_pane = false;
            s.save_settings(settings, cx).unwrap();
            s.select(key(1), cx);
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.dispatch_action(Box::new(crate::ui::root::FocusQuestion), cx));
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| state.read(cx).settings.agent_pane),
        "the pane opens"
    );
    let focused = cx.update(|window, cx| {
        let input = agents.read(cx).question.read(cx).input.clone();
        gpui::Focusable::focus_handle(input.read(cx), cx).is_focused(window)
    });
    assert!(focused, "the question input has the keyboard");
    assert!(
        crate::keymap::merge(None)
            .0
            .iter()
            .any(|b| b.keys == "cmd-?" && b.command() == "periscope.conversation.focusInput")
    );
}

#[gpui::test]
fn the_settings_keys_close_settings_as_soon_as_it_opens(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    assert!(
        crate::keymap::merge(None)
            .0
            .iter()
            .any(|b| b.keys == "cmd-,"
                && b.context.as_deref() == Some("Settings")
                && b.command() == "periscope.settings.close")
    );
    for keys in ["escape", "cmd-,"] {
        cx.update(|window, cx| root.update(cx, |r, cx| r.open_settings(window, cx)));
        cx.run_until_parked();
        assert!(bounds(cx, "settings-floating".into()).is_some());
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        assert!(
            bounds(cx, "settings-floating".into()).is_none(),
            "{keys} closes Settings"
        );
    }
}

#[gpui::test]
fn the_question_input_grows_with_its_text(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, agents) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.agents.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let empty = bounds(cx, "question-input".into()).unwrap().size.height;
    cx.update(|window, cx| {
        let input = agents.read(cx).question.read(cx).input.clone();
        input.update(cx, |s, cx| {
            s.set_value("1\n2\n3\n4\n5\n6\n7\n8", window, cx)
        });
    });
    cx.run_until_parked();
    let grown = bounds(cx, "question-input".into()).unwrap().size.height;
    assert!(grown > empty, "{empty:?} -> {grown:?}");
}

#[gpui::test]
fn a_shortcut_row_copies_its_name_id_and_keys_from_its_menu(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let view = open_keybindings(&root, cx);
    cx.update(|window, cx| view.update(cx, |v, cx| v.filter_for_test("review.start", window, cx)));
    cx.run_until_parked();
    let row = "keys-row-periscope.review.start@@cmd-r";
    for (downs, expected) in [
        (1, "PR: Review (first or again)"),
        (2, "periscope.review.start"),
        (3, "cmd-r"),
    ] {
        let at = bounds(cx, row.into()).expect("the row").center();
        cx.simulate_mouse_down(at, gpui::MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(at, gpui::MouseButton::Right, Modifiers::default());
        cx.run_until_parked();
        // The menu opens with nothing selected: the first `down` selects its
        // first item.
        for _ in 0..downs {
            cx.simulate_keystrokes("down");
        }
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
        assert_eq!(copied.as_deref(), Some(expected));
    }
}

#[gpui::test]
fn cmd_up_and_down_select_prs_from_any_pane(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let selected = |cx: &mut VisualTestContext| cx.update(|_, cx| state.read(cx).selected.clone());
    let point =
        |cx: &mut VisualTestContext| cx.update(|_, cx| root.read(cx).note.read(cx).last_point);

    // From the note, ⌘↑ selects the PR above without moving the point.
    cx.simulate_keystrokes("cmd-3");
    let at = point(cx);
    cx.simulate_keystrokes("cmd-up");
    assert_eq!(selected(cx), Some(key(2)));
    // From the PR pane, ⌘↓ goes back down.
    cx.simulate_keystrokes("cmd-2 cmd-down");
    assert_eq!(selected(cx), Some(key(1)));
    cx.simulate_keystrokes("cmd-3");
    assert_eq!(point(cx), at);
}

#[gpui::test]
fn up_and_down_select_prs_only_in_the_pr_list(cx: &mut TestAppContext) {
    use crate::ui::root::PaneFocus;
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let selected = |cx: &mut VisualTestContext| cx.update(|_, cx| state.read(cx).selected.clone());

    // In the PR pane, ↑ / ↓ and K / J leave the PR alone.
    cx.simulate_keystrokes("cmd-2");
    assert_eq!(cx.update(|_, cx| root.read(cx).pane_focus), PaneFocus::Pr);
    cx.simulate_keystrokes("up k");
    assert_eq!(selected(cx), Some(key(1)));
    cx.update(|_, cx| root.update(cx, |r, cx| r.select_next(-1, cx)));
    assert_eq!(selected(cx), Some(key(1)));

    // Back in the PR list, they select.
    cx.simulate_keystrokes("cmd-1 up");
    assert_eq!(selected(cx), Some(key(2)));
}

#[gpui::test]
fn the_focused_review_point_runs_its_actions_when_clicked(cx: &mut TestAppContext) {
    let (root, cx) = setup_with(cx, with_config_in_diff(state()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("cmd-3");
    cx.run_until_parked();
    let click = |cx: &mut VisualTestContext, id: &str| {
        let at = bounds(cx, id.into()).unwrap_or_else(|| panic!("{id}"));
        cx.simulate_click(at.center(), Modifiers::default());
        cx.run_until_parked();
    };

    // Ask Claude quotes the point into the question.
    click(cx, "point-ask");
    let question = cx.update(|_, cx| {
        let agents = root.read(cx).agents.read(cx);
        agents.question.read(cx).input.read(cx).value().to_string()
    });
    assert!(question.starts_with("Review point (must)"), "{question}");

    // Open in the diff marks the point's lines there.
    cx.simulate_keystrokes("cmd-3");
    click(cx, "point-open");
    let highlight = cx.update(|_, cx| root.read(cx).pr_pane.read(cx).highlight.clone());
    let (_, range) = highlight.expect("the point's lines are marked");
    assert_eq!(range.path().as_str(), "src/config.rs");

    // Comment starts a draft comment with the point.
    cx.simulate_keystrokes("cmd-3");
    click(cx, "point-comment");
    let draft = cx.update(|_, cx| {
        let pr = root.read(cx).pr_pane.read(cx);
        pr.editor
            .as_ref()
            .map(|e| e.input.read(cx).value().to_string())
    });
    assert!(
        draft
            .as_deref()
            .is_some_and(|d| d.starts_with("**mtime is read after the file**")),
        "{draft:?}"
    );
}

#[gpui::test]
fn review_points_outside_the_diff_are_marked(cx: &mut TestAppContext) {
    // The diff shows src/config.rs around line 42 (the first point), not
    // line 30 (the second).
    let mut s = state();
    if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
        let mut f = files[0].clone();
        f.filename = "src/config.rs".into();
        f.patch = Some("@@ -40,3 +40,4 @@\n a\n+b\n c\n d".into());
        files.push(f);
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "point-not-in-diff-0".into()).is_none());
    assert!(bounds(cx, "point-not-in-diff-1".into()).is_some());
}

#[gpui::test]
fn a_review_point_outside_the_diff_offers_no_comment(cx: &mut TestAppContext) {
    use crate::ui::root::PaneFocus;
    // src/config.rs is in the diff at lines 40 to 43 only; the other files
    // of the note are not in it at all.
    let mut s = state();
    if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
        let mut f = files[0].clone();
        f.filename = "src/config.rs".into();
        f.patch = Some("@@ -40,3 +40,4 @@\n a\n+b\n c\n d".into());
        files.push(f);
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let shown = |cx: &mut VisualTestContext| {
        ["point-comment", "point-ask", "point-open"].map(|id| bounds(cx, id.into()).is_some())
    };
    let editor = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| root.read(cx).pr_pane.read(cx).editor.is_some())
    };

    // The first point (src/config.rs:42) is in the diff: all three.
    cx.simulate_keystrokes("cmd-3");
    assert_eq!(cx.update(|_, cx| root.read(cx).pane_focus), PaneFocus::Note);
    assert_eq!(shown(cx), [true, true, true]);

    // The second (src/config.rs:30) is in a file of the diff, not its lines:
    // no comment, from the button or from C.
    cx.simulate_keystrokes("j");
    assert_eq!(shown(cx), [false, true, true]);
    cx.simulate_keystrokes("c");
    assert!(!editor(cx));

    // tests/config.rs is not in the diff: nothing to open either.
    cx.simulate_keystrokes("j j");
    assert_eq!(shown(cx), [false, true, false]);
    cx.simulate_keystrokes("o");
    let highlight = cx.update(|_, cx| root.read(cx).pr_pane.read(cx).highlight.clone());
    assert!(highlight.is_none());
}

#[gpui::test]
fn the_focused_review_point_opens_in_the_editor(cx: &mut TestAppContext) {
    // Not even its lines need be in the diff; without the PR's worktree the
    // editor reports that instead of starting.
    let (root, cx) = setup_with(cx, state());
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("cmd-3");
    cx.run_until_parked();
    let at = bounds(cx, "point-editor".into()).expect("open in editor");
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
    let error = cx.update(|_, cx| state.read(cx).editor_error.clone());
    assert_eq!(error, Some(rust_i18n::t!("editor.no_worktree").to_string()));

    cx.update(|_, cx| state.update(cx, |s, _| s.editor_error = None));
    cx.simulate_keystrokes("e");
    let error = cx.update(|_, cx| state.read(cx).editor_error.clone());
    assert!(error.is_some(), "E opens it too");
}

#[gpui::test]
fn review_points_are_marked_in_the_diff_gutter(cx: &mut TestAppContext) {
    use crate::ui::root::PaneFocus;
    // src/config.rs lines 28 to 48 are added, so the diff shows them all
    // rather than folding them as unchanged.
    let mut s = state();
    if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
        let mut f = files[0].clone();
        f.filename = "src/config.rs".into();
        let lines: String = (28..=48).map(|n| format!("+line {n}\n")).collect();
        f.patch = Some(format!("@@ -27,0 +28,21 @@\n{lines}"));
        files.push(f);
    }
    let (root, cx) = setup_with(cx, s);
    cx.simulate_resize(size(px(1800.), px(2400.)));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|_, cx| pane.update(cx, |p, cx| p.set_tab(PrTab::Diff, cx)));
    cx.run_until_parked();
    // The note's points at src/config.rs 30, 42 and 44 are all marked,
    // without the pointer on their lines.
    let points = cx.update(|_, cx| {
        state.read(cx).records[&key(1)]
            .note
            .as_ref()
            .unwrap()
            .review_points
            .clone()
    });
    let marked: Vec<usize> = (0..points.len())
        .filter(|ix| bounds(cx, format!("review-point-{ix}")).is_some())
        .collect();
    let in_config: Vec<usize> = points
        .iter()
        .enumerate()
        .filter(|(_, r)| r.target().is_some_and(|t| t.path == "src/config.rs"))
        .map(|(ix, _)| ix)
        .collect();
    assert!(!in_config.is_empty());
    assert_eq!(marked, in_config);

    // Clicking a marker focuses its point in the note and marks its lines.
    let ix = *in_config.last().unwrap();
    let at = bounds(cx, format!("review-point-{ix}")).unwrap();
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| root.read(cx).pane_focus), PaneFocus::Note);
    let focused = cx.update(|_, cx| root.read(cx).note.read(cx).focused_target(cx));
    assert_eq!(focused, points[ix].target());
    let (_, range) = cx
        .update(|_, cx| pane.read(cx).highlight.clone())
        .expect("its lines are marked");
    let t = points[ix].target().unwrap();
    assert_eq!(
        (range.start(), range.end()),
        (t.start as usize, t.end as usize)
    );
}

#[test]
fn the_panes_need_their_default_widths_as_columns() {
    use crate::ui::root::is_compact;
    // All four panes: 340 + 560 + 480 + 280.
    assert!(is_compact(1440., true, true));
    assert!(!is_compact(1660., true, true));
    // Without the agent conversations the three panes fit a laptop.
    assert!(!is_compact(1440., false, true));
    assert!(!is_compact(1100., true, false));
}

#[gpui::test]
fn a_narrow_window_opens_the_list_and_agents_as_drawers(cx: &mut TestAppContext) {
    use crate::ui::root::{FocusAgentPane, FocusListPane, FocusNotePane, ToggleListPane};
    let (root, cx) = setup(cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    assert!(bounds(cx, "pane-list".into()).is_none(), "no list column");
    assert!(
        bounds(cx, "pane-agents".into()).is_none(),
        "no agents column"
    );
    let note = bounds(cx, "pane-note".into()).unwrap();
    let pr = bounds(cx, "pane-pr".into()).unwrap();
    assert!(
        pr.right() <= note.left(),
        "the PR pane and the note side by side"
    );

    cx.dispatch_action(FocusListPane);
    let drawer = bounds(cx, "drawer".into()).expect("the list drawer opens");
    let list = bounds(cx, "pane-list".into()).unwrap();
    assert!(drawer.contains(&list.center()));
    assert!(
        drawer.left() <= pr.left() && drawer.right() > pr.left(),
        "from the left edge, over the PR pane"
    );
    assert_eq!(
        bounds(cx, "pane-note".into()),
        Some(note),
        "the columns stay put"
    );

    cx.dispatch_action(FocusNotePane);
    assert!(
        bounds(cx, "drawer".into()).is_none(),
        "moving to the note closes it"
    );

    cx.dispatch_action(FocusAgentPane);
    let drawer = bounds(cx, "drawer".into()).expect("the agents drawer opens");
    assert!(drawer.contains(&bounds(cx, "pane-agents".into()).unwrap().center()));
    assert!(
        drawer.right() >= note.right() && drawer.left() < note.right(),
        "from the right edge, over the note"
    );
    // The agent pane setting is left alone.
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    assert!(cx.update(|_, cx| state.read(cx).settings.agent_pane));

    // The list key swaps the drawer, and closes it when pressed again.
    cx.dispatch_action(ToggleListPane);
    assert!(bounds(cx, "pane-list".into()).is_some());
    assert!(bounds(cx, "pane-agents".into()).is_none());
    cx.dispatch_action(ToggleListPane);
    assert!(bounds(cx, "drawer".into()).is_none());

    // Widening the window puts the columns back.
    cx.dispatch_action(FocusListPane);
    cx.simulate_resize(size(px(1800.), px(900.)));
    assert!(bounds(cx, "drawer".into()).is_none());
    for pane in ["pane-list", "pane-agents", "pane-note", "pane-pr"] {
        assert!(bounds(cx, pane.into()).is_some(), "{pane} is missing");
    }
}

#[gpui::test]
fn the_list_column_can_be_hidden_in_a_wide_window(cx: &mut TestAppContext) {
    use crate::ui::root::{FocusListPane, ToggleListPane};
    let (_, cx) = setup(cx);
    cx.dispatch_action(ToggleListPane);
    assert!(bounds(cx, "pane-list".into()).is_none());
    assert!(bounds(cx, "drawer".into()).is_none());
    cx.dispatch_action(FocusListPane);
    assert!(bounds(cx, "pane-list".into()).is_some());
}

#[gpui::test]
fn zoom_draws_the_active_pane_over_the_window(cx: &mut TestAppContext) {
    use crate::ui::root::{FocusNotePane, FocusPrPane, ToggleZoom};
    let (_, cx) = setup(cx);
    let list = bounds(cx, "pane-list".into()).unwrap();
    cx.dispatch_action(FocusPrPane);
    cx.dispatch_action(ToggleZoom);
    let zoomed = bounds(cx, "zoomed".into()).expect("zoomed");
    let pr = bounds(cx, "pane-pr".into()).unwrap();
    assert_eq!(pr.left(), list.left(), "from the window's left edge");
    assert!(zoomed.contains(&pr.center()));
    assert!(pr.size.width > px(1700.));

    cx.dispatch_action(ToggleZoom);
    assert!(bounds(cx, "zoomed".into()).is_none());

    // Moving to another pane puts the zoomed one back.
    cx.dispatch_action(ToggleZoom);
    cx.dispatch_action(FocusNotePane);
    assert!(bounds(cx, "zoomed".into()).is_none());
    assert!(bounds(cx, "pane-pr".into()).is_some());
}

#[gpui::test]
fn shift_escape_zooms(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    cx.simulate_keystrokes("shift-escape");
    assert!(bounds(cx, "zoomed".into()).is_some());
    assert!(cx.update(|_, cx| root.read(cx).zoomed.is_some()));
    cx.simulate_keystrokes("shift-escape");
    assert!(bounds(cx, "zoomed".into()).is_none());
}

#[gpui::test]
fn commits_tab_lists_the_commits_and_opens_one(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let commit = server
        .mock("GET", format!("/repos/acme/app/commits/{FIRST_COMMIT}").as_str())
        .with_body(
            serde_json::json!({
                "sha": FIRST_COMMIT,
                "author": { "login": "octocat" },
                "commit": { "message": "Add the cache\n\nKeeps the parsed config.", "author": { "date": "2026-12-01T00:00:00Z" } },
                "files": [{ "filename": "src/cache.rs", "status": "added", "additions": 1, "deletions": 0, "patch": "@@ -0,0 +1 @@\n+pub struct Cache;" }]
            })
            .to_string(),
        )
        .expect(1)
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowCommits);
    cx.run_until_parked();
    assert!(bounds(cx, "pr-commits".into()).is_some());
    let second = bounds(cx, format!("commit-{SECOND_COMMIT}")).expect("second commit row");
    let first = bounds(cx, format!("commit-{FIRST_COMMIT}")).expect("first commit row");
    assert!(first.top() < second.top(), "oldest first");

    cx.simulate_click(first.center(), Modifiers::default());
    cx.run_until_parked();
    commit.assert();
    assert!(bounds(cx, "pr-commit".into()).is_some());
    assert!(bounds(cx, "commit-subject".into()).is_some());
    assert!(bounds(cx, "copy-sha".into()).is_some());

    // Opening it again uses the commit already fetched (`expect(1)`).
    let back = bounds(cx, "commit-back".into()).expect("back button");
    cx.simulate_click(back.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "pr-commits".into()).is_some());
    let first = bounds(cx, format!("commit-{FIRST_COMMIT}")).unwrap();
    cx.simulate_click(first.center(), Modifiers::default());
    cx.run_until_parked();
    commit.assert();
    assert!(bounds(cx, "commit-subject".into()).is_some());
}

#[gpui::test]
fn a_markdown_file_in_the_diff_is_previewed(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let head = format!("{:040}", 1);
    let file = server
        .mock(
            "GET",
            format!("/repos/acme/app/contents/docs/guide.md?ref={head}").as_str(),
        )
        .with_body("# Guide\n\nHow to **cache**.")
        .expect(1)
        .create();
    let mut s = state_with_github(server.url());
    if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
        files.push(FileChange {
            filename: "docs/guide.md".into(),
            status: "added".into(),
            additions: 1,
            deletions: 0,
            patch: Some("@@ -0,0 +1 @@\n+# Guide".into()),
        });
    }
    let (root, cx) = setup_with(cx, s);
    let (state, pane) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.pr_pane.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    // Only the Markdown file offers a preview.
    assert!(bounds(cx, "diff-preview-file-src/lib.rs".into()).is_none());
    let eye = bounds(cx, "diff-preview-file-docs/guide.md".into()).expect("preview button");
    cx.simulate_click(eye.center(), Modifiers::default());
    cx.run_until_parked();
    file.assert();
    assert!(bounds(cx, "markdown-preview-body".into()).is_some());
    assert!(bounds(cx, "pr-diff".into()).is_none());

    let back = bounds(cx, "preview-back".into()).expect("back button");
    cx.simulate_click(back.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "pr-diff".into()).is_some());
    assert!(cx.update(|_, cx| pane.read(cx).open_preview.is_none()));

    // Opening it again uses the file already fetched (`expect(1)`).
    let eye = bounds(cx, "diff-preview-file-docs/guide.md".into()).unwrap();
    cx.simulate_click(eye.center(), Modifiers::default());
    cx.run_until_parked();
    file.assert();
    assert!(bounds(cx, "markdown-preview-body".into()).is_some());

    // ⇧⌘V goes back, and again opens the diff's Markdown file.
    cx.dispatch_action(crate::ui::root::PreviewMarkdown);
    cx.run_until_parked();
    assert!(bounds(cx, "pr-diff".into()).is_some());
    cx.dispatch_action(crate::ui::root::PreviewMarkdown);
    cx.run_until_parked();
    assert!(bounds(cx, "markdown-preview-body".into()).is_some());
}

#[gpui::test]
fn artifacts_tab_lists_the_artifacts_and_opens_one(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowArtifacts);
    cx.run_until_parked();
    assert!(bounds(cx, "pr-artifacts".into()).is_some());
    let newest = bounds(cx, "artifact-2".into()).expect("newest artifact row");
    let older = bounds(cx, "artifact-1".into()).expect("older artifact row");
    assert!(newest.top() < older.top(), "most recently updated first");

    // A Markdown artifact reads in the tab.
    cx.simulate_click(newest.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "pr-artifact".into()).is_some());
    assert!(bounds(cx, "artifact-name".into()).is_some());
    assert!(bounds(cx, "artifact-html".into()).is_none());

    // Back to the list, then an HTML artifact, which GitHub renders.
    let back = bounds(cx, "artifact-back".into()).expect("back button");
    cx.simulate_click(back.center(), Modifiers::default());
    cx.run_until_parked();
    let older = bounds(cx, "artifact-1".into()).unwrap();
    cx.simulate_click(older.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, "artifact-html".into()).is_some());
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    assert_eq!(cx.update(|_, cx| pane.read(cx).tab), PrTab::Artifacts);
}

#[gpui::test]
fn a_commit_link_opens_the_commit_in_the_commits_tab(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let other = server
        .mock("GET", "/repos/octo/lib/commits/abcdef1")
        .with_status(404)
        .with_body(r#"{"message":"Not Found"}"#)
        .create();
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    cx.dispatch_action(OpenCommit(CommitRef::new("octo", "lib", "abcdef1")));
    cx.run_until_parked();
    other.assert();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let (tab, open) = cx.update(|_, cx| {
        let p = pane.read(cx);
        (p.tab, p.open_commit.clone())
    });
    assert_eq!(tab, PrTab::Commits);
    assert_eq!(open.map(|(_, c)| c.sha), Some("abcdef1".to_string()));
    // A commit of another repository, which GitHub could not give.
    assert!(bounds(cx, "pr-commit".into()).is_some());
    assert!(bounds(cx, "commit-subject".into()).is_none());
}

#[gpui::test]
fn commit_hashes_link_to_the_prs_commits(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let linked = cx.update(|_, cx| {
        crate::ui::CommitLinks::of(state.read(cx), &key(1))
            .apply("Fixed in a1b2c3d4 and 0123456789a, not 0123456.")
    });
    assert_eq!(
        linked,
        format!(
            "Fixed in [`a1b2c3d`](https://github.com/acme/app/commit/{FIRST_COMMIT}) and [`0123456`](https://github.com/acme/app/commit/{SECOND_COMMIT}), not 0123456."
        )
    );
}

/// The text in the draft editor, or None when it is closed.
fn editor_text(pane: &Entity<PrPane>, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| {
        pane.read(cx)
            .editor
            .as_ref()
            .map(|e| e.input.read(cx).value().to_string())
    })
}

#[gpui::test]
fn a_comment_closed_unsent_comes_back(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, pane) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.pr_pane.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    // The new line 1, and the old line 1 it replaced.
    let line = |n| match n {
        1 => DiffLineRange::new("src/lib.rs", DiffSide::Modified, 1, 1),
        _ => DiffLineRange::new("src/lib.rs", DiffSide::Original, 1, 1),
    };
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.open_editor(&line(1), window, cx);
            let input = p.editor.as_ref().unwrap().input.clone();
            input.update(cx, |s, cx| s.set_value("Why new?\nSecond line", window, cx));
        })
    });
    cx.run_until_parked();

    // Close keeps the text, shown under the line with its first line.
    cx.update(|_, cx| pane.update(cx, |p, cx| p.close_editor(cx)));
    cx.run_until_parked();
    assert_eq!(editor_text(&pane, cx), None);
    let unsent = "unsent-src/lib.rs-Right1-Right1";
    assert!(bounds(cx, unsent.into()).is_some());

    // Opening another line keeps the first comment unsent too.
    cx.update(|window, cx| pane.update(cx, |p, cx| p.open_editor(&line(2), window, cx)));
    assert_eq!(editor_text(&pane, cx).as_deref(), Some(""));
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            let input = p.editor.as_ref().unwrap().input.clone();
            input.update(cx, |s, cx| s.set_value("On the old line", window, cx));
        })
    });
    cx.update(|window, cx| pane.update(cx, |p, cx| p.open_editor(&line(1), window, cx)));
    assert_eq!(
        editor_text(&pane, cx).as_deref(),
        Some("Why new?\nSecond line")
    );
    cx.update(|_, cx| {
        let s = state.read(cx);
        let target = |side| UnsentTarget::Lines {
            path: "src/lib.rs".into(),
            start: (side, 1),
            end: (side, 1),
        };
        assert!(
            s.unsent(&key(1), &target(Side::Right)).is_none(),
            "taken back"
        );
        assert_eq!(
            s.unsent(&key(1), &target(Side::Left)).map(String::as_str),
            Some("On the old line")
        );
    });

    // Saved, it is no longer unsent.
    cx.update(|_, cx| pane.update(cx, |p, cx| p.save_draft(cx)));
    cx.run_until_parked();
    assert!(bounds(cx, unsent.into()).is_none());

    // Discard drops the other one, from its row in the diff.
    let other = "unsent-src/lib.rs-Left1-Left1";
    let discard = bounds(cx, format!("{other}-discard")).expect("discard button");
    cx.simulate_click(discard.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, other.into()).is_none());
    assert!(cx.update(|_, cx| state.read(cx).unsent.is_empty()));

    // Discard in the editor drops what was written.
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.open_file_editor("src/lib.rs", window, cx);
            let input = p.editor.as_ref().unwrap().input.clone();
            input.update(cx, |s, cx| s.set_value("On the file", window, cx));
        })
    });
    cx.update(|_, cx| pane.update(cx, |p, cx| p.close_editor(cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "unsent-src/lib.rs".into()).is_some());
    let resume = bounds(cx, "unsent-src/lib.rs-resume".into()).expect("continue button");
    cx.simulate_click(resume.center(), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(editor_text(&pane, cx).as_deref(), Some("On the file"));
    cx.update(|_, cx| pane.update(cx, |p, cx| p.discard_editor(cx)));
    cx.run_until_parked();
    assert!(cx.update(|_, cx| state.read(cx).unsent.is_empty()));
}

#[gpui::test]
fn an_edit_of_a_draft_closed_unsaved_comes_back(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, pane) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.pr_pane.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    write_draft(&root, cx, 1, "First");
    let id = cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].id);
    cx.update(|window, cx| {
        pane.update(cx, |p, cx| {
            p.edit_draft(id, window, cx);
            let input = p.editor.as_ref().unwrap().input.clone();
            input.update(cx, |s, cx| s.set_value("First, edited", window, cx));
        })
    });
    cx.update(|_, cx| pane.update(cx, |p, cx| p.close_editor(cx)));
    cx.run_until_parked();
    cx.update(|_, cx| {
        let s = state.read(cx);
        assert_eq!(s.drafts[&key(1)][0].comment.body, "First", "not saved");
        assert!(s.unsent(&key(1), &UnsentTarget::Draft(id)).is_some());
    });
    cx.update(|window, cx| pane.update(cx, |p, cx| p.edit_draft(id, window, cx)));
    assert_eq!(editor_text(&pane, cx).as_deref(), Some("First, edited"));
    cx.update(|_, cx| pane.update(cx, |p, cx| p.close_editor(cx)));

    // Removing the draft forgets its edit.
    cx.update(|_, cx| state.update(cx, |s, cx| s.remove_draft(&key(1), id, cx)));
    assert!(cx.update(|_, cx| state.read(cx).unsent.is_empty()));
}

#[gpui::test]
fn a_review_summary_closed_unsent_comes_back(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let (state, pane) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.pr_pane.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    cx.dispatch_action(ToggleReviewForm);
    cx.run_until_parked();
    let form = cx.update(|_, cx| pane.read(cx).review_form.clone().unwrap());
    let body = cx.update(|_, cx| form.read(cx).body.clone());
    cx.update(|window, cx| body.update(cx, |b, cx| b.set_value("Nice work", window, cx)));
    cx.dispatch_action(ToggleReviewForm);
    cx.run_until_parked();
    assert!(bounds(cx, "review-form".into()).is_none());

    // Another PR's form starts empty, and keeps its own summary.
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(2), cx)));
    cx.dispatch_action(ToggleReviewForm);
    cx.run_until_parked();
    let form = cx.update(|_, cx| pane.read(cx).review_form.clone().unwrap());
    let body = cx.update(|_, cx| form.read(cx).body.clone());
    assert_eq!(cx.update(|_, cx| body.read(cx).value().to_string()), "");
    cx.update(|window, cx| body.update(cx, |b, cx| b.set_value("For PR 2", window, cx)));

    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ToggleReviewForm);
    cx.run_until_parked();
    let form = cx.update(|_, cx| pane.read(cx).review_form.clone().unwrap());
    let body = cx.update(|_, cx| form.read(cx).body.clone());
    assert_eq!(
        cx.update(|_, cx| body.read(cx).value().to_string()),
        "Nice work"
    );
    cx.update(|_, cx| {
        let s = state.read(cx);
        assert_eq!(
            s.unsent(&key(2), &UnsentTarget::Review).map(String::as_str),
            Some("For PR 2")
        );
    });
}

#[gpui::test]
fn a_reply_closed_unsent_comes_back(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _mocks = thread_mocks(&mut server);
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let threads = cx.update(|_, cx| root.read(cx).pr_pane.read(cx).threads.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    cx.update(|window, cx| {
        threads.update(cx, |t, cx| {
            t.start_reply(ReplyTarget::Thread(12), window, cx)
        })
    });
    cx.run_until_parked();
    cx.simulate_input("Will fix");
    cx.update(|_, cx| threads.update(cx, |t, cx| t.close_reply(cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "reply-box".into()).is_none());

    cx.update(|window, cx| {
        threads.update(cx, |t, cx| {
            t.start_reply(ReplyTarget::Thread(12), window, cx)
        })
    });
    let text = cx.update(|_, cx| threads.read(cx).input.read(cx).value().to_string());
    assert_eq!(text, "Will fix");
}

#[gpui::test]
fn a_draft_takes_draft_replies_sent_in_its_thread(cx: &mut TestAppContext) {
    let mut server = mockito::Server::new();
    let _detail = pr_detail_mock(&mut server);
    let (root, cx) = setup_with(cx, state_with_github(server.url()));
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    write_draft(&root, cx, 1, "Why new?");
    let id = cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].id);
    let replies = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].replies.clone())
    };
    let write = |cx: &mut VisualTestContext, text: &str| {
        let input = cx.update(|_, cx| pane.read(cx).editor.as_ref().unwrap().input.clone());
        cx.update(|window, cx| input.update(cx, |s, cx| s.set_value(text, window, cx)));
    };

    let reply = bounds(cx, format!("draft-reply-to-{id}")).expect("reply button");
    cx.simulate_click(reply.center(), Modifiers::default());
    cx.run_until_parked();
    // The reply is written in the draft's box, which stays.
    let editor = bounds(cx, "draft-editor".into()).expect("editor");
    let draft = bounds(cx, format!("draft-{id}")).expect("draft stays");
    assert!(draft.top() < editor.top() && editor.bottom() <= draft.bottom());
    assert!(
        cx.update(|_, cx| !pane.read(cx).can_post(cx)),
        "a reply waits for the review"
    );
    write(cx, "Or is it reused?");
    cx.update(|_, cx| pane.update(cx, |p, cx| p.save_draft(cx)));
    cx.run_until_parked();
    let r = replies(cx);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].body, "Or is it reused?");
    assert!(bounds(cx, format!("draft-reply-{}", r[0].id)).is_some());
    assert!(bounds(cx, "draft-editor".into()).is_none());

    // A reply closed unsent comes back on the reply button.
    cx.update(|window, cx| pane.update(cx, |p, cx| p.reply_to_draft(id, window, cx)));
    write(cx, "Second");
    cx.update(|_, cx| pane.update(cx, |p, cx| p.close_editor(cx)));
    cx.run_until_parked();
    cx.update(|window, cx| pane.update(cx, |p, cx| p.reply_to_draft(id, window, cx)));
    let input = cx.update(|_, cx| pane.read(cx).editor.as_ref().unwrap().input.clone());
    assert_eq!(cx.update(|_, cx| input.read(cx).value()), "Second");
    cx.update(|_, cx| pane.update(cx, |p, cx| p.save_draft(cx)));
    cx.run_until_parked();
    assert_eq!(replies(cx).len(), 2);

    // A reply is edited in place.
    let first = replies(cx)[0].id;
    let edit = bounds(cx, format!("draft-edit-{first}")).expect("edit reply");
    cx.simulate_click(edit.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(bounds(cx, format!("draft-reply-{first}")).is_some());
    assert!(bounds(cx, format!("draft-{id}")).is_some());
    write(cx, "Is it reused?");
    cx.update(|_, cx| pane.update(cx, |p, cx| p.save_draft(cx)));
    cx.run_until_parked();
    assert_eq!(replies(cx)[0].body, "Is it reused?");

    // A draft with replies cannot go out on its own, and stays shown while
    // it is edited.
    cx.update(|window, cx| pane.update(cx, |p, cx| p.edit_draft(id, window, cx)));
    cx.run_until_parked();
    assert!(bounds(cx, format!("draft-{id}")).is_some());
    assert!(cx.update(|_, cx| !pane.read(cx).can_post(cx)));
    cx.update(|_, cx| pane.update(cx, |p, cx| p.post_comment(cx)));
    cx.update(|_, cx| pane.update(cx, |p, cx| p.discard_editor(cx)));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| state.read(cx).drafts[&key(1)].len()), 1);

    // Removing a reply leaves the draft.
    let second = replies(cx)[1].id;
    cx.update(|_, cx| state.update(cx, |s, cx| s.remove_draft(&key(1), second, cx)));
    cx.run_until_parked();
    assert_eq!(replies(cx).len(), 1);
    assert!(bounds(cx, format!("draft-reply-{second}")).is_none());

    // The review form lists the reply under its comment.
    cx.update(|window, cx| pane.update(cx, |p, cx| p.open_review_form(window, cx)));
    cx.run_until_parked();
    assert!(bounds(cx, format!("form-draft-reply-{first}")).is_some());

    // Sent, the draft opens a thread in a pending review and the reply goes
    // in it before the review is submitted.
    let pending = server
        .mock("POST", "/repos/acme/app/pulls/1/reviews")
        .match_body(mockito::Matcher::Json(serde_json::json!({
            "commit_id": format!("{:040}", 1),
            "comments": []
        })))
        .with_body(r#"{ "id": 5, "node_id": "PRR_5", "state": "PENDING" }"#)
        .create();
    let thread = server
        .mock("POST", "/graphql")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({
            "variables": { "review": "PRR_5", "path": "src/lib.rs", "body": "Why new?", "line": 1 }
        })))
        .with_body(r#"{ "data": { "addPullRequestReviewThread": { "thread": { "id": "T" } } } }"#)
        .create();
    let reply = server
        .mock("POST", "/graphql")
        .match_body(mockito::Matcher::PartialJson(serde_json::json!({
            "variables": { "review": "PRR_5", "thread": "T", "body": "Is it reused?" }
        })))
        .with_body(
            r#"{ "data": { "addPullRequestReviewThreadReply": { "comment": { "id": "C" } } } }"#,
        )
        .create();
    let submit = server
        .mock("POST", "/repos/acme/app/pulls/1/reviews/5/events")
        .with_body(r#"{ "id": 5, "user": { "login": "me" }, "state": "COMMENTED" }"#)
        .create();
    let _threads = thread_mocks(&mut server);
    let form = cx.update(|_, cx| pane.read(cx).review_form.clone().unwrap());
    cx.update(|_, cx| form.update(cx, |f, cx| f.submit(ReviewEvent::Comment, cx)));
    cx.run_until_parked();
    pending.assert();
    thread.assert();
    reply.assert();
    submit.assert();
    assert!(cx.update(|_, cx| state.read(cx).drafts[&key(1)].is_empty()));
}

#[gpui::test]
fn removing_a_draft_removes_its_replies(cx: &mut TestAppContext) {
    let (root, cx) = setup_with(cx, state());
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    write_draft(&root, cx, 1, "Why new?");
    let id = cx.update(|_, cx| state.read(cx).drafts[&key(1)][0].id);
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.add_draft_reply(&key(1), id, "Kept?".into(), cx)
        })
    });
    // A reply left unsent goes with the draft too.
    cx.update(|window, cx| pane.update(cx, |p, cx| p.reply_to_draft(id, window, cx)));
    let input = cx.update(|_, cx| pane.read(cx).editor.as_ref().unwrap().input.clone());
    cx.update(|window, cx| input.update(cx, |s, cx| s.set_value("Unsent", window, cx)));
    cx.update(|_, cx| pane.update(cx, |p, cx| p.close_editor(cx)));
    cx.run_until_parked();
    let remove = bounds(cx, format!("draft-remove-{id}")).expect("remove");
    cx.simulate_click(remove.center(), Modifiers::default());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let s = state.read(cx);
        assert!(s.drafts[&key(1)].is_empty());
        assert!(s.unsent(&key(1), &UnsentTarget::DraftReply(id)).is_none());
    });
}

#[gpui::test]
fn pr_tabs_show_how_many_items_they_hold(cx: &mut TestAppContext) {
    let mut s = state();
    let comment = |id: u64| crate::github::IssueComment {
        id,
        author: "octocat".into(),
        body: "Looks good".into(),
        created_at: "2026-12-01T00:00:00Z".into(),
    };
    s.threads.insert(
        key(1),
        ThreadsBody::Loaded {
            review: vec![],
            resolved: Default::default(),
            issue: vec![comment(1), comment(2), comment(3)],
            reviews: vec![],
            reactions: HashMap::new(),
        },
    );
    if let Some(PrBody::Loaded { artifacts, .. }) = s.bodies.get_mut(&key(1)) {
        *artifacts = Ok(vec![]);
    }
    let (root, cx) = setup_with(cx, s);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    assert!(bounds(cx, "pr-tab-count-comments".into()).is_some());
    assert!(bounds(cx, "pr-tab-count-commits".into()).is_some());
    // No count at zero.
    assert!(bounds(cx, "pr-tab-count-artifacts".into()).is_none());
    // Nor while the comments load.
    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.threads.insert(key(1), ThreadsBody::Loading);
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(bounds(cx, "pr-tab-count-comments".into()).is_none());
}

#[gpui::test]
fn pr_tabs_that_do_not_fit_move_to_a_menu(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    // A window too narrow for every tab (`fitting_tabs` tests the split).
    cx.simulate_resize(size(px(600.), px(900.)));
    cx.run_until_parked();
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    assert!(
        bounds(cx, "pr-tabs-more".into()).is_some(),
        "menu of the hidden tabs"
    );
    assert!(
        bounds(cx, "pr-tab-count-artifacts".into()).is_none(),
        "Artifacts moved"
    );
    // The selected tab stays in the strip.
    cx.dispatch_action(ShowArtifacts);
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| pane.read(cx).tab), PrTab::Artifacts);
    assert!(bounds(cx, "pr-tab-count-artifacts".into()).is_some());
}

/// Where to press in the diff's row of `line` on `side`: its line number, its
/// "+" button, and its code.
struct DiffRow {
    number: gpui::Point<Pixels>,
    add: gpui::Point<Pixels>,
    code: gpui::Point<Pixels>,
}

fn diff_row(cx: &mut VisualTestContext, side: DiffSide, line: usize) -> DiffRow {
    // The button that opens a line in the editor sits in a lane between the
    // line numbers and the code.
    let lane = bounds(cx, format!("diff-open-line-{side:?}-{line}-src/lib.rs"))
        .unwrap_or_else(|| panic!("no row for {side:?} {line}"));
    let add = bounds(cx, format!("diff-comment-line-{side:?}-{line}-src/lib.rs"))
        .unwrap_or_else(|| panic!("no \"+\" button for {side:?} {line}"));
    let y = lane.center().y;
    DiffRow {
        number: point(lane.left() - px(12.), y),
        add: add.center(),
        code: point(lane.right() + px(60.), y),
    }
}

/// The PR pane showing the diff of a file with a replaced line.
fn setup_diff_rows(cx: &mut TestAppContext) -> (Entity<PrPane>, &mut VisualTestContext) {
    let mut s = state();
    if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
        files[0].patch = Some("@@ -1,4 +1,5 @@\n a\n-old\n+new\n+more\n b\n c".into());
    }
    let (root, cx) = setup_with(cx, s);
    let (state, pane) = cx.update(|_, cx| {
        let r = root.read(cx);
        (r.state.clone(), r.pr_pane.clone())
    });
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.dispatch_action(ShowDiff);
    cx.run_until_parked();
    (pane, cx)
}

/// Moves to `at` and presses there, with a frame drawn before the release, as
/// between a person's press and release.
fn press(cx: &mut VisualTestContext, at: gpui::Point<Pixels>, modifiers: Modifiers) {
    cx.simulate_mouse_move(at, None, modifiers);
    cx.run_until_parked();
    cx.simulate_mouse_down(at, gpui::MouseButton::Left, modifiers);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn drag(cx: &mut VisualTestContext, from: gpui::Point<Pixels>, to: gpui::Point<Pixels>) {
    press(cx, from, Modifiers::default());
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_mouse_up(to, gpui::MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

fn click(cx: &mut VisualTestContext, at: gpui::Point<Pixels>, modifiers: Modifiers) {
    press(cx, at, modifiers);
    cx.simulate_mouse_up(at, gpui::MouseButton::Left, modifiers);
    cx.run_until_parked();
}

/// The lines the open editor comments on.
fn commented_lines(pane: &Entity<PrPane>, cx: &mut VisualTestContext) -> DiffLineRange {
    cx.update(|_, cx| {
        let editor = pane.read(cx).editor.as_ref().expect("an editor is open");
        editor.range.clone()
    })
}

#[gpui::test]
fn line_numbers_dragged_across_get_a_range_comment(cx: &mut TestAppContext) {
    let (pane, cx) = setup_diff_rows(cx);
    let from = diff_row(cx, DiffSide::Modified, 2);
    let to = diff_row(cx, DiffSide::Modified, 4);
    drag(cx, from.number, to.number);
    click(cx, to.add, Modifiers::default());
    assert_eq!(
        commented_lines(&pane, cx),
        DiffLineRange::new("src/lib.rs", DiffSide::Modified, 2, 4)
    );
}

/// The test platform lays out no text, so no code can be selected in it: this
/// covers the lines taken from the drag alone.
#[test]
fn a_text_selection_is_on_the_lines_it_was_dragged_across() {
    let patch = "@@ -1,4 +1,5 @@\n a\n-old\n+new\n+more\n b\n c";
    let at = |side, line| DiffLinePosition::new("src/lib.rs", side, line);
    let lines = |from: &DiffLinePosition, to: &DiffLinePosition, text: &str| {
        crate::ui::pr_pane::dragged_lines(Some(patch), from, to, text)
            .map(|r| (r.side(), r.start(), r.end()))
    };
    let (old, new) = (DiffSide::Original, DiffSide::Modified);
    assert_eq!(
        lines(&at(new, 2), &at(new, 4), "new\nmore\nb"),
        Some((new, 2, 4))
    );
    assert_eq!(
        lines(&at(new, 4), &at(new, 2), "new\nmore\nb"),
        Some((new, 2, 4)),
        "upwards"
    );
    assert_eq!(
        lines(&at(new, 2), &at(new, 4), "new\nmore\n"),
        Some((new, 2, 3)),
        "nothing is selected on the last line"
    );
    assert_eq!(
        lines(&at(old, 2), &at(new, 3), "old"),
        Some((old, 2, 2)),
        "a selection stays on the side it started on"
    );
}

#[gpui::test]
fn shift_clicks_get_a_range_comment(cx: &mut TestAppContext) {
    let (pane, cx) = setup_diff_rows(cx);
    let from = diff_row(cx, DiffSide::Modified, 4);
    let to = diff_row(cx, DiffSide::Modified, 2);
    click(cx, from.number, Modifiers::default());
    click(cx, to.number, Modifiers::shift());
    click(cx, to.add, Modifiers::default());
    assert_eq!(
        commented_lines(&pane, cx),
        DiffLineRange::new("src/lib.rs", DiffSide::Modified, 2, 4)
    );
}

#[gpui::test]
fn a_shift_click_on_code_extends_the_drag_from_where_it_started(cx: &mut TestAppContext) {
    let (pane, cx) = setup_diff_rows(cx);
    let from = diff_row(cx, DiffSide::Modified, 2);
    let to = diff_row(cx, DiffSide::Modified, 4);
    click(cx, from.code, Modifiers::default());
    click(cx, to.code, Modifiers::shift());
    let dragged = cx.update(|_, cx| pane.read(cx).dragged.clone());
    let at = |line| DiffLinePosition::new("src/lib.rs", DiffSide::Modified, line);
    assert_eq!(dragged, Some((key(1), at(2), Some(at(4)))));
}

#[gpui::test]
fn line_numbers_dragged_across_the_sides_get_a_range_comment(cx: &mut TestAppContext) {
    let (pane, cx) = setup_diff_rows(cx);
    let removed = diff_row(cx, DiffSide::Original, 2);
    let to = diff_row(cx, DiffSide::Modified, 3);
    // The old line number is in the first of the two columns.
    let from = point(removed.number.x - px(30.), removed.number.y);
    drag(cx, from, to.number);
    click(cx, to.add, Modifiers::default());
    assert_eq!(
        commented_lines(&pane, cx),
        DiffLineRange::new("src/lib.rs", DiffSide::Original, 2, 3)
            .with_end_side(DiffSide::Modified)
    );
}

#[gpui::test]
fn the_add_button_stays_clear_of_the_code(cx: &mut TestAppContext) {
    use gpui_component::ActiveTheme;

    let (_, cx) = setup_diff_rows(cx);
    let (rem, code_size) = cx.update(|window, cx| {
        let rem = window.rem_size();
        (rem, rem * (f32::from(cx.theme().mono_font_size) / 16.))
    });
    let diff = bounds(cx, "pr-diff".into()).unwrap();
    // As gpui-component lays a row out: padding, two number columns of one
    // digit, the marker lane, and half a rem in place of the sign.
    let number = code_size * 0.7 + rem;
    let code = diff.left() + rem / 2. + number * 2. + code_size * 1.6 + rem / 2.;
    for (side, line) in [
        (DiffSide::Modified, 1),
        (DiffSide::Original, 2),
        (DiffSide::Modified, 2),
    ] {
        let add = bounds(cx, format!("diff-comment-line-{side:?}-{line}-src/lib.rs")).unwrap();
        let open = bounds(cx, format!("diff-open-line-{side:?}-{line}-src/lib.rs")).unwrap();
        assert!(
            add.right() <= code + px(0.5),
            "{side:?} {line}: {add:?} covers the code at {code:?}"
        );
        assert!(
            open.right() <= add.left() + px(0.5),
            "{open:?} under {add:?}"
        );
    }
}

#[gpui::test]
fn the_add_button_outside_the_selection_comments_on_its_line(cx: &mut TestAppContext) {
    let (pane, cx) = setup_diff_rows(cx);
    let from = diff_row(cx, DiffSide::Modified, 2);
    let to = diff_row(cx, DiffSide::Modified, 3);
    let other = diff_row(cx, DiffSide::Modified, 5);
    drag(cx, from.number, to.number);
    click(cx, other.add, Modifiers::default());
    let line = DiffLineRange::new("src/lib.rs", DiffSide::Modified, 5, 5);
    assert_eq!(commented_lines(&pane, cx), line);
}

/// The labels of the markers that open lines in the editor, as drawn next.
fn line_markers(cx: &mut VisualTestContext, root: &Entity<RootView>) -> Vec<(String, String)> {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|_, cx| {
        root.read(cx)
            .pr_pane
            .read(cx)
            .line_markers_for_test(&key(1), cx)
    })
}

#[gpui::test]
fn the_line_buttons_follow_a_refresh(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
    cx.run_until_parked();
    cx.dispatch_action(ShowDiff);
    let before = line_markers(cx, &root);
    assert_eq!(before.len(), 2, "{before:?}");

    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            if let Some(PrBody::Loaded { files, .. }) = s.bodies.get_mut(&key(1)) {
                files[0].patch = Some("@@ -7 +7,2 @@\n-old\n+new\n+newer".into());
            }
            *s.refreshes.entry(key(1)).or_default() += 1;
            cx.notify();
        })
    });
    let after = line_markers(cx, &root);
    let ids: Vec<_> = after.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "diff-open-line-Original-7-src/lib.rs",
            "diff-open-line-Modified-7-src/lib.rs",
            "diff-open-line-Modified-8-src/lib.rs",
        ]
    );

    // Collapsing every file leaves one, so the gutter keeps its lane.
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    let diff = cx.update(|_, cx| pane.read(cx).diffs_for_test(&key(1)).unwrap());
    cx.update(|_, cx| diff.update(cx, |d, cx| d.set_all_files_collapsed(true, cx)));
    assert_eq!(line_markers(cx, &root).len(), 1);
}

#[gpui::test]
fn the_list_follows_the_records_while_its_drawing_is_kept(cx: &mut TestAppContext) {
    let (root, cx) = setup(cx);
    let badge = format!("count-{}-must", key(1).file_stem());
    let state = cx.update(|_, cx| root.read(cx).state.clone());
    assert!(bounds(cx, badge.clone()).is_some());
    // Drawn again for another pane: the list is as it was.
    let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
    cx.update(|_, cx| pane.update(cx, |_, cx| cx.notify()));
    assert!(bounds(cx, badge.clone()).is_some());

    cx.update(|_, cx| {
        state.update(cx, |s, cx| {
            s.records.get_mut(&key(1)).unwrap().note = None;
            cx.notify();
        })
    });
    assert!(bounds(cx, badge).is_none());
}

/// `state()` with `listed` more PRs in the list, and `files` files of 200
/// lines and `threads` review threads on PR 1.
fn large_state(listed: u64, files: usize, threads: u64) -> AppState {
    use periscope_core::thread::{CommentThread, ReviewComment};
    let markdown = "Some **text** with `code` and #123 and a1b2c3d4e5 here.\nAnother line, \
                    see https://example.com/x\n\n- item one\n- item two\n\n\
                    ```rust\nfn x() {}\n```\n\n"
        .repeat(5);
    let mut s = state();
    for n in 10..10 + listed {
        let mut pr = s.prs[0].clone();
        pr.key = key(n);
        s.prs.push(pr);
    }
    let Some(PrBody::Loaded {
        files: all, meta, ..
    }) = s.bodies.get_mut(&key(1))
    else {
        unreachable!("the fixture is loaded");
    };
    meta.body = markdown.repeat(4);
    *all = (0..files)
        .map(|f| {
            let lines: String = (0..50)
                .map(|n| format!(" kept {n}\n-old line {n} of {f}\n+new line {n} of {f}\n kept\n"))
                .collect();
            FileChange {
                filename: format!("src/dir{}/file{f}.rs", f / 10),
                status: "modified".into(),
                additions: 50,
                deletions: 50,
                patch: Some(format!("@@ -1,150 +1,150 @@\n{lines}")),
            }
        })
        .collect();
    let review = (1..=threads)
        .map(|id| CommentThread {
            root: ReviewComment {
                id,
                in_reply_to_id: None,
                // On the last line of a file each, clear of the first lines.
                path: all[id as usize % files].filename.clone(),
                line: Some(150),
                start_line: None,
                side: Some(Side::Right),
                author: "octocat".into(),
                body: markdown.clone(),
                created_at: "2026-12-02T00:00:00Z".into(),
                diff_hunk: "@@ -1 +1 @@\n-old\n+new".into(),
                line_count: 1,
                on_file: false,
            },
            replies: vec![],
        })
        .collect();
    s.threads.insert(
        key(1),
        ThreadsBody::Loaded {
            review,
            resolved: Default::default(),
            issue: vec![],
            reviews: vec![],
            reactions: Default::default(),
        },
    );
    s
}

/// Prints how long a frame takes on each tab, for PRs of several sizes:
///
/// `cargo test --release -p periscope --lib frame_times -- --ignored --nocapture`
#[gpui::test]
#[ignore = "a measurement, not a check"]
fn frame_times(cx: &mut TestAppContext) {
    use std::time::Instant;
    for (listed, files, threads) in [(100, 100, 40), (30, 20, 10), (0, 1, 0)] {
        println!("{listed} PRs, {files} files, {threads} threads");
        let (root, cx) = setup_with(cx, large_state(listed, files, threads));
        let state = cx.update(|_, cx| root.read(cx).state.clone());
        cx.update(|_, cx| state.update(cx, |s, cx| s.select(key(1), cx)));
        cx.run_until_parked();
        let pane = cx.update(|_, cx| root.read(cx).pr_pane.clone());
        // A change draws the window once, before the update returns.
        let median = |cx: &mut VisualTestContext, step: &dyn Fn(&mut VisualTestContext)| {
            let mut times: Vec<_> = (0..45)
                .map(|_| {
                    let start = Instant::now();
                    step(cx);
                    start.elapsed()
                })
                .collect();
            times.sort();
            times[times.len() / 2]
        };
        for tab in [PrTab::Description, PrTab::Diff, PrTab::Comments] {
            cx.update(|_, cx| pane.update(cx, |p, cx| p.set_tab(tab, cx)));
            cx.run_until_parked();
            let of_pane = median(cx, &|cx| {
                cx.update(|_, cx| pane.update(cx, |_, cx| cx.notify()));
            });
            let of_state = median(cx, &|cx| {
                cx.update(|_, cx| state.update(cx, |_, cx| cx.notify()));
            });
            println!("  {tab:?}: pane {of_pane:.1?}, app state {of_state:.1?}");
        }
    }
}
