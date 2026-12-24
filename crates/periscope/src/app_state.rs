//! `AppState`: the one entity that holds the PR list, the queue and the PR
//! records, and the only writer of stored data (plan D2-A).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui::{AppContext, Context, Task};
use periscope_core::agent_comments::Unplaced;
use periscope_core::checks::{Check, rollup};
use periscope_core::commit_links::CommitRef;
use periscope_core::diff::Side;
use periscope_core::knowledge::{KnowledgeState, PROFILE_BATCH, new_questions};
use periscope_core::point_edits::{self, Applied, Skipped};
use periscope_core::pr::{CiState, PrKey, PrSummary};
use periscope_core::prompt::{CommitInfo, FileChange, PrMeta};
use periscope_core::queue::{JobKind, ReviewJob, ReviewQueue};
use periscope_core::record::{PrRecord, Question, utc_timestamp};
use periscope_core::settings::Settings;
use periscope_core::thread::{CommentThread, build_threads, quote_reply};
use periscope_core::usage::{Quota, Tripped, latest_quota};
use rust_i18n::t;

use crate::claude::ClaudeCodeRunner;
use crate::env::Tools;
use crate::git::Git;
use crate::github::{
    API_URL, Artifact, CommitDetail, DraftComment, DraftThread, GitHubClient, GitHubError,
    IssueComment, PrReview, PrSearch, Reaction, ReactionGroup, ReactionTarget, Reactions,
    ReviewEvent,
};
use crate::poller::{AskOutcome, JobOutcome, JobResult, Jobs, confirm_closed};
use crate::store::Store;

/// The PR description and files shown in the right pane, fetched when a PR is
/// selected.
#[derive(Debug, Clone)]
pub enum PrBody {
    Loading,
    Loaded {
        meta: Box<PrMeta>,
        files: Vec<FileChange>,
        /// The files `.gitattributes` marks `linguist-generated`, which the
        /// diff starts collapsed.
        generated: HashSet<String>,
        /// The PR's commits, oldest first, or why they could not be
        /// fetched; the rest of the PR shows either way.
        commits: Result<Vec<CommitInfo>, String>,
        /// The documents published to the PR's Artifacts tab, or why they
        /// could not be fetched.
        artifacts: Result<Vec<Artifact>, String>,
    },
    Failed(String),
}

/// A commit opened from the Commits tab or a link, with its changes.
#[derive(Debug, Clone)]
pub enum CommitBody {
    Loading,
    Loaded(Box<CommitDetail>),
    Failed(String),
}

/// A file of a PR's repository at a revision, fetched to preview it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileAt {
    pub key: PrKey,
    pub path: String,
    pub rev: String,
}

/// The text of a [`FileAt`], once fetched.
#[derive(Debug, Clone)]
pub enum FileBody {
    Loading,
    Loaded(Arc<str>),
    /// There is no such file at the revision.
    Missing,
    Failed(String),
}

/// The PR's comments, fetched with its body and again after each reply or reaction.
#[derive(Debug, Clone)]
pub enum ThreadsBody {
    Loading,
    Loaded {
        review: Vec<CommentThread>,
        /// Root comment ids of resolved review threads.
        resolved: HashSet<u64>,
        issue: Vec<IssueComment>,
        /// Submitted reviews with a verdict or a summary, oldest first.
        reviews: Vec<PrReview>,
        reactions: HashMap<ReactionTarget, Reactions>,
    },
    Failed(String),
}

impl ThreadsBody {
    /// How many comments the Comments tab lists, for its count: every review
    /// comment (roots and replies, resolved or not), every conversation
    /// comment, and every submitted review. `None` until they are loaded.
    pub fn count(&self) -> Option<usize> {
        match self {
            ThreadsBody::Loaded {
                review,
                issue,
                reviews,
                ..
            } => Some(
                review.iter().map(|t| 1 + t.replies.len()).sum::<usize>()
                    + issue.len()
                    + reviews.len(),
            ),
            _ => None,
        }
    }
}

/// What a reply answers: a review thread by its root comment, or an issue comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyTarget {
    Thread(u64),
    Issue(IssueComment),
}

/// A line comment kept until the review is submitted. Drafts live only in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub id: u64,
    pub comment: DraftComment,
    /// The head of the diff the comment was written on.
    pub head_sha: String,
    /// Replies in the comment's thread, sent with it.
    pub replies: Vec<DraftReply>,
}

/// A reply to a draft comment, kept until the review is submitted. Its id
/// is drawn from the same count as the drafts'.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftReply {
    pub id: u64,
    pub body: String,
}

/// What a comment input writes on: the text left in it when it closes
/// unsent is kept under this, and comes back when it opens there again.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UnsentTarget {
    /// The summary of the review in the review form.
    Review,
    /// A new comment on lines `start` to `end` of `path`, each with its side.
    Lines {
        path: String,
        start: (Side, u32),
        end: (Side, u32),
    },
    /// A new comment on the whole file at the path.
    File(String),
    /// An edit of the draft, or of the draft reply, with this id.
    Draft(u64),
    /// A new reply to the draft with this id.
    DraftReply(u64),
    /// A reply to the review thread or conversation comment with this id
    /// (as `threads::target_id` names it).
    Reply(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitState {
    Sending,
    Failed(String),
    Sent,
}

/// How long a toast stays when the pointer is not on it (Zed's default).
pub const TOAST_DURATION: Duration = Duration::from_secs(10);

/// A short message at the bottom of the window that goes away by itself,
/// like Zed's status toast: the outcome of something whose own view closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub id: u64,
    pub text: String,
    /// The PR it is about; the toast offers to show its comments.
    pub pr: Option<PrKey>,
}

pub struct AppState {
    pub settings: Settings,
    pub records: HashMap<PrKey, PrRecord>,
    pub queue: ReviewQueue,
    pub prs: Vec<PrSummary>,
    pub selected: Option<PrKey>,
    pub bodies: HashMap<PrKey, PrBody>,
    pub poll_error: Option<String>,
    pub save_error: Option<String>,
    /// Why the last attempt to open a worktree in the editor failed.
    pub editor_error: Option<String>,
    /// Why the last single comment on a PR could not be posted.
    pub comment_errors: HashMap<PrKey, String>,
    /// Entries of keymap.json that could not be used.
    pub keymap_errors: Vec<String>,
    /// The plan usage Claude Code reported last.
    pub quota: Quota,
    /// The open PRs of the stack of each PR whose body was loaded.
    pub stacks: HashMap<PrKey, Vec<PrSummary>>,
    /// The checks on the head commit of each PR whose body was loaded.
    pub checks: HashMap<PrKey, Vec<Check>>,
    /// The stacks opened in the PR list, by their first PR there; the
    /// others are folded under it.
    pub open_stacks: HashSet<PrKey>,
    /// Why the last clone path picked from a PR could not be used.
    pub clone_error: Option<String>,
    pub tools: Tools,
    pub has_pat: bool,
    pub threads: HashMap<PrKey, ThreadsBody>,
    /// The commits opened in the app, kept while it runs: a commit does not
    /// change.
    pub commit_bodies: HashMap<CommitRef, CommitBody>,
    /// The files previewed in the app, kept while it runs: a file at a
    /// revision does not change.
    pub file_bodies: HashMap<FileAt, FileBody>,
    /// The last failed reply or reaction per PR.
    pub thread_errors: HashMap<PrKey, String>,
    /// PRs being fetched again by `refresh_pr`.
    pub refreshing: HashSet<PrKey>,
    /// Why the last `refresh_pr` of a PR failed.
    pub refresh_errors: HashMap<PrKey, String>,
    /// How many times each PR was fetched again, so views built from its
    /// files know to rebuild.
    pub refreshes: HashMap<PrKey, u64>,
    pub drafts: HashMap<PrKey, Vec<Draft>>,
    /// The text of comment inputs closed without sending, per PR and what
    /// they write on. Like drafts, it lives only in memory.
    pub unsent: HashMap<PrKey, HashMap<UnsentTarget, String>>,
    pub submits: HashMap<PrKey, SubmitState>,
    pub toast: Option<Toast>,
    next_toast_id: u64,
    /// Hides the toast when it ends; dropped while the pointer is on it.
    toast_timer: Option<Task<()>>,
    next_draft_id: u64,
    pub(crate) store: Store,
    jobs: Option<Jobs>,
    poll_task: Option<Task<()>>,
    /// True while the PR search is in flight; the list shows it.
    pub polling: bool,
    /// A refresh asked for while a search was in flight; it runs right after.
    refresh_pending: bool,
    /// When the last search succeeded.
    pub last_polled: Option<SystemTime>,
    /// What the last search found in all, when that is more than it listed.
    pub unlisted_total: Option<u64>,
    job_task: Option<Task<()>>,
    /// The running knowledge profile update, if any.
    knowledge_task: Option<Task<()>>,
    /// Why the last knowledge profile update failed.
    pub knowledge_error: Option<String>,
}

