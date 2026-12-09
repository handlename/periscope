//! How each queued job runs. Every function blocks and returns its result as a
//! value; `AppState` applies it to the queue and the PR records.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use periscope_core::agent::{AgentRunner, Answer, AskRequest, ReviewOutcome, ReviewRequest};
use periscope_core::git_remote::pick_remote;
use periscope_core::note::REVIEW_NOTE_SCHEMA;
use periscope_core::pr::PrKey;
use periscope_core::prompt::{DIFF_LIMIT_BYTES, build_review_prompt};
use periscope_core::queue::{JobKind, ReviewJob};
use periscope_core::record::PrRecord;
use periscope_core::settings::Settings;

use crate::git::Git;
use crate::github::GitHubClient;
use crate::store::Store;

pub const REVIEW_TIMEOUT: Duration = Duration::from_secs(15 * 60);
pub const ASK_TIMEOUT: Duration = Duration::from_secs(5 * 60);

#[derive(Debug)]
pub enum JobOutcome {
    Reviewed(Box<ReviewOutcome>),
    /// The PR head moved after the job was queued. Nothing ran; the new head
    /// goes back to waiting.
    HeadMoved {
        new_head: String,
    },
    Answered(Answer),
    WorktreeRemoved,
}

pub type JobResult = Result<JobOutcome, String>;

#[derive(Clone)]
pub struct Jobs {
    pub github: GitHubClient,
    pub git: Git,
    pub runner: Arc<dyn AgentRunner>,
    pub store: Store,
}

impl Jobs {
    /// Runs one job. `record` is the PR record as it is when the job starts,
    /// so an Ask resumes the session of the latest review.
    pub fn run(&self, job: &ReviewJob, settings: &Settings, record: &PrRecord) -> JobResult {
        let clone = settings
            .clone_path(&job.key)
            .ok_or_else(|| format!("no clone path is set for {}", job.key.repo_full_name()))?;
        match &job.kind {
            JobKind::Review { head_sha, .. } => self.review(&job.key, clone, head_sha, settings),
            JobKind::Ask { question_id } => {
                self.ask(&job.key, clone, *question_id, record, settings)
            }
            JobKind::RemoveWorktree => self
                .git
                .remove_worktree(clone, &self.store.worktree_path(&job.key), job.key.number)
                .map(|()| JobOutcome::WorktreeRemoved)
                .map_err(|e| e.to_string()),
        }
    }

    fn review(&self, key: &PrKey, clone: &Path, head: &str, settings: &Settings) -> JobResult {
        let detail = self.github.pr_detail(key).map_err(|e| e.to_string())?;
        if detail.meta.head_sha != head {
            return Ok(JobOutcome::HeadMoved {
                new_head: detail.meta.head_sha,
            });
        }
        let wt = self.prepare_worktree(key, clone, head, true)?;
        let commits = self.github.pr_commits(key).map_err(|e| e.to_string())?;
        let files = self.github.pr_files(key).map_err(|e| e.to_string())?;
        let status = self.github.pr_status(key).map_err(|e| e.to_string())?;
        let prompt = build_review_prompt(
            &settings.prompt,
            settings.locale,
            &detail.meta,
            &status,
            &commits,
            &files,
            DIFF_LIMIT_BYTES,
        );
        let before = self.status(&wt)?;
        let result = self.runner.review(&ReviewRequest {
            cwd: wt.clone(),
            prompt,
            schema: REVIEW_NOTE_SCHEMA.to_string(),
            model: settings.review_model.clone(),
            timeout: REVIEW_TIMEOUT,
            log: Some(self.store.new_log_path(key, "review")),
        });
        self.ensure_untouched(&wt, &before)?;
        result
            .map(|o| JobOutcome::Reviewed(Box::new(o)))
            .map_err(|e| e.to_string())
    }

