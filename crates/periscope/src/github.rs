use std::collections::{HashMap, HashSet};
use std::time::Duration;

use periscope_core::checks::{Check, CheckState};
use periscope_core::commit_links::CommitRef;
use periscope_core::diff::Side;
use periscope_core::permalink::Permalink;
use periscope_core::poll::FetchedList;
use periscope_core::pr::{CiState, PrKey, PrSummary, ReviewerState, reviewers};
use periscope_core::prompt::{CommitInfo, FileChange, PrMeta, PrStatus, ThreadExcerpt};
use periscope_core::thread::ReviewComment;
use serde::Serialize;
use serde_json::{Value, json};
use ureq::Agent;
use ureq::http::Response;

pub const API_URL: &str = "https://api.github.com";
const TIMEOUT: Duration = Duration::from_secs(60);
const PER_PAGE: u32 = 100;
/// GitHub returns at most 3000 files for a pull request.
const MAX_FILES: usize = 3000;

#[derive(Debug, thiserror::Error)]
pub enum GitHubError {
    #[error("GitHub rejected the token")]
    Unauthorized,
    #[error("GitHub rate limit reached")]
    RateLimited { reset_epoch: Option<u64> },
    #[error("GitHub refused the request: {0}")]
    Unprocessable(String),
    #[error("GitHub returned {status}: {message}")]
    Status { status: u16, message: String },
    #[error("GitHub GraphQL error: {0}")]
    GraphQl(String),
    #[error("unexpected response from GitHub: {0}")]
    Decode(String),
    #[error(transparent)]
    Http(#[from] ureq::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewEvent {
    Comment,
    Approve,
    RequestChanges,
}

impl ReviewEvent {
    /// Where the review leaves its author among the PR's reviewers.
    pub fn reviewer_state(self) -> ReviewerState {
        match self {
            Self::Comment => ReviewerState::Commented,
            Self::Approve => ReviewerState::Approved,
            Self::RequestChanges => ReviewerState::ChangesRequested,
        }
    }
}

/// A comment on a diff line, or on the lines from `start_line` to `line`,
/// or, with `on_file`, on the whole file, sent with a review submission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftComment {
    pub path: String,
    /// Unused for a comment on the file.
    pub line: u32,
    pub side: Side,
    pub start_line: Option<u32>,
    pub start_side: Option<Side>,
    pub body: String,
    /// Whether the comment is on the whole file rather than on lines.
    pub on_file: bool,
}

impl DraftComment {
    /// A comment on the lines from `start` to `end`; one line is a plain
    /// single-line comment.
    pub fn on_lines(path: String, start: (Side, u32), end: (Side, u32), body: String) -> Self {
        let range = start != end;
        Self {
            path,
            line: end.1,
            side: end.0,
            start_line: range.then_some(start.1),
            start_side: range.then_some(start.0),
            body,
            on_file: false,
        }
    }

    /// A comment on the whole file at `path`.
    pub fn on_file(path: String, body: String) -> Self {
        Self {
            path,
            line: 0,
            side: Side::Right,
            start_line: None,
            start_side: None,
            body,
            on_file: true,
        }
    }

    /// The comment as GitHub's REST API takes it.
    fn payload(&self) -> Value {
        if self.on_file {
            return json!({ "path": self.path, "body": self.body, "subject_type": "file" });
        }
        let mut v = json!({
            "path": self.path,
            "line": self.line,
            "side": self.side,
            "body": self.body,
        });
        if let Some(start) = self.start_line {
            v["start_line"] = json!(start);
        }
        if let Some(side) = self.start_side {
            v["start_side"] = json!(side);
        }
        v
    }
}

/// A draft comment with the draft replies under it: a review thread that a
/// review submission opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftThread {
    pub comment: DraftComment,
    pub replies: Vec<String>,
}

impl From<DraftComment> for DraftThread {
    fn from(comment: DraftComment) -> Self {
        Self {
            comment,
            replies: Vec::new(),
        }
    }
}

/// What a pull request artifact holds, as GitHub types it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtifactKind {
    /// A Markdown report (GitHub's `generic`).
    Markdown,
    /// An HTML document GitHub renders (`embedded_html`).
    Html,
    /// A type GitHub added after this was written, shown as its source.
    Other(String),
}

impl ArtifactKind {
    fn from_api(kind: &str) -> Self {
        match kind {
            "" | "generic" => Self::Markdown,
            "embedded_html" => Self::Html,
            other => Self::Other(other.to_string()),
        }
    }
}

/// A document published to a PR's Artifacts tab: a report, screenshots, a
/// walkthrough. Its newest version, whatever commit that describes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    /// The artifact's number within the PR.
    pub number: u64,
    pub name: String,
    pub kind: ArtifactKind,
    pub body: String,
    /// The full SHA of the commit the artifact describes, when it names one.
    pub commit: Option<String>,
    /// Who wrote this version (else who created the artifact).
    pub author: String,
    pub updated_at: String,
}

/// A comment on the conversation tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueComment {
    pub id: u64,
    pub author: String,
    pub body: String,
    pub created_at: String,
}

/// What a submitted review said of the PR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewVerdict {
    Approved,
    ChangesRequested,
    Commented,
    /// An approval or change request that was dismissed later.
    Dismissed,
}

impl ReviewVerdict {
    /// GitHub's review `state`; a pending review is not submitted yet.
    fn from_state(state: &str) -> Option<Self> {
        match state {
            "APPROVED" => Some(Self::Approved),
            "CHANGES_REQUESTED" => Some(Self::ChangesRequested),
            "COMMENTED" => Some(Self::Commented),
            "DISMISSED" => Some(Self::Dismissed),
            _ => None,
        }
    }
}

/// A submitted review, as the conversation shows it: its verdict and summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrReview {
    pub id: u64,
    pub author: String,
    pub verdict: ReviewVerdict,
    pub body: String,
    pub submitted_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Reaction {
    #[serde(rename = "+1")]
    ThumbsUp,
    #[serde(rename = "-1")]
    ThumbsDown,
    #[serde(rename = "laugh")]
    Laugh,
    #[serde(rename = "confused")]
    Confused,
    #[serde(rename = "heart")]
    Heart,
    #[serde(rename = "hooray")]
    Hooray,
    #[serde(rename = "rocket")]
    Rocket,
    #[serde(rename = "eyes")]
    Eyes,
}

impl Reaction {
    /// The name GitHub's GraphQL API gives it.
    fn graphql(self) -> &'static str {
        match self {
            Reaction::ThumbsUp => "THUMBS_UP",
            Reaction::ThumbsDown => "THUMBS_DOWN",
            Reaction::Laugh => "LAUGH",
            Reaction::Confused => "CONFUSED",
            Reaction::Heart => "HEART",
            Reaction::Hooray => "HOORAY",
            Reaction::Rocket => "ROCKET",
            Reaction::Eyes => "EYES",
        }
    }

    pub const ALL: [Reaction; 8] = [
        Reaction::ThumbsUp,
        Reaction::ThumbsDown,
        Reaction::Laugh,
        Reaction::Hooray,
        Reaction::Confused,
        Reaction::Heart,
        Reaction::Rocket,
        Reaction::Eyes,
    ];
}

/// The reactions of one kind on a comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactionGroup {
    pub reaction: Reaction,
    pub count: usize,
    /// Whether the token's user is among them.
    pub viewer: bool,
    /// The logins of the first few who reacted.
    pub reactors: Vec<String>,
}

/// The reactions on a comment, by kind, with the comment's node id that
/// removing one needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reactions {
    pub subject: String,
    pub groups: Vec<ReactionGroup>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReactionTarget {
    ReviewComment(u64),
    IssueComment(u64),
}

#[derive(Debug, Clone)]
pub struct PrDetail {
    pub meta: PrMeta,
    pub open: bool,
}

/// A PR search read a page at a time, so the list can be shown before the
/// last page arrives.
#[derive(Debug, Clone)]
pub struct PrSearch {
    query: String,
    after: Option<String>,
    items: Vec<PrSummary>,
    count: u64,
    done: bool,
    pages_complete: bool,
    /// Off once GitHub refuses team review requests to a token without `read:org`.
    teams: bool,
}

impl PrSearch {
    pub fn new(query: &str) -> Self {
        Self {
            query: with_is_pr(query),
            after: None,
            items: Vec::new(),
            count: 0,
            done: false,
            pages_complete: true,
            teams: true,
        }
    }

    pub fn items(&self) -> &[PrSummary] {
        &self.items
    }

    pub fn is_done(&self) -> bool {
        self.done
    }

    /// How many PRs GitHub found, which can be more than search returns.
    pub fn total(&self) -> u64 {
        self.count
    }

    /// `complete` is false when a page was missing or the count disagrees with
    /// `issueCount` (search stops at 1000).
    pub fn into_list(self) -> FetchedList {
        let complete = self.pages_complete && self.count == self.items.len() as u64;
        FetchedList {
            items: self.items,
            complete,
        }
    }
}

/// Blocking GitHub client; callers run it on the background executor.
/// `base_url` is swapped for a mock server in tests.
/// A commit with the files it changes.
#[derive(Debug, Clone)]
pub struct CommitDetail {
    pub info: CommitInfo,
    pub files: Vec<FileChange>,
}

#[derive(Clone)]
pub struct GitHubClient {
    agent: Agent,
    base_url: String,
    token: String,
}

