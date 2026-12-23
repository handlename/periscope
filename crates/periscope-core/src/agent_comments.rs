//! Draft comments the agent writes on lines of the diff when a question asks
//! for them. The agent has no tool to reach periscope (ADR 7), so it puts them
//! in its answer as a fenced JSON block, which periscope takes out, checks
//! against the PR's diff and adds as draft comments for the user to review.

use serde::Deserialize;

use crate::diff::{Side, parse_patch};
use crate::prompt::FileChange;

/// The info string of the fenced block the comments come in.
pub const FENCE: &str = "periscope-comments";

/// Added after every question, so a session from before this feature knows
/// the format too.
pub fn instructions() -> String {
    format!(
        "## Draft comments\n\n\
         Only if the reviewer asks you to comment on the diff (for example \"add a comment on this line\" or \"leave these points as review comments\"), \
         end your answer with one fenced code block whose info string is `{FENCE}`, holding a JSON array of comments:\n\n\
         ```{FENCE}\n\
         [{{\"path\": \"src/lib.rs\", \"line\": 42, \"body\": \"Comment text in Markdown\"}}]\n\
         ```\n\n\
         - `path` is the file's path in the repository; `line` is a line number of the new file that appears in the PR's diff (an added or unchanged line of a hunk).\n\
         - For a removed line, add `\"side\": \"LEFT\"` and give its line number in the old file.\n\
         - For several lines, add `\"start_line\"` (the first line, in the same hunk); `line` is the last.\n\
         - Write each `body` to the PR's author, in the language of the question, as the reviewer would post it.\n\
         - periscope adds the comments to the diff as drafts; the reviewer edits and sends them. Do not say you posted them.\n\
         - Without such a request, add no block.\n"
    )
}

/// The question as the agent gets it: the question, then [`instructions`],
/// [`crate::code_links::ANSWER_INSTRUCTIONS`] and
/// [`crate::mermaid::ANSWER_INSTRUCTIONS`].
pub fn question_with_instructions(question: &str) -> String {
    format!(
        "{question}\n\n{}\n{}\n{}",
        instructions(),
        crate::code_links::ANSWER_INSTRUCTIONS,
        crate::mermaid::ANSWER_INSTRUCTIONS
    )
}

/// One comment as the agent wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SuggestedComment {
    pub path: String,
    pub line: u32,
    #[serde(default)]
    pub start_line: Option<u32>,
    #[serde(default = "right")]
    pub side: Side,
    #[serde(default)]
    pub start_side: Option<Side>,
    pub body: String,
}

fn right() -> Side {
    Side::Right
}

/// What came of the block in an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Extracted {
    /// No block: the answer is as the agent wrote it.
    None,
    /// The answer without the block, and the comments in it.
    Comments {
        answer: String,
        comments: Vec<SuggestedComment>,
    },
    /// The block is not a JSON array of comments. The answer keeps it.
    Invalid(String),
}

/// Takes the last `periscope-comments` block out of `markdown`.
pub fn extract(markdown: &str) -> Extracted {
    let Some((before, json, after)) = find_block(markdown, FENCE) else {
        return Extracted::None;
    };
    match serde_json::from_str::<Vec<SuggestedComment>>(json) {
        Ok(comments) => {
            let answer = format!("{}\n\n{}", before.trim_end(), after.trim_start())
                .trim()
                .to_string();
            Extracted::Comments { answer, comments }
        }
        Err(e) => Extracted::Invalid(e.to_string()),
    }
}

/// `(before, body, after)` of the last block whose opening fence is
/// ```` ```{fence} ````, at any fence length of three or more.
pub(crate) fn find_block<'a>(
    markdown: &'a str,
    fence: &str,
) -> Option<(&'a str, &'a str, &'a str)> {
    let mut found = None;
    let mut offset = 0;
    let mut open: Option<(usize, usize, usize)> = None; // (start, body start, fence length)
    for line in markdown.split_inclusive('\n') {
        let trimmed = line.trim();
        let ticks = trimmed.chars().take_while(|&c| c == '`').count();
        match open {
            None if ticks >= 3 && trimmed[ticks..].trim() == fence => {
                open = Some((offset, offset + line.len(), ticks));
            }
            Some((start, body, len)) if ticks >= len && trimmed.len() == ticks => {
                found = Some((start, body, offset, offset + line.len()));
                open = None;
            }
            _ => {}
        }
        offset += line.len();
    }
    let (start, body, end_body, end) = found?;
    Some((
        &markdown[..start],
        &markdown[body..end_body],
        &markdown[end..],
    ))
}

/// Why a comment could not be put on the diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unplaced {
    EmptyBody,
    /// The file is not in the PR's diff, or GitHub shows no patch for it.
    FileNotInDiff,
    LineNotInDiff,
    /// The first and last lines are not in one hunk, or are in the wrong order.
    RangeNotInOneHunk,
}

/// A comment on lines the diff shows, ready to become a draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub path: String,
    pub line: u32,
    pub side: Side,
    /// The first line of a comment on several lines.
    pub start: Option<(Side, u32)>,
    pub body: String,
}

