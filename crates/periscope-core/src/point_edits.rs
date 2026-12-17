//! Changes the agent makes to the note's review points when a conversation
//! shows that one is wrong, overstated, understated, already handled or
//! misdescribed. As with draft comments (ADR 18), the agent has no tool to
//! reach periscope, so it puts them in its answer as a fenced JSON block,
//! which periscope takes out and applies. Each change keeps how the point
//! read before it, so the user can see what changed and go back.

use serde::{Deserialize, Serialize};

use crate::agent_comments::find_block;
use crate::note::{ReviewNote, ReviewPoint, Severity};

/// The info string of the fenced block the changes come in.
pub const FENCE: &str = "periscope-points";

/// How a review point read at one time: the parts a change can touch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub severity: Severity,
    pub title: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub withdrawn: bool,
}

/// One change to a review point: how it read before, why it changed, and
/// what changed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revision {
    /// When the change was made, `YYYY-MM-DDTHH:MM:SSZ`.
    pub at: String,
    /// The question whose answer made the change; `None` when the user
    /// restored an earlier version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question_id: Option<u64>,
    /// The agent's reason, in the language of the question. Empty for a restore.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    pub before: Version,
}

impl ReviewPoint {
    /// How the point reads now.
    pub fn version(&self) -> Version {
        Version {
            severity: self.severity,
            title: self.title.clone(),
            detail: self.detail.clone(),
            withdrawn: self.withdrawn,
        }
    }

    fn set_version(&mut self, v: Version) {
        self.severity = v.severity;
        self.title = v.title;
        self.detail = v.detail;
        self.withdrawn = v.withdrawn;
    }

    /// How the point read after revision `ix`: the next revision's `before`,
    /// or the point as it is now after the last one.
    pub fn version_after(&self, ix: usize) -> Version {
        self.revisions
            .get(ix + 1)
            .map(|r| r.before.clone())
            .unwrap_or_else(|| self.version())
    }

    /// Puts the point back as it read before revision `ix`, recorded as a
    /// change of its own. False when there is no such revision or nothing
    /// would change.
    pub fn restore(&mut self, ix: usize, at: &str) -> bool {
        let Some(old) = self.revisions.get(ix).map(|r| r.before.clone()) else {
            return false;
        };
        let now = self.version();
        if old == now {
            return false;
        }
        self.revisions.push(Revision {
            at: at.to_string(),
            question_id: None,
            reason: String::new(),
            before: now,
        });
        self.set_version(old);
        true
    }
}

/// The points still standing: all but the withdrawn ones.
pub fn standing(points: &[ReviewPoint]) -> impl Iterator<Item = &ReviewPoint> {
    points.iter().filter(|p| !p.withdrawn)
}

/// Added after every question, with the points as they read now, so the agent
/// knows their numbers and any change made since its review.
pub fn instructions(points: &[ReviewPoint]) -> String {
    if points.is_empty() {
        return String::new();
    }
    let list = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let severity = serde_json::to_value(p.severity)
                .ok()
                .and_then(|v| v.as_str().map(String::from))
                .unwrap_or_default();
            let withdrawn = if p.withdrawn { " (withdrawn)" } else { "" };
            format!("{}. [{severity}] {}{withdrawn}\n", i + 1, p.title)
        })
        .collect::<String>();
    format!(
        "## Review points\n\n\
         The review points of your note, as they read now:\n\n{list}\n\
         When this conversation shows that one of them does not hold as written, \
         for example the reviewer explains context that settles it, you find on a second look that it is wrong or already handled, \
         or its importance is over- or understated, update it: \
         end your answer with one fenced code block whose info string is `{FENCE}`, holding a JSON array of changes:\n\n\
         ```{FENCE}\n\
         [{{\"point\": 2, \"severity\": \"nit\", \"reason\": \"Why, in one sentence\"}}]\n\
         ```\n\n\
         - `point` is the number in the list above.\n\
         - Give only what changes: `severity` (`must`, `should`, `question` or `nit`), `title`, `detail` (Markdown, the whole new text), \
         `withdrawn` (`true` to take the point back, `false` to bring a withdrawn one back).\n\
         - `reason` is required: why the point changed, in the language of the question.\n\
         - Also mention the change in your answer. periscope applies it and keeps the old version for the reviewer.\n\
         - Change nothing when the conversation does not bear on a point, and add no block then.\n"
    )
}

