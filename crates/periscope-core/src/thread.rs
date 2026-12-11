use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::diff::Side;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewComment {
    pub id: u64,
    pub in_reply_to_id: Option<u64>,
    pub path: String,
    /// None when the comment is on a line the current diff no longer has.
    pub line: Option<u32>,
    /// The first line of a comment on a range of lines.
    #[serde(default)]
    pub start_line: Option<u32>,
    pub side: Option<Side>,
    pub author: String,
    pub body: String,
    pub created_at: String,
    /// The hunk the comment was written on, ending at its (last) line.
    #[serde(default)]
    pub diff_hunk: String,
    /// How many lines the comment is on: 1, or more for a range.
    #[serde(default = "one")]
    pub line_count: u32,
    /// Whether the comment is on the whole file rather than on lines.
    #[serde(default)]
    pub on_file: bool,
}

fn one() -> u32 {
    1
}

impl ReviewComment {
    /// The lines the comment is on, from the end of its hunk: as many lines
    /// of its side as it covers, with the other side's lines among them.
    pub fn code(&self) -> Vec<crate::diff::DiffLine> {
        let Some(hunk) = crate::diff::parse_patch(&self.diff_hunk).pop() else {
            return Vec::new();
        };
        let left = self.side == Some(Side::Left);
        let want = self.line_count.max(1);
        let (mut seen, mut lines) = (0, Vec::new());
        for l in hunk.lines.into_iter().rev() {
            if seen == want {
                break;
            }
            if if left {
                l.old_line.is_some()
            } else {
                l.new_line.is_some()
            } {
                seen += 1;
            }
            lines.push(l);
        }
        lines.reverse();
        lines
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentThread {
    pub root: ReviewComment,
    pub replies: Vec<ReviewComment>,
}

/// Groups review comments by `in_reply_to_id`, keeping the input order.
/// A reply whose root is missing starts its own thread.
pub fn build_threads(comments: &[ReviewComment]) -> Vec<CommentThread> {
    let parent: HashMap<u64, Option<u64>> =
        comments.iter().map(|c| (c.id, c.in_reply_to_id)).collect();
    let root_of = |mut id: u64| {
        for _ in 0..comments.len() {
            match parent.get(&id) {
                Some(Some(p)) if parent.contains_key(p) => id = *p,
                _ => break,
            }
        }
        id
    };

    let mut threads: Vec<CommentThread> = Vec::new();
    let mut index: HashMap<u64, usize> = HashMap::new();
    for c in comments.iter().filter(|c| root_of(c.id) == c.id) {
        index.insert(c.id, threads.len());
        threads.push(CommentThread {
            root: c.clone(),
            replies: Vec::new(),
        });
    }
    for c in comments.iter().filter(|c| root_of(c.id) != c.id) {
        threads[index[&root_of(c.id)]].replies.push(c.clone());
    }
    threads
}

/// The body of an issue comment that answers `body` by `author`, since the
/// conversation tab has no reply API.
pub fn quote_reply(author: &str, body: &str, reply: &str) -> String {
    let quoted: Vec<String> = body.lines().map(|l| format!("> {l}")).collect();
    format!("@{author} wrote:\n\n{}\n\n{reply}", quoted.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comment(id: u64, reply_to: Option<u64>) -> ReviewComment {
        ReviewComment {
            id,
            in_reply_to_id: reply_to,
            path: "src/lib.rs".into(),
            line: Some(3),
            start_line: None,
            side: Some(Side::Right),
            author: "dev".into(),
            body: format!("comment {id}"),
            created_at: format!("2026-12-08T00:00:{id:02}Z"),
            diff_hunk: String::new(),
            line_count: 1,
            on_file: false,
        }
    }

    #[test]
    fn the_code_is_the_commented_lines() {
        let mut c = comment(1, None);
        c.diff_hunk = "@@ -1,5 +1,6 @@\n a\n b\n-c\n+C\n+D\n d\n e".into();
        let text = |c: &ReviewComment| c.code().iter().map(|l| l.text.clone()).collect::<Vec<_>>();
        assert_eq!(text(&c), ["e"], "only the commented line");
        assert_eq!(c.code()[0].new_line, Some(6));
        c.line_count = 4;
        assert_eq!(text(&c), ["C", "D", "d", "e"]);
        c.line_count = 5;
        assert_eq!(
            text(&c),
            ["b", "c", "C", "D", "d", "e"],
            "removed lines in the range too"
        );
        c.diff_hunk = "@@ -1,2 +1,1 @@\n a\n-b".into();
        c.side = Some(Side::Left);
        c.line_count = 1;
        assert_eq!(text(&c), ["b"]);
        c.diff_hunk.clear();
        assert!(c.code().is_empty());
    }

    #[test]
    fn quote_reply_quotes_every_line() {
        assert_eq!(
            quote_reply("dev", "one\ntwo", "Agreed."),
            "@dev wrote:\n\n> one\n> two\n\nAgreed."
        );
    }

    #[test]
    fn group_by_in_reply_to() {
        let comments = vec![
            comment(1, None),
            comment(2, None),
            comment(3, Some(1)),
            comment(4, Some(3)),
            comment(5, Some(2)),
            comment(6, Some(99)),
        ];
        let threads = build_threads(&comments);
        let shape: Vec<(u64, Vec<u64>)> = threads
            .iter()
            .map(|t| (t.root.id, t.replies.iter().map(|r| r.id).collect()))
            .collect();
        assert_eq!(shape, vec![(1, vec![3, 4]), (2, vec![5]), (6, vec![])]);
    }
}