impl AppState {
    /// Builds the state without starting anything; `start` begins polling.
    pub fn new(
        settings: Settings,
        records: HashMap<PrKey, PrRecord>,
        store: Store,
        tools: Tools,
        jobs: Option<Jobs>,
    ) -> Self {
        let mut queue = ReviewQueue::new();
        for (key, record) in &records {
            for id in record.pending_questions() {
                queue.push_ask(key.clone(), id);
            }
        }
        Self {
            settings,
            records,
            queue,
            prs: Vec::new(),
            selected: None,
            bodies: HashMap::new(),
            poll_error: None,
            save_error: None,
            editor_error: None,
            comment_errors: HashMap::new(),
            keymap_errors: Vec::new(),
            quota: store.load_quota(),
            clone_error: None,
            stacks: HashMap::new(),
            checks: HashMap::new(),
            open_stacks: HashSet::new(),
            tools,
            has_pat: jobs.is_some(),
            threads: HashMap::new(),
            commit_bodies: HashMap::new(),
            file_bodies: HashMap::new(),
            thread_errors: HashMap::new(),
            drafts: HashMap::new(),
            unsent: HashMap::new(),
            submits: HashMap::new(),
            toast: None,
            next_toast_id: 0,
            toast_timer: None,
            next_draft_id: 0,
            store,
            jobs,
            poll_task: None,
            polling: false,
            refresh_pending: false,
            refreshing: HashSet::new(),
            refresh_errors: HashMap::new(),
            refreshes: HashMap::new(),
            last_polled: None,
            unlisted_total: None,
            job_task: None,
            knowledge_task: None,
            knowledge_error: None,
        }
    }

    /// Builds `Jobs` from a PAT and the resolved tools. Without a PAT or git,
    /// nothing can be polled or reviewed.
    pub fn make_jobs(pat: Option<String>, tools: &Tools, store: &Store) -> Option<Jobs> {
        let pat = pat.filter(|p| !p.is_empty())?;
        let git = tools.git.clone()?;
        Some(Jobs {
            github: GitHubClient::new(API_URL, pat),
            git: Git::new(git, tools.path.clone()),
            runner: Arc::new(ClaudeCodeRunner::new(
                tools.claude.clone(),
                tools.path.clone(),
            )),
            store: store.clone(),
        })
    }

