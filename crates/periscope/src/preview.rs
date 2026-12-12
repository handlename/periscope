//! Fixture data for looking at the UI without GitHub (local preview only).
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;

use periscope_core::note::parse_note;
use periscope_core::pr::{CiState, PrKey, PrSummary, Reviewer, ReviewerState};
use periscope_core::prompt::{FileChange, PrMeta};
use periscope_core::record::PrRecord;
use periscope_core::settings::{Appearance, RepoSetting, Settings};

use crate::app_state::{AppState, PrBody};
use crate::env::Tools;
use crate::store::Store;

const NOTE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../periscope-core/fixtures/review_note.json"
));

pub fn state(dark: bool) -> AppState {
    let dir = std::env::temp_dir().join(format!("periscope-preview-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut settings = Settings::default();
    settings.appearance = if dark {
        Appearance::Dark
    } else {
        Appearance::Light
    };
    settings.locale = periscope_core::settings::Locale::Ja;
    settings.repos = vec![RepoSetting {
        repo: "natureglobal/nature-server".into(),
        clone_path: dir.clone(),
    }];
    let rv = |l: &str, s: ReviewerState| Reviewer {
        login: l.into(),
        state: s,
        team: false,
    };
    // number, group, title, CI, reviewers, draft
    type Row<'a> = (u64, &'a str, &'a str, Option<CiState>, Vec<Reviewer>, bool);
    let rows: Vec<Row> = vec![
        (
            376,
            "Performance",
            "chore(deps): update dependency ruby to v4",
            Some(CiState::Passed),
            vec![
                rv("alice", ReviewerState::Approved),
                rv("bob", ReviewerState::Pending),
            ],
            false,
        ),
        (
            834,
            "Performance",
            "Update dependency ruby to v4",
            Some(CiState::Failed),
            vec![rv("carol", ReviewerState::ChangesRequested)],
            false,
        ),
        (
            298,
            "Reliability",
            "feat: nature-server が確かめた時刻で uncertaintyInMilliseconds を決める",
            Some(CiState::Passed),
            vec![
                rv("dave", ReviewerState::Commented),
                rv("erin", ReviewerState::Pending),
                rv("frank", ReviewerState::Pending),
            ],
            false,
        ),
        (
            456,
            "Reliability",
            "[irdb] Add aqua/aqa-re1a",
            Some(CiState::Running),
            vec![rv("gina", ReviewerState::Pending)],
            false,
        ),
        (
            44,
            "Other",
            "Rename the handler module",
            None,
            vec![rv("alice", ReviewerState::Pending)],
            true,
        ),
    ];
    let mut records = HashMap::new();
    let mut prs = Vec::new();
    for (n, group, title, ci, reviewers, draft) in rows {
        let key = PrKey::new("natureglobal", "nature-server", n);
        if !draft {
            let mut note = parse_note(&serde_json::from_str(NOTE).unwrap()).unwrap();
            note.group = group.into();
            records.insert(
                key.clone(),
                PrRecord {
                    note: Some(note),
                    reviewed_head_sha: Some(format!("{n:040}")),
                    attempted_head_sha: Some(format!("{n:040}")),
                    ..Default::default()
                },
            );
        }
        prs.push(PrSummary {
            key,
            head_sha: format!("{n:040}"),
            title: title.into(),
            author: "octocat".into(),
            updated_at: "2026-12-12T01:00:00Z".into(),
            created_at: "2026-12-10T00:00:00Z".into(),
            reviewers,
            ci,
            is_draft: draft,
            base_ref: "main".into(),
            head_ref: "feature".into(),
            cross_repo: false,
        });
    }
    let tools = Tools {
        claude: None,
        git: None,
        path: OsString::new(),
    };
    let mut state = AppState::new(settings, records, Store::new(dir), tools, None);
    for pr in &prs {
        state.bodies.insert(
            pr.key.clone(),
            PrBody::Loaded {
                meta: Box::new(PrMeta {
                    key: pr.key.clone(),
                    title: pr.title.clone(),
                    body: "Caches the parsed configuration between requests.\n\n- Adds `ConfigCache`\n- Uses it in the handler".into(),
                    author: pr.author.clone(),
                    base_ref: "main".into(),
                    head_sha: pr.head_sha.clone(),
                }),
                files: vec![FileChange {
                    filename: "src/config.rs".into(),
                    status: "modified".into(),
                    additions: 11,
                    deletions: 4,
                    patch: Some("@@ -1,5 +1,9 @@\n use std::fs;\n use std::io;\n+use std::sync::Mutex;\n+use std::time::SystemTime;\n-pub fn load(path: &Path) -> io::Result<Config> {\n-    let text = fs::read_to_string(path)?;\n+pub struct ConfigCache {\n+    path: PathBuf,\n+    cached: Mutex<Option<(SystemTime, Config)>>,\n+}\n }\n@@ -26,13 +28,17 @@ impl ConfigCache {\n     pub fn get(&self) -> io::Result<Config> {\n         let mut cached = self.cached.lock().unwrap();\n-        let text = fs::read_to_string(&self.path)?;\n+        if let Some((mtime, config)) = cached.as_ref() {\n+            return Ok(config.clone());\n+        }\n         let config = parse(&text)?;\n         Ok(config)\n     }\n \n     fn refresh(&self) -> io::Result<()> {\n         let text = fs::read_to_string(&self.path)?;\n-        let mtime = fs::metadata(&self.path)?.modified()?;\n+        let config = parse(&text)?;\n+        let mtime = fs::metadata(&self.path)?.modified()?;\n+        *self.cached.lock().unwrap() = Some((mtime, config));\n         Ok(())\n     }\n }\n".into()),
                }],
                generated: HashSet::new(),
            },
        );
    }
    state.has_pat = true;
    state.selected = prs.first().map(|p| p.key.clone());
    state.prs = prs;
    state
}