    fn ask(
        &self,
        key: &PrKey,
        clone: &Path,
        question_id: u64,
        record: &PrRecord,
        settings: &Settings,
    ) -> JobResult {
        let session_id = record
            .session_id
            .clone()
            .ok_or("there is no review session to ask")?;
        let head = record
            .reviewed_head_sha
            .as_deref()
            .ok_or("the PR has not been reviewed")?;
        let question = record
            .questions
            .iter()
            .find(|q| q.id == question_id)
            .ok_or("the question no longer exists")?;
        let wt = self.prepare_worktree(key, clone, head, false)?;
        let before = self.status(&wt)?;
        let result = self.runner.ask(&AskRequest {
            cwd: wt.clone(),
            session_id,
            question: question.text.clone(),
            model: settings.ask_model.clone(),
            timeout: ASK_TIMEOUT,
            log: Some(self.store.new_log_path(key, &format!("ask-{question_id}"))),
        });
        self.ensure_untouched(&wt, &before)?;
        result.map(JobOutcome::Answered).map_err(|e| e.to_string())
    }

    /// Puts the PR's worktree at `head`. An Ask fetches only when the worktree
    /// cannot be made from what the clone already has.
    fn prepare_worktree(
        &self,
        key: &PrKey,
        clone: &Path,
        head: &str,
        always_fetch: bool,
    ) -> Result<PathBuf, String> {
        let wt = self.store.worktree_path(key);
        if !always_fetch && self.git.ensure_worktree(clone, &wt, head).is_ok() {
            return Ok(wt);
        }
        let remotes = self.git.remotes(clone).map_err(|e| e.to_string())?;
        let remote = pick_remote(&remotes, &key.owner, &key.repo).ok_or_else(|| {
            format!(
                "no remote of {} points at github.com/{}",
                clone.display(),
                key.repo_full_name()
            )
        })?;
        self.git
            .fetch_pr(clone, &remote, key.number)
            .map_err(|e| e.to_string())?;
        self.git
            .ensure_worktree(clone, &wt, head)
            .map_err(|e| e.to_string())?;
        Ok(wt)
    }

    fn status(&self, wt: &Path) -> Result<String, String> {
        self.git.status(wt).map_err(|e| e.to_string())
    }

    /// The runtime check of ADR 7: a job that left any file behind fails. Files
    /// that were there before the agent ran are not its doing.
    fn ensure_untouched(&self, wt: &Path, before: &str) -> Result<(), String> {
        if self.status(wt)? == before {
            Ok(())
        } else {
            Err("the agent changed files in the worktree".into())
        }
    }
}

