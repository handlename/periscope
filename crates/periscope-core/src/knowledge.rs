//! The knowledge profile: what the user seems to know well and less well,
//! inferred from the questions they ask, and handed to later reviews and
//! answers so they are pitched at the right level.

use std::collections::HashMap;
use std::fmt::Write;

use serde::{Deserialize, Serialize};

use crate::pr::PrKey;
use crate::record::PrRecord;
use crate::settings::Locale;

/// New answered questions it takes to update the profile.
pub const PROFILE_BATCH: usize = 3;
/// Questions put in one update at most; older ones past it are skipped.
pub const PROFILE_MAX_QUESTIONS: usize = 30;
/// The longest profile handed to the agent, in characters. The profile run is
/// asked to stay under it, and a longer one (as the user may write) is cut.
pub const PROFILE_MAX_CHARS: usize = 2000;
const QUESTION_MAX_CHARS: usize = 1000;

/// How far the profile has read the questions, kept in the data directory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KnowledgeState {
    /// `asked_at` of the newest question folded into the profile.
    pub updated_through: Option<String>,
}

/// A question as the profile run sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileQuestion {
    pub repo: String,
    pub asked_at: String,
    pub text: String,
}

/// Answered questions asked after `through`, oldest first, at most
/// [`PROFILE_MAX_QUESTIONS`] of the newest. Unanswered or failed questions
/// wait: the answer may still change what the question was about.
pub fn new_questions(
    records: &HashMap<PrKey, PrRecord>,
    through: Option<&str>,
) -> Vec<ProfileQuestion> {
    let mut out: Vec<ProfileQuestion> = records
        .iter()
        .flat_map(|(key, record)| {
            record
                .questions
                .iter()
                .filter(|q| q.answer.is_some() && through.is_none_or(|t| q.asked_at.as_str() > t))
                .map(move |q| ProfileQuestion {
                    repo: key.repo_full_name(),
                    asked_at: q.asked_at.clone(),
                    text: q.text.clone(),
                })
        })
        .collect();
    out.sort_by(|a, b| a.asked_at.cmp(&b.asked_at));
    let skip = out.len().saturating_sub(PROFILE_MAX_QUESTIONS);
    out.drain(..skip);
    out
}

/// The stdin prompt of a profile update: the current profile and the new
/// questions in, the whole new profile out.
pub fn build_profile_prompt(
    current: &str,
    questions: &[ProfileQuestion],
    locale: Locale,
) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "You keep a short profile of what a code reviewer knows, so that first-pass review notes and answers to their questions can be pitched at their level.\n\
         Below are the current profile and the questions the reviewer asked about pull requests since it was last updated.\n\
         Reply with the whole updated profile and nothing else: no preamble, no code fence.\n\n\
         Rules:\n\
         - Use three Markdown sections: `## Familiar`, `## Less familiar` and `## Preferences`, each a list of short bullets.\n\
         - Name concrete areas: languages, frameworks, libraries, protocols, tools, parts of a codebase (with its `owner/repo`).\n\
         - One question about a topic does not show the reviewer does not know it. Move a topic to Less familiar only when the questions ask for basics, or ask about it again and again.\n\
         - Keep what the current profile says unless the new questions contradict it. Merge duplicates. Drop the least useful items to stay short.\n\
         - Preferences are how the reviewer wants things explained, such as with code examples or step by step, only when the questions show it.\n\
         - Keep only what helps explain code to this reviewer. Leave out anything personal and anything about who wrote the pull requests.\n\
         - Stay under {PROFILE_MAX_CHARS} characters. Write the bullets in {}.\n",
        language(locale)
    );
    let _ = writeln!(out, "# Current profile\n");
    if current.trim().is_empty() {
        let _ = writeln!(out, "(empty)\n");
    } else {
        let _ = writeln!(out, "{}\n", cut(current.trim(), PROFILE_MAX_CHARS));
    }
    let _ = writeln!(out, "# New questions\n");
    for q in questions {
        let text = cut(q.text.trim(), QUESTION_MAX_CHARS).replace('\n', " ");
        let _ = writeln!(out, "- [{}] {text}", q.repo);
    }
    out
}

/// The profile as the review prompt and questions carry it, or `None` when
/// there is no profile.
pub fn reader_context(profile: &str) -> Option<String> {
    let profile = profile.trim();
    if profile.is_empty() {
        return None;
    }
    Some(format!(
        "## About the reviewer\n\n\
         This profile of what the reviewer knows was inferred from their earlier questions. \
         Explain more where they are less familiar and skip basics where they are familiar. \
         It does not change what is worth pointing out.\n\n{}\n",
        cut(profile, PROFILE_MAX_CHARS)
    ))
}

