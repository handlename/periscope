use std::fmt::Write;

use crate::pr::PrKey;
use crate::settings::Locale;

/// Total patch bytes put in the review prompt; files past it are listed by name.
pub const DIFF_LIMIT_BYTES: usize = 200 * 1024;

#[derive(Debug, Clone)]
pub struct PrMeta {
    pub key: PrKey,
    pub title: String,
    pub body: String,
    pub author: String,
    pub base_ref: String,
    pub head_sha: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommitInfo {
    pub sha: String,
    pub message: String,
    /// The author's GitHub login, or their git name when the commit's
    /// email belongs to no GitHub account.
    pub author: String,
    /// When the commit was authored, as GitHub gives it (RFC 3339).
    pub date: String,
}

impl CommitInfo {
    /// The message's first line.
    pub fn subject(&self) -> &str {
        self.message.lines().next().unwrap_or("")
    }

    /// The message after its first line, without the blank lines around it.
    pub fn body(&self) -> &str {
        self.message
            .split_once('\n')
            .map_or("", |(_, rest)| rest.trim())
    }
}

/// One entry of `GET /pulls/{n}/files`. GitHub leaves out `patch` for large or binary files.
#[derive(Debug, Clone)]
pub struct FileChange {
    pub filename: String,
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
    pub patch: Option<String>,
}

/// What GitHub says about the PR besides its diff, for the note's `ci`,
/// `review_state` and `open_threads`.
#[derive(Debug, Clone, Default)]
pub struct PrStatus {
    /// The combined check state of the head commit, such as `SUCCESS` or `FAILURE`.
    pub ci: Option<String>,
    /// GitHub's review decision, such as `APPROVED` or `CHANGES_REQUESTED`.
    pub review_state: Option<String>,
    pub open_threads: Vec<ThreadExcerpt>,
}

/// The first comment of an unresolved review thread.
#[derive(Debug, Clone)]
pub struct ThreadExcerpt {
    pub path: String,
    pub line: Option<u32>,
    pub author: String,
    pub body: String,
    pub replies: usize,
}

const THREAD_BODY_CHARS: usize = 600;

/// Builds the stdin prompt for a first-pass review. Each patch that fits in what
/// is left of `limit_bytes` is included; the rest are listed for the agent to Read.
pub fn build_review_prompt(
    user_prompt: &str,
    locale: Locale,
    pr: &PrMeta,
    status: &PrStatus,
    commits: &[CommitInfo],
    files: &[FileChange],
    limit_bytes: usize,
) -> String {
    let mut out = String::new();
    if !user_prompt.trim().is_empty() {
        let _ = writeln!(out, "{}\n", user_prompt.trim());
    }
    let _ = writeln!(
        out,
        "Write a first-pass review note for pull request {} that matches the JSON Schema you were given.\n\
         The working directory is a checkout of the PR head ({}). Read files there for context.\n\
         Write every prose field of the note in {}. Keep code, identifiers and paths as they are.\n\
         summary, key_changes, focus, review point details and open thread summaries are rendered as GitHub-flavored Markdown.\n\
         Break lines in them with real line breaks, never with the two characters `\\n`.\n",
        pr.key,
        pr.head_sha,
        language(locale)
    );
    let _ = writeln!(out, "# {}\n", pr.title);
    let _ = writeln!(out, "Author: {}", pr.author);
    let _ = writeln!(out, "Base: {}\n", pr.base_ref);
    if !pr.body.trim().is_empty() {
        let _ = writeln!(out, "## Description\n\n{}\n", pr.body.trim());
    }

    let _ = writeln!(
        out,
        "## Status\n\nCI: {}\nReview state: {}\n\nFill `ci` and `review_state` from these, and summarize each unresolved thread below in `open_threads`.\n",
        status.ci.as_deref().unwrap_or("no checks"),
        status.review_state.as_deref().unwrap_or("no review yet")
    );
    if status.open_threads.is_empty() {
        let _ = writeln!(out, "There are no unresolved review threads.\n");
    } else {
        let _ = writeln!(out, "Unresolved review threads:\n");
        for t in &status.open_threads {
            let location = match t.line {
                Some(line) => format!("{}:{line}", t.path),
                None => t.path.clone(),
            };
            let body: String = t.body.chars().take(THREAD_BODY_CHARS).collect();
            let more = if t.body.chars().count() > THREAD_BODY_CHARS {
                " …"
            } else {
                ""
            };
            let _ = writeln!(
                out,
                "- {location} by {} ({} replies): {}{more}",
                t.author,
                t.replies,
                body.replace('\n', " ")
            );
        }
        out.push('\n');
    }

    if !commits.is_empty() {
        let _ = writeln!(out, "## Commits\n");
        for c in commits {
            let short = c.sha.get(..7).unwrap_or(&c.sha);
            let subject = c.message.lines().next().unwrap_or("");
            let _ = writeln!(out, "- {short} {subject}");
        }
        out.push('\n');
    }

    let mut budget = limit_bytes;
    let mut omitted: Vec<&FileChange> = Vec::new();
    let _ = writeln!(out, "## Diff\n");
    for f in files {
        match &f.patch {
            Some(patch) if patch.len() <= budget => {
                budget -= patch.len();
                let fence = "`".repeat(longest_backtick_run(patch).max(2) + 1);
                let _ = writeln!(
                    out,
                    "### {} ({}, +{} -{})\n\n{fence}diff\n{}\n{fence}\n",
                    f.filename, f.status, f.additions, f.deletions, patch
                );
            }
            _ => omitted.push(f),
        }
    }
    if !omitted.is_empty() {
        let _ = writeln!(
            out,
            "## Files without a diff here\n\nThese diffs were too large or not available. Use Read on the files you need.\n"
        );
        for f in omitted {
            let _ = writeln!(
                out,
                "- {} ({}, +{} -{})",
                f.filename, f.status, f.additions, f.deletions
            );
        }
    }
    out
}

fn language(locale: Locale) -> &'static str {
    match locale {
        Locale::En => "English",
        Locale::Ja => "Japanese",
    }
}

