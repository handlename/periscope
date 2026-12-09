use std::collections::HashMap;

use crate::pr::{PrKey, PrSummary};
use crate::record::PrRecord;
use crate::settings::RepoSetting;

/// The PRs the query returned. `complete` is true only when every page was read
/// and the count matched `issueCount`.
#[derive(Debug, Clone, Default)]
pub struct FetchedList {
    pub items: Vec<PrSummary>,
    pub complete: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PollPlan {
    /// `(key, head_sha)` to queue for a first-pass review, most recently
    /// updated first.
    pub enqueue: Vec<(PrKey, String)>,
    pub unconfigured: Vec<PrKey>,
    /// PRs whose worktree should go because they left the query.
    pub removed: Vec<PrKey>,
}

/// Call only after a successful search: a failed search must not remove anything.
pub fn plan_poll(
    records: &HashMap<PrKey, PrRecord>,
    fetched: &FetchedList,
    repos: &[RepoSetting],
) -> PollPlan {
    let mut plan = PollPlan::default();
    let mut candidates: Vec<&PrSummary> = Vec::new();
    for pr in &fetched.items {
        let full = pr.key.repo_full_name();
        if !repos.iter().any(|r| r.repo.eq_ignore_ascii_case(&full)) {
            plan.unconfigured.push(pr.key.clone());
            continue;
        }
        let attempted = records
            .get(&pr.key)
            .and_then(|r| r.attempted_head_sha.as_deref());
        if attempted != Some(pr.head_sha.as_str()) {
            candidates.push(pr);
        }
    }
    if fetched.complete {
        plan.removed = records
            .iter()
            .filter(|(key, r)| r.worktree_present && !fetched.items.iter().any(|p| &p.key == *key))
            .map(|(key, _)| key.clone())
            .collect();
    }
    candidates.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.key.cmp(&b.key)));
    plan.enqueue = candidates
        .into_iter()
        .map(|pr| (pr.key.clone(), pr.head_sha.clone()))
        .collect();
    plan.unconfigured.sort();
    plan.removed.sort();
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pr(number: u64, head: &str) -> PrSummary {
        PrSummary {
            key: PrKey::new("acme", "app", number),
            head_sha: head.into(),
            title: format!("PR {number}"),
            author: "dev".into(),
            updated_at: "2026-12-08T00:00:00Z".into(),
            created_at: String::new(),
            reviewers: vec![],
            ci: None,
            is_draft: false,
            base_ref: String::new(),
            head_ref: String::new(),
            cross_repo: false,
        }
    }

    fn repos() -> Vec<RepoSetting> {
        vec![RepoSetting {
            repo: "acme/app".into(),
            clone_path: "/src/app".into(),
        }]
    }

    fn list(items: Vec<PrSummary>) -> FetchedList {
        FetchedList {
            items,
            complete: true,
        }
    }

    fn record(attempted: &str, worktree_present: bool) -> PrRecord {
        PrRecord {
            attempted_head_sha: Some(attempted.into()),
            reviewed_head_sha: Some(attempted.into()),
            worktree_present,
            ..PrRecord::default()
        }
    }

    #[test]
    fn enqueue_only_when_head_changed() {
        let records = HashMap::from([
            (PrKey::new("acme", "app", 1), record("a", true)),
            (PrKey::new("acme", "app", 2), record("b", true)),
        ]);
        let plan = plan_poll(&records, &list(vec![pr(1, "a"), pr(2, "c")]), &repos());
        assert_eq!(
            plan.enqueue,
            vec![(PrKey::new("acme", "app", 2), "c".into())]
        );
    }

    #[test]
    fn new_pr_enqueued() {
        let plan = plan_poll(&HashMap::new(), &list(vec![pr(1, "a")]), &repos());
        assert_eq!(
            plan.enqueue,
            vec![(PrKey::new("acme", "app", 1), "a".into())]
        );
    }

    #[test]
    fn unconfigured_not_enqueued() {
        let mut other = pr(1, "a");
        other.key = PrKey::new("acme", "other", 1);
        let plan = plan_poll(&HashMap::new(), &list(vec![other]), &repos());
        assert!(plan.enqueue.is_empty());
        assert_eq!(plan.unconfigured, vec![PrKey::new("acme", "other", 1)]);
    }

    #[test]
    fn failed_head_not_requeued() {
        let mut failed = PrRecord::default();
        failed.start_review("a");
        failed.finish_review_err("agent error");
        let records = HashMap::from([(PrKey::new("acme", "app", 1), failed)]);
        let plan = plan_poll(&records, &list(vec![pr(1, "a")]), &repos());
        assert!(plan.enqueue.is_empty());
    }

    #[test]
    fn removed_when_absent() {
        let records = HashMap::from([
            (PrKey::new("acme", "app", 1), record("a", true)),
            (PrKey::new("acme", "app", 2), record("b", true)),
        ]);
        let plan = plan_poll(&records, &list(vec![pr(1, "a")]), &repos());
        assert_eq!(plan.removed, vec![PrKey::new("acme", "app", 2)]);
    }

    #[test]
    fn removed_only_once() {
        let records = HashMap::from([(PrKey::new("acme", "app", 2), record("b", false))]);
        let plan = plan_poll(&records, &list(vec![]), &repos());
        assert!(plan.removed.is_empty());
    }

    #[test]
    fn incomplete_results_removes_nothing() {
        // A PR opened or closed while paging also makes the list incomplete.
        // Skipping removal for that poll is fine: the next poll catches up.
        let records = HashMap::from([(PrKey::new("acme", "app", 2), record("b", true))]);
        let fetched = FetchedList {
            items: vec![pr(1, "a")],
            complete: false,
        };
        let plan = plan_poll(&records, &fetched, &repos());
        assert!(plan.removed.is_empty());
        assert_eq!(plan.enqueue.len(), 1);
    }

    #[test]
    fn most_recently_updated_first() {
        let mut old = pr(1, "a");
        old.updated_at = "2026-12-01T00:00:00Z".into();
        let plan = plan_poll(&HashMap::new(), &list(vec![old, pr(2, "b")]), &repos());
        let numbers: Vec<u64> = plan.enqueue.iter().map(|(k, _)| k.number).collect();
        assert_eq!(numbers, vec![2, 1]);
    }
}