/// The text sent for a question: the reviewer's profile, then the question.
pub fn question_with_context(question: &str, profile: &str) -> String {
    match reader_context(profile) {
        Some(context) => format!("{context}\n## Question\n\n{question}"),
        None => question.to_string(),
    }
}

/// The profile the agent returned, cleaned of a code fence around it.
pub fn clean_profile(text: &str) -> String {
    let text = text.trim();
    let inner = text
        .strip_prefix("```markdown")
        .or_else(|| text.strip_prefix("```md"))
        .or_else(|| text.strip_prefix("```"))
        .and_then(|t| t.strip_suffix("```"));
    inner.unwrap_or(text).trim().to_string()
}

fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{} …", &s[..i]),
        None => s.to_string(),
    }
}

fn language(locale: Locale) -> &'static str {
    match locale {
        Locale::En => "English",
        Locale::Ja => "Japanese",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Question;

    fn question(id: u64, at: &str, text: &str, answered: bool) -> Question {
        Question {
            id,
            asked_at: at.into(),
            text: text.into(),
            head_sha: None,
            answer: answered.then(|| "answer".into()),
            error: None,
        }
    }

    fn records() -> HashMap<PrKey, PrRecord> {
        let a = PrRecord {
            questions: vec![
                question(1, "2026-12-01T00:00:00Z", "What is a lifetime?", true),
                question(2, "2026-12-03T00:00:00Z", "Still running", false),
            ],
            ..PrRecord::default()
        };
        let b = PrRecord {
            questions: vec![question(1, "2026-12-02T00:00:00Z", "Why\nthis?", true)],
            ..PrRecord::default()
        };
        HashMap::from([
            (PrKey::new("acme", "app", 1), a),
            (PrKey::new("acme", "lib", 2), b),
        ])
    }

    #[test]
    fn new_questions_are_answered_and_after_the_mark() {
        let all = new_questions(&records(), None);
        let texts: Vec<_> = all.iter().map(|q| q.text.as_str()).collect();
        assert_eq!(texts, ["What is a lifetime?", "Why\nthis?"]);
        assert_eq!(all[0].repo, "acme/app");

        let later = new_questions(&records(), Some("2026-12-01T00:00:00Z"));
        assert_eq!(later.len(), 1);
        assert_eq!(later[0].repo, "acme/lib");
        assert!(new_questions(&records(), Some("2026-12-02T00:00:00Z")).is_empty());
    }

    #[test]
    fn new_questions_keep_the_newest() {
        let r = PrRecord {
            questions: (0..PROFILE_MAX_QUESTIONS as u64 + 5)
                .map(|i| {
                    question(
                        i,
                        &format!("2026-12-01T00:{i:02}:00Z"),
                        &i.to_string(),
                        true,
                    )
                })
                .collect(),
            ..PrRecord::default()
        };
        let qs = new_questions(&HashMap::from([(PrKey::new("a", "b", 1), r)]), None);
        assert_eq!(qs.len(), PROFILE_MAX_QUESTIONS);
        assert_eq!(qs[0].text, "5");
    }

    #[test]
    fn prompt_carries_profile_and_questions() {
        let qs = new_questions(&records(), None);
        let prompt = build_profile_prompt("## Familiar\n- Rust", &qs, Locale::Ja);
        assert!(prompt.contains("## Familiar\n- Rust"));
        assert!(prompt.contains("- [acme/app] What is a lifetime?"));
        assert!(prompt.contains("- [acme/lib] Why this?"));
        assert!(prompt.contains("in Japanese"));
        assert!(build_profile_prompt("", &qs, Locale::En).contains("(empty)"));
    }

    #[test]
    fn context_is_left_out_without_a_profile() {
        assert_eq!(reader_context("  \n"), None);
        assert_eq!(question_with_context("Why?", ""), "Why?");
        let q = question_with_context("Why?", "- Rust");
        assert!(q.starts_with("## About the reviewer"));
        assert!(q.ends_with("## Question\n\nWhy?"));
    }

    #[test]
    fn long_profiles_are_cut() {
        let long = "あ".repeat(PROFILE_MAX_CHARS + 10);
        let context = reader_context(&long).unwrap();
        assert!(context.contains(" …"));
        assert!(!context.contains(&long));
    }

    #[test]
    fn fences_are_removed() {
        assert_eq!(
            clean_profile("```markdown\n## Familiar\n```\n"),
            "## Familiar"
        );
        assert_eq!(clean_profile("```\n- a\n```"), "- a");
        assert_eq!(clean_profile(" - a "), "- a");
    }

    #[test]
    fn state_reads_an_empty_file() {
        let s: KnowledgeState = serde_json::from_str("{}").unwrap();
        assert_eq!(s, KnowledgeState::default());
    }
}