fn longest_backtick_run(s: &str) -> usize {
    s.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta() -> PrMeta {
        PrMeta {
            key: PrKey::new("acme", "app", 7),
            title: "Cache the config".into(),
            body: "Reads the file once.".into(),
            author: "dev".into(),
            base_ref: "main".into(),
            head_sha: "0123456789abcdef".into(),
        }
    }

    fn file(name: &str, patch: Option<&str>) -> FileChange {
        FileChange {
            filename: name.into(),
            status: "modified".into(),
            additions: 1,
            deletions: 1,
            patch: patch.map(str::to_string),
        }
    }

    #[test]
    fn truncates_over_limit_with_file_list() {
        let big = "+x\n".repeat(50);
        let files = vec![
            file("src/a.rs", Some("+a")),
            file("Cargo.lock", Some(&big)),
            file("src/b.rs", Some("+b")),
        ];
        let p = build_review_prompt(
            "",
            Locale::En,
            &meta(),
            &PrStatus::default(),
            &[],
            &files,
            10,
        );
        assert!(p.contains("```diff\n+a\n```"));
        assert!(p.contains("```diff\n+b\n```"));
        assert!(!p.contains(&big));
        let listed = p.split("## Files without a diff here").nth(1).unwrap();
        assert!(listed.contains("- Cargo.lock (modified, +1 -1)"));
        assert!(!listed.contains("src/a.rs"));
    }

    #[test]
    fn missing_patch_listed() {
        let files = vec![file("logo.png", None)];
        let p = build_review_prompt(
            "Be brief.",
            Locale::En,
            &meta(),
            &PrStatus::default(),
            &[],
            &files,
            DIFF_LIMIT_BYTES,
        );
        assert!(p.starts_with("Be brief."));
        assert!(p.contains("Use Read"));
        assert!(p.contains("- logo.png"));
    }

    #[test]
    fn fence_outlasts_backticks_in_patch() {
        let files = vec![file("README.md", Some("+```rust\n+fn main() {}\n+```"))];
        let p = build_review_prompt(
            "",
            Locale::En,
            &meta(),
            &PrStatus::default(),
            &[],
            &files,
            DIFF_LIMIT_BYTES,
        );
        assert!(p.contains("````diff\n+```rust"));
        assert!(p.contains("+```\n````\n"));
    }

    #[test]
    fn includes_meta_and_commits() {
        let commits = vec![CommitInfo {
            sha: "abcdef0123".into(),
            message: "Add cache\n\nLonger text".into(),
            ..Default::default()
        }];
        let p = build_review_prompt(
            "",
            Locale::En,
            &meta(),
            &PrStatus::default(),
            &commits,
            &[],
            DIFF_LIMIT_BYTES,
        );
        assert!(p.contains("acme/app#7"));
        assert!(p.contains("# Cache the config"));
        assert!(p.contains("- abcdef0 Add cache\n"));
        assert!(!p.contains("Longer text"));
        assert!(!p.contains("Files without a diff here"));
    }

    #[test]
    fn note_language_follows_locale() {
        let en = build_review_prompt(
            "",
            Locale::En,
            &meta(),
            &PrStatus::default(),
            &[],
            &[],
            DIFF_LIMIT_BYTES,
        );
        let ja = build_review_prompt(
            "",
            Locale::Ja,
            &meta(),
            &PrStatus::default(),
            &[],
            &[],
            DIFF_LIMIT_BYTES,
        );
        assert!(en.contains("note in English."));
        assert!(ja.contains("note in Japanese."));
    }

    #[test]
    fn status_and_open_threads() {
        let empty = build_review_prompt(
            "",
            Locale::En,
            &meta(),
            &PrStatus::default(),
            &[],
            &[],
            DIFF_LIMIT_BYTES,
        );
        assert!(empty.contains("CI: no checks\nReview state: no review yet"));
        assert!(empty.contains("There are no unresolved review threads."));

        let status = PrStatus {
            ci: Some("FAILURE".into()),
            review_state: Some("CHANGES_REQUESTED".into()),
            open_threads: vec![ThreadExcerpt {
                path: "src/a.rs".into(),
                line: Some(12),
                author: "rev".into(),
                body: format!("Why a mutex?\n{}", "x".repeat(700)),
                replies: 2,
            }],
        };
        let p = build_review_prompt("", Locale::En, &meta(), &status, &[], &[], DIFF_LIMIT_BYTES);
        assert!(p.contains("CI: FAILURE\nReview state: CHANGES_REQUESTED"));
        assert!(p.contains("- src/a.rs:12 by rev (2 replies): Why a mutex? xxx"));
        assert!(p.contains("x …\n"));
        assert!(!p.contains(&"x".repeat(700)));
    }
}