    /// Polls now. A search already in flight may predate the change the user
    /// is waiting for, so another runs as soon as it ends.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.polling {
            self.refresh_pending = true;
        } else {
            self.start(cx);
        }
        cx.notify();
    }

    /// (Re)starts the poll loop; its first search runs right away.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        crate::images::set_client(self.github(), cx);
        self.poll_task = None;
        self.polling = false;
        self.refresh_pending = false;
        // An empty query would page through every PR on GitHub.
        if self.jobs.is_none() || self.settings.query.trim().is_empty() {
            return;
        }
        self.polling = true;
        self.poll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(Some((github, query))) = this.update(cx, |s, cx| {
                    s.polling = true;
                    cx.notify();
                    s.jobs
                        .as_ref()
                        .map(|j| (j.github.clone(), s.settings.query.clone()))
                }) else {
                    return;
                };
                let mut search = PrSearch::new(&query);
                let fetched = loop {
                    let (next, read) = cx
                        .background_spawn({
                            let github = github.clone();
                            async move {
                                let read = github.next_page(&mut search);
                                (search, read)
                            }
                        })
                        .await;
                    search = next;
                    if let Err(e) = read {
                        break Err(e);
                    }
                    if search.is_done() {
                        break Ok((search.total(), search.into_list()));
                    }
                    // The last page can be many seconds away on a broad query.
                    let shown = search.items().to_vec();
                    let _ = this.update(cx, |s, cx| {
                        s.prs = shown;
                        s.mark_selected_seen();
                        cx.notify();
                    });
                };
                let _ = this.update(cx, |s, cx| {
                    s.polling = false;
                    cx.notify();
                });
                let plan = match fetched {
                    Ok((total, list)) => this
                        .update(cx, |s, cx| {
                            s.last_polled = Some(SystemTime::now());
                            s.unlisted_total = (total > list.items.len() as u64).then_some(total);
                            s.apply_list(list, cx)
                        })
                        .ok(),
                    Err(e) => {
                        let _ = this.update(cx, |s, cx| {
                            s.poll_error = Some(e.to_string());
                            cx.notify();
                        });
                        None
                    }
                };
                if let Some(removed) = plan.filter(|r| !r.is_empty()) {
                    let closed = cx
                        .background_spawn(async move { confirm_closed(&github, &removed) })
                        .await;
                    let _ = this.update(cx, |s, cx| {
                        for key in &closed {
                            let dropped = s.queue.remove(key);
                            s.fail_dropped_asks(key, dropped);
                        }
                        s.pump(cx);
                    });
                }
                let Ok((secs, pending)) = this.update(cx, |s, _| {
                    let pending = std::mem::take(&mut s.refresh_pending);
                    (s.settings.poll_interval_secs(), pending)
                }) else {
                    return;
                };
                if pending {
                    continue;
                }
                cx.background_executor()
                    .timer(Duration::from_secs(secs))
                    .await;
            }
        }));
    }

    /// Applies a successful search and returns the PRs that left the query.
    fn apply_list(
        &mut self,
        list: periscope_core::poll::FetchedList,
        cx: &mut Context<Self>,
    ) -> Vec<PrKey> {
        let plan = periscope_core::poll::plan_poll(&self.records, &list, &self.settings.repos);
        self.poll_error = None;
        self.prs = list.items;
        self.mark_selected_seen();
        self.recheck_selected(cx);
        self.queue_auto_reviews();
        self.pump(cx);
        cx.notify();
        plan.removed
    }

    /// Queues first-pass reviews of the listed PRs, newest first, keeping at
    /// most `max_auto_reviews` of them waiting or running.
    fn queue_auto_reviews(&mut self) {
        use periscope_core::queue::JobState;
        let listed = periscope_core::poll::FetchedList {
            items: self.prs.clone(),
            complete: false,
        };
        let plan = periscope_core::poll::plan_poll(&self.records, &listed, &self.settings.repos);
        if self.auto_paused().is_some() {
            self.queue.drop_waiting_auto();
            return;
        }
        let room = self
            .settings
            .max_auto_reviews
            .saturating_sub(self.queue.auto_reviews());
        let fresh: Vec<_> = plan
            .enqueue
            .into_iter()
            .filter(|(key, _)| {
                !matches!(
                    self.queue.state(key),
                    Some(JobState::Waiting | JobState::Running)
                )
            })
            .take(room)
            .collect();
        for (key, head) in fresh {
            self.queue.push_review(key, head, false);
        }
    }

    /// The usage limit that keeps the poller from starting reviews, if any.
    pub fn auto_paused(&self) -> Option<Tripped> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.quota.tripped(
            self.settings.pause_at_five_hour,
            self.settings.pause_at_seven_day,
            now,
        )
    }

    pub fn is_unconfigured(&self, key: &PrKey) -> bool {
        self.settings.clone_path(key).is_none()
    }

    /// Whether the PR has activity or a new note the user has not opened.
    pub fn is_unread(&self, pr: &PrSummary) -> bool {
        self.records
            .get(&pr.key)
            .is_none_or(|r| r.is_unread(&pr.updated_at))
    }

    /// Records the selected PR as seen as it is now.
    fn mark_selected_seen(&mut self) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        let Some(pr) = self.prs.iter().find(|p| p.key == key) else {
            return;
        };
        let record = self.records.entry(key.clone()).or_default();
        let seen = record.seen_now(&pr.updated_at);
        if record.seen.as_ref() != Some(&seen) {
            record.seen = Some(seen);
            self.save_record(&key);
        }
    }

    pub fn select(&mut self, key: PrKey, cx: &mut Context<Self>) {
        self.selected = Some(key.clone());
        self.mark_selected_seen();
        self.editor_error = None;
        cx.notify();
        if !matches!(
            self.threads.get(&key),
            Some(ThreadsBody::Loading | ThreadsBody::Loaded { .. })
        ) {
            self.load_threads(key.clone(), cx);
        }
        if matches!(
            self.bodies.get(&key),
            Some(PrBody::Loading | PrBody::Loaded { .. })
        ) {
            return;
        }
        self.load_checks(key.clone(), cx);
        let Some(github) = self.jobs.as_ref().map(|j| j.github.clone()) else {
            return;
        };
        self.bodies.insert(key.clone(), PrBody::Loading);
        cx.spawn(async move |this, cx| {
            let fetch_key = key.clone();
            let body = cx
                .background_spawn(async move { fetch_body(&github, &fetch_key) })
                .await;
            let body = match body {
                Ok((body, stack)) => {
                    let _ = this.update(cx, |s, _| s.stacks.insert(key.clone(), stack));
                    body
                }
                Err(e) => PrBody::Failed(e.to_string()),
            };
            let _ = this.update(cx, |s, cx| {
                s.bodies.insert(key, body);
                cx.notify();
            });
        })
        .detach();
    }

    /// Fetches a file at a revision, unless it is loaded or loading. A
    /// failure is kept, and opening the file again retries.
    pub fn load_file(&mut self, file: FileAt, cx: &mut Context<Self>) {
        if matches!(
            self.file_bodies.get(&file),
            Some(FileBody::Loading | FileBody::Loaded(_) | FileBody::Missing)
        ) {
            return;
        }
        let Some(github) = self.github() else {
            return;
        };
        self.file_bodies.insert(file.clone(), FileBody::Loading);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let fetch = file.clone();
            let body = match cx
                .background_spawn(
                    async move { github.file_at(&fetch.key, &fetch.path, &fetch.rev) },
                )
                .await
            {
                Ok(Some(text)) => FileBody::Loaded(text.into()),
                Ok(None) => FileBody::Missing,
                Err(e) => FileBody::Failed(e.to_string()),
            };
            let _ = this.update(cx, |s, cx| {
                s.file_bodies.insert(file, body);
                cx.notify();
            });
        })
        .detach();
    }

    /// Fetches a commit and its changes, unless it is loaded or loading. A
    /// failure is kept, and opening the commit again retries.
    pub fn load_commit(&mut self, commit: CommitRef, cx: &mut Context<Self>) {
        if matches!(
            self.commit_bodies.get(&commit),
            Some(CommitBody::Loading | CommitBody::Loaded(_))
        ) {
            return;
        }
        let Some(github) = self.github() else {
            return;
        };
        self.commit_bodies
            .insert(commit.clone(), CommitBody::Loading);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let fetch = commit.clone();
            let body = match cx
                .background_spawn(async move { github.commit(&fetch) })
                .await
            {
                Ok(detail) => CommitBody::Loaded(Box::new(detail)),
                Err(e) => CommitBody::Failed(e.to_string()),
            };
            let _ = this.update(cx, |s, cx| {
                s.commit_bodies.insert(commit, body);
                cx.notify();
            });
        })
        .detach();
    }

    /// Fetches the checks on the PR's head commit. They are only decoration: a
    /// failure keeps the ones shown.
    pub fn load_checks(&mut self, key: PrKey, cx: &mut Context<Self>) {
        let Some(github) = self.github() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let fetch_key = key.clone();
            let checks = cx
                .background_spawn(async move { github.pr_checks(&fetch_key) })
                .await;
            if let Ok(checks) = checks {
                let _ = this.update(cx, |s, cx| {
                    s.checks.insert(key, checks);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Fetches the selected PR's checks again after a poll when its CI is
    /// still running or no longer matches the checks shown.
    fn recheck_selected(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.selected.clone() else {
            return;
        };
        let Some(shown) = self.checks.get(&key) else {
            return;
        };
        let ci = self.prs.iter().find(|p| p.key == key).and_then(|p| p.ci);
        if ci == Some(CiState::Running) || ci != rollup(shown) {
            self.load_checks(key, cx);
        }
    }

    /// Fetches everything shown for the PR again, keeping what is on screen
    /// until the new data arrives, and searches the list again for its checks
    /// and reviewers. A refresh already in flight is not started twice.
    pub fn refresh_pr(&mut self, key: PrKey, cx: &mut Context<Self>) {
        let Some(github) = self.jobs.as_ref().map(|j| j.github.clone()) else {
            return;
        };
        if !self.refreshing.insert(key.clone()) {
            return;
        }
        self.refresh_errors.remove(&key);
        self.refresh(cx);
        self.load_checks(key.clone(), cx);
        cx.spawn(async move |this, cx| {
            let fetch_key = key.clone();
            let fetched = cx
                .background_spawn(async move {
                    std::thread::scope(|s| {
                        let threads = s.spawn(|| fetch_threads(&github, &fetch_key));
                        let body = fetch_body(&github, &fetch_key)?;
                        Ok::<_, GitHubError>((body, joined(threads)?))
                    })
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.refreshing.remove(&key);
                match fetched {
                    Ok(((body, stack), threads)) => {
                        s.bodies.insert(key.clone(), body);
                        *s.refreshes.entry(key.clone()).or_default() += 1;
                        s.stacks.insert(key.clone(), stack);
                        s.threads.insert(key, threads);
                    }
                    Err(e) => {
                        s.refresh_errors.insert(key, e.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The GitHub client, once a token is set.
    pub fn github(&self) -> Option<GitHubClient> {
        self.jobs.as_ref().map(|j| j.github.clone())
    }

    pub fn load_threads(&mut self, key: PrKey, cx: &mut Context<Self>) {
        let Some(github) = self.jobs.as_ref().map(|j| j.github.clone()) else {
            return;
        };
        if !matches!(self.threads.get(&key), Some(ThreadsBody::Loaded { .. })) {
            self.threads.insert(key.clone(), ThreadsBody::Loading);
        }
        cx.spawn(async move |this, cx| {
            let fetch_key = key.clone();
            let body = cx
                .background_spawn(async move { fetch_threads(&github, &fetch_key) })
                .await
                .unwrap_or_else(|e| ThreadsBody::Failed(e.to_string()));
            let _ = this.update(cx, |s, cx| {
                s.threads.insert(key, body);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reply(&mut self, key: PrKey, target: ReplyTarget, body: String, cx: &mut Context<Self>) {
        if body.trim().is_empty() {
            return;
        }
        self.thread_action(key, cx, move |github, key| match target {
            ReplyTarget::Thread(root) => github.reply_to_comment(key, root, &body),
            ReplyTarget::Issue(c) => {
                github.create_issue_comment(key, &quote_reply(&c.author, &c.body, &body))
            }
        });
    }

    /// Adds the token's user's `reaction` to the comment, or removes it when
    /// it is there. The comment shows the change at once; it is undone when
    /// GitHub refuses it.
    pub fn toggle_reaction(
        &mut self,
        key: PrKey,
        target: ReactionTarget,
        reaction: Reaction,
        cx: &mut Context<Self>,
    ) {
        let Some(github) = self.jobs.as_ref().map(|j| j.github.clone()) else {
            return;
        };
        let Some(ThreadsBody::Loaded { reactions, .. }) = self.threads.get_mut(&key) else {
            return;
        };
        let entry = reactions.entry(target).or_default();
        let before = entry.clone();
        let removing = toggle_group(entry, reaction);
        let subject = entry.subject.clone();
        self.thread_errors.remove(&key);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let run_key = key.clone();
            let result = cx
                .background_spawn(async move {
                    if removing {
                        github.remove_reaction(&subject, reaction)
                    } else {
                        github.add_reaction(&run_key, target, reaction)
                    }
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                match result {
                    Ok(()) => s.load_threads(key, cx),
                    Err(e) => {
                        if let Some(ThreadsBody::Loaded { reactions, .. }) = s.threads.get_mut(&key)
                        {
                            reactions.insert(target, before);
                        }
                        s.thread_errors.insert(key, e.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn thread_action(
        &mut self,
        key: PrKey,
        cx: &mut Context<Self>,
        action: impl FnOnce(&GitHubClient, &PrKey) -> Result<(), crate::github::GitHubError>
        + Send
        + 'static,
    ) {
        let Some(github) = self.jobs.as_ref().map(|j| j.github.clone()) else {
            return;
        };
        self.thread_errors.remove(&key);
        cx.spawn(async move |this, cx| {
            let run_key = key.clone();
            let result = cx
                .background_spawn(async move { action(&github, &run_key) })
                .await;
            let _ = this.update(cx, |s, cx| {
                match result {
                    Ok(()) => s.load_threads(key, cx),
                    Err(e) => {
                        s.thread_errors.insert(key, e.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn selected_summary(&self) -> Option<&PrSummary> {
        self.summary(self.selected.as_ref()?)
    }

    pub fn summary(&self, key: &PrKey) -> Option<&PrSummary> {
        self.prs.iter().find(|p| &p.key == key)
    }

    /// The listed PRs and the members of the stacks read so far.
    pub fn stack_pool(&self) -> Vec<PrSummary> {
        let mut pool = self.prs.clone();
        for pr in self.stacks.values().flatten() {
            if pool.iter().all(|p| p.key != pr.key) {
                pool.push(pr.clone());
            }
        }
        pool
    }

    /// The newest Claude Code session log of `key`.
    pub fn latest_log(&self, key: &PrKey) -> Option<PathBuf> {
        self.store.latest_log(key)
    }

    pub fn rereview(&mut self, key: &PrKey, cx: &mut Context<Self>) {
        let Some(head) = self.summary(key).map(|p| p.head_sha.clone()) else {
            return;
        };
        self.queue.push_review(key.clone(), head, true);
        self.pump(cx);
        cx.notify();
    }

    pub fn add_draft(
        &mut self,
        key: PrKey,
        comment: DraftComment,
        head_sha: String,
        cx: &mut Context<Self>,
    ) {
        self.next_draft_id += 1;
        self.drafts.entry(key).or_default().push(Draft {
            id: self.next_draft_id,
            comment,
            head_sha,
            replies: Vec::new(),
        });
        cx.notify();
    }

    /// Adds a reply with `body` to draft `draft`, sent in its thread with
    /// the review.
    pub fn add_draft_reply(
        &mut self,
        key: &PrKey,
        draft: u64,
        body: String,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = self
            .drafts
            .get_mut(key)
            .and_then(|ds| ds.iter_mut().find(|d| d.id == draft))
        else {
            return;
        };
        self.next_draft_id += 1;
        d.replies.push(DraftReply {
            id: self.next_draft_id,
            body,
        });
        cx.notify();
    }

    /// Replaces the body of draft reply `id`.
    pub fn update_draft_reply(
        &mut self,
        key: &PrKey,
        id: u64,
        body: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(r) = self
            .drafts
            .get_mut(key)
            .into_iter()
            .flatten()
            .flat_map(|d| d.replies.iter_mut())
            .find(|r| r.id == id)
        {
            r.body = body;
        }
        cx.notify();
    }

    /// Posts `comment` on its own on the PR's head at send time. A comment
    /// GitHub refuses is kept as a draft.
    pub fn post_comment(
        &mut self,
        key: PrKey,
        comment: DraftComment,
        head_sha: String,
        cx: &mut Context<Self>,
    ) {
        let Some(github) = self.jobs.as_ref().map(|j| j.github.clone()) else {
            self.add_draft(key, comment, head_sha, cx);
            return;
        };
        self.comment_errors.remove(&key);
        cx.spawn(async move |this, cx| {
            let (send_key, sent) = (key.clone(), comment.clone());
            let result = cx
                .background_spawn(async move {
                    let head = github.pr_detail(&send_key)?.meta.head_sha;
                    github.create_review_comment(&send_key, &head, &sent)
                })
                .await;
            let _ = this.update(cx, |s, cx| match result {
                Ok(()) => s.load_threads(key, cx),
                Err(e) => {
                    s.comment_errors.insert(key.clone(), e.to_string());
                    s.add_draft(key, comment, head_sha, cx);
                }
            });
        })
        .detach();
    }

    /// Replaces the comment of draft `id`, keeping the head it was written on.
    pub fn update_draft(
        &mut self,
        key: &PrKey,
        id: u64,
        comment: DraftComment,
        cx: &mut Context<Self>,
    ) {
        if let Some(d) = self
            .drafts
            .get_mut(key)
            .and_then(|ds| ds.iter_mut().find(|d| d.id == id))
        {
            d.comment = comment;
        }
        cx.notify();
    }

    /// Removes draft `id` with its replies, or the draft reply `id`.
    pub fn remove_draft(&mut self, key: &PrKey, id: u64, cx: &mut Context<Self>) {
        let mut gone = vec![UnsentTarget::Draft(id)];
        if let Some(drafts) = self.drafts.get_mut(key) {
            if let Some(d) = drafts.iter().find(|d| d.id == id) {
                gone.push(UnsentTarget::DraftReply(id));
                gone.extend(d.replies.iter().map(|r| UnsentTarget::Draft(r.id)));
            }
            drafts.retain(|d| d.id != id);
            for d in drafts.iter_mut() {
                d.replies.retain(|r| r.id != id);
            }
        }
        for target in &gone {
            self.take_unsent(key, target);
        }
        cx.notify();
    }

    /// Keeps `text` as what was written on `target` and not sent; blank text
    /// forgets it instead.
    pub fn keep_unsent(&mut self, key: &PrKey, target: UnsentTarget, text: String) {
        if text.trim().is_empty() {
            self.take_unsent(key, &target);
        } else {
            self.unsent
                .entry(key.clone())
                .or_default()
                .insert(target, text);
        }
    }

    /// Takes the text kept for `target`, if any.
    pub fn take_unsent(&mut self, key: &PrKey, target: &UnsentTarget) -> Option<String> {
        let texts = self.unsent.get_mut(key)?;
        let text = texts.remove(target);
        if texts.is_empty() {
            self.unsent.remove(key);
        }
        text
    }

    /// The text kept for `target`, if any.
    pub fn unsent(&self, key: &PrKey, target: &UnsentTarget) -> Option<&String> {
        self.unsent.get(key)?.get(target)
    }

    /// Drafts written on a head older than the PR's latest one.
    pub fn outdated_drafts(&self, key: &PrKey) -> usize {
        let Some(head) = self.prs.iter().find(|p| &p.key == key).map(|p| &p.head_sha) else {
            return 0;
        };
        self.drafts
            .get(key)
            .map_or(0, |ds| ds.iter().filter(|d| &d.head_sha != head).count())
    }

    /// Sends the drafts as one review on the head at send time, then reloads
    /// the review threads and the list's reviewers to show it. The drafts
    /// stay when GitHub refuses them.
    pub fn submit_review(
        &mut self,
        key: PrKey,
        event: ReviewEvent,
        body: String,
        cx: &mut Context<Self>,
    ) {
        if self.submits.get(&key) == Some(&SubmitState::Sending) {
            return;
        }
        let Some(github) = self.jobs.as_ref().map(|j| j.github.clone()) else {
            return;
        };
        let drafts = self.drafts.get(&key).cloned().unwrap_or_default();
        self.submits.insert(key.clone(), SubmitState::Sending);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let send_key = key.clone();
            let sent_ids: Vec<u64> = drafts.iter().map(|d| d.id).collect();
            // Edits and replies left unsent go with what they were on.
            let sent_unsent: Vec<UnsentTarget> = drafts
                .iter()
                .flat_map(|d| {
                    [UnsentTarget::Draft(d.id), UnsentTarget::DraftReply(d.id)]
                        .into_iter()
                        .chain(d.replies.iter().map(|r| UnsentTarget::Draft(r.id)))
                })
                .collect();
            let result = cx
                .background_spawn(async move {
                    let head = github.pr_detail(&send_key)?.meta.head_sha;
                    let threads: Vec<DraftThread> = drafts
                        .into_iter()
                        .map(|d| DraftThread {
                            comment: d.comment,
                            replies: d.replies.into_iter().map(|r| r.body).collect(),
                        })
                        .collect();
                    github.create_review(&send_key, &head, event, &body, &threads)
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                let state = match result {
                    Ok(login) => {
                        // The list shows the review right away; the search
                        // started here then brings GitHub's own reviewers.
                        if let (Some(login), Some(pr)) =
                            (login, s.prs.iter_mut().find(|p| p.key == key))
                        {
                            periscope_core::pr::record_review(
                                &mut pr.reviewers,
                                &pr.author,
                                &login,
                                event.reviewer_state(),
                            );
                        }
                        s.refresh(cx);
                        // Drafts added while sending stay for the next review.
                        if let Some(ds) = s.drafts.get_mut(&key) {
                            ds.retain(|d| !sent_ids.contains(&d.id));
                        }
                        for target in &sent_unsent {
                            s.take_unsent(&key, target);
                        }
                        s.load_threads(key.clone(), cx);
                        let pr = key.to_string();
                        let text = match event {
                            ReviewEvent::Comment => t!("toast.review_comment", pr = pr),
                            ReviewEvent::Approve => t!("toast.review_approve", pr = pr),
                            ReviewEvent::RequestChanges => {
                                t!("toast.review_request_changes", pr = pr)
                            }
                        };
                        s.show_toast(text.to_string(), Some(key.clone()), cx);
                        SubmitState::Sent
                    }
                    Err(e) => SubmitState::Failed(e.to_string()),
                };
                s.submits.insert(key, state);
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows `text` as the toast, in place of any shown one, for
    /// `TOAST_DURATION`.
    pub fn show_toast(&mut self, text: String, pr: Option<PrKey>, cx: &mut Context<Self>) {
        self.next_toast_id += 1;
        self.toast = Some(Toast {
            id: self.next_toast_id,
            text,
            pr,
        });
        self.resume_toast(cx);
        cx.notify();
    }

    pub fn dismiss_toast(&mut self, cx: &mut Context<Self>) {
        self.toast_timer = None;
        if self.toast.take().is_some() {
            cx.notify();
        }
    }

    /// Keeps the toast while the pointer is on it.
    pub fn pause_toast(&mut self) {
        self.toast_timer = None;
    }

    /// Hides the toast `TOAST_DURATION` from now.
    pub fn resume_toast(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.toast.as_ref().map(|t| t.id) else {
            return;
        };
        self.toast_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_DURATION).await;
            let _ = this.update(cx, |s, cx| {
                if s.toast.as_ref().is_some_and(|t| t.id == id) {
                    s.dismiss_toast(cx);
                }
            });
        }));
    }

    /// Saves the question and queues it behind any running job. It resumes the
    /// PR's Claude Code session, so a PR without a note cannot be asked.
    /// Puts review point `point` of `key`'s note back as it read before its
    /// revision `revision`. The restore is kept as a revision of its own.
    pub fn restore_point(
        &mut self,
        key: &PrKey,
        point: usize,
        revision: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self
            .records
            .get_mut(key)
            .and_then(|r| r.note.as_mut())
            .and_then(|n| n.review_points.get_mut(point))
        else {
            return;
        };
        if p.restore(revision, &utc_timestamp(now_secs())) {
            self.save_record(key);
            cx.notify();
        }
    }

    pub fn ask(&mut self, key: PrKey, text: String, cx: &mut Context<Self>) {
        let Some(record) = self.records.get_mut(&key) else {
            return;
        };
        if record.reviewed_head_sha.is_none() || text.trim().is_empty() {
            return;
        }
        let secs = now_secs();
        let id = record.next_question_id();
        record.questions.push(Question {
            id,
            asked_at: utc_timestamp(secs),
            text,
            head_sha: record.reviewed_head_sha.clone(),
            answer: None,
            error: None,
        });
        self.save_record(&key);
        self.queue.push_ask(key, id);
        self.pump(cx);
        cx.notify();
    }

    /// Opens the PR's worktree with the editor command from the settings.
    /// Only the user starts this; nothing the agent writes reaches it.
    pub fn open_in_editor(&mut self, key: &PrKey, cx: &mut Context<Self>) {
        let worktree = self.store.worktree_path(key);
        self.editor_error =
            launch_editor(&self.settings.editor, &worktree, None, &self.tools.path).err();
        cx.notify();
    }

    /// Opens `path` of the PR's worktree at `line`, a line of the new file
    /// or, with `old`, of the old one, which goes to the nearest new line.
    pub fn open_line_in_editor(
        &mut self,
        key: &PrKey,
        path: &str,
        line: u32,
        old: bool,
        cx: &mut Context<Self>,
    ) {
        let line = if old {
            let patch = match self.bodies.get(key) {
                Some(PrBody::Loaded { files, .. }) => files
                    .iter()
                    .find(|f| f.filename == path)
                    .and_then(|f| f.patch.as_deref()),
                _ => None,
            };
            periscope_core::diff::new_line_for(patch.unwrap_or_default(), line)
        } else {
            line
        };
        let worktree = self.store.worktree_path(key);
        let file = worktree.join(path);
        self.editor_error = launch_editor(
            &self.settings.editor,
            &worktree,
            Some((&file, line)),
            &self.tools.path,
        )
        .err();
        cx.notify();
    }

    pub fn save_settings(
        &mut self,
        settings: Settings,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        rust_i18n::set_locale(settings.locale.code());
        crate::ui::root::set_menus(cx);
        let saved = self
            .store
            .save_settings(&settings)
            .map_err(|e| e.to_string());
        let theme = |s: &Settings| (s.appearance, s.light_theme.clone(), s.dark_theme.clone());
        if theme(&settings) != theme(&self.settings) {
            crate::theme::set_theme(&settings, cx);
        }
        let fonts = |s: &Settings| {
            (
                s.ui_font_family.clone(),
                s.ui_font_size,
                s.code_font_family.clone(),
                s.code_font_size,
            )
        };
        if fonts(&settings) != fonts(&self.settings) {
            crate::theme::set_fonts(&settings, cx);
        }
        let repoll = settings.query != self.settings.query
            || settings.poll_interval_secs() != self.settings.poll_interval_secs();
        self.settings = settings;
        self.update_knowledge(cx);
        if repoll {
            self.start(cx);
        } else {
            self.queue_auto_reviews();
            self.pump(cx);
        }
        cx.refresh_windows();
        cx.notify();
        saved
    }

    /// Asks in Finder for the folder of a clone of `repo` (`owner/repo`) and
    /// saves it as the repository's clone path.
    pub fn pick_clone_path(&mut self, repo: String, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("settings.pick_clone").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                let _ = this.update(cx, |s, cx| s.set_clone_path(&repo, path, cx));
            }
        })
        .detach();
    }

    /// Saves `path` as the clone path of `repo` when its GitHub remote is `repo`.
    pub fn set_clone_path(&mut self, repo: &str, path: PathBuf, cx: &mut Context<Self>) {
        let found = crate::ui::settings_view::github_repo_of(&path);
        if !found
            .as_deref()
            .is_some_and(|f| f.eq_ignore_ascii_case(repo))
        {
            self.clone_error = Some(
                t!(
                    "list.clone_mismatch",
                    path = path.display(),
                    repo = repo,
                    found = found.unwrap_or_else(|| "-".into())
                )
                .to_string(),
            );
            cx.notify();
            return;
        }
        self.clone_error = None;
        let mut settings = self.settings.clone();
        settings
            .repos
            .retain(|r| !r.repo.eq_ignore_ascii_case(repo));
        settings.repos.push(periscope_core::settings::RepoSetting {
            repo: repo.to_string(),
            clone_path: path,
        });
        self.save_error = self.save_settings(settings, cx).err();
    }

    /// Swaps the GitHub client after the PAT changes and restarts polling.
    pub fn set_pat(&mut self, pat: Option<String>, cx: &mut Context<Self>) {
        self.jobs = Self::make_jobs(pat, &self.tools, &self.store);
        self.has_pat = self.jobs.is_some();
        self.bodies.clear();
        self.threads.clear();
        self.start(cx);
        cx.notify();
    }

    /// The knowledge profile as saved; empty when there is none.
    pub fn knowledge(&self) -> Result<String, String> {
        self.store.load_knowledge().map_err(|e| e.to_string())
    }

    pub fn knowledge_updating(&self) -> bool {
        self.knowledge_task.is_some()
    }

    /// Saves the profile as the user edited it.
    pub fn save_knowledge(&mut self, profile: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let saved = self
            .store
            .save_knowledge(profile)
            .map_err(|e| e.to_string());
        cx.notify();
        saved
    }

    /// Folds the answered questions the profile has not read into it, once
    /// there are `PROFILE_BATCH` of them. It is automatic use of the plan, so
    /// it waits while automatic reviews are paused.
    fn update_knowledge(&mut self, cx: &mut Context<Self>) {
        if !self.settings.knowledge_profile
            || self.knowledge_task.is_some()
            || self.auto_paused().is_some()
        {
            return;
        }
        let Some(jobs) = self.jobs.clone() else {
            return;
        };
        let state = self.store.load_knowledge_state();
        let questions = new_questions(&self.records, state.updated_through.as_deref());
        let Some(through) = questions.last().map(|q| q.asked_at.clone()) else {
            return;
        };
        if questions.len() < PROFILE_BATCH {
            return;
        }
        let settings = self.settings.clone();
        self.knowledge_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { jobs.update_profile(&questions, &settings) })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.knowledge_task = None;
                s.knowledge_error = match result {
                    Ok(_) => s
                        .store
                        .save_knowledge_state(&KnowledgeState {
                            updated_through: Some(through),
                        })
                        .err()
                        .map(|e| e.to_string()),
                    Err(e) => Some(e),
                };
                cx.notify();
            });
        }));
    }

    /// Starts the next job when none is running.
    fn pump(&mut self, cx: &mut Context<Self>) {
        if self.job_task.is_some() {
            return;
        }
        let Some(jobs) = self.jobs.clone() else {
            return;
        };
        let Some(job) = self.queue.start_next() else {
            return;
        };
        let record = self.records.entry(job.key.clone()).or_default();
        // Kept to undo `start_review` when the head moved and nothing ran.
        let before = (record.attempted_head_sha.clone(), record.last_error.clone());
        // Set before the job so a quit mid-job still leaves the worktree to be
        // removed; `apply_result` corrects it from the disk.
        match &job.kind {
            JobKind::Review { head_sha, .. } => {
                record.start_review(head_sha);
                record.worktree_present = true;
            }
            JobKind::Ask { .. } => record.worktree_present = true,
            JobKind::RemoveWorktree => {}
        }
        let record = record.clone();
        self.save_record(&job.key);
        let settings = self.settings.clone();
        self.job_task = Some(cx.spawn(async move |this, cx| {
            let run_job = job.clone();
            let (result, quota) = cx
                .background_spawn(async move {
                    let result = jobs.run(&run_job, &settings, &record);
                    let quota = match run_job.kind {
                        JobKind::Review { .. } | JobKind::Ask { .. } => jobs
                            .store
                            .latest_log(&run_job.key)
                            .and_then(|p| std::fs::read_to_string(p).ok())
                            .and_then(|log| latest_quota(&log)),
                        JobKind::RemoveWorktree => None,
                    };
                    (result, quota)
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.job_task = None;
                if let Some(quota) = quota {
                    s.quota = quota;
                    if let Err(e) = s.store.save_quota(&quota) {
                        s.save_error = Some(e.to_string());
                    }
                }
                s.apply_result(job, result, before);
                s.update_knowledge(cx);
                s.mark_selected_seen();
                s.queue_auto_reviews();
                s.pump(cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn apply_result(
        &mut self,
        job: ReviewJob,
        result: JobResult,
        before: (Option<String>, Option<String>),
    ) {
        let present = self.store.worktree_path(&job.key).exists();
        let record = self.records.entry(job.key.clone()).or_default();
        record.worktree_present = present;
        let queue_result = match (&job.kind, result) {
            (JobKind::Review { head_sha, .. }, Ok(JobOutcome::Reviewed(outcome))) => {
                record.finish_review_ok(head_sha, outcome.note, outcome.session_id);
                Ok(())
            }
            (JobKind::Review { manual, .. }, Ok(JobOutcome::HeadMoved { new_head })) => {
                // The search can lag behind the PR; a head already attempted is
                // not reviewed again unless the user asked for it.
                let attempted = before.0.as_deref() == Some(new_head.as_str());
                (record.attempted_head_sha, record.last_error) = before;
                self.queue.finish(job.id, Ok(()));
                if *manual || !attempted {
                    self.queue.push_review(job.key.clone(), new_head, *manual);
                }
                self.save_record(&job.key);
                return;
            }
            (JobKind::Review { .. }, Err(reason)) => {
                record.finish_review_err(reason.clone());
                Err(reason)
            }
            (JobKind::Ask { question_id }, mut result) => {
                let mut head = record.reviewed_head_sha.clone();
                // Changes to the review points apply to the note as it is now.
                let applied = match (&mut result, record.note.as_mut()) {
                    (Ok(JobOutcome::Answered(o)), Some(note)) => point_edits::apply(
                        note,
                        std::mem::take(&mut o.point_edits),
                        &utc_timestamp(now_secs()),
                        *question_id,
                    ),
                    _ => Vec::new(),
                };
                if let Some(q) = record.question_mut(*question_id) {
                    head = q.head_sha.clone().or(head);
                    match &result {
                        Ok(JobOutcome::Answered(o)) => {
                            let mut answer = answer_with_comments(o);
                            answer.push_str(&point_changes(&applied, o.points_error.as_deref()));
                            q.answer = Some(answer.trim().to_string());
                        }
                        Err(reason) => q.error = Some(reason.clone()),
                        Ok(other) => q.error = Some(format!("unexpected job outcome: {other:?}")),
                    }
                }
                if let Ok(JobOutcome::Answered(o)) = result {
                    record.session_id = Some(o.answer.session_id);
                    let head = head.unwrap_or_default();
                    for comment in o.comments {
                        self.next_draft_id += 1;
                        self.drafts.entry(job.key.clone()).or_default().push(Draft {
                            id: self.next_draft_id,
                            comment,
                            head_sha: head.clone(),
                            replies: Vec::new(),
                        });
                    }
                }
                Ok(())
            }
            (_, Err(reason)) => Err(reason),
            (_, Ok(_)) => Ok(()),
        };
        self.queue.finish(job.id, queue_result);
        self.save_record(&job.key);
    }

    /// Questions whose Ask was dropped with the PR's jobs would otherwise wait forever.
    fn fail_dropped_asks(&mut self, key: &PrKey, dropped: Vec<ReviewJob>) {
        let Some(record) = self.records.get_mut(key) else {
            return;
        };
        let mut changed = false;
        for job in dropped {
            if let JobKind::Ask { question_id } = job.kind
                && let Some(q) = record.question_mut(question_id)
            {
                q.error = Some("the PR was closed before the question ran".into());
                changed = true;
            }
        }
        if changed {
            self.save_record(key);
        }
    }

    fn save_record(&mut self, key: &PrKey) {
        if let Some(record) = self.records.get(key) {
            self.save_error = self
                .store
                .save_record(key, record)
                .err()
                .map(|e| e.to_string());
        }
    }
}

/// The answer as the question history keeps it: the agent's text, then what
/// became of the draft comments it wrote.
fn answer_with_comments(o: &AskOutcome) -> String {
    let mut out = o.answer.markdown.clone();
    let location = |path: &str, start: Option<u32>, line: u32, side: Side| {
        let lines = match start {
            Some(start) => t!("agent_comments.lines", start = start, end = line),
            None => t!("agent_comments.line", line = line),
        };
        match side {
            Side::Right => format!("`{path}` {lines}"),
            Side::Left => format!("`{path}` {lines} {}", t!("agent_comments.old")),
        }
    };
    if !o.comments.is_empty() {
        out.push_str(&format!(
            "\n\n---\n\n**{}**\n\n",
            crate::counted("agent_comments.added", o.comments.len())
        ));
        for c in &o.comments {
            out.push_str(&format!(
                "- {}\n",
                location(&c.path, c.start_line, c.line, c.side)
            ));
        }
    }
    if !o.unplaced.is_empty() {
        out.push_str(&format!(
            "\n\n**{}**\n\n",
            crate::counted("agent_comments.unplaced", o.unplaced.len())
        ));
        for (c, why) in &o.unplaced {
            let why = match why {
                Unplaced::EmptyBody => t!("agent_comments.empty_body"),
                Unplaced::FileNotInDiff => t!("agent_comments.file_not_in_diff"),
                Unplaced::LineNotInDiff => t!("agent_comments.line_not_in_diff"),
                Unplaced::RangeNotInOneHunk => t!("agent_comments.range_not_in_one_hunk"),
            };
            let body = c
                .body
                .lines()
                .map(|l| format!("  > {l}\n"))
                .collect::<String>();
            out.push_str(&format!(
                "- {}: {why}\n{body}",
                location(&c.path, c.start_line, c.line, c.side)
            ));
        }
    }
    if let Some(e) = &o.comments_error {
        out.push_str(&format!(
            "\n\n**{}**",
            t!("agent_comments.error", reason = e)
        ));
    }
    out.trim_end().to_string()
}

/// Seconds since the Unix epoch.
pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// What became of the review point changes in an answer, for the end of the
/// answer as the question history keeps it. Empty when there were none.
pub(crate) fn point_changes(applied: &[Applied], error: Option<&str>) -> String {
    let mut out = String::new();
    let changed: Vec<_> = applied
        .iter()
        .filter_map(|a| match a {
            Applied::Changed {
                ix,
                before,
                after,
                reason,
            } => Some((ix, before, after, reason)),
            Applied::Skipped { .. } => None,
        })
        .collect();
    if !changed.is_empty() {
        out.push_str(&format!(
            "\n\n---\n\n**{}**\n\n",
            crate::counted("point_edits.changed", changed.len())
        ));
        for (ix, before, after, reason) in changed {
            let mut what = Vec::new();
            if before.severity != after.severity {
                what.push(format!(
                    "{} → {}",
                    crate::ui::pr_list::severity_label(before.severity),
                    crate::ui::pr_list::severity_label(after.severity)
                ));
            }
            if before.withdrawn != after.withdrawn {
                what.push(if after.withdrawn {
                    t!("point_edits.withdrawn").to_string()
                } else {
                    t!("point_edits.reinstated").to_string()
                });
            }
            if before.title != after.title {
                what.push(t!("point_edits.title_changed").to_string());
            }
            if before.detail != after.detail {
                what.push(t!("point_edits.detail_changed").to_string());
            }
            out.push_str(&format!(
                "- #{} {}: {}",
                ix + 1,
                after.title,
                what.join(", ")
            ));
            if !reason.is_empty() {
                out.push_str(&format!(" — {reason}"));
            }
            out.push('\n');
        }
    }
    let skipped: Vec<_> = applied
        .iter()
        .filter_map(|a| match a {
            Applied::Skipped { edit, why } => Some((edit.point, why)),
            Applied::Changed { .. } => None,
        })
        .collect();
    if !skipped.is_empty() {
        out.push_str(&format!(
            "\n\n**{}**\n\n",
            crate::counted("point_edits.skipped", skipped.len())
        ));
        for (point, why) in skipped {
            let why = match why {
                Skipped::NoSuchPoint => t!("point_edits.no_such_point"),
                Skipped::NoChange => t!("point_edits.no_change"),
            };
            out.push_str(&format!("- #{point}: {why}\n"));
        }
    }
    if let Some(e) = error {
        out.push_str(&format!("\n\n**{}**", t!("point_edits.error", reason = e)));
    }
    out
}

/// What the PR list shows for a PR's first-pass review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewDisplay {
    Waiting,
    Running,
    Failed(String),
    Interrupted,
    Done,
}

impl AppState {
    pub fn review_display(&self, key: &PrKey) -> Option<ReviewDisplay> {
        use periscope_core::queue::JobState;
        use periscope_core::record::ReviewStatus;
        match self.queue.state(key) {
            Some(JobState::Waiting) => return Some(ReviewDisplay::Waiting),
            Some(JobState::Running) => return Some(ReviewDisplay::Running),
            _ => {}
        }
        match self.records.get(key)?.review_status() {
            ReviewStatus::NotReviewed => None,
            ReviewStatus::Reviewed => Some(ReviewDisplay::Done),
            ReviewStatus::Failed { reason } => Some(ReviewDisplay::Failed(reason)),
            ReviewStatus::Interrupted => Some(ReviewDisplay::Interrupted),
        }
    }
}

/// Starts `command` on `worktree` and reaps it in the background.
pub fn launch_editor(
    command: &str,
    worktree: &std::path::Path,
    target: Option<(&std::path::Path, u32)>,
    path_env: &std::ffi::OsStr,
) -> Result<(), String> {
    if !worktree.is_dir() {
        return Err(t!("editor.no_worktree").to_string());
    }
    let file = target.map(|(f, line)| (f.to_string_lossy(), line));
    let (program, args) = periscope_core::settings::editor_args(
        command,
        &worktree.to_string_lossy(),
        file.as_ref().map(|(f, line)| (f.as_ref(), *line)),
    )
    .ok_or_else(|| t!("editor.no_command").to_string())?;
    let mut child = std::process::Command::new(&program)
        .args(args)
        .current_dir(worktree)
        .env("PATH", path_env)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// What `thread` returned; a panic in it goes on in the caller.
fn joined<T>(thread: std::thread::ScopedJoinHandle<'_, T>) -> T {
    thread
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// The PR as the pane shows it, and its stack. What does not depend on
/// another answer is asked for at the same time.
fn fetch_body(github: &GitHubClient, key: &PrKey) -> Result<(PrBody, Vec<PrSummary>), GitHubError> {
    let (detail, files, commits, artifacts, stack) = std::thread::scope(|s| {
        let files = s.spawn(|| github.pr_files(key));
        let commits = s.spawn(|| github.pr_commits(key));
        let artifacts = s.spawn(|| github.pr_artifacts(key));
        let stack = s.spawn(|| github.pr_stack(key));
        (
            github.pr_detail(key),
            joined(files),
            joined(commits),
            joined(artifacts),
            joined(stack),
        )
    });
    let (detail, files) = (detail?, files?);
    let commits = commits.map_err(|e| e.to_string());
    let artifacts = artifacts.map_err(|e| e.to_string());
    // Only decoration: without it every file starts expanded.
    let generated = github
        .generated_files(key, &detail.meta.head_sha, &files)
        .unwrap_or_default();
    // A stack is extra; a failure to read it leaves the PR shown.
    let stack = stack.unwrap_or_default();
    Ok((
        PrBody::Loaded {
            meta: Box::new(detail.meta),
            files,
            generated,
            commits,
            artifacts,
        },
        stack,
    ))
}

fn fetch_threads(github: &GitHubClient, key: &PrKey) -> Result<ThreadsBody, GitHubError> {
    let (review, resolved, issue, reviews, reactions) = std::thread::scope(|s| {
        let resolved = s.spawn(|| github.resolved_threads(key));
        let issue = s.spawn(|| github.issue_comments(key));
        let reviews = s.spawn(|| github.pr_reviews(key));
        let reactions = s.spawn(|| github.reactions(key));
        (
            github.review_comments(key),
            joined(resolved),
            joined(issue),
            joined(reviews),
            joined(reactions),
        )
    });
    Ok(ThreadsBody::Loaded {
        review: build_threads(&review?),
        resolved: resolved?,
        issue: issue?,
        reviews: reviews?,
        // Only decoration: the comments show without them.
        reactions: reactions.unwrap_or_default(),
    })
}

/// Flips the viewer's `reaction` in `reactions` and returns whether it was
/// there, so is being removed.
fn toggle_group(reactions: &mut Reactions, reaction: Reaction) -> bool {
    let groups = &mut reactions.groups;
    match groups.iter().position(|g| g.reaction == reaction) {
        Some(i) if groups[i].viewer => {
            groups[i].viewer = false;
            groups[i].count -= 1;
            if groups[i].count == 0 {
                groups.remove(i);
            }
            true
        }
        Some(i) => {
            groups[i].viewer = true;
            groups[i].count += 1;
            false
        }
        None => {
            groups.push(ReactionGroup {
                reaction,
                count: 1,
                viewer: true,
                reactors: Vec::new(),
            });
            groups.sort_by_key(|g| Reaction::ALL.iter().position(|r| *r == g.reaction));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::launch_editor;
    use std::os::unix::fs::PermissionsExt;

    /// A fake editor that records its arguments, one per line.
    fn fake_editor(dir: &std::path::Path) -> std::path::PathBuf {
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = bin.join("fake-editor");
        let out = dir.join("args");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nfor a in \"$@\"; do echo \"$a\"; done > '{}'\n",
                out.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        bin
    }

    #[test]
    fn the_editor_gets_the_worktree_as_plain_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let bin = fake_editor(dir.path());
        let worktree = dir.path().join("wt $(touch pwned)");
        std::fs::create_dir(&worktree).unwrap();
        // The editor runs detached, so the test learns it finished from a FIFO:
        // reading blocks until the editor opens it and ends when it exits.
        let args = dir.path().join("args");
        let fifo = std::ffi::CString::new(args.as_os_str().as_encoded_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        launch_editor(
            r#"fake-editor --new "a b;c""#,
            &worktree,
            None,
            bin.as_os_str(),
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(&args).unwrap(),
            format!("--new\na b;c\n{}\n", worktree.display())
        );
        assert!(!dir.path().join("pwned").exists());
    }

    #[test]
    fn a_missing_worktree_or_command_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let bin = fake_editor(dir.path());
        let none = dir.path().join("none");
        assert!(launch_editor("fake-editor", &none, None, bin.as_os_str()).is_err());
        assert!(launch_editor("  ", dir.path(), None, bin.as_os_str()).is_err());
        assert!(launch_editor("no-such-editor", dir.path(), None, bin.as_os_str()).is_err());
    }

    #[test]
    fn toggling_a_reaction_flips_the_viewers_share() {
        use super::toggle_group;
        use crate::github::{Reaction, ReactionGroup, Reactions};
        let group = |reaction, count, viewer| ReactionGroup {
            reaction,
            count,
            viewer,
            reactors: vec![],
        };
        let mut r = Reactions {
            subject: "C_1".into(),
            groups: vec![group(Reaction::Heart, 2, false)],
        };
        assert!(!toggle_group(&mut r, Reaction::Heart));
        assert_eq!(r.groups, vec![group(Reaction::Heart, 3, true)]);
        assert!(!toggle_group(&mut r, Reaction::ThumbsUp));
        assert_eq!(
            r.groups[0],
            group(Reaction::ThumbsUp, 1, true),
            "in GitHub's order"
        );
        assert!(toggle_group(&mut r, Reaction::ThumbsUp));
        assert!(toggle_group(&mut r, Reaction::Heart));
        assert_eq!(r.groups, vec![group(Reaction::Heart, 2, false)]);
    }

    #[test]
    fn the_comment_count_takes_replies_comments_and_reviews() {
        use super::ThreadsBody;
        use crate::github::{IssueComment, PrReview, ReviewVerdict};
        use periscope_core::thread::{ReviewComment, build_threads};
        let review_comment = |id: u64, reply_to: Option<u64>| -> ReviewComment {
            serde_json::from_value(serde_json::json!({
                "id": id, "in_reply_to_id": reply_to, "path": "src/lib.rs",
                "line": 1, "side": "RIGHT", "author": "octocat", "body": "Why?",
                "created_at": "2026-12-01T00:00:00Z",
            }))
            .unwrap()
        };
        let body = ThreadsBody::Loaded {
            // Two threads, one with two replies: four comments.
            review: build_threads(&[
                review_comment(1, None),
                review_comment(2, Some(1)),
                review_comment(3, Some(1)),
                review_comment(4, None),
            ]),
            resolved: [4].into(),
            issue: vec![IssueComment {
                id: 5,
                author: "hubot".into(),
                body: "Thanks".into(),
                created_at: "2026-12-02T00:00:00Z".into(),
            }],
            reviews: vec![PrReview {
                id: 6,
                author: "hubot".into(),
                verdict: ReviewVerdict::Approved,
                body: String::new(),
                submitted_at: "2026-12-03T00:00:00Z".into(),
            }],
            reactions: Default::default(),
        };
        assert_eq!(body.count(), Some(6));
        assert_eq!(ThreadsBody::Loading.count(), None);
    }

    /// A GitHub where every request but those to `served` paths fails, each
    /// with a status of its own.
    fn failing_github(
        served: &[(&str, &str)],
        failing: &[(&str, usize)],
    ) -> (mockito::ServerGuard, super::GitHubClient) {
        let mut server = mockito::Server::new();
        let any_query = mockito::Matcher::Any;
        for (path, body) in served {
            server
                .mock("GET", *path)
                .match_query(any_query.clone())
                .with_body(body)
                .create();
        }
        for (path, status) in failing {
            server
                .mock("GET", *path)
                .match_query(any_query.clone())
                .with_status(*status)
                .create();
        }
        let github = super::GitHubClient::new(server.url(), "t");
        (server, github)
    }

    const DETAIL: &str = r#"{"title":"T","body":"","user":{"login":"o"},"base":{"ref":"main"},"head":{"sha":"abc"},"state":"open"}"#;

    #[test]
    fn a_pr_fails_with_the_first_of_its_errors() {
        let key = super::PrKey::new("acme", "app", 1);
        let (_server, github) = failing_github(
            &[],
            &[
                ("/repos/acme/app/pulls/1", 404),
                ("/repos/acme/app/pulls/1/files", 422),
            ],
        );
        let error = super::fetch_body(&github, &key).unwrap_err().to_string();
        assert!(error.contains("404"), "{error}");
    }

    #[test]
    fn a_pr_shows_without_its_commits_and_stack() {
        let key = super::PrKey::new("acme", "app", 1);
        let (_server, github) = failing_github(
            &[
                ("/repos/acme/app/pulls/1", DETAIL),
                ("/repos/acme/app/pulls/1/files", "[]"),
                ("/repos/acme/app/pulls/1/artifacts", "[]"),
            ],
            &[("/repos/acme/app/pulls/1/commits", 418)],
        );
        let (body, stack) = super::fetch_body(&github, &key).unwrap();
        let super::PrBody::Loaded {
            commits, artifacts, ..
        } = body
        else {
            panic!("{body:?}");
        };
        assert!(commits.unwrap_err().contains("418"));
        assert_eq!(artifacts.map(|a| a.len()), Ok(0));
        assert!(stack.is_empty());
    }
}
