use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PrKey {
    pub owner: String,
    pub repo: String,
    pub number: u64,
}

impl PrKey {
    pub fn new(owner: impl Into<String>, repo: impl Into<String>, number: u64) -> Self {
        Self {
            owner: owner.into(),
            repo: repo.into(),
            number,
        }
    }

    /// `owner/repo`, the form used in `RepoSetting::repo`.
    pub fn repo_full_name(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }

    /// The stem of the PR record file: `{owner}__{repo}__{number}`.
    pub fn file_stem(&self) -> String {
        format!("{}__{}__{}", self.owner, self.repo, self.number)
    }

    /// The inverse of `file_stem`. GitHub owners cannot contain `_`, so the first
    /// `__` ends the owner; repo names may contain `__`, so the last one starts the number.
    pub fn from_file_stem(stem: &str) -> Option<Self> {
        let (owner, rest) = stem.split_once("__")?;
        let (repo, number) = rest.rsplit_once("__")?;
        if owner.is_empty() || repo.is_empty() {
            return None;
        }
        Some(Self::new(owner, repo, number.parse().ok()?))
    }
}

impl fmt::Display for PrKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}#{}", self.owner, self.repo, self.number)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrSummary {
    pub key: PrKey,
    pub head_sha: String,
    pub title: String,
    pub author: String,
    pub updated_at: String,
    #[serde(default)]
    pub reviewers: Vec<Reviewer>,
    #[serde(default)]
    pub ci: Option<CiState>,
    #[serde(default)]
    pub additions: u32,
    #[serde(default)]
    pub deletions: u32,
    #[serde(default)]
    pub changed_files: u32,
    #[serde(default)]
    pub is_draft: bool,
}

/// The head commit's check rollup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CiState {
    Passed,
    Failed,
    Running,
}

impl CiState {
    /// GitHub's `StatusState`; a PR without checks has none.
    pub fn from_rollup(state: &str) -> Option<Self> {
        match state {
            "SUCCESS" => Some(Self::Passed),
            "FAILURE" | "ERROR" => Some(Self::Failed),
            "PENDING" | "EXPECTED" => Some(Self::Running),
            _ => None,
        }
    }
}

/// A requested reviewer or someone who reviewed, with where they stand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reviewer {
    pub login: String,
    pub state: ReviewerState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewerState {
    Pending,
    Commented,
    ChangesRequested,
    Approved,
}

impl ReviewerState {
    /// GitHub's `PullRequestReviewState`; `PENDING` and `DISMISSED` reviews count for nothing.
    pub fn from_review(state: &str) -> Option<Self> {
        match state {
            "APPROVED" => Some(Self::Approved),
            "CHANGES_REQUESTED" => Some(Self::ChangesRequested),
            "COMMENTED" => Some(Self::Commented),
            _ => None,
        }
    }
}

/// Merges review requests with reviews the way GitHub's reviewer list does: a
/// requested reviewer is pending even after an earlier review, and an approval
/// or change request outweighs a later comment. `opinionated` and `latest` are
/// GitHub's `latestOpinionatedReviews` and `latestReviews` as (login, state).
pub fn reviewers(
    author: &str,
    requested: &[String],
    opinionated: &[(String, String)],
    latest: &[(String, String)],
) -> Vec<Reviewer> {
    let mut out: Vec<Reviewer> = requested
        .iter()
        .map(|login| Reviewer {
            login: login.clone(),
            state: ReviewerState::Pending,
        })
        .collect();
    for (login, state) in opinionated.iter().chain(latest) {
        if login == author || out.iter().any(|r| &r.login == login) {
            continue;
        }
        if let Some(state) = ReviewerState::from_review(state) {
            out.push(Reviewer {
                login: login.clone(),
                state,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviewers_follow_github() {
        let pair = |l: &str, s: &str| (l.to_string(), s.to_string());
        let got = reviewers(
            "author",
            &["alice".into(), "core-team".into()],
            &[pair("alice", "APPROVED"), pair("bob", "CHANGES_REQUESTED")],
            &[
                pair("alice", "APPROVED"),
                pair("bob", "COMMENTED"),
                pair("carol", "COMMENTED"),
                pair("dave", "DISMISSED"),
                pair("author", "COMMENTED"),
            ],
        );
        let got: Vec<_> = got.iter().map(|r| (r.login.as_str(), r.state)).collect();
        assert_eq!(
            got,
            [
                ("alice", ReviewerState::Pending),
                ("core-team", ReviewerState::Pending),
                ("bob", ReviewerState::ChangesRequested),
                ("carol", ReviewerState::Commented),
            ]
        );
    }

    #[test]
    fn names() {
        let key = PrKey::new("acme", "app", 42);
        assert_eq!(key.repo_full_name(), "acme/app");
        assert_eq!(key.file_stem(), "acme__app__42");
        assert_eq!(key.to_string(), "acme/app#42");
    }

    #[test]
    fn file_stem_roundtrip() {
        for key in [
            PrKey::new("acme", "app", 42),
            PrKey::new("a-b", "x__y_z", 7),
        ] {
            assert_eq!(PrKey::from_file_stem(&key.file_stem()), Some(key));
        }
        assert_eq!(PrKey::from_file_stem("acme__app"), None);
        assert_eq!(PrKey::from_file_stem("acme__app__x"), None);
        assert_eq!(PrKey::from_file_stem("__app__1"), None);
    }
}
