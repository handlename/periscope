//! Fixture data for looking at the UI without GitHub (local preview only).
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;

use periscope_core::note::parse_note;
use periscope_core::pr::{CiState, PrKey, PrSummary, Reviewer, ReviewerState};
use periscope_core::prompt::{FileChange, PrMeta};
use periscope_core::record::PrRecord;
use periscope_core::settings::{Appearance, Locale, RepoSetting, Settings};

use crate::app_state::{AppState, PrBody};
use crate::env::Tools;
use crate::store::Store;

const NOTE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../periscope-core/fixtures/review_note.json"
));

/// The fixture state. `locale` is the UI language (`en` or `ja`, default `ja`).
/// Every repository and person in it is made up, so screenshots of it can be
/// published.
pub fn state(dark: bool, locale: Option<&str>) -> AppState {
    let dir = std::env::temp_dir().join(format!("periscope-preview-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut settings = Settings::default();
    settings.appearance = if dark {
        Appearance::Dark
    } else {
        Appearance::Light
    };
    settings.locale = match locale {
        Some("en") => Locale::En,
        _ => Locale::Ja,
    };
    settings.repos = ["example/api", "example/web"]
        .into_iter()
        .map(|repo| RepoSetting {
            repo: repo.into(),
            clone_path: dir.clone(),
        })
        .collect();
    let rv = |l: &str, s: ReviewerState| Reviewer {
        login: l.into(),
        state: s,
        team: false,
    };
    // repo, number, group, title, CI, reviewers, draft
    type Row<'a> = (
        &'a str,
        u64,
        &'a str,
        &'a str,
        Option<CiState>,
        Vec<Reviewer>,
        bool,
    );
    let rows: Vec<Row> = vec![
        (
            "api",
            42,
            "Performance",
            "Cache the parsed config between requests",
            Some(CiState::Passed),
            vec![
                rv("alice", ReviewerState::Approved),
                rv("bob", ReviewerState::Pending),
            ],
            false,
        ),
        (
            "web",
            128,
            "Performance",
            "Lazy-load the settings page",
            Some(CiState::Failed),
            vec![rv("carol", ReviewerState::ChangesRequested)],
            false,
        ),
        (
            "api",
            45,
            "Reliability",
            "Retry webhook deliveries with backoff",
            Some(CiState::Passed),
            vec![
                rv("dave", ReviewerState::Commented),
                rv("erin", ReviewerState::Pending),
                rv("frank", ReviewerState::Pending),
            ],
            false,
        ),
        (
            "web",
            131,
            "Reliability",
            "Keep the draft when the upload fails",
            Some(CiState::Running),
            vec![rv("gina", ReviewerState::Pending)],
            false,
        ),
        (
            "api",
            51,
            "Other",
            "Rename the handler module",
            None,
            vec![rv("alice", ReviewerState::Pending)],
            true,
        ),
    ];
    let mut records = HashMap::new();
    let mut prs = Vec::new();
    for (repo, n, group, title, ci, reviewers, draft) in rows {
        let key = PrKey::new("example", repo, n);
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
