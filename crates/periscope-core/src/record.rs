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
    /// What the PR looked like when the user last had it open.
    pub seen: Option<Seen>,
}

/// The PR's `updated_at` and the review session of the note, as last seen.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    pub updated_at: String,
    pub note_session: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewStatus {
    NotReviewed,
    Reviewed,
    Failed { reason: String },
    Interrupted,
}

impl PrRecord {
    /// What the user sees of `updated_at` and the note right now.
    pub fn seen_now(&self, updated_at: &str) -> Seen {
        Seen {
            updated_at: updated_at.to_string(),
            note_session: self.note.as_ref().and(self.session_id.clone()),
        }
    }

    /// Whether the PR changed on GitHub (commits, comments, reviews) or got a
    /// new first-pass note since the user last opened it. A PR never opened
    /// counts as unread.
    pub fn is_unread(&self, updated_at: &str) -> bool {
        match &self.seen {
            None => true,
            Some(seen) => {
                updated_at > seen.updated_at.as_str()
                    || (self.note.is_some() && self.session_id != seen.note_session)
            }
        }
    }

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

    /// Questions with neither an answer nor an error: they were waiting or
    /// running when the app quit.
    pub fn pending_questions(&self) -> Vec<u64> {
        self.questions
            .iter()
            .filter(|q| q.answer.is_none() && q.error.is_none())
            .map(|q| q.id)
            .collect()
    }
}

/// `secs` since the Unix epoch as `YYYY-MM-DDTHH:MM:SSZ` (Hinnant's civil_from_days).
pub fn utc_timestamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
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

    #[test]
    fn unread_until_opened_and_again_after_activity_or_a_new_note() {
        let note: serde_json::Value =
            serde_json::from_str(include_str!("../fixtures/review_note.json")).unwrap();
        let note = crate::note::parse_note(&note).unwrap();
        let mut r = PrRecord::default();
        assert!(r.is_unread("2026-12-08T10:00:00Z"));
        r.seen = Some(r.seen_now("2026-12-08T10:00:00Z"));
        assert!(!r.is_unread("2026-12-08T10:00:00Z"));
        assert!(r.is_unread("2026-12-08T11:00:00Z"));

        r.finish_review_ok("abc", note.clone(), "s1".into());
        assert!(r.is_unread("2026-12-08T10:00:00Z"), "a new note");
        r.seen = Some(r.seen_now("2026-12-08T10:00:00Z"));
        assert!(!r.is_unread("2026-12-08T10:00:00Z"));
        r.finish_review_ok("abc", note, "s2".into());
        assert!(
            r.is_unread("2026-12-08T10:00:00Z"),
            "a re-review of the same head"
        );
    }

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
    fn utc_timestamps() {
        assert_eq!(utc_timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_timestamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc_timestamp(1_796_731_199), "2026-12-08T11:59:59Z");
    }

    #[test]
    fn pending_questions_have_no_result() {
        let mut answered = question(1);
        answered.answer = Some("a".into());
        let mut failed = question(2);
        failed.answer = None;
        failed.error = Some("e".into());
        let mut pending = question(3);
        pending.answer = None;
        let record = PrRecord {
            questions: vec![answered, failed, pending],
            ..PrRecord::default()
        };
        assert_eq!(record.pending_questions(), [3]);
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
}
