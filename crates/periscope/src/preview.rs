//! Fixture data for looking at the UI without GitHub (local preview only).
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;

use periscope_core::checks::{Check, CheckState};
use periscope_core::commit_links::CommitRef;
use periscope_core::note::{Severity, parse_note};
use periscope_core::point_edits::{self, PointEdit};
use periscope_core::pr::{CiState, PrKey, PrSummary, Reviewer, ReviewerState};
use periscope_core::prompt::{CommitInfo, FileChange, PrMeta};
use periscope_core::record::{PrRecord, Question};
use periscope_core::settings::{Appearance, Locale, RepoSetting, Settings};

use crate::app_state::{AppState, CommitBody, FileAt, FileBody, PrBody, ThreadsBody};
use crate::env::Tools;
use crate::github::{Artifact, ArtifactKind, CommitDetail, IssueComment, PrReview, ReviewVerdict};
use crate::store::Store;

const NOTE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../periscope-core/fixtures/review_note.json"
));

const QUESTION: &str = "> **must** mtime is read after the file (`src/config.rs:42`)\n\nWould reading the mtime first fix this, or is there still a window where a stale config is cached?";

const QUESTION_2: &str = "The test in `tests/config.rs` follows the naming of the other tests in that file. Is the nit still worth raising?";

const ANSWER_2: &str = "No. The other tests in `tests/config.rs` use the same `loads_*` names, so renaming this one alone would make the file less consistent. I withdrew the nit.";