impl GitHubClient {
    pub fn new(base_url: impl Into<String>, token: impl Into<String>) -> Self {
        let agent = Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            agent,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            token: token.into(),
        }
    }

    /// Every PR matching `query`, 50 per page: with reviewers and checks a larger page can take GitHub past its timeout.
    pub fn list_prs(&self, query: &str) -> Result<FetchedList, GitHubError> {
        let mut search = PrSearch::new(query);
        while !search.is_done() {
            self.next_page(&mut search)?;
        }
        Ok(search.into_list())
    }

    /// Reads the next page of `search` into its items.
    pub fn next_page(&self, search: &mut PrSearch) -> Result<(), GitHubError> {
        const GQL: &str = "query($q: String!, $after: String) {
  search(query: $q, type: ISSUE, first: 50, after: $after) {
    issueCount
    pageInfo { hasNextPage endCursor }
    nodes { ... on PullRequest {
      number title updatedAt createdAt headRefOid
      baseRefName headRefName isCrossRepository
      author { login }
      repository { name owner { login } }
      reviewRequests(first: 20) { nodes { requestedReviewer {
        ... on User { login } ... on Bot { login } TEAM
      } } }
      latestOpinionatedReviews(first: 20) { nodes { state author { login } } }
      latestReviews(first: 20) { nodes { state author { login } } }
      isDraft
      commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }
    } }
  }
}";
        let run = |teams: bool| {
            let q = GQL.replace("TEAM", if teams { "... on Team { slug }" } else { "" });
            self.graphql(&q, json!({ "q": search.query, "after": search.after }))
        };
        let data = match run(search.teams) {
            Err(GitHubError::GraphQl(m)) if search.teams && m.contains("read:org") => {
                search.teams = false;
                run(false)?
            }
            r => r?,
        };
        let found = &data["search"];
        for node in found["nodes"].as_array().into_iter().flatten() {
            if let Some(pr) = pr_summary(node) {
                search.items.push(pr);
            }
        }
        search.count = found["issueCount"].as_u64().unwrap_or(0);
        let page = &found["pageInfo"];
        match (page["hasNextPage"].as_bool(), page["endCursor"].as_str()) {
            (Some(true), Some(cursor)) => search.after = Some(cursor.to_string()),
            (Some(true), None) => (search.done, search.pages_complete) = (true, false),
            _ => search.done = true,
        }
        Ok(())
    }

    /// The open PRs of the stack `key` is in, `key` included: down through
    /// the PRs whose head branch is the base of the one before, then up
    /// through those based on each head branch. Small stacks are the common
    /// case, so this makes one query a step, up to `MAX_STEPS`.
    pub fn pr_stack(&self, key: &PrKey) -> Result<Vec<PrSummary>, GitHubError> {
        const MAX_STEPS: usize = 15;
        const FRAGMENT: &str = "fragment pr on PullRequest {
  number title updatedAt createdAt headRefOid isDraft
  baseRefName headRefName isCrossRepository
  author { login }
  repository { name owner { login } }
}";
        let pr = format!(
            "query($owner: String!, $name: String!, $number: Int!) {{
  repository(owner: $owner, name: $name) {{ pullRequest(number: $number) {{ ...pr }} }}
}}
{FRAGMENT}"
        );
        let by = |field: &str| {
            format!(
                "query($owner: String!, $name: String!, $ref: String!) {{
  repository(owner: $owner, name: $name) {{
    pullRequests(states: OPEN, {field}: $ref, first: 20) {{ nodes {{ ...pr }} }}
  }}
}}
{FRAGMENT}"
            )
        };
        let (by_head, by_base) = (by("headRefName"), by("baseRefName"));
        let repo = |extra: Value| {
            let mut vars = json!({ "owner": key.owner, "name": key.repo });
            vars.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            vars
        };
        let steps = std::cell::Cell::new(0);
        let find = |query: &str, git_ref: &str| -> Result<Vec<PrSummary>, GitHubError> {
            steps.set(steps.get() + 1);
            let data = self.graphql(query, repo(json!({ "ref": git_ref })))?;
            Ok(nodes(&data["repository"]["pullRequests"])
                .filter_map(pr_summary)
                .collect())
        };
        let data = self.graphql(&pr, repo(json!({ "number": key.number })))?;
        let Some(first) = pr_summary(&data["repository"]["pullRequest"]) else {
            return Ok(Vec::new());
        };
        let mut found = vec![first.clone()];
        let mut bottom = first;
        while steps.get() < MAX_STEPS {
            let below = find(&by_head, &bottom.base_ref)?;
            let new = |p: &PrSummary| !p.cross_repo && found.iter().all(|f| f.key != p.key);
            match below.into_iter().find(new) {
                Some(p) => {
                    found.push(p.clone());
                    bottom = p;
                }
                None => break,
            }
        }
        let mut todo = vec![bottom];
        let mut walked = std::collections::HashSet::new();
        while let Some(pr) = todo.pop() {
            if steps.get() >= MAX_STEPS
                || pr.cross_repo
                || pr.head_ref.is_empty()
                || !walked.insert(pr.key.clone())
            {
                continue;
            }
            for p in find(&by_base, &pr.head_ref)? {
                if found.iter().all(|f| f.key != p.key) {
                    found.push(p.clone());
                }
                todo.push(p);
            }
        }
        Ok(found)
    }

    pub fn pr_detail(&self, key: &PrKey) -> Result<PrDetail, GitHubError> {
        let pr = self.get_json(&self.repo_url(key, &format!("pulls/{}", key.number)))?;
        crate::images::remember(pr["body_html"].as_str().unwrap_or_default());
        let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
        Ok(PrDetail {
            meta: PrMeta {
                key: key.clone(),
                title: s(&pr["title"]),
                body: s(&pr["body"]),
                author: s(&pr["user"]["login"]),
                base_ref: s(&pr["base"]["ref"]),
                head_sha: s(&pr["head"]["sha"]),
            },
            open: pr["state"] == "open",
        })
    }

    /// CI state of the head commit, the review decision, and the unresolved review
    /// threads (the first 100) in one GraphQL query.
    pub fn pr_status(&self, key: &PrKey) -> Result<PrStatus, GitHubError> {
        const GQL: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      reviewDecision
      commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }
      reviewThreads(first: 100) { nodes {
        isResolved path line
        comments(first: 1) { totalCount nodes { body author { login } } }
      } }
    }
  }
}";
        let data = self.graphql(
            GQL,
            json!({ "owner": key.owner, "name": key.repo, "number": key.number }),
        )?;
        let pr = &data["repository"]["pullRequest"];
        if pr.is_null() {
            return Err(GitHubError::Decode(format!("{key} was not found")));
        }
        let open_threads = pr["reviewThreads"]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|t| t["isResolved"] == false)
            .map(|t| {
                let comments = &t["comments"];
                let first = &comments["nodes"][0];
                ThreadExcerpt {
                    path: str_of(&t["path"]),
                    line: t["line"].as_u64().map(|l| l as u32),
                    author: first["author"]["login"]
                        .as_str()
                        .unwrap_or("ghost")
                        .to_string(),
                    body: str_of(&first["body"]),
                    replies: (comments["totalCount"]
                        .as_u64()
                        .unwrap_or(1)
                        .saturating_sub(1)) as usize,
                }
            })
            .collect();
        Ok(PrStatus {
            ci: pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"]
                .as_str()
                .map(str::to_string),
            review_state: pr["reviewDecision"].as_str().map(str::to_string),
            open_threads,
        })
    }

    /// The checks on the PR's head commit (the first 100): GitHub Actions
    /// jobs with their workflow run, and commit statuses.
    pub fn pr_checks(&self, key: &PrKey) -> Result<Vec<Check>, GitHubError> {
        const GQL: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      commits(last: 1) { nodes { commit { statusCheckRollup { contexts(first: 100) { nodes {
        __typename
        ... on CheckRun {
          name status conclusion detailsUrl
          checkSuite { workflowRun { url workflow { name } } }
        }
        ... on StatusContext { context state targetUrl }
      } } } } } }
    }
  }
}";
        let data = self.graphql(
            GQL,
            json!({ "owner": key.owner, "name": key.repo, "number": key.number }),
        )?;
        let pr = &data["repository"]["pullRequest"];
        if pr.is_null() {
            return Err(GitHubError::Decode(format!("{key} was not found")));
        }
        let url = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
        Ok(
            nodes(&pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"])
                .filter_map(|n| match n["__typename"].as_str()? {
                    "CheckRun" => {
                        let run = &n["checkSuite"]["workflowRun"];
                        Some(Check {
                            name: str_of(&n["name"]),
                            state: CheckState::of_run(
                                n["status"].as_str().unwrap_or_default(),
                                n["conclusion"].as_str(),
                            ),
                            url: url(&n["detailsUrl"]),
                            workflow: run["workflow"]["name"].as_str().map(str::to_string),
                            workflow_url: url(&run["url"]),
                        })
                    }
                    "StatusContext" => Some(Check {
                        name: str_of(&n["context"]),
                        state: CheckState::of_status(n["state"].as_str().unwrap_or_default()),
                        url: url(&n["targetUrl"]),
                        workflow: None,
                        workflow_url: None,
                    }),
                    _ => None,
                })
                .collect(),
        )
    }

    /// The REST ids of the first comments of resolved review threads (the first
    /// 100 threads). REST has no resolved state.
    pub fn resolved_threads(&self, key: &PrKey) -> Result<HashSet<u64>, GitHubError> {
        const GQL: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      reviewThreads(first: 100) { nodes { isResolved comments(first: 1) { nodes { databaseId } } } }
    }
  }
}";
        let data = self.graphql(
            GQL,
            json!({ "owner": key.owner, "name": key.repo, "number": key.number }),
        )?;
        Ok(data["repository"]["pullRequest"]["reviewThreads"]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|t| t["isResolved"] == true)
            .filter_map(|t| t["comments"]["nodes"][0]["databaseId"].as_u64())
            .collect())
    }

    pub fn pr_commits(&self, key: &PrKey) -> Result<Vec<CommitInfo>, GitHubError> {
        let url = self.repo_url(key, &format!("pulls/{}/commits", key.number));
        Ok(self
            .get_pages(&url, usize::MAX)?
            .iter()
            .map(commit_info)
            .collect())
    }

    /// The PR's artifacts, newest version of each whatever commit it
    /// describes, most recently updated first.
    pub fn pr_artifacts(&self, key: &PrKey) -> Result<Vec<Artifact>, GitHubError> {
        let url = self.repo_url(
            key,
            &format!("pulls/{}/artifacts?commit_oid=all", key.number),
        );
        let mut artifacts: Vec<Artifact> = self
            .get_pages(&url, usize::MAX)?
            .iter()
            .filter_map(|a| {
                crate::images::remember(a["body_html"].as_str().unwrap_or_default());
                let login = |actor: &Value| str_of(&actor["login"]);
                let author = Some(login(&a["updated_by_actor"]))
                    .filter(|l| !l.is_empty())
                    .unwrap_or_else(|| login(&a["creator"]));
                Some(Artifact {
                    number: a["number"].as_u64()?,
                    name: str_of(&a["name"]),
                    kind: ArtifactKind::from_api(a["type"].as_str().unwrap_or_default()),
                    body: str_of(&a["body"]),
                    commit: a["commit_oid"]
                        .as_str()
                        .filter(|c| !c.is_empty())
                        .map(str::to_string),
                    author,
                    updated_at: Some(str_of(&a["updated_at"]))
                        .filter(|t| !t.is_empty())
                        .unwrap_or_else(|| str_of(&a["created_at"])),
                })
            })
            .collect();
        // RFC 3339 times in UTC sort as text.
        artifacts.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(artifacts)
    }

    /// One commit of any repository, with its changed files (GitHub gives
    /// the first 300).
    pub fn commit(&self, commit: &CommitRef) -> Result<CommitDetail, GitHubError> {
        let url = format!(
            "{}/repos/{}/{}/commits/{}",
            self.base_url, commit.owner, commit.repo, commit.sha
        );
        let c = self.get_json(&url)?;
        Ok(CommitDetail {
            info: commit_info(&c),
            files: c["files"]
                .as_array()
                .into_iter()
                .flatten()
                .map(file_change)
                .collect(),
        })
    }

    pub fn pr_files(&self, key: &PrKey) -> Result<Vec<FileChange>, GitHubError> {
        let url = self.repo_url(key, &format!("pulls/{}/files", key.number));
        Ok(self
            .get_pages(&url, MAX_FILES)?
            .iter()
            .map(file_change)
            .collect())
    }

    pub fn review_comments(&self, key: &PrKey) -> Result<Vec<ReviewComment>, GitHubError> {
        let url = self.repo_url(key, &format!("pulls/{}/comments", key.number));
        Ok(self
            .get_pages(&url, usize::MAX)?
            .iter()
            .filter_map(|c| {
                crate::images::remember(c["body_html"].as_str().unwrap_or_default());
                Some(ReviewComment {
                    id: c["id"].as_u64()?,
                    in_reply_to_id: c["in_reply_to_id"].as_u64(),
                    path: str_of(&c["path"]),
                    line: c["line"].as_u64().map(|l| l as u32),
                    start_line: c["start_line"].as_u64().map(|l| l as u32),
                    side: serde_json::from_value(c["side"].clone()).ok(),
                    author: str_of(&c["user"]["login"]),
                    body: str_of(&c["body"]),
                    created_at: str_of(&c["created_at"]),
                    diff_hunk: str_of(&c["diff_hunk"]),
                    line_count: line_count(c),
                    on_file: c["subject_type"] == "file",
                })
            })
            .collect())
    }

    pub fn issue_comments(&self, key: &PrKey) -> Result<Vec<IssueComment>, GitHubError> {
        let url = self.repo_url(key, &format!("issues/{}/comments", key.number));
        Ok(self
            .get_pages(&url, usize::MAX)?
            .iter()
            .filter_map(|c| {
                crate::images::remember(c["body_html"].as_str().unwrap_or_default());
                Some(IssueComment {
                    id: c["id"].as_u64()?,
                    author: str_of(&c["user"]["login"]),
                    body: str_of(&c["body"]),
                    created_at: str_of(&c["created_at"]),
                })
            })
            .collect())
    }

    /// The PR's submitted reviews, oldest first. A review that only carries
    /// line comments (commented, with no summary) is left out: its comments
    /// show as review threads.
    pub fn pr_reviews(&self, key: &PrKey) -> Result<Vec<PrReview>, GitHubError> {
        let url = self.repo_url(key, &format!("pulls/{}/reviews", key.number));
        Ok(self
            .get_pages(&url, usize::MAX)?
            .iter()
            .filter_map(|r| {
                let verdict = ReviewVerdict::from_state(r["state"].as_str()?)?;
                let body = str_of(&r["body"]);
                if verdict == ReviewVerdict::Commented && body.trim().is_empty() {
                    return None;
                }
                crate::images::remember(r["body_html"].as_str().unwrap_or_default());
                Some(PrReview {
                    id: r["id"].as_u64()?,
                    author: r["user"]["login"].as_str().unwrap_or("ghost").to_string(),
                    verdict,
                    body,
                    submitted_at: str_of(&r["submitted_at"]),
                })
            })
            .collect())
    }

    pub fn reply_to_comment(
        &self,
        key: &PrKey,
        comment_id: u64,
        body: &str,
    ) -> Result<(), GitHubError> {
        let path = format!("pulls/{}/comments/{comment_id}/replies", key.number);
        self.post_json(&self.repo_url(key, &path), &json!({ "body": body }))
            .map(drop)
    }

    /// The conversation tab has no reply API; replies there are new comments.
    pub fn create_issue_comment(&self, key: &PrKey, body: &str) -> Result<(), GitHubError> {
        let path = format!("issues/{}/comments", key.number);
        self.post_json(&self.repo_url(key, &path), &json!({ "body": body }))
            .map(drop)
    }

    pub fn add_reaction(
        &self,
        key: &PrKey,
        target: ReactionTarget,
        reaction: Reaction,
    ) -> Result<(), GitHubError> {
        let path = match target {
            ReactionTarget::ReviewComment(id) => format!("pulls/comments/{id}/reactions"),
            ReactionTarget::IssueComment(id) => format!("issues/comments/{id}/reactions"),
        };
        self.post_json(&self.repo_url(key, &path), &json!({ "content": reaction }))
            .map(drop)
    }

    /// Posts `comment` on its own, not as part of a review.
    pub fn create_review_comment(
        &self,
        key: &PrKey,
        commit_id: &str,
        comment: &DraftComment,
    ) -> Result<(), GitHubError> {
        let path = format!("pulls/{}/comments", key.number);
        let mut payload = comment.payload();
        payload["commit_id"] = json!(commit_id);
        self.post_json(&self.repo_url(key, &path), &payload)
            .map(drop)
    }

    /// Removes the token's user's `reaction` from the comment with node id
    /// `subject`.
    pub fn remove_reaction(&self, subject: &str, reaction: Reaction) -> Result<(), GitHubError> {
        const GQL: &str = "mutation($subject: ID!, $content: ReactionContent!) {
  removeReaction(input: { subjectId: $subject, content: $content }) { clientMutationId }
}";
        self.graphql(
            GQL,
            json!({ "subject": subject, "content": reaction.graphql() }),
        )
        .map(drop)
    }

    /// The reactions on the PR's comments (the first 100 comments of the
    /// conversation and of each of the first 100 review threads).
    pub fn reactions(
        &self,
        key: &PrKey,
    ) -> Result<HashMap<ReactionTarget, Reactions>, GitHubError> {
        const GROUPS: &str = "id databaseId reactionGroups { content viewerHasReacted \
reactors(first: 10) { totalCount nodes { ... on Actor { login } } } }";
        let gql = format!(
            "query($owner: String!, $name: String!, $number: Int!) {{
  repository(owner: $owner, name: $name) {{
    pullRequest(number: $number) {{
      comments(first: 100) {{ nodes {{ {GROUPS} }} }}
      reviewThreads(first: 100) {{ nodes {{ comments(first: 100) {{ nodes {{ {GROUPS} }} }} }} }}
    }}
  }}
}}"
        );
        let data = self.graphql(
            &gql,
            json!({ "owner": key.owner, "name": key.repo, "number": key.number }),
        )?;
        Ok(parse_reactions(&data["repository"]["pullRequest"]))
    }

    /// Sends the drafts and the event as one review on `commit_id`. The
    /// review endpoint takes only line comments without replies, so with
    /// comments on files or replies the review is opened pending, those
    /// threads are added to it with their replies, and then it is
    /// submitted. Returns the login of the review's author when GitHub's
    /// answer names it.
    pub fn create_review(
        &self,
        key: &PrKey,
        commit_id: &str,
        event: ReviewEvent,
        body: &str,
        threads: &[DraftThread],
    ) -> Result<Option<String>, GitHubError> {
        let path = format!("pulls/{}/reviews", key.number);
        let (added, plain): (Vec<_>, Vec<_>) = threads
            .iter()
            .partition(|t| t.comment.on_file || !t.replies.is_empty());
        let lines: Vec<Value> = plain.iter().map(|t| t.comment.payload()).collect();
        if added.is_empty() {
            let payload = json!({
                "commit_id": commit_id,
                "event": event,
                "body": body,
                "comments": lines,
            });
            return self
                .post_json(&self.repo_url(key, &path), &payload)
                .map(|r| review_author(&r));
        }
        let pending = self.post_json(
            &self.repo_url(key, &path),
            &json!({ "commit_id": commit_id, "comments": lines }),
        )?;
        let (Some(id), Some(node_id)) = (pending["id"].as_u64(), pending["node_id"].as_str())
        else {
            return Err(GitHubError::Decode(format!(
                "a pending review without an id: {pending}"
            )));
        };
        let result = added.iter().try_for_each(|t| {
            let thread = self.add_thread(node_id, &t.comment)?;
            t.replies
                .iter()
                .try_for_each(|reply| self.add_thread_reply(node_id, &thread, reply))
        });
        if let Err(e) = result {
            // Leave no pending review behind for the next try.
            let _ = self.delete(&self.repo_url(key, &format!("{path}/{id}")));
            return Err(e);
        }
        self.post_json(
            &self.repo_url(key, &format!("{path}/{id}/events")),
            &json!({ "event": event, "body": body }),
        )
        .map(|r| review_author(&r))
    }

    /// Adds `comment` to the pending review `review` (a node id) as a new
    /// thread, and returns the thread's node id.
    fn add_thread(&self, review: &str, comment: &DraftComment) -> Result<String, GitHubError> {
        const GQL: &str = "mutation($review: ID!, $path: String!, $body: String!, $line: Int,
  $side: DiffSide, $startLine: Int, $startSide: DiffSide,
  $subjectType: PullRequestReviewThreadSubjectType) {
  addPullRequestReviewThread(input: {
    pullRequestReviewId: $review, path: $path, body: $body, line: $line, side: $side,
    startLine: $startLine, startSide: $startSide, subjectType: $subjectType
  }) { thread { id } }
}";
        let variables = if comment.on_file {
            json!({
                "review": review,
                "path": comment.path,
                "body": comment.body,
                "subjectType": "FILE",
            })
        } else {
            json!({
                "review": review,
                "path": comment.path,
                "body": comment.body,
                "line": comment.line,
                "side": comment.side,
                "startLine": comment.start_line,
                "startSide": comment.start_side.unwrap_or(comment.side),
                "subjectType": "LINE",
            })
        };
        let data = self.graphql(GQL, variables)?;
        data["addPullRequestReviewThread"]["thread"]["id"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| GitHubError::Decode(format!("a review thread without an id: {data}")))
    }

    /// Adds `body` as a reply in `thread` (a node id) to the pending review
    /// `review` (a node id).
    fn add_thread_reply(&self, review: &str, thread: &str, body: &str) -> Result<(), GitHubError> {
        const GQL: &str = "mutation($review: ID!, $thread: ID!, $body: String!) {
  addPullRequestReviewThreadReply(input: {
    pullRequestReviewId: $review, pullRequestReviewThreadId: $thread, body: $body
  }) { comment { id } }
}";
        self.graphql(
            GQL,
            json!({ "review": review, "thread": thread, "body": body }),
        )
        .map(drop)
    }

    /// The text of the file a permalink points at, at its revision, from
    /// this client's API only; files over 1 MiB are refused.
    pub fn permalink_file(&self, link: &Permalink) -> Result<String, GitHubError> {
        self.raw_file(&link.owner, &link.repo, &link.path, &link.rev)
    }

    /// The text of the PR repository's file at `path` at `rev`, or `None` when
    /// there is no such file.
    pub fn file_at(
        &self,
        key: &PrKey,
        path: &str,
        rev: &str,
    ) -> Result<Option<String>, GitHubError> {
        match self.raw_file(&key.owner, &key.repo, path, rev) {
            Ok(text) => Ok(Some(text)),
            Err(GitHubError::Status { status: 404, .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Which of `files` the head's root `.gitattributes` marks
    /// `linguist-generated`. Without that file none are.
    pub fn generated_files(
        &self,
        key: &PrKey,
        head_sha: &str,
        files: &[FileChange],
    ) -> Result<HashSet<String>, GitHubError> {
        let Some(text) = self.file_at(key, ".gitattributes", head_sha)? else {
            return Ok(HashSet::new());
        };
        let mut generated = periscope_core::gitattributes::Generated::default();
        generated.add("", &text);
        Ok(files
            .iter()
            .filter(|f| generated.is_generated(&f.filename))
            .map(|f| f.filename.clone())
            .collect())
    }

    /// The bytes of a file of any repository at `rev`; files over `limit`
    /// bytes are refused.
    pub fn file_bytes(
        &self,
        owner: &str,
        repo: &str,
        path: &str,
        rev: &str,
        limit: u64,
    ) -> Result<Vec<u8>, GitHubError> {
        self.raw_body(owner, repo, path, rev)?
            .into_with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| GitHubError::Decode(e.to_string()))
    }

    fn raw_file(
        &self,
        owner: &str,
        repo: &str,
        path: &str,
        rev: &str,
    ) -> Result<String, GitHubError> {
        self.raw_body(owner, repo, path, rev)?
            .into_with_config()
            .limit(1 << 20)
            .read_to_string()
            .map_err(|e| GitHubError::Decode(e.to_string()))
    }

    fn raw_body(
        &self,
        owner: &str,
        repo: &str,
        path: &str,
        rev: &str,
    ) -> Result<ureq::Body, GitHubError> {
        let url = format!(
            "{}/repos/{owner}/{repo}/contents/{path}?ref={rev}",
            self.base_url
        );
        let resp = self
            .agent
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Accept", "application/vnd.github.raw+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "periscope")
            .call()?;
        Ok(check(resp)?.into_body())
    }

    fn repo_url(&self, key: &PrKey, path: &str) -> String {
        format!("{}/repos/{}/{}/{path}", self.base_url, key.owner, key.repo)
    }

    fn graphql(&self, query: &str, variables: Value) -> Result<Value, GitHubError> {
        let url = format!("{}/graphql", self.base_url);
        let mut body = self.post_json(&url, &json!({ "query": query, "variables": variables }))?;
        if let Some(errors) = body["errors"].as_array().filter(|e| !e.is_empty()) {
            let messages: Vec<&str> = errors
                .iter()
                .filter_map(|e| e["message"].as_str())
                .collect();
            return Err(GitHubError::GraphQl(messages.join("; ")));
        }
        Ok(body["data"].take())
    }

    fn get_json(&self, url: &str) -> Result<Value, GitHubError> {
        let resp = self.authorize(self.agent.get(url)).call()?;
        read_json(check(resp)?)
    }

    /// Follows `Link: rel="next"` until there is none or `limit` items are read.
    fn get_pages(&self, url: &str, limit: usize) -> Result<Vec<Value>, GitHubError> {
        let mut items = Vec::new();
        let sep = if url.contains('?') { '&' } else { '?' };
        let mut next = Some(format!("{url}{sep}per_page={PER_PAGE}"));
        while let Some(page_url) = next.take() {
            let resp = check(self.authorize(self.agent.get(&page_url)).call()?)?;
            next = resp
                .headers()
                .get("link")
                .and_then(|v| v.to_str().ok())
                .and_then(next_link);
            match read_json(resp)? {
                Value::Array(page) => items.extend(page),
                other => {
                    return Err(GitHubError::Decode(format!(
                        "expected an array, got {other}"
                    )));
                }
            }
            if items.len() >= limit {
                items.truncate(limit);
                break;
            }
        }
        Ok(items)
    }

    fn post_json(&self, url: &str, body: &Value) -> Result<Value, GitHubError> {
        let resp = self.authorize(self.agent.post(url)).send_json(body)?;
        read_json(check(resp)?)
    }

    fn delete(&self, url: &str) -> Result<(), GitHubError> {
        check(self.authorize(self.agent.delete(url)).call()?).map(drop)
    }

    fn authorize<B>(&self, req: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
        req.header("Authorization", format!("Bearer {}", self.token))
            // `full` adds each body's rendered HTML, which holds signed URLs
            // for images attached to private repositories.
            .header("Accept", "application/vnd.github.full+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "periscope")
    }
}

fn check(mut resp: Response<ureq::Body>) -> Result<Response<ureq::Body>, GitHubError> {
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(resp);
    }
    let header = |name: &str| {
        resp.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let remaining = header("x-ratelimit-remaining");
    let reset_epoch = header("x-ratelimit-reset").and_then(|v| v.parse().ok());
    let retry_after = header("retry-after");
    let body: Value = resp.body_mut().read_json().unwrap_or(Value::Null);
    let message = error_message(&body);
    match status {
        401 => Err(GitHubError::Unauthorized),
        429 => Err(GitHubError::RateLimited { reset_epoch }),
        403 if remaining.as_deref() == Some("0") || retry_after.is_some() => {
            Err(GitHubError::RateLimited { reset_epoch })
        }
        422 => Err(GitHubError::Unprocessable(message)),
        _ => Err(GitHubError::Status { status, message }),
    }
}

/// `message` plus the details GitHub puts in `errors`, which may be strings or objects.
fn error_message(body: &Value) -> String {
    let mut parts: Vec<String> = body["message"]
        .as_str()
        .map(str::to_string)
        .into_iter()
        .collect();
    for e in body["errors"].as_array().into_iter().flatten() {
        match e {
            Value::String(s) => parts.push(s.clone()),
            other => {
                if let Some(m) = other["message"].as_str() {
                    parts.push(m.to_string());
                }
            }
        }
    }
    parts.join(": ")
}

/// The login of the author of the review in `review`, a REST review object.
fn review_author(review: &Value) -> Option<String> {
    review["user"]["login"].as_str().map(str::to_string)
}

fn read_json(mut resp: Response<ureq::Body>) -> Result<Value, GitHubError> {
    resp.body_mut()
        .read_json()
        .map_err(|e| GitHubError::Decode(e.to_string()))
}

fn next_link(header: &str) -> Option<String> {
    header.split(',').find_map(|part| {
        let (url, rel) = part.split_once(';')?;
        rel.contains(r#"rel="next""#).then(|| {
            url.trim()
                .trim_start_matches('<')
                .trim_end_matches('>')
                .to_string()
        })
    })
}

fn with_is_pr(query: &str) -> String {
    if query
        .split_whitespace()
        .any(|w| w == "is:pr" || w == "type:pr")
    {
        query.to_string()
    } else {
        format!("{query} is:pr")
    }
}

fn pr_summary(node: &Value) -> Option<PrSummary> {
    let repo = &node["repository"];
    Some(PrSummary {
        key: PrKey::new(
            repo["owner"]["login"].as_str()?,
            repo["name"].as_str()?,
            node["number"].as_u64()?,
        ),
        head_sha: node["headRefOid"].as_str()?.to_string(),
        title: str_of(&node["title"]),
        // A deleted account has no author.
        author: node["author"]["login"]
            .as_str()
            .unwrap_or("ghost")
            .to_string(),
        updated_at: str_of(&node["updatedAt"]),
        created_at: str_of(&node["createdAt"]),
        reviewers: {
            let requested = || nodes(&node["reviewRequests"]).map(|n| &n["requestedReviewer"]);
            let teams: Vec<&str> = requested().filter_map(|r| r["slug"].as_str()).collect();
            let mut list = reviewers(
                node["author"]["login"].as_str().unwrap_or("ghost"),
                &requested()
                    .filter_map(|r| r["login"].as_str().or(r["slug"].as_str()).map(String::from))
                    .collect::<Vec<_>>(),
                &reviews(&node["latestOpinionatedReviews"]),
                &reviews(&node["latestReviews"]),
            );
            for r in &mut list {
                r.team = r.state == ReviewerState::Pending && teams.contains(&r.login.as_str());
            }
            list
        },
        ci: node["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"]
            .as_str()
            .and_then(CiState::from_rollup),
        is_draft: node["isDraft"].as_bool().unwrap_or(false),
        base_ref: str_of(&node["baseRefName"]),
        head_ref: str_of(&node["headRefName"]),
        cross_repo: node["isCrossRepository"].as_bool().unwrap_or(false),
    })
}

fn nodes(v: &Value) -> impl Iterator<Item = &Value> {
    v["nodes"].as_array().into_iter().flatten()
}

fn reviews(v: &Value) -> Vec<(String, String)> {
    nodes(v)
        .filter_map(|n| Some((n["author"]["login"].as_str()?.into(), str_of(&n["state"]))))
        .collect()
}

fn parse_reactions(pr: &Value) -> HashMap<ReactionTarget, Reactions> {
    let nodes = |v: &Value| v["nodes"].as_array().cloned().unwrap_or_default();
    let issue = nodes(&pr["comments"]).into_iter().map(|c| {
        (
            c["databaseId"].as_u64().map(ReactionTarget::IssueComment),
            c,
        )
    });
    let review = nodes(&pr["reviewThreads"])
        .into_iter()
        .flat_map(|t| nodes(&t["comments"]))
        .map(|c| {
            (
                c["databaseId"].as_u64().map(ReactionTarget::ReviewComment),
                c,
            )
        });
    issue
        .chain(review)
        .filter_map(|(target, c)| {
            let groups = c["reactionGroups"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|g| {
                    let reaction = Reaction::ALL
                        .into_iter()
                        .find(|r| g["content"] == r.graphql())?;
                    let count = g["reactors"]["totalCount"].as_u64().unwrap_or(0) as usize;
                    (count > 0).then(|| ReactionGroup {
                        reaction,
                        count,
                        viewer: g["viewerHasReacted"] == true,
                        reactors: nodes(&g["reactors"])
                            .iter()
                            .filter_map(|r| r["login"].as_str().map(str::to_string))
                            .collect(),
                    })
                })
                .collect();
            Some((
                target?,
                Reactions {
                    subject: str_of(&c["id"]),
                    groups,
                },
            ))
        })
        .collect()
}

/// How many lines a review comment is on, from its current lines or, when
/// it is outdated, its original ones.
fn line_count(c: &Value) -> u32 {
    let span = |start: &str, end: &str| {
        let end = c[end].as_u64()?;
        Some(end.saturating_sub(c[start].as_u64().unwrap_or(end)) as u32 + 1)
    };
    span("start_line", "line")
        .or_else(|| span("original_start_line", "original_line"))
        .unwrap_or(1)
}

/// A commit as `GET /pulls/{n}/commits` and `GET /commits/{sha}` give it.
fn commit_info(c: &Value) -> CommitInfo {
    let login = str_of(&c["author"]["login"]);
    CommitInfo {
        sha: str_of(&c["sha"]),
        message: str_of(&c["commit"]["message"]),
        author: if login.is_empty() {
            str_of(&c["commit"]["author"]["name"])
        } else {
            login
        },
        date: str_of(&c["commit"]["author"]["date"]),
    }
}

/// A changed file as `GET /pulls/{n}/files` and `GET /commits/{sha}` give it.
fn file_change(f: &Value) -> FileChange {
    FileChange {
        filename: str_of(&f["filename"]),
        status: str_of(&f["status"]),
        additions: f["additions"].as_u64().unwrap_or(0) as u32,
        deletions: f["deletions"].as_u64().unwrap_or(0) as u32,
        patch: f["patch"].as_str().map(str::to_string),
    }
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockito::{Matcher, Server};

    fn key() -> PrKey {
        PrKey::new("acme", "app", 7)
    }

    fn node(n: u64) -> Value {
        json!({
            "number": n, "title": format!("PR {n}"), "updatedAt": "2026-12-08T00:00:00Z",
            "headRefOid": format!("sha{n}"), "author": { "login": "dev" },
            "repository": { "name": "app", "owner": { "login": "acme" } }
        })
    }

    fn search_page(count: u64, nodes: Vec<Value>, next: Option<&str>) -> String {
        json!({ "data": { "search": {
            "issueCount": count,
            "pageInfo": { "hasNextPage": next.is_some(), "endCursor": next },
            "nodes": nodes
        } } })
        .to_string()
    }

    #[test]
    fn list_prs_paginates() {
        let mut server = Server::new();
        let first = server
            .mock("POST", "/graphql")
            .match_header("authorization", "Bearer t0k")
            .match_body(Matcher::PartialJson(
                json!({ "variables": { "after": null } }),
            ))
            .with_body(search_page(3, vec![node(1), node(2)], Some("c1")))
            .create();
        let second = server
            .mock("POST", "/graphql")
            .match_body(Matcher::PartialJson(
                json!({ "variables": { "after": "c1" } }),
            ))
            .with_body(search_page(3, vec![node(3), json!({})], None))
            .create();

        let list = GitHubClient::new(server.url(), "t0k")
            .list_prs("is:open")
            .unwrap();
        first.assert();
        second.assert();
        let numbers: Vec<u64> = list.items.iter().map(|p| p.key.number).collect();
        assert_eq!(numbers, vec![1, 2, 3]);
        assert_eq!(list.items[2].head_sha, "sha3");
        assert!(list.complete);
    }

    #[test]
    fn search_reads_reviewers() {
        let mut pr = node(1);
        pr["reviewRequests"] = json!({ "nodes": [
            { "requestedReviewer": { "login": "alice" } },
            { "requestedReviewer": { "slug": "core" } },
        ] });
        pr["latestOpinionatedReviews"] =
            json!({ "nodes": [{ "state": "APPROVED", "author": { "login": "bob" } }] });
        pr["latestReviews"] =
            json!({ "nodes": [{ "state": "COMMENTED", "author": { "login": "bob" } }] });
        pr["isDraft"] = json!(true);
        pr["commits"] =
            json!({ "nodes": [{ "commit": { "statusCheckRollup": { "state": "ERROR" } } }] });
        let mut server = Server::new();
        server
            .mock("POST", "/graphql")
            .with_body(search_page(1, vec![pr], None))
            .create();
        let list = GitHubClient::new(server.url(), "t").list_prs("x").unwrap();
        let got: Vec<_> = list.items[0]
            .reviewers
            .iter()
            .map(|r| (r.login.as_str(), r.state))
            .collect();
        use periscope_core::pr::ReviewerState::*;
        assert_eq!(
            got,
            [("alice", Pending), ("core", Pending), ("bob", Approved)]
        );
    }

    #[test]
    fn search_drops_teams_without_read_org() {
        let mut server = Server::new();
        let refused = server
            .mock("POST", "/graphql")
            .match_body(Matcher::Regex("on Team".into()))
            .with_body(r#"{"data":null,"errors":[{"type":"INSUFFICIENT_SCOPES","message":"The 'slug' field requires one of the following scopes: ['read:org']"}]}"#)
            .expect(1)
            .create();
        let without = server
            .mock("POST", "/graphql")
            .with_body(search_page(1, vec![node(1)], None))
            .expect(1)
            .create();
        let list = GitHubClient::new(server.url(), "t").list_prs("x").unwrap();
        refused.assert();
        without.assert();
        assert_eq!(list.items.len(), 1);
    }

    #[test]
    fn list_prs_incomplete_when_count_differs() {
        let mut server = Server::new();
        server
            .mock("POST", "/graphql")
            .with_body(search_page(1500, vec![node(1)], None))
            .create();
        let list = GitHubClient::new(server.url(), "t")
            .list_prs("is:open")
            .unwrap();
        assert!(!list.complete);
    }

    #[test]
    fn list_prs_adds_is_pr() {
        let mut server = Server::new();
        let m = server
            .mock("POST", "/graphql")
            .match_body(Matcher::PartialJson(
                json!({ "variables": { "q": "review-requested:@me is:pr" } }),
            ))
            .with_body(search_page(0, vec![], None))
            .create();
        GitHubClient::new(server.url(), "t")
            .list_prs("review-requested:@me")
            .unwrap();
        m.assert();
        assert_eq!(with_is_pr("is:pr is:open"), "is:pr is:open");
    }

    #[test]
    fn graphql_errors_are_reported() {
        let mut server = Server::new();
        server
            .mock("POST", "/graphql")
            .with_body(r#"{"data":null,"errors":[{"message":"bad query"}]}"#)
            .create();
        let err = GitHubClient::new(server.url(), "t")
            .list_prs("x")
            .unwrap_err();
        assert!(matches!(err, GitHubError::GraphQl(m) if m == "bad query"));
    }

    #[test]
    fn stack_walks_down_then_up() {
        let mut server = Server::new();
        let pr = |n: u64, base: &str, head: &str| {
            let mut v = node(n);
            v["baseRefName"] = json!(base);
            v["headRefName"] = json!(head);
            v
        };
        let reply = |field: &str, nodes: Vec<Value>| {
            json!({ "data": { "repository": { field: { "nodes": nodes } } } }).to_string()
        };
        let mut mock = |field: &str, vars: Value, body: String| {
            server
                .mock("POST", "/graphql")
                .match_body(Matcher::AllOf(vec![
                    Matcher::Regex(format!("{field}[:(]")),
                    Matcher::PartialJson(json!({ "variables": vars })),
                ]))
                .with_body(body)
                .create()
        };
        let own = json!({ "data": { "repository": { "pullRequest": pr(7, "b", "c") } } });
        let _m = [
            mock("pullRequest", json!({ "number": 7 }), own.to_string()),
            mock(
                "headRefName",
                json!({ "ref": "b" }),
                reply("pullRequests", vec![pr(6, "a", "b")]),
            ),
            mock(
                "headRefName",
                json!({ "ref": "a" }),
                reply("pullRequests", vec![pr(5, "main", "a")]),
            ),
            mock(
                "headRefName",
                json!({ "ref": "main" }),
                reply("pullRequests", vec![]),
            ),
            mock(
                "baseRefName",
                json!({ "ref": "a" }),
                reply("pullRequests", vec![pr(6, "a", "b"), pr(9, "a", "x")]),
            ),
            mock(
                "baseRefName",
                json!({ "ref": "b" }),
                reply("pullRequests", vec![pr(7, "b", "c")]),
            ),
            mock(
                "baseRefName",
                json!({ "ref": "c" }),
                reply("pullRequests", vec![pr(8, "c", "d")]),
            ),
            mock(
                "baseRefName",
                json!({ "ref": "d" }),
                reply("pullRequests", vec![]),
            ),
            mock(
                "baseRefName",
                json!({ "ref": "x" }),
                reply("pullRequests", vec![]),
            ),
        ];
        let found = GitHubClient::new(server.url(), "t")
            .pr_stack(&key())
            .unwrap();
        let mut numbers: Vec<_> = found.iter().map(|p| p.key.number).collect();
        numbers.sort();
        assert_eq!(numbers, vec![5, 6, 7, 8, 9]);
    }

    #[test]
    fn resolved_threads_by_root_comment() {
        let mut server = Server::new();
        server
            .mock("POST", "/graphql")
            .match_body(Matcher::PartialJson(json!({
                "variables": { "owner": "acme", "name": "app", "number": 7 }
            })))
            .with_body(
                json!({ "data": { "repository": { "pullRequest": { "reviewThreads": { "nodes": [
                    { "isResolved": true, "comments": { "nodes": [{ "databaseId": 11 }] } },
                    { "isResolved": false, "comments": { "nodes": [{ "databaseId": 12 }] } },
                    { "isResolved": true, "comments": { "nodes": [] } }
                ] } } } } })
                .to_string(),
            )
            .create();
        let resolved = GitHubClient::new(server.url(), "t")
            .resolved_threads(&key())
            .unwrap();
        assert_eq!(resolved, HashSet::from([11]));
    }

    #[test]
    fn pr_status_reads_ci_decision_and_unresolved_threads() {
        let mut server = Server::new();
        let m = server
            .mock("POST", "/graphql")
            .match_body(Matcher::PartialJson(
                json!({ "variables": { "owner": "acme", "name": "app", "number": 7 } }),
            ))
            .with_body(
                json!({ "data": { "repository": { "pullRequest": {
                    "reviewDecision": "CHANGES_REQUESTED",
                    "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "state": "FAILURE" } } }] },
                    "reviewThreads": { "nodes": [
                        { "isResolved": true, "path": "a.rs", "line": 1,
                          "comments": { "totalCount": 1, "nodes": [{ "body": "done", "author": { "login": "r" } }] } },
                        { "isResolved": false, "path": "b.rs", "line": null,
                          "comments": { "totalCount": 3, "nodes": [{ "body": "Why?", "author": null }] } }
                    ] }
                } } } })
                .to_string(),
            )
            .create();
        let status = GitHubClient::new(server.url(), "t")
            .pr_status(&key())
            .unwrap();
        m.assert();
        assert_eq!(status.ci.as_deref(), Some("FAILURE"));
        assert_eq!(status.review_state.as_deref(), Some("CHANGES_REQUESTED"));
        assert_eq!(status.open_threads.len(), 1);
        let t = &status.open_threads[0];
        assert_eq!(
            (t.path.as_str(), t.line, t.author.as_str(), t.replies),
            ("b.rs", None, "ghost", 2)
        );
    }

    #[test]
    fn checks_read_jobs_with_their_workflow_and_statuses() {
        let mut server = mockito::Server::new();
        let _m = server
            .mock("POST", "/graphql")
            .match_body(mockito::Matcher::Regex("statusCheckRollup".into()))
            .with_body(
                json!({ "data": { "repository": { "pullRequest": { "commits": { "nodes": [{ "commit": {
                    "statusCheckRollup": { "contexts": { "nodes": [
                        { "__typename": "CheckRun", "name": "test", "status": "COMPLETED",
                          "conclusion": "FAILURE", "detailsUrl": "https://example.com/job/1",
                          "checkSuite": { "workflowRun": { "url": "https://example.com/run/1",
                                                           "workflow": { "name": "CI" } } } },
                        { "__typename": "CheckRun", "name": "lint", "status": "IN_PROGRESS",
                          "conclusion": null, "detailsUrl": "https://example.com/job/2",
                          "checkSuite": { "workflowRun": null } },
                        { "__typename": "StatusContext", "context": "deploy", "state": "SUCCESS",
                          "targetUrl": "" }
                    ] } }
                } }] } } } } })
                .to_string(),
            )
            .create();
        let checks = GitHubClient::new(server.url(), "t")
            .pr_checks(&key())
            .unwrap();
        assert_eq!(
            checks,
            [
                Check {
                    name: "test".into(),
                    state: CheckState::Failed,
                    url: Some("https://example.com/job/1".into()),
                    workflow: Some("CI".into()),
                    workflow_url: Some("https://example.com/run/1".into()),
                },
                Check {
                    name: "lint".into(),
                    state: CheckState::Running,
                    url: Some("https://example.com/job/2".into()),
                    workflow: None,
                    workflow_url: None,
                },
                Check {
                    name: "deploy".into(),
                    state: CheckState::Passed,
                    url: None,
                    workflow: None,
                    workflow_url: None,
                },
            ]
        );
    }

    #[test]
    fn pr_status_without_checks_or_reviews() {
        let mut server = Server::new();
        server
            .mock("POST", "/graphql")
            .with_body(
                json!({ "data": { "repository": { "pullRequest": {
                    "reviewDecision": null,
                    "commits": { "nodes": [{ "commit": { "statusCheckRollup": null } }] },
                    "reviewThreads": { "nodes": [] }
                } } } })
                .to_string(),
            )
            .create();
        let status = GitHubClient::new(server.url(), "t")
            .pr_status(&key())
            .unwrap();
        assert_eq!((status.ci, status.review_state), (None, None));
        assert!(status.open_threads.is_empty());
    }

    #[test]
    fn list_commits() {
        let mut server = Server::new();
        let next = format!(
            "{}/repos/acme/app/pulls/7/commits?per_page=100&page=2",
            server.url()
        );
        server
            .mock("GET", "/repos/acme/app/pulls/7/commits?per_page=100")
            .with_header(
                "link",
                &format!(r#"<{next}>; rel="next", <{next}>; rel="last""#),
            )
            .with_body(
                json!([{
                    "sha": "a1",
                    "author": { "login": "octocat" },
                    "commit": { "message": "First", "author": { "name": "Octo Cat", "date": "2026-12-01T00:00:00Z" } }
                }])
                .to_string(),
            )
            .create();
        server
            .mock("GET", "/repos/acme/app/pulls/7/commits?per_page=100&page=2")
            .with_body(
                json!([{ "sha": "b2", "author": null, "commit": { "message": "Second\n\nbody", "author": { "name": "Ann" } } }]).to_string(),
            )
            .create();
        let commits = GitHubClient::new(server.url(), "t")
            .pr_commits(&key())
            .unwrap();
        let shas: Vec<&str> = commits.iter().map(|c| c.sha.as_str()).collect();
        assert_eq!(shas, vec!["a1", "b2"]);
        assert_eq!(commits[1].message, "Second\n\nbody");
        assert_eq!(commits[0].author, "octocat");
        assert_eq!(commits[0].date, "2026-12-01T00:00:00Z");
        assert_eq!(commits[1].author, "Ann");
    }

    #[test]
    fn list_artifacts_newest_first() {
        let mut server = Server::new();
        server
            .mock(
                "GET",
                "/repos/acme/app/pulls/7/artifacts?commit_oid=all&per_page=100",
            )
            .with_body(
                json!([
                    {
                        "id": 41, "number": 1, "name": "test-report", "type": "generic",
                        "body": "## Passed", "commit_oid": "a1b2",
                        "creator": { "login": "ci-bot", "id": 2 },
                        "updated_by_actor": null,
                        "created_at": "2026-12-01T00:00:00Z", "updated_at": "2026-12-01T00:00:00Z"
                    },
                    {
                        "id": 42, "number": 2, "name": "walkthrough", "type": "embedded_html",
                        "body": "<h1>Hi</h1>", "commit_oid": null,
                        "creator": { "login": "octocat", "id": 1 },
                        "updated_by_actor": { "login": "hubot", "id": 3 },
                        "created_at": "2026-12-01T00:00:00Z", "updated_at": "2026-12-02T00:00:00Z"
                    },
                    { "id": 43, "number": 3, "name": "plan", "type": "plan", "body": "x" }
                ])
                .to_string(),
            )
            .create();
        let artifacts = GitHubClient::new(server.url(), "t")
            .pr_artifacts(&key())
            .unwrap();
        let numbers: Vec<u64> = artifacts.iter().map(|a| a.number).collect();
        assert_eq!(numbers, vec![2, 1, 3]);
        assert_eq!(artifacts[0].kind, ArtifactKind::Html);
        assert_eq!(artifacts[0].author, "hubot");
        assert_eq!(artifacts[0].commit, None);
        assert_eq!(artifacts[1].kind, ArtifactKind::Markdown);
        assert_eq!(artifacts[1].author, "ci-bot");
        assert_eq!(artifacts[1].commit.as_deref(), Some("a1b2"));
        assert_eq!(artifacts[2].kind, ArtifactKind::Other("plan".into()));
    }

    #[test]
    fn one_commit_with_its_files() {
        let mut server = Server::new();
        server
            .mock("GET", "/repos/octo/lib/commits/abc1234")
            .with_body(
                json!({
                    "sha": "abc1234def",
                    "author": { "login": "octocat" },
                    "commit": { "message": "Fix\n\nBecause", "author": { "name": "Octo", "date": "2026-12-02T00:00:00Z" } },
                    "files": [{ "filename": "a.rs", "status": "modified", "additions": 1, "deletions": 0, "patch": "@@ -1 +1,2 @@\n a\n+b" }]
                })
                .to_string(),
            )
            .create();
        let commit = GitHubClient::new(server.url(), "t")
            .commit(&CommitRef::new("octo", "lib", "abc1234"))
            .unwrap();
        assert_eq!(commit.info.sha, "abc1234def");
        assert_eq!(commit.info.body(), "Because");
        assert_eq!(commit.files[0].filename, "a.rs");
        assert_eq!(commit.files[0].additions, 1);
    }

    #[test]
    fn files_and_detail() {
        let mut server = Server::new();
        server
            .mock("GET", "/repos/acme/app/pulls/7/files?per_page=100")
            .with_body(
                json!([
                    { "filename": "a.rs", "status": "modified", "additions": 1, "deletions": 2, "patch": "@@ -1 +1 @@" },
                    { "filename": "logo.png", "status": "added", "additions": 0, "deletions": 0 }
                ])
                .to_string(),
            )
            .create();
        server
            .mock("GET", "/repos/acme/app/pulls/7")
            .with_body(
                json!({ "title": "T", "body": null, "state": "closed", "user": { "login": "dev" },
                        "base": { "ref": "main" }, "head": { "sha": "abc" } })
                .to_string(),
            )
            .create();
        let client = GitHubClient::new(server.url(), "t");
        let files = client.pr_files(&key()).unwrap();
        assert_eq!(files[0].patch.as_deref(), Some("@@ -1 +1 @@"));
        assert_eq!(files[1].patch, None);
        let detail = client.pr_detail(&key()).unwrap();
        assert_eq!(detail.meta.head_sha, "abc");
        assert_eq!(detail.meta.body, "");
        assert!(!detail.open);
    }

    #[test]
    fn bodies_register_signed_image_urls() {
        let id = "11111111-2222-3333-4444-555555555555";
        let signed =
            format!("https://private-user-images.githubusercontent.com/1/2-{id}.png?jwt=x");
        let mut server = Server::new();
        server
            .mock("GET", "/repos/acme/app/pulls/7")
            .match_header("accept", "application/vnd.github.full+json")
            .with_body(
                json!({ "title": "T", "body": format!("![s](https://github.com/user-attachments/assets/{id})"),
                        "body_html": format!(r#"<img src="{signed}">"#), "state": "open",
                        "user": { "login": "dev" }, "base": { "ref": "main" }, "head": { "sha": "abc" } })
                .to_string(),
            )
            .create();
        GitHubClient::new(server.url(), "t")
            .pr_detail(&key())
            .unwrap();
        assert_eq!(crate::images::signed_url(id), Some(signed));
    }

    #[test]
    fn create_review_with_comments() {
        let mut server = Server::new();
        let m = server
            .mock("POST", "/repos/acme/app/pulls/7/reviews")
            .match_body(Matcher::Json(json!({
                "commit_id": "abc",
                "event": "REQUEST_CHANGES",
                "body": "See comments",
                "comments": [
                    { "path": "a.rs", "line": 3, "side": "RIGHT", "body": "Why?" },
                    { "path": "a.rs", "line": 1, "side": "LEFT", "body": "Gone?" },
                    { "path": "a.rs", "line": 9, "side": "RIGHT",
                      "start_line": 2, "start_side": "LEFT", "body": "This block" }
                ]
            })))
            .with_status(200)
            .with_body("{}")
            .create();
        let drafts = vec![
            DraftComment::on_lines(
                "a.rs".into(),
                (Side::Right, 3),
                (Side::Right, 3),
                "Why?".into(),
            ),
            DraftComment::on_lines(
                "a.rs".into(),
                (Side::Left, 1),
                (Side::Left, 1),
                "Gone?".into(),
            ),
            DraftComment::on_lines(
                "a.rs".into(),
                (Side::Left, 2),
                (Side::Right, 9),
                "This block".into(),
            ),
        ];
        GitHubClient::new(server.url(), "t")
            .create_review(
                &key(),
                "abc",
                ReviewEvent::RequestChanges,
                "See comments",
                &drafts
                    .into_iter()
                    .map(DraftThread::from)
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        m.assert();
    }

    #[test]
    fn create_review_with_file_comments() {
        let mut server = Server::new();
        let pending = server
            .mock("POST", "/repos/acme/app/pulls/7/reviews")
            .match_body(Matcher::Json(json!({
                "commit_id": "abc",
                "comments": [
                    { "path": "a.rs", "line": 3, "side": "RIGHT", "body": "Why?" }
                ]
            })))
            .with_status(200)
            .with_body(r#"{ "id": 12, "node_id": "PRR_12", "state": "PENDING" }"#)
            .create();
        let thread = server
            .mock("POST", "/graphql")
            .match_body(Matcher::PartialJson(json!({
                "variables": { "review": "PRR_12", "path": "b.rs", "body": "Split this file" }
            })))
            .with_status(200)
            .with_body(
                r#"{ "data": { "addPullRequestReviewThread": { "thread": { "id": "T" } } } }"#,
            )
            .create();
        let submit = server
            .mock("POST", "/repos/acme/app/pulls/7/reviews/12/events")
            .match_body(Matcher::Json(
                json!({ "event": "COMMENT", "body": "Notes" }),
            ))
            .with_status(200)
            .with_body("{}")
            .create();
        let drafts = vec![
            DraftComment::on_lines(
                "a.rs".into(),
                (Side::Right, 3),
                (Side::Right, 3),
                "Why?".into(),
            ),
            DraftComment::on_file("b.rs".into(), "Split this file".into()),
        ];
        GitHubClient::new(server.url(), "t")
            .create_review(
                &key(),
                "abc",
                ReviewEvent::Comment,
                "Notes",
                &drafts
                    .into_iter()
                    .map(DraftThread::from)
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        pending.assert();
        thread.assert();
        submit.assert();
    }

    #[test]
    fn create_review_with_draft_replies() {
        let mut server = Server::new();
        let pending = server
            .mock("POST", "/repos/acme/app/pulls/7/reviews")
            .match_body(Matcher::Json(json!({ "commit_id": "abc", "comments": [] })))
            .with_status(200)
            .with_body(r#"{ "id": 12, "node_id": "PRR_12", "state": "PENDING" }"#)
            .create();
        let thread = server
            .mock("POST", "/graphql")
            .match_body(Matcher::PartialJson(json!({
                "variables": { "review": "PRR_12", "path": "a.rs", "body": "Why?",
                               "line": 9, "side": "RIGHT", "startLine": 2,
                               "startSide": "LEFT", "subjectType": "LINE" }
            })))
            .with_status(200)
            .with_body(
                r#"{ "data": { "addPullRequestReviewThread": { "thread": { "id": "T1" } } } }"#,
            )
            .create();
        let replies: Vec<_> = ["First", "Second"]
            .into_iter()
            .map(|body| {
                server
                    .mock("POST", "/graphql")
                    .match_body(Matcher::PartialJson(json!({
                        "variables": { "review": "PRR_12", "thread": "T1", "body": body }
                    })))
                    .with_status(200)
                    .with_body(
                        r#"{ "data": { "addPullRequestReviewThreadReply": { "comment": { "id": "C" } } } }"#,
                    )
                    .create()
            })
            .collect();
        let submit = server
            .mock("POST", "/repos/acme/app/pulls/7/reviews/12/events")
            .match_body(Matcher::Json(json!({ "event": "COMMENT", "body": "" })))
            .with_status(200)
            .with_body("{}")
            .create();
        let threads = [DraftThread {
            comment: DraftComment::on_lines(
                "a.rs".into(),
                (Side::Left, 2),
                (Side::Right, 9),
                "Why?".into(),
            ),
            replies: vec!["First".into(), "Second".into()],
        }];
        GitHubClient::new(server.url(), "t")
            .create_review(&key(), "abc", ReviewEvent::Comment, "", &threads)
            .unwrap();
        pending.assert();
        thread.assert();
        for reply in replies {
            reply.assert();
        }
        submit.assert();
    }

    #[test]
    fn a_refused_file_comment_drops_the_pending_review() {
        let mut server = Server::new();
        server
            .mock("POST", "/repos/acme/app/pulls/7/reviews")
            .with_status(200)
            .with_body(r#"{ "id": 12, "node_id": "PRR_12" }"#)
            .create();
        server
            .mock("POST", "/graphql")
            .with_status(200)
            .with_body(r#"{ "errors": [{ "message": "no such path" }] }"#)
            .create();
        let dropped = server
            .mock("DELETE", "/repos/acme/app/pulls/7/reviews/12")
            .with_status(200)
            .with_body("{}")
            .create();
        let submit = server
            .mock("POST", "/repos/acme/app/pulls/7/reviews/12/events")
            .expect(0)
            .create();
        let drafts = [DraftComment::on_file("b.rs".into(), "Hm".into()).into()];
        let err = GitHubClient::new(server.url(), "t")
            .create_review(&key(), "abc", ReviewEvent::Comment, "", &drafts)
            .unwrap_err();
        assert!(err.to_string().contains("no such path"), "{err}");
        dropped.assert();
        submit.assert();
    }

    #[test]
    fn post_a_file_comment() {
        let mut server = Server::new();
        let m = server
            .mock("POST", "/repos/acme/app/pulls/7/comments")
            .match_body(Matcher::Json(json!({
                "path": "b.rs",
                "body": "Split this file",
                "subject_type": "file",
                "commit_id": "abc"
            })))
            .with_status(201)
            .with_body("{}")
            .create();
        GitHubClient::new(server.url(), "t")
            .create_review_comment(
                &key(),
                "abc",
                &DraftComment::on_file("b.rs".into(), "Split this file".into()),
            )
            .unwrap();
        m.assert();
    }

    #[test]
    fn reply_to_comment() {
        let mut server = Server::new();
        let m = server
            .mock("POST", "/repos/acme/app/pulls/7/comments/55/replies")
            .match_body(Matcher::Json(json!({ "body": "Thanks" })))
            .with_status(201)
            .with_body("{}")
            .create();
        GitHubClient::new(server.url(), "t")
            .reply_to_comment(&key(), 55, "Thanks")
            .unwrap();
        m.assert();
    }

    #[test]
    fn add_reaction() {
        let mut server = Server::new();
        let review = server
            .mock("POST", "/repos/acme/app/pulls/comments/55/reactions")
            .match_body(Matcher::Json(json!({ "content": "+1" })))
            .with_status(201)
            .with_body("{}")
            .create();
        let issue = server
            .mock("POST", "/repos/acme/app/issues/comments/9/reactions")
            .match_body(Matcher::Json(json!({ "content": "eyes" })))
            .with_status(200)
            .with_body("{}")
            .create();
        let client = GitHubClient::new(server.url(), "t");
        client
            .add_reaction(
                &key(),
                ReactionTarget::ReviewComment(55),
                Reaction::ThumbsUp,
            )
            .unwrap();
        client
            .add_reaction(&key(), ReactionTarget::IssueComment(9), Reaction::Eyes)
            .unwrap();
        review.assert();
        issue.assert();
    }

    #[test]
    fn rate_limited_returns_error() {
        let mut server = Server::new();
        server
            .mock("GET", "/repos/acme/app/pulls/7")
            .with_status(403)
            .with_header("x-ratelimit-remaining", "0")
            .with_header("x-ratelimit-reset", "1765000000")
            .with_body(r#"{"message":"API rate limit exceeded"}"#)
            .create();
        server
            .mock("POST", "/graphql")
            .with_status(429)
            .with_body("{}")
            .create();
        let client = GitHubClient::new(server.url(), "t");
        assert!(matches!(
            client.pr_detail(&key()),
            Err(GitHubError::RateLimited {
                reset_epoch: Some(1765000000)
            })
        ));
        assert!(matches!(
            client.list_prs("x"),
            Err(GitHubError::RateLimited { .. })
        ));
    }

    #[test]
    fn unprocessable_maps_to_error() {
        let mut server = Server::new();
        server
            .mock("POST", "/repos/acme/app/pulls/7/reviews")
            .with_status(422)
            .with_body(
                r#"{"message":"Unprocessable Entity","errors":["Can not approve your own pull request"]}"#,
            )
            .create();
        let err = GitHubClient::new(server.url(), "t")
            .create_review(&key(), "abc", ReviewEvent::Approve, "", &[])
            .unwrap_err();
        assert!(
            matches!(&err, GitHubError::Unprocessable(m) if m.contains("Can not approve your own")),
            "{err}"
        );
    }

    #[test]
    fn unauthorized_and_other_status() {
        let mut server = Server::new();
        server
            .mock("GET", "/repos/acme/app/pulls/7")
            .with_status(401)
            .create();
        server
            .mock("GET", "/repos/acme/app/pulls/7/files?per_page=100")
            .with_status(404)
            .with_body(r#"{"message":"Not Found"}"#)
            .create();
        let client = GitHubClient::new(server.url(), "t");
        assert!(matches!(
            client.pr_detail(&key()),
            Err(GitHubError::Unauthorized)
        ));
        assert!(matches!(
            client.pr_files(&key()),
            Err(GitHubError::Status { status: 404, ref message }) if message == "Not Found"
        ));
    }

    #[test]
    fn generated_files_follow_the_heads_gitattributes() {
        let mut server = Server::new();
        server
            .mock("GET", "/repos/acme/app/contents/.gitattributes?ref=sha1")
            .match_header("accept", "application/vnd.github.raw+json")
            .with_body("*.pb.go linguist-generated=true\n")
            .create();
        server
            .mock("GET", "/repos/acme/app/contents/.gitattributes?ref=sha2")
            .with_status(404)
            .with_body(r#"{"message":"Not Found"}"#)
            .create();
        let file = |name: &str| FileChange {
            filename: name.into(),
            status: "modified".into(),
            additions: 1,
            deletions: 0,
            patch: None,
        };
        let files = [file("api/user.pb.go"), file("api/user.go")];
        let client = GitHubClient::new(server.url(), "t");
        assert_eq!(
            client.generated_files(&key(), "sha1", &files).unwrap(),
            HashSet::from(["api/user.pb.go".to_string()])
        );
        assert!(
            client
                .generated_files(&key(), "sha2", &files)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn link_header_parsing() {
        let h = r#"<https://x/a?page=2>; rel="next", <https://x/a?page=5>; rel="last""#;
        assert_eq!(next_link(h).as_deref(), Some("https://x/a?page=2"));
        assert_eq!(next_link(r#"<https://x/a?page=1>; rel="prev""#), None);
    }
}