/// Checks `comment` against the PR's `files`, as GitHub would refuse a
/// review comment on a line outside the diff.
pub fn place(comment: &SuggestedComment, files: &[FileChange]) -> Result<Placed, Unplaced> {
    if comment.body.trim().is_empty() {
        return Err(Unplaced::EmptyBody);
    }
    let patch = files
        .iter()
        .find(|f| f.filename == comment.path)
        .and_then(|f| f.patch.as_deref())
        .ok_or(Unplaced::FileNotInDiff)?;
    let hunks = parse_patch(patch);
    // The index in its hunk of each line, by hunk.
    let find = |side: Side, line: u32| {
        hunks.iter().enumerate().find_map(|(h, hunk)| {
            hunk.lines
                .iter()
                .position(|l| match side {
                    Side::Right => l.new_line == Some(line),
                    Side::Left => l.old_line == Some(line),
                })
                .map(|i| (h, i))
        })
    };
    let end = find(comment.side, comment.line).ok_or(Unplaced::LineNotInDiff)?;
    let start_side = comment.start_side.unwrap_or(comment.side);
    let start = match comment.start_line {
        Some(first) if (start_side, first) != (comment.side, comment.line) => {
            let start = find(start_side, first).ok_or(Unplaced::LineNotInDiff)?;
            if start.0 != end.0 || start.1 > end.1 {
                return Err(Unplaced::RangeNotInOneHunk);
            }
            Some((start_side, first))
        }
        _ => None,
    };
    Ok(Placed {
        path: comment.path.clone(),
        line: comment.line,
        side: comment.side,
        start,
        body: comment.body.trim().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, patch: &str) -> FileChange {
        FileChange {
            filename: name.into(),
            status: "modified".into(),
            additions: 0,
            deletions: 0,
            patch: Some(patch.into()),
        }
    }

    const PATCH: &str = "@@ -1,3 +1,4 @@\n a\n-b\n+B\n+C\n d\n@@ -10,2 +11,2 @@\n x\n-y\n+Y";

    fn comment(line: u32) -> SuggestedComment {
        SuggestedComment {
            path: "src/a.rs".into(),
            line,
            start_line: None,
            side: Side::Right,
            start_side: None,
            body: "Why?".into(),
        }
    }

    #[test]
    fn instructions_follow_the_question() {
        let q = question_with_instructions("Comment on line 3");
        assert!(q.starts_with("Comment on line 3\n\n## Draft comments"));
        assert!(q.contains("```periscope-comments"));
        assert!(q.contains(crate::code_links::ANSWER_INSTRUCTIONS));
        assert!(q.ends_with(crate::mermaid::ANSWER_INSTRUCTIONS));
    }

    #[test]
    fn an_answer_without_a_block_is_left_alone() {
        assert_eq!(
            extract("Just **text**\n```rust\nfn a() {}\n```"),
            Extracted::None
        );
    }

    #[test]
    fn the_block_is_taken_out_of_the_answer() {
        let md = "Added two comments.\n\n```periscope-comments\n[{\"path\":\"src/a.rs\",\"line\":3,\"body\":\"Why?\"},\n {\"path\":\"src/a.rs\",\"line\":2,\"side\":\"LEFT\",\"body\":\"Gone\"}]\n```\n\nDone.";
        let Extracted::Comments { answer, comments } = extract(md) else {
            panic!("{:?}", extract(md));
        };
        assert_eq!(answer, "Added two comments.\n\nDone.");
        assert_eq!(comments.len(), 2);
        assert_eq!(comments[0], comment(3));
        assert_eq!(comments[1].side, Side::Left);
    }

    #[test]
    fn a_longer_fence_and_a_block_at_the_end() {
        let md = "Here.\n````periscope-comments\n[]\n````";
        assert_eq!(
            extract(md),
            Extracted::Comments {
                answer: "Here.".into(),
                comments: vec![]
            }
        );
    }

    #[test]
    fn a_broken_block_stays_in_the_answer() {
        assert!(matches!(
            extract("x\n```periscope-comments\n[{\"path\": 1}]\n```"),
            Extracted::Invalid(_)
        ));
        // Never closed: not a block.
        assert_eq!(extract("```periscope-comments\n[]"), Extracted::None);
    }

    #[test]
    fn comments_go_only_on_lines_in_the_diff() {
        let files = [file("src/a.rs", PATCH)];
        let placed = place(&comment(3), &files).unwrap();
        assert_eq!(
            (placed.line, placed.side, placed.start),
            (3, Side::Right, None)
        );
        // An unchanged line, and a removed one on the left.
        assert!(place(&comment(1), &files).is_ok());
        let removed = SuggestedComment {
            side: Side::Left,
            line: 2,
            ..comment(0)
        };
        assert!(place(&removed, &files).is_ok());
        // Between the hunks, past the end, another file, an empty body.
        assert_eq!(place(&comment(7), &files), Err(Unplaced::LineNotInDiff));
        assert_eq!(place(&comment(40), &files), Err(Unplaced::LineNotInDiff));
        let other = SuggestedComment {
            path: "b.rs".into(),
            ..comment(3)
        };
        assert_eq!(place(&other, &files), Err(Unplaced::FileNotInDiff));
        let empty = SuggestedComment {
            body: "  ".into(),
            ..comment(3)
        };
        assert_eq!(place(&empty, &files), Err(Unplaced::EmptyBody));
    }

    #[test]
    fn a_range_stays_in_one_hunk() {
        let files = [file("src/a.rs", PATCH)];
        let range = |start, line| SuggestedComment {
            start_line: Some(start),
            ..comment(line)
        };
        let placed = place(&range(2, 4), &files).unwrap();
        assert_eq!(placed.start, Some((Side::Right, 2)));
        assert_eq!(place(&range(3, 3), &files).unwrap().start, None);
        assert_eq!(
            place(&range(4, 2), &files),
            Err(Unplaced::RangeNotInOneHunk)
        );
        assert_eq!(
            place(&range(4, 12), &files),
            Err(Unplaced::RangeNotInOneHunk)
        );
        let mixed = SuggestedComment {
            start_side: Some(Side::Left),
            ..range(2, 3)
        };
        assert_eq!(place(&mixed, &files).unwrap().start, Some((Side::Left, 2)));
    }
}
