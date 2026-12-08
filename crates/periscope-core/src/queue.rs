use std::collections::{HashMap, VecDeque};

use crate::pr::PrKey;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobKind {
    Review {
        head_sha: String,
        manual: bool,
    },
    /// The session to resume is read from `PrRecord.session_id` when the job starts,
    /// so a Review that runs first hands its new session to this question.
    Ask {
        question_id: u64,
    },
    RemoveWorktree,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewJob {
    pub id: u64,
    pub key: PrKey,
    pub kind: JobKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobState {
    Waiting,
    Running,
    Failed(String),
    Done,
}

/// One serial queue for every job that touches a worktree.
#[derive(Debug, Default)]
pub struct ReviewQueue {
    next_id: u64,
    waiting: VecDeque<ReviewJob>,
    running: Option<ReviewJob>,
    /// The outcome of the last finished Review per PR.
    finished: HashMap<PrKey, JobState>,
}

impl ReviewQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// A waiting Review for the same PR takes the new head instead of queueing twice.
    pub fn push_review(&mut self, key: PrKey, head_sha: String, manual: bool) {
        let pending = self
            .waiting
            .iter_mut()
            .find(|j| j.key == key && matches!(j.kind, JobKind::Review { .. }));
        match pending {
            Some(job) => {
                let was_manual = matches!(job.kind, JobKind::Review { manual: true, .. });
                job.kind = JobKind::Review {
                    head_sha,
                    manual: manual || was_manual,
                };
            }
            None => self.push(key, JobKind::Review { head_sha, manual }),
        }
    }

    pub fn push_ask(&mut self, key: PrKey, question_id: u64) {
        self.push(key, JobKind::Ask { question_id });
    }

    /// Drops the PR's waiting jobs and returns them; a running job finishes first,
    /// then the worktree is removed.
    pub fn remove(&mut self, key: &PrKey) -> Vec<ReviewJob> {
        let is_removal = |j: &ReviewJob| &j.key == key && j.kind == JobKind::RemoveWorktree;
        let already =
            self.running.as_ref().is_some_and(is_removal) || self.waiting.iter().any(is_removal);
        let (dropped, kept): (Vec<_>, Vec<_>) = self
            .waiting
            .drain(..)
            .partition(|j| &j.key == key && j.kind != JobKind::RemoveWorktree);
        self.waiting = kept.into();
        self.finished.remove(key);
        if !already {
            self.push(key.clone(), JobKind::RemoveWorktree);
        }
        dropped
    }

    pub fn start_next(&mut self) -> Option<ReviewJob> {
        if self.running.is_some() {
            return None;
        }
        let job = self.waiting.pop_front()?;
        self.running = Some(job.clone());
        Some(job)
    }

    /// Returns the finished job. The caller records a Review's result with the job's
    /// own `head_sha`, not the PR's current head.
    pub fn finish(&mut self, job_id: u64, result: Result<(), String>) -> Option<ReviewJob> {
        if self.running.as_ref()?.id != job_id {
            return None;
        }
        let job = self.running.take()?;
        match (&job.kind, result) {
            (JobKind::Review { .. }, Ok(())) => {
                self.finished.insert(job.key.clone(), JobState::Done);
            }
            (JobKind::Review { .. }, Err(reason)) => {
                self.finished
                    .insert(job.key.clone(), JobState::Failed(reason));
            }
            (JobKind::RemoveWorktree, _) => {
                self.finished.remove(&job.key);
            }
            (JobKind::Ask { .. }, _) => {}
        }
        Some(job)
    }

    pub fn running(&self) -> Option<&ReviewJob> {
        self.running.as_ref()
    }

    pub fn is_ask_running(&self, key: &PrKey, question_id: u64) -> bool {
        self.running
            .as_ref()
            .is_some_and(|j| &j.key == key && j.kind == JobKind::Ask { question_id })
    }

    /// Drops the reviews the poller queued that have not started.
    pub fn drop_waiting_auto(&mut self) {
        self.waiting
            .retain(|j| !matches!(j.kind, JobKind::Review { manual: false, .. }));
    }

    /// Reviews the poller queued, waiting or running.
    pub fn auto_reviews(&self) -> usize {
        let auto = |j: &ReviewJob| matches!(j.kind, JobKind::Review { manual: false, .. });
        self.waiting.iter().filter(|j| auto(j)).count()
            + usize::from(self.running.as_ref().is_some_and(auto))
    }

    /// The review state shown in the PR list.
    pub fn state(&self, key: &PrKey) -> Option<JobState> {
        let is_review = |j: &ReviewJob| &j.key == key && matches!(j.kind, JobKind::Review { .. });
        if self.running.as_ref().is_some_and(is_review) {
            return Some(JobState::Running);
        }
        if self.waiting.iter().any(is_review) {
            return Some(JobState::Waiting);
        }
        self.finished.get(key).cloned()
    }

    fn push(&mut self, key: PrKey, kind: JobKind) {
        self.next_id += 1;
        self.waiting.push_back(ReviewJob {
            id: self.next_id,
            key,
            kind,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{PrRecord, ReviewStatus};

    #[test]
    fn dropping_waiting_auto_reviews_keeps_manual_and_running_jobs() {
        let mut q = ReviewQueue::new();
        q.push_review(key(1), "a".into(), false);
        q.push_review(key(2), "b".into(), false);
        q.push_review(key(3), "c".into(), true);
        q.push_ask(key(2), 7);
        let running = q.start_next().unwrap();
        q.drop_waiting_auto();
        assert_eq!(running.key, key(1));
        assert_eq!(q.state(&key(2)), None);
        assert_eq!(q.state(&key(3)), Some(JobState::Waiting));
        assert_eq!(q.auto_reviews(), 1, "the running one");
        assert_eq!(q.waiting.len(), 2);
    }

    fn key(n: u64) -> PrKey {
        PrKey::new("acme", "app", n)
    }

    fn review_head(job: &ReviewJob) -> &str {
        match &job.kind {
            JobKind::Review { head_sha, .. } => head_sha,
            other => panic!("not a review: {other:?}"),
        }
    }

    #[test]
    fn serial_only_one_running() {
        let mut q = ReviewQueue::new();
        q.push_review(key(1), "a".into(), false);
        q.push_review(key(2), "b".into(), false);
        let first = q.start_next().unwrap();
        assert!(q.start_next().is_none());
        assert_eq!(q.state(&key(1)), Some(JobState::Running));
        assert_eq!(q.state(&key(2)), Some(JobState::Waiting));
        q.finish(first.id, Ok(()));
        assert_eq!(q.start_next().unwrap().key, key(2));
    }

    #[test]
    fn pending_review_head_overwritten() {
        let mut q = ReviewQueue::new();
        q.push_review(key(1), "a".into(), false);
        q.push_review(key(1), "b".into(), false);
        let job = q.start_next().unwrap();
        assert_eq!(review_head(&job), "b");
        assert!(q.start_next().is_none());
        q.finish(job.id, Ok(()));
        assert!(q.start_next().is_none());
    }

    #[test]
    fn finish_records_job_head() {
        let mut q = ReviewQueue::new();
        let mut record = PrRecord::default();
        q.push_review(key(1), "a".into(), false);
        let job = q.start_next().unwrap();
        record.start_review(review_head(&job));
        // The head moves while the review runs; it is queued for later.
        q.push_review(key(1), "b".into(), false);
        let done = q.finish(job.id, Ok(())).unwrap();
        record.finish_review_ok(review_head(&done), sample_note(), "s1".into());
        assert_eq!(record.reviewed_head_sha.as_deref(), Some("a"));
        assert_eq!(q.state(&key(1)), Some(JobState::Waiting));
    }

    #[test]
    fn manual_rerun_requeues_done() {
        let mut q = ReviewQueue::new();
        q.push_review(key(1), "a".into(), false);
        let job = q.start_next().unwrap();
        q.finish(job.id, Ok(()));
        assert_eq!(q.state(&key(1)), Some(JobState::Done));
        q.push_review(key(1), "a".into(), true);
        assert_eq!(q.state(&key(1)), Some(JobState::Waiting));
        let rerun = q.start_next().unwrap();
        assert_eq!(
            rerun.kind,
            JobKind::Review {
                head_sha: "a".into(),
                manual: true
            }
        );
    }

    #[test]
    fn failed_then_manual_rerun() {
        let mut q = ReviewQueue::new();
        let mut record = PrRecord {
            reviewed_head_sha: Some("old".into()),
            ..PrRecord::default()
        };
        q.push_review(key(1), "a".into(), false);
        let job = q.start_next().unwrap();
        record.start_review(review_head(&job));
        q.finish(job.id, Err("schema mismatch".into()));
        record.finish_review_err("schema mismatch");
        assert_eq!(
            q.state(&key(1)),
            Some(JobState::Failed("schema mismatch".into()))
        );
        assert_eq!(record.reviewed_head_sha.as_deref(), Some("old"));
        assert!(matches!(
            record.review_status(),
            ReviewStatus::Failed { .. }
        ));

        q.push_review(key(1), "a".into(), true);
        assert_eq!(q.state(&key(1)), Some(JobState::Waiting));
        let rerun = q.start_next().unwrap();
        record.start_review(review_head(&rerun));
        q.finish(rerun.id, Ok(()));
        record.finish_review_ok("a", sample_note(), "s2".into());
        assert_eq!(record.review_status(), ReviewStatus::Reviewed);
    }

    #[test]
    fn remove_after_running() {
        let mut q = ReviewQueue::new();
        q.push_review(key(1), "a".into(), false);
        let running = q.start_next().unwrap();
        q.push_ask(key(1), 7);
        q.push_review(key(2), "b".into(), false);
        q.push_review(key(1), "c".into(), false);

        let dropped = q.remove(&key(1));
        assert_eq!(dropped.len(), 2);
        assert!(
            dropped
                .iter()
                .any(|j| j.kind == JobKind::Ask { question_id: 7 })
        );

        q.finish(running.id, Ok(()));
        assert_eq!(q.start_next().unwrap().key, key(2));
        q.finish(q.running().unwrap().id, Ok(()));
        let removal = q.start_next().unwrap();
        assert_eq!(
            (removal.key, removal.kind),
            (key(1), JobKind::RemoveWorktree)
        );
    }

    #[test]
    fn remove_twice_keeps_one_removal() {
        let mut q = ReviewQueue::new();
        q.push_review(key(1), "a".into(), false);
        let running = q.start_next().unwrap();
        q.remove(&key(2));
        q.push_review(key(3), "c".into(), false);
        assert!(q.remove(&key(2)).is_empty());
        q.finish(running.id, Ok(()));
        let removal = q.start_next().unwrap();
        assert_eq!(removal.kind, JobKind::RemoveWorktree);
        q.remove(&key(2));
        q.finish(removal.id, Ok(()));
        assert_eq!(q.start_next().unwrap().key, key(3));
        assert!(q.start_next().is_none());
    }

    #[test]
    fn state_cleared_after_removal() {
        let mut q = ReviewQueue::new();
        q.push_review(key(1), "a".into(), false);
        let review = q.start_next().unwrap();
        q.remove(&key(1));
        q.finish(review.id, Ok(()));
        let removal = q.start_next().unwrap();
        q.finish(removal.id, Ok(()));
        assert_eq!(q.state(&key(1)), None);
    }

    #[test]
    fn ask_serialized_with_review() {
        let mut q = ReviewQueue::new();
        q.push_review(key(1), "a".into(), false);
        q.push_ask(key(1), 1);
        let review = q.start_next().unwrap();
        assert!(q.start_next().is_none());
        q.finish(review.id, Ok(()));
        assert!(!q.is_ask_running(&key(1), 1));
        let ask = q.start_next().unwrap();
        assert_eq!(ask.kind, JobKind::Ask { question_id: 1 });
        assert!(q.is_ask_running(&key(1), 1));
        assert!(!q.is_ask_running(&key(1), 2));
        // An Ask does not change the PR's review state.
        q.finish(ask.id, Err("timeout".into()));
        assert_eq!(q.state(&key(1)), Some(JobState::Done));
    }

    #[test]
    fn finish_ignores_other_job() {
        let mut q = ReviewQueue::new();
        q.push_review(key(1), "a".into(), false);
        let job = q.start_next().unwrap();
        assert!(q.finish(job.id + 1, Ok(())).is_none());
        assert_eq!(q.running(), Some(&job));
    }

    fn sample_note() -> crate::note::ReviewNote {
        let json: serde_json::Value = serde_json::from_str(crate::note::tests::SAMPLE).unwrap();
        crate::note::parse_note(&json).unwrap()
    }

    #[test]
    fn auto_reviews_counts_poller_reviews_only() {
        let mut q = ReviewQueue::new();
        q.push_review(key(1), "a".into(), false);
        q.push_review(key(2), "b".into(), false);
        q.push_review(key(3), "c".into(), true);
        q.push_ask(key(4), 1);
        q.start_next();
        assert_eq!(q.auto_reviews(), 2);
        q.push_review(key(2), "b2".into(), true);
        assert_eq!(q.auto_reviews(), 1);
    }
}