/// Of the PRs `plan_poll` marked as removed, those GitHub confirms are closed or
/// merged. A PR that only left the query, or whose state could not be read, keeps
/// its worktree: a search can miss a PR while paging.
pub fn confirm_closed(github: &GitHubClient, removed: &[PrKey]) -> Vec<PrKey> {
    removed
        .iter()
        .filter(|key| github.pr_detail(key).is_ok_and(|d| !d.open))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use mockito::{Server, ServerGuard};
    use periscope_core::agent::AgentError;
    use periscope_core::note::parse_note;
    use periscope_core::record::Question;
    use periscope_core::settings::RepoSetting;
    use serde_json::json;

    use super::*;
    use crate::git::tests::{fixture, git, sh};

    const NOTE: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../periscope-core/fixtures/review_note.json"
    ));

    #[derive(Default)]
    struct FakeRunner {
        dirty: bool,
        prompts: Mutex<Vec<String>>,
        sessions: Mutex<Vec<String>>,
    }

    impl AgentRunner for FakeRunner {
        fn review(&self, req: &ReviewRequest) -> Result<ReviewOutcome, AgentError> {
            self.prompts.lock().unwrap().push(req.prompt.clone());
            if self.dirty {
                std::fs::write(req.cwd.join("pwned.txt"), "x").unwrap();
            }
            let note = parse_note(&serde_json::from_str(NOTE).unwrap())?;
            Ok(ReviewOutcome {
                note,
                session_id: "s1".into(),
            })
        }

        fn ask(&self, req: &AskRequest) -> Result<Answer, AgentError> {
            self.sessions.lock().unwrap().push(req.session_id.clone());
            Ok(Answer {
                markdown: format!("answer to {}", req.question),
                session_id: req.session_id.clone(),
            })
        }
    }

    struct Env {
        _root: tempfile::TempDir,
        server: ServerGuard,
        jobs: Jobs,
        runner: Arc<FakeRunner>,
        settings: Settings,
        head: String,
    }

    fn env(runner: FakeRunner) -> Env {
        let (root, clone, _bare, head) = fixture();
        let server = Server::new();
        let runner = Arc::new(runner);
        let jobs = Jobs {
            github: GitHubClient::new(server.url(), "t"),
            git: git(),
            runner: runner.clone(),
            store: Store::new(root.path().join("data")),
        };
        let mut settings = Settings::default();
        settings.prompt = "Focus on safety.".into();
        settings.repos = vec![RepoSetting {
            repo: "acme/app".into(),
            clone_path: clone,
        }];
        Env {
            _root: root,
            server,
            jobs,
            runner,
            settings,
            head,
        }
    }

    fn key() -> PrKey {
        PrKey::new("acme", "app", 1)
    }

    fn mock_pr(server: &mut ServerGuard, head: &str, state: &str) {
        server
            .mock("GET", "/repos/acme/app/pulls/1")
            .with_body(
                json!({ "title": "Change a.txt", "body": "", "state": state, "user": { "login": "dev" },
                        "base": { "ref": "main" }, "head": { "sha": head } })
                .to_string(),
            )
            .create();
        server
            .mock("GET", "/repos/acme/app/pulls/1/commits?per_page=100")
            .with_body(json!([{ "sha": head, "commit": { "message": "two" } }]).to_string())
            .create();
        server
            .mock("POST", "/graphql")
            .with_body(
                json!({ "data": { "repository": { "pullRequest": {
                    "reviewDecision": "REVIEW_REQUIRED",
                    "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "state": "SUCCESS" } } }] },
                    "reviewThreads": { "nodes": [] }
                } } } })
                .to_string(),
            )
            .create();
        server
            .mock("GET", "/repos/acme/app/pulls/1/files?per_page=100")
            .with_body(
                json!([{ "filename": "a.txt", "status": "modified", "additions": 1, "deletions": 1,
                         "patch": "@@ -1 +1 @@\n-one\n+two" }])
                .to_string(),
            )
            .create();
    }

    fn review_job(head: &str) -> ReviewJob {
        ReviewJob {
            id: 1,
            key: key(),
            kind: JobKind::Review {
                head_sha: head.into(),
                manual: false,
            },
        }
    }

    #[test]
    fn review_runs_in_fresh_worktree() {
        let mut e = env(FakeRunner::default());
        mock_pr(&mut e.server, &e.head, "open");
        let result = e
            .jobs
            .run(&review_job(&e.head), &e.settings, &PrRecord::default());
        assert!(
            matches!(result, Ok(JobOutcome::Reviewed(ref o)) if o.session_id == "s1"),
            "{result:?}"
        );

        let wt = e.jobs.store.worktree_path(&key());
        assert_eq!(sh(&wt, &["rev-parse", "HEAD"]), e.head);
        let prompts = e.runner.prompts.lock().unwrap();
        assert!(prompts[0].starts_with("Focus on safety."));
        assert!(prompts[0].contains("+two"));
        assert!(prompts[0].contains("CI: SUCCESS\nReview state: REVIEW_REQUIRED"));
    }

    #[test]
    fn review_stops_when_head_moved() {
        let mut e = env(FakeRunner::default());
        mock_pr(&mut e.server, "f00d", "open");
        let result = e
            .jobs
            .run(&review_job(&e.head), &e.settings, &PrRecord::default());
        assert!(matches!(result, Ok(JobOutcome::HeadMoved { ref new_head }) if new_head == "f00d"));
        assert!(e.runner.prompts.lock().unwrap().is_empty());
    }

    #[test]
    fn changed_worktree_fails_the_job() {
        let mut e = env(FakeRunner {
            dirty: true,
            ..FakeRunner::default()
        });
        mock_pr(&mut e.server, &e.head, "open");
        let result = e
            .jobs
            .run(&review_job(&e.head), &e.settings, &PrRecord::default());
        assert!(
            matches!(result, Err(ref m) if m.contains("changed files")),
            "{result:?}"
        );
    }

    #[test]
    fn files_left_before_the_agent_ran_do_not_fail_the_review() {
        let mut e = env(FakeRunner::default());
        mock_pr(&mut e.server, &e.head, "open");
        e.jobs
            .run(&review_job(&e.head), &e.settings, &PrRecord::default())
            .unwrap();
        let wt = e.jobs.store.worktree_path(&key());
        std::fs::write(wt.join(".env.local"), "x").unwrap();
        let again = e
            .jobs
            .run(&review_job(&e.head), &e.settings, &PrRecord::default());
        assert!(matches!(again, Ok(JobOutcome::Reviewed(_))), "{again:?}");
        assert!(!wt.join(".env.local").exists());
    }

    #[test]
    fn ask_recreates_removed_worktree() {
        let mut e = env(FakeRunner::default());
        mock_pr(&mut e.server, &e.head, "open");
        e.jobs
            .run(&review_job(&e.head), &e.settings, &PrRecord::default())
            .unwrap();

        let remove = ReviewJob {
            id: 2,
            key: key(),
            kind: JobKind::RemoveWorktree,
        };
        let removed = e.jobs.run(&remove, &e.settings, &PrRecord::default());
        assert!(matches!(removed, Ok(JobOutcome::WorktreeRemoved)));
        let wt = e.jobs.store.worktree_path(&key());
        assert!(!wt.exists());

        let record = PrRecord {
            session_id: Some("s1".into()),
            reviewed_head_sha: Some(e.head.clone()),
            questions: vec![Question {
                id: 4,
                asked_at: "2026-12-08T00:00:00Z".into(),
                text: "Why two?".into(),
                head_sha: Some(e.head.clone()),
                answer: None,
                error: None,
            }],
            ..PrRecord::default()
        };
        let ask = ReviewJob {
            id: 3,
            key: key(),
            kind: JobKind::Ask { question_id: 4 },
        };
        let result = e.jobs.run(&ask, &e.settings, &record);
        assert!(
            matches!(result, Ok(JobOutcome::Answered(ref a)) if a.markdown == "answer to Why two?"),
            "{result:?}"
        );
        assert_eq!(*e.runner.sessions.lock().unwrap(), vec!["s1".to_string()]);
        assert_eq!(sh(&wt, &["rev-parse", "HEAD"]), e.head);
    }

    #[test]
    fn unconfigured_repo_fails() {
        let e = env(FakeRunner::default());
        let mut job = review_job(&e.head);
        job.key = PrKey::new("acme", "other", 1);
        assert!(e.jobs.run(&job, &e.settings, &PrRecord::default()).is_err());
    }

    #[test]
    fn confirm_closed_keeps_open_and_unknown() {
        let mut server = Server::new();
        for (n, state) in [(1, "open"), (2, "closed")] {
            server
                .mock("GET", format!("/repos/acme/app/pulls/{n}").as_str())
                .with_body(json!({ "state": state, "head": { "sha": "x" } }).to_string())
                .create();
        }
        server
            .mock("GET", "/repos/acme/app/pulls/3")
            .with_status(500)
            .create();
        let keys: Vec<PrKey> = (1..=3).map(|n| PrKey::new("acme", "app", n)).collect();
        let closed = confirm_closed(&GitHubClient::new(server.url(), "t"), &keys);
        assert_eq!(closed, vec![PrKey::new("acme", "app", 2)]);
    }
}
