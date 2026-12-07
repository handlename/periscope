use serde::{Deserialize, Serialize};

use crate::note::ReviewNote;

/// Stored in `last_error` when a first-pass review starts, and cleared when it ends.
/// Finding it after a restart means the app quit mid-review.
pub const INTERRUPTED: &str = "interrupted";

/// What periscope keeps per PR. `AppState` is its only writer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PrRecord {
    pub note: Option<ReviewNote>,
    pub session_id: Option<String>,
    pub reviewed_head_sha: Option<String>,
    pub attempted_head_sha: Option<String>,
    pub worktree_present: bool,
    pub questions: Vec<Question>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewStatus {
    NotReviewed,
    Reviewed,
    Failed { reason: String },
    Interrupted,
}

impl PrRecord {
    pub fn start_review(&mut self, head_sha: &str) {
        self.attempted_head_sha = Some(head_sha.to_string());
        self.last_error = Some(INTERRUPTED.to_string());
    }

    pub fn finish_review_ok(&mut self, head_sha: &str, note: ReviewNote, session_id: String) {
        self.note = Some(note);
        self.session_id = Some(session_id);
        self.reviewed_head_sha = Some(head_sha.to_string());
        self.last_error = None;
    }

    /// The note and reviewed head of the last success stay as they are.
    pub fn finish_review_err(&mut self, reason: impl Into<String>) {
        self.last_error = Some(reason.into());
    }

    /// The review stopped before it ran because the head moved; it goes back to waiting.
    pub fn abandon_review(&mut self) {
        if self.last_error.as_deref() == Some(INTERRUPTED) {
            self.last_error = None;
        }
    }

    pub fn review_status(&self) -> ReviewStatus {
        match self.last_error.as_deref() {
            Some(INTERRUPTED) => ReviewStatus::Interrupted,
            Some(reason) => ReviewStatus::Failed {
                reason: reason.to_string(),
            },
            None if self.reviewed_head_sha.is_some() => ReviewStatus::Reviewed,
            None => ReviewStatus::NotReviewed,
        }
    }

    pub fn question_mut(&mut self, id: u64) -> Option<&mut Question> {
        self.questions.iter_mut().find(|q| q.id == id)
    }

    pub fn next_question_id(&self) -> u64 {
        self.questions.iter().map(|q| q.id + 1).max().unwrap_or(1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub id: u64,
    pub asked_at: String,
    pub text: String,
    /// The reviewed head whose session answered, for the "since the review of head ..." divider.
    #[serde(default)]
    pub head_sha: Option<String>,
    #[serde(default)]
    pub answer: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(id: u64) -> Question {
        Question {
            id,
            asked_at: "2026-12-08T10:00:00Z".into(),
            text: "Why a mutex?".into(),
            head_sha: Some("abc".into()),
            answer: Some("Because **writers** are rare.".into()),
            error: None,
        }
    }

    #[test]
    fn questions_roundtrip() {
        let record = PrRecord {
            session_id: Some("s1".into()),
            reviewed_head_sha: Some("abc".into()),
            attempted_head_sha: Some("abc".into()),
            worktree_present: true,
            questions: vec![question(1), question(2)],
            ..PrRecord::default()
        };
        let json = serde_json::to_string(&record).unwrap();
        assert_eq!(serde_json::from_str::<PrRecord>(&json).unwrap(), record);
        assert_eq!(record.next_question_id(), 3);
    }

    #[test]
    fn interrupted_review_shows_failed() {
        let mut record = PrRecord::default();
        record.start_review("new");
        let reloaded: PrRecord =
            serde_json::from_str(&serde_json::to_string(&record).unwrap()).unwrap();
        assert_eq!(reloaded.review_status(), ReviewStatus::Interrupted);
        assert_eq!(reloaded.attempted_head_sha.as_deref(), Some("new"));
        assert_eq!(reloaded.reviewed_head_sha, None);
    }

    #[test]
    fn failure_keeps_previous_review() {
        let mut record = PrRecord {
            reviewed_head_sha: Some("old".into()),
            ..PrRecord::default()
        };
        record.start_review("new");
        record.finish_review_err("schema mismatch");
        assert_eq!(record.reviewed_head_sha.as_deref(), Some("old"));
        assert_eq!(
            record.review_status(),
            ReviewStatus::Failed {
                reason: "schema mismatch".into()
            }
        );
    }

    #[test]
    fn abandon_clears_only_interrupted() {
        let mut record = PrRecord::default();
        record.start_review("a");
        record.abandon_review();
        assert_eq!(record.review_status(), ReviewStatus::NotReviewed);
    }
}
