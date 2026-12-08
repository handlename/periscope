//! UI tests (plan ch.6): AppState built from fixture notes, with no poll task.

use std::collections::HashMap;
use std::ffi::OsString;

use gpui::{
    AppContext, Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, px, size,
};
use gpui_component::Root;
use periscope_core::note::{ReviewNote, Severity, parse_note};
use periscope_core::pr::{PrKey, PrSummary};
use periscope_core::prompt::{FileChange, PrMeta};
use periscope_core::record::PrRecord;
use periscope_core::settings::Settings;

use crate::app_state::{AppState, PrBody};
use crate::env::Tools;
use crate::store::Store;
use crate::ui::pr_pane::PrTab;
use crate::ui::root::{RootView, ShowDiff};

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
        });
    }
    let tools = Tools {
        claude: None,
        git: None,
        path: OsString::new(),
    };
    let dir = std::env::temp_dir().join("periscope-ui-tests");
    let mut state = AppState::new(Settings::default(), records, Store::new(dir), tools, None);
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
            },
        );
    }
    state.prs = prs;
    state
}

fn setup(cx: &mut TestAppContext) -> (Entity<RootView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::ui::root::bind_keys(cx);
    });
    let app_state = cx.new(|_| state());
    let (root, vcx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| RootView::new(app_state, window, cx));
        Root::new(view, window, cx)
    });
    vcx.simulate_resize(size(px(1400.), px(900.)));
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
fn three_panes_render(cx: &mut TestAppContext) {
    let (_, cx) = setup(cx);
    for pane in ["pane-list", "pane-note", "pane-pr"] {
        assert!(bounds(cx, pane.into()).is_some(), "{pane} is missing");
    }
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