/// One change as the agent wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PointEdit {
    /// 1-based, as in [`instructions`].
    pub point: usize,
    #[serde(default)]
    pub severity: Option<Severity>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub withdrawn: Option<bool>,
    #[serde(default)]
    pub reason: String,
}

/// What came of the block in an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Extracted {
    /// No block: the answer is as the agent wrote it.
    None,
    /// The answer without the block, and the changes in it.
    Edits {
        answer: String,
        edits: Vec<PointEdit>,
    },
    /// The block is not a JSON array of changes. The answer keeps it.
    Invalid(String),
}

/// Takes the last `periscope-points` block out of `markdown`.
pub fn extract(markdown: &str) -> Extracted {
    let Some((before, json, after)) = find_block(markdown, FENCE) else {
        return Extracted::None;
    };
    match serde_json::from_str::<Vec<PointEdit>>(json) {
        Ok(edits) => {
            let answer = format!("{}\n\n{}", before.trim_end(), after.trim_start())
                .trim()
                .to_string();
            Extracted::Edits { answer, edits }
        }
        Err(e) => Extracted::Invalid(e.to_string()),
    }
}

/// Why a change was not applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skipped {
    /// The number names no review point.
    NoSuchPoint,
    /// The change leaves the point as it is.
    NoChange,
}

/// What became of one change: the point's index and how it read before and
/// after; or why it was skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Applied {
    Changed {
        ix: usize,
        before: Version,
        after: Version,
        reason: String,
    },
    Skipped {
        edit: PointEdit,
        why: Skipped,
    },
}

