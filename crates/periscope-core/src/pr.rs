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

    /// The PR's page on GitHub.
    pub fn html_url(&self) -> String {
        format!(
            "https://github.com/{}/pull/{}",
            self.repo_full_name(),
            self.number
        )
    }

    /// The permalink of a review comment (a comment on lines of the diff).
    pub fn review_comment_url(&self, id: u64) -> String {
        format!("{}#discussion_r{id}", self.html_url())
    }

    /// The permalink of a comment on the PR's conversation.
    pub fn issue_comment_url(&self, id: u64) -> String {
        format!("{}#issuecomment-{id}", self.html_url())
    }

    /// The permalink of a submitted review.
    pub fn review_url(&self, id: u64) -> String {
        format!("{}#pullrequestreview-{id}", self.html_url())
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
    pub created_at: String,
    #[serde(default)]
    pub reviewers: Vec<Reviewer>,
    #[serde(default)]
    pub ci: Option<CiState>,
    #[serde(default)]
    pub is_draft: bool,
    /// The branch the PR merges into.
    #[serde(default)]
    pub base_ref: String,
    #[serde(default)]
    pub head_ref: String,
    /// Whether the head branch is in a fork.
    #[serde(default)]
    pub cross_repo: bool,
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

/// How long ago a GitHub timestamp such as `2026-12-08T09:30:00Z` was, from
/// `now` in seconds since the Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    Now,
    Minutes(u64),
    Hours(u64),
    Days(u64),
}

pub fn age(timestamp: &str, now: i64) -> Option<Age> {
    let secs = (now - unix_secs(timestamp)?).max(0) as u64;
    Some(match secs {
        0..60 => Age::Now,
        60..3600 => Age::Minutes(secs / 60),
        3600..86400 => Age::Hours(secs / 3600),
        _ => Age::Days(secs / 86400),
    })
}

/// A UTC `YYYY-MM-DDTHH:MM:SSZ` timestamp as `YYYY-MM-DD HH:MM` in a time
/// zone `offset` seconds east of UTC, named `zone`. The timestamp as it is
/// when it does not parse.
pub fn local_timestamp(t: &str, offset: impl Fn(i64) -> (i64, String)) -> String {
    let Some(secs) = unix_secs(t) else {
        return t.to_string();
    };
    let (offset, zone) = offset(secs);
    let local = secs + offset;
    let days = local.div_euclid(86400);
    let rem = local.rem_euclid(86400);
    // Civil from days, Howard Hinnant's algorithm.
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let time = format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60
    );
    if zone.is_empty() {
        time
    } else {
        format!("{time} {zone}")
    }
}

/// Seconds since the Unix epoch of a UTC `YYYY-MM-DDTHH:MM:SSZ` timestamp.
fn unix_secs(t: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| t.get(r)?.parse::<i64>().ok();
    if t.len() != 20 || !t.ends_with('Z') {
        return None;
    }
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    // Days from civil, Howard Hinnant's algorithm.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?)
}

/// A requested reviewer or someone who reviewed, with where they stand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reviewer {
    pub login: String,
    pub state: ReviewerState,
    /// A team asked to review; `login` is its slug.
    #[serde(default)]
    pub team: bool,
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
            team: false,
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
                team: false,
            });
        }
    }
    out
}

/// Shows a review `login` just submitted in `reviewers` until the next search
/// brings GitHub's own list: it answers the review request, and, as on GitHub,
/// a comment does not undo an earlier approval or change request. The
/// author's own reviews are not listed.
pub fn record_review(
    reviewers: &mut Vec<Reviewer>,
    author: &str,
    login: &str,
    state: ReviewerState,
) {
    if login == author {
        return;
    }
    match reviewers.iter_mut().find(|r| !r.team && r.login == login) {
        Some(r) => {
            let opinion = matches!(
                r.state,
                ReviewerState::Approved | ReviewerState::ChangesRequested
            );
            if !(opinion && state == ReviewerState::Commented) {
                r.state = state;
            }
        }
        None => reviewers.push(Reviewer {
            login: login.to_string(),
            state,
            team: false,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_permalinks() {
        let key = PrKey {
            owner: "acme".into(),
            repo: "app".into(),
            number: 7,
        };
        let pr = "https://github.com/acme/app/pull/7";
        assert_eq!(key.review_comment_url(3), format!("{pr}#discussion_r3"));
        assert_eq!(key.issue_comment_url(4), format!("{pr}#issuecomment-4"));
        assert_eq!(key.review_url(5), format!("{pr}#pullrequestreview-5"));
    }

    #[test]
    fn age_of_timestamps() {
        assert_eq!(unix_secs("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix_secs("2026-12-08T00:00:00Z"), Some(1_796_688_000));
        assert_eq!(unix_secs("2024-02-29T12:34:56Z"), Some(1_709_210_096));
        assert_eq!(unix_secs("2026-12-08"), None);
        let now = 1_796_688_000;
        let at = |t| age(t, now);
        assert_eq!(at("2026-12-08T00:00:30Z"), Some(Age::Now));
        assert_eq!(at("2026-12-07T23:55:00Z"), Some(Age::Minutes(5)));
        assert_eq!(at("2026-12-07T21:00:00Z"), Some(Age::Hours(3)));
        assert_eq!(at("2026-11-28T00:00:00Z"), Some(Age::Days(10)));
        assert_eq!(at(""), None);
    }

    #[test]
    fn submitted_reviews_update_the_reviewers() {
        let r = |login: &str, state| Reviewer {
            login: login.into(),
            state,
            team: false,
        };
        let mut got = vec![
            r("alice", ReviewerState::Pending),
            r("bob", ReviewerState::Approved),
        ];
        record_review(&mut got, "author", "alice", ReviewerState::Approved);
        record_review(&mut got, "author", "bob", ReviewerState::Commented);
        record_review(&mut got, "author", "carol", ReviewerState::ChangesRequested);
        record_review(&mut got, "author", "author", ReviewerState::Commented);
        assert_eq!(
            got,
            vec![
                r("alice", ReviewerState::Approved),
                r("bob", ReviewerState::Approved),
                r("carol", ReviewerState::ChangesRequested),
            ]
        );
        record_review(&mut got, "author", "bob", ReviewerState::ChangesRequested);
        assert_eq!(got[1].state, ReviewerState::ChangesRequested);
    }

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

    #[test]
    fn timestamps_in_a_local_time_zone() {
        let zone = |offset: i64, name: &str| {
            let name = name.to_string();
            move |_| (offset, name.clone())
        };
        let t = "2026-12-08T23:56:28Z";
        assert_eq!(
            local_timestamp(t, zone(9 * 3600, "JST")),
            "2026-12-09 08:56 JST"
        );
        assert_eq!(
            local_timestamp(t, zone(-5 * 3600, "EST")),
            "2026-12-08 18:56 EST"
        );
        assert_eq!(local_timestamp(t, zone(0, "")), "2026-12-08 23:56");
        assert_eq!(
            local_timestamp("2024-02-29T00:30:00Z", zone(-3600, "")),
            "2024-02-28 23:30"
        );
        assert_eq!(local_timestamp("yesterday", zone(0, "")), "yesterday");
    }
}