const ANSWER: &str = "Reading the mtime first closes the main window: if the file changes after the stat, the next request sees a newer mtime and reloads.\n\nOne gap remains. On a filesystem with 1-second mtime resolution, two writes within the same second leave the mtime unchanged, so the second write is missed until the file changes again (`src/config.rs:44`).\n\nTo cover that too, compare the file length as well as the mtime, or hash the contents when the mtime is less than a second old.";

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
    // The fixture answers below render translated text (the review point
    // changes), so the fixture's language must be set before they are built.
    rust_i18n::set_locale(settings.locale.code());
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
            let mut questions = Vec::new();
            if n == 42 {
                // The selected PR: no call tree, so its review points fit in a
                // screenshot, and a question to the agent.
                note.call_tree.clear();
                // The answers changed two review points.
                let edit = |point, severity, withdrawn, reason: &str| PointEdit {
                    point,
                    severity,
                    title: None,
                    detail: None,
                    withdrawn,
                    reason: reason.into(),
                };
                let first = point_edits::apply(
                    &mut note,
                    vec![edit(
                        3,
                        Some(Severity::Should),
                        None,
                        "A second write within the same second is missed, so this is a gap to fix rather than an open question.",
                    )],
                    "2026-12-12T01:31:00Z",
                    1,
                );
                let second = point_edits::apply(
                    &mut note,
                    vec![edit(
                        4,
                        None,
                        Some(true),
                        "The name matches the other tests in the file.",
                    )],
                    "2026-12-12T01:40:00Z",
                    2,
                );
                let answer = |text: &str, applied| {
                    format!("{text}{}", crate::app_state::point_changes(applied, None))
                };
                questions = vec![
                    Question {
                        id: 1,
                        asked_at: "2026-12-12T01:30:00Z".into(),
                        text: QUESTION.into(),
                        head_sha: None,
                        answer: Some(answer(ANSWER, &first)),
                        error: None,
                    },
                    Question {
                        id: 2,
                        asked_at: "2026-12-12T01:39:00Z".into(),
                        text: QUESTION_2.into(),
                        head_sha: None,
                        answer: Some(answer(ANSWER_2, &second)),
                        error: None,
                    },
                ];
            }
            records.insert(
                key.clone(),
                PrRecord {
                    note: Some(note),
                    questions,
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
                    body: "Caches the parsed configuration between requests.\n\n- Adds `ConfigCache` (3f9c2a7)\n- Uses it in the handler".into(),
                    author: pr.author.clone(),
                    base_ref: "main".into(),
                    head_sha: pr.head_sha.clone(),
                }),
                files: vec![FileChange {
                    filename: "src/config.rs".into(),
                    status: "modified".into(),
                    additions: 12,
                    deletions: 4,
                    patch: Some("@@ -1,5 +1,9 @@\n use std::fs;\n use std::io;\n+use std::sync::Mutex;\n+use std::time::SystemTime;\n-pub fn load(path: &Path) -> io::Result<Config> {\n-    let text = fs::read_to_string(path)?;\n+pub struct ConfigCache {\n+    path: PathBuf,\n+    cached: Mutex<Option<(SystemTime, Config)>>,\n+}\n }\n@@ -26,13 +28,17 @@ impl ConfigCache {\n     pub fn get(&self) -> io::Result<Config> {\n         let mut cached = self.cached.lock().unwrap();\n-        let text = fs::read_to_string(&self.path)?;\n+        if let Some((mtime, config)) = cached.as_ref() {\n+            return Ok(config.clone());\n+        }\n         let config = parse(&text)?;\n         Ok(config)\n     }\n \n     fn refresh(&self) -> io::Result<()> {\n         let text = fs::read_to_string(&self.path)?;\n-        let mtime = fs::metadata(&self.path)?.modified()?;\n+        let config = parse(&text)?;\n+        let mtime = fs::metadata(&self.path)?.modified()?;\n+        *self.cached.lock().unwrap() = Some((mtime, config));\n         Ok(())\n     }\n }\n".into()),
                }, FileChange {
                    filename: "docs/caching.md".into(),
                    status: "added".into(),
                    additions: 9,
                    deletions: 0,
                    patch: Some(format!("@@ -0,0 +1,9 @@\n{}", CACHING_DOC.lines().map(|l| format!("+{l}\n")).collect::<String>())),
                }],
                generated: HashSet::new(),
                commits: Ok(commits()),
                artifacts: Ok(artifacts(&pr.head_sha)),
            },
        );
    }
    for pr in &prs {
        state.threads.insert(pr.key.clone(), threads());
        state.checks.insert(pr.key.clone(), checks(pr.ci));
    }
    let first = commits().remove(0);
    state.commit_bodies.insert(
        CommitRef::new(&prs[0].key.owner, &prs[0].key.repo, first.sha.clone()),
        CommitBody::Loaded(Box::new(CommitDetail {
            info: first,
            files: vec![FileChange {
                filename: "src/config.rs".into(),
                status: "modified".into(),
                additions: 5,
                deletions: 2,
                patch: Some("@@ -1,5 +1,8 @@\n use std::fs;\n use std::io;\n+use std::sync::Mutex;\n-pub fn load(path: &Path) -> io::Result<Config> {\n-    let text = fs::read_to_string(path)?;\n+pub struct ConfigCache {\n+    path: PathBuf,\n+    cached: Mutex<Option<Config>>,\n+}\n }\n".into()),
            }],
        })),
    );
    for pr in &prs {
        state.file_bodies.insert(
            FileAt {
                key: pr.key.clone(),
                path: "docs/caching.md".into(),
                rev: pr.head_sha.clone(),
            },
            FileBody::Loaded(CACHING_DOC.into()),
        );
    }
    state.has_pat = true;
    state.selected = prs.first().map(|p| p.key.clone());
    state.prs = prs;
    state
}

/// The Markdown file of the fixture diff, which its preview shows.
const CACHING_DOC: &str = "# Config caching

The handler reads the configuration through `ConfigCache`, which parses
the file once and again only when its modification time changes.

| Call | Reads the file |
| --- | --- |
| First `get` | Yes |
| Later `get`, file unchanged | No |
";