/// Applies `edits` to `note` in order, recording a revision on each point
/// that changes.
pub fn apply(
    note: &mut ReviewNote,
    edits: Vec<PointEdit>,
    at: &str,
    question_id: u64,
) -> Vec<Applied> {
    edits
        .into_iter()
        .map(|edit| {
            let ix = edit.point.wrapping_sub(1);
            let Some(point) = note.review_points.get_mut(ix) else {
                return Applied::Skipped {
                    edit,
                    why: Skipped::NoSuchPoint,
                };
            };
            let before = point.version();
            let non_empty = |s: &Option<String>| {
                s.as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| crate::line_breaks::literal_breaks(s).into_owned())
            };
            let after = Version {
                severity: edit.severity.unwrap_or(before.severity),
                title: non_empty(&edit.title).unwrap_or_else(|| before.title.clone()),
                detail: non_empty(&edit.detail).unwrap_or_else(|| before.detail.clone()),
                withdrawn: edit.withdrawn.unwrap_or(before.withdrawn),
            };
            if after == before {
                return Applied::Skipped {
                    edit,
                    why: Skipped::NoChange,
                };
            }
            let reason = edit.reason.trim().to_string();
            point.revisions.push(Revision {
                at: at.to_string(),
                question_id: Some(question_id),
                reason: reason.clone(),
                before: before.clone(),
            });
            point.set_version(after.clone());
            Applied::Changed {
                ix,
                before,
                after,
                reason,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::parse_note;

    fn note() -> ReviewNote {
        let point = |severity: &str, title: &str| {
            serde_json::json!({
                "severity": severity, "title": title, "detail": "d", "location": "src/a.rs:1"
            })
        };
        parse_note(&serde_json::json!({
            "summary": "s", "key_changes": [], "focus": "f", "effort": "S", "group": "g",
            "depends_on": [], "ci": "", "review_state": "",
            "review_points": [point("must", "First"), point("should", "Second")],
            "open_threads": []
        }))
        .unwrap()
    }

    fn edit(point: usize) -> PointEdit {
        PointEdit {
            point,
            severity: None,
            title: None,
            detail: None,
            withdrawn: None,
            reason: "Because".into(),
        }
    }

    #[test]
    fn instructions_number_the_points_as_they_read_now() {
        let mut n = note();
        n.review_points[1].withdrawn = true;
        let text = instructions(&n.review_points);
        assert!(text.contains("1. [must] First\n2. [should] Second (withdrawn)\n"));
        assert!(text.contains("```periscope-points"));
        assert_eq!(instructions(&[]), "");
    }

    #[test]
    fn the_block_is_taken_out_of_the_answer() {
        let md = "It is fine.\n\n```periscope-points\n[{\"point\": 1, \"severity\": \"nit\", \"reason\": \"Handled upstream\"}]\n```\n";
        let Extracted::Edits { answer, edits } = extract(md) else {
            panic!("{:?}", extract(md));
        };
        assert_eq!(answer, "It is fine.");
        assert_eq!(edits[0].severity, Some(Severity::Nit));
        assert_eq!(extract("No block."), Extracted::None);
        assert!(matches!(
            extract("```periscope-points\n[{\"point\": 1, \"colour\": 2}]\n```"),
            Extracted::Invalid(_)
        ));
    }

    #[test]
    fn a_change_keeps_the_old_version() {
        let mut n = note();
        let results = apply(
            &mut n,
            vec![
                PointEdit {
                    severity: Some(Severity::Nit),
                    detail: Some(" New detail ".into()),
                    ..edit(1)
                },
                PointEdit {
                    withdrawn: Some(true),
                    ..edit(2)
                },
            ],
            "2026-12-16T10:00:00Z",
            7,
        );
        assert!(matches!(results[0], Applied::Changed { ix: 0, .. }));
        assert!(matches!(results[1], Applied::Changed { ix: 1, .. }));
        let p = &n.review_points[0];
        assert_eq!(
            (p.severity, p.detail.as_str()),
            (Severity::Nit, "New detail")
        );
        assert_eq!(p.revisions.len(), 1);
        assert_eq!(p.revisions[0].before.severity, Severity::Must);
        assert_eq!(p.revisions[0].question_id, Some(7));
        assert_eq!(p.revisions[0].reason, "Because");
        assert!(n.review_points[1].withdrawn);
        assert_eq!(standing(&n.review_points).count(), 1);
    }

    #[test]
    fn changes_that_change_nothing_are_skipped() {
        let mut n = note();
        let results = apply(
            &mut n,
            vec![
                edit(0),
                edit(3),
                PointEdit {
                    severity: Some(Severity::Must),
                    title: Some("  ".into()),
                    ..edit(1)
                },
            ],
            "t",
            1,
        );
        let why: Vec<_> = results
            .iter()
            .map(|r| match r {
                Applied::Skipped { why, .. } => *why,
                Applied::Changed { .. } => panic!("{r:?}"),
            })
            .collect();
        assert_eq!(
            why,
            [
                Skipped::NoSuchPoint,
                Skipped::NoSuchPoint,
                Skipped::NoChange
            ]
        );
        assert!(n.review_points[0].revisions.is_empty());
    }

    #[test]
    fn restoring_is_a_change_of_its_own() {
        let mut n = note();
        apply(
            &mut n,
            vec![PointEdit {
                severity: Some(Severity::Nit),
                ..edit(1)
            }],
            "t1",
            1,
        );
        let p = &mut n.review_points[0];
        assert_eq!(p.version_after(0).severity, Severity::Nit);
        assert!(p.restore(0, "t2"));
        assert_eq!(p.severity, Severity::Must);
        assert_eq!(p.revisions.len(), 2);
        assert_eq!(p.revisions[1].question_id, None);
        assert_eq!(p.revisions[1].before.severity, Severity::Nit);
        assert_eq!(p.version_after(0).severity, Severity::Nit);
        // Restoring to what it already reads changes nothing.
        assert!(!p.restore(0, "t3"));
        assert!(!p.restore(9, "t3"));
    }

    #[test]
    fn revisions_survive_a_save() {
        let mut n = note();
        apply(
            &mut n,
            vec![PointEdit {
                withdrawn: Some(true),
                ..edit(2)
            }],
            "t",
            3,
        );
        let json = serde_json::to_value(&n).unwrap();
        let back: ReviewNote = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back, n);
        // An untouched point saves as before.
        assert!(json["review_points"][0].get("revisions").is_none());
        assert!(json["review_points"][0].get("withdrawn").is_none());
    }
}