/// The Commits tab's fixture, oldest first. The description links the
/// first by its hash.
/// Made-up reports on the PR: one on its head, one on an older commit.
fn artifacts(head_sha: &str) -> Vec<Artifact> {
    vec![
        Artifact {
            number: 2,
            name: "Benchmark report".into(),
            kind: ArtifactKind::Markdown,
            body: "## Config load time\n\nMeasured over 10,000 requests against the sample config.\n\n| | p50 | p99 |\n|---|---|---|\n| main | 1.84 ms | 4.10 ms |\n| This PR | 0.02 ms | 0.31 ms |\n\nThe cache hit rate was 99.9%. The first request after a config change still parses the file.\n\n<details>\n<summary>How it was measured</summary>\n\n`cargo bench --bench config_load` on a 4-core runner, 5 runs, median shown.\n\n</details>".into(),
            commit: Some(head_sha.to_string()),
            author: "bench-bot".into(),
            updated_at: "2026-12-08T10:20:00Z".into(),
        },
        Artifact {
            number: 1,
            name: "Coverage".into(),
            kind: ArtifactKind::Html,
            body: "<h1>Coverage</h1><p>src/config.rs: 92%</p>".into(),
            commit: Some("3f9c2a7d41e85b06c3a9f1d27e4b8c5a0d6e1f92".into()),
            author: "carol".into(),
            updated_at: "2026-12-07T09:30:00Z".into(),
        },
    ]
}

fn commits() -> Vec<CommitInfo> {
    let commit = |sha: &str, message: &str, author: &str, date: &str| CommitInfo {
        sha: sha.into(),
        message: message.into(),
        author: author.into(),
        date: date.into(),
    };
    vec![
        commit(
            "3f9c2a7d41e85b06c3a9f1d27e4b8c5a0d6e1f92",
            "Add ConfigCache\n\nParsing the config on every request showed up in the profile.\nThe cache keeps the parsed config with the file's mtime.",
            "octocat",
            "2026-12-07T09:12:00Z",
        ),
        commit(
            "8a1e4c9b2f7d03e65a8c1b9d4f2e7a60c3b5d184",
            "Use the cache in the handler",
            "octocat",
            "2026-12-07T09:40:00Z",
        ),
        commit(
            "c47b1d8e9a2f36c05b7e4a1d8c9f2b3e6a0d5c71",
            "Read the mtime before the file",
            "octocat",
            "2026-12-08T09:55:00Z",
        ),
    ]
}

/// The Comments tab's fixture: a conversation with reviews and no review
/// threads.
fn threads() -> ThreadsBody {
    let review = |id, author: &str, verdict, body: &str, at: &str| PrReview {
        id,
        author: author.into(),
        verdict,
        body: body.into(),
        submitted_at: at.into(),
    };
    ThreadsBody::Loaded {
        review: Vec::new(),
        resolved: HashSet::new(),
        issue: vec![IssueComment {
            id: 1,
            author: "octocat".into(),
            body: "Moved the mtime read before the parse in c47b1d8, as suggested.".into(),
            created_at: "2026-12-08T10:00:00Z".into(),
        }],
        reviews: vec![
            review(
                2,
                "carol",
                ReviewVerdict::ChangesRequested,
                "The cache can serve a stale config if the file changes between the read and the stat.",
                "2026-12-08T09:00:00Z",
            ),
            review(
                3,
                "carol",
                ReviewVerdict::Approved,
                "Looks good now.",
                "2026-12-08T11:00:00Z",
            ),
        ],
        reactions: HashMap::new(),
    }
}

/// Checks that add up to `ci`: two workflows of jobs and a commit status.
fn checks(ci: Option<CiState>) -> Vec<Check> {
    let Some(ci) = ci else {
        return Vec::new();
    };
    let job = |name: &str, workflow: &str, run: u32, state| Check {
        name: name.into(),
        state,
        url: Some(format!(
            "https://github.com/example/api/actions/runs/{run}/job/1"
        )),
        workflow: Some(workflow.into()),
        workflow_url: Some(format!("https://github.com/example/api/actions/runs/{run}")),
    };
    let test = match ci {
        CiState::Passed => CheckState::Passed,
        CiState::Failed => CheckState::Failed,
        CiState::Running => CheckState::Running,
    };
    vec![
        job("build (macos)", "CI", 1, CheckState::Passed),
        job("build (linux)", "CI", 1, CheckState::Passed),
        job("test", "CI", 1, test),
        job("clippy", "Lint", 2, CheckState::Passed),
        job("docs", "Lint", 2, CheckState::Skipped),
        Check {
            name: "coverage".into(),
            state: CheckState::Passed,
            url: Some("https://coverage.example.com/example/api".into()),
            workflow: None,
            workflow_url: None,
        },
    ]
}
