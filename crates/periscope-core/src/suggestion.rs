//! GitHub's ` ```suggestion ` blocks: the text a review comment proposes
//! for the lines it is on.

use crate::diff::{DiffLine, LineKind, parse_patch};

/// The lines of the new file from `start` to `end` in `patch`.
pub fn lines_on(patch: &str, start: u32, end: u32) -> Vec<DiffLine> {
    parse_patch(patch)
        .into_iter()
        .flat_map(|h| h.lines)
        .filter(|l| l.new_line.is_some_and(|n| (start..=end).contains(&n)))
        .collect()
}

/// `original`'s lines of the new file taken out and `suggested` put in
/// their place, numbered as GitHub shows a suggested change.
pub fn change(original: &[DiffLine], suggested: &str) -> Vec<DiffLine> {
    let original: Vec<&DiffLine> = original.iter().filter(|l| l.new_line.is_some()).collect();
    let first = original.first().and_then(|l| l.new_line);
    let removed = original.iter().map(|l| DiffLine {
        kind: LineKind::Removed,
        old_line: l.new_line,
        new_line: None,
        text: l.text.clone(),
    });
    let added = suggested.lines().enumerate().map(|(i, text)| DiffLine {
        kind: LineKind::Added,
        old_line: None,
        new_line: first.map(|n| n + i as u32),
        text: text.to_string(),
    });
    removed.chain(added).collect()
}

/// The code a suggestion on `lines` starts from: their text in the new file.
/// None unless all `count` lines commented on are there, since the ones
/// missing from it would be deleted when the suggestion is applied.
pub fn code(lines: &[DiffLine], count: usize) -> Option<String> {
    let code: Vec<&str> = lines
        .iter()
        .filter(|l| l.new_line.is_some())
        .map(|l| l.text.as_str())
        .collect();
    (count > 0 && code.len() == count).then(|| code.join("\n"))
}

/// What to insert at byte `at` of the comment `text` to suggest a change to
/// `code`: a suggestion block on lines of its own, and where in it the
/// cursor goes, the end of the code. The fence is longer than any in `code`.
pub fn insertion(text: &str, at: usize, code: &str) -> (String, usize) {
    let (before, after) = text.split_at(at);
    let ticks = code
        .lines()
        .map(|l| l.trim_start())
        .map(|l| l.len() - l.trim_start_matches('`').len())
        .max()
        .unwrap_or(0);
    let fence = "`".repeat(3.max(ticks + 1));
    let start = if before.is_empty() || before.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let end = if after.starts_with('\n') { "" } else { "\n" };
    let head = format!("{start}{fence}suggestion\n{code}");
    let cursor = head.len();
    (format!("{head}\n{fence}{end}"), cursor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggestion_starts_from_all_the_commented_lines() {
        let patch = "@@ -1,3 +1,4 @@\n a\n-b\n+B\n+\n d";
        assert_eq!(code(&lines_on(patch, 2, 3), 2).as_deref(), Some("B\n"));
        assert_eq!(code(&lines_on(patch, 4, 5), 2), None, "line 5 is unknown");
        assert_eq!(code(&[], 0), None);
        let removed = &parse_patch(patch)[0].lines[1..2];
        assert_eq!(code(removed, 1), None, "a deleted line");
    }

    #[test]
    fn a_suggestion_block_goes_on_its_own_lines() {
        let insert = |text: &str, at: usize, code: &str| {
            let (block, cursor) = insertion(text, at, code);
            format!(
                "{}{}|{}{}",
                &text[..at],
                &block[..cursor],
                &block[cursor..],
                &text[at..]
            )
        };
        assert_eq!(insert("", 0, "  a"), "```suggestion\n  a|\n```\n");
        assert_eq!(insert("Hi", 2, "a"), "Hi\n```suggestion\na|\n```\n");
        assert_eq!(
            insert("Hi\n\nyou", 3, "a"),
            "Hi\n```suggestion\na|\n```\nyou"
        );
        assert_eq!(
            insert("", 0, "```rust\nx\n```"),
            "````suggestion\n```rust\nx\n```|\n````\n"
        );
    }

    #[test]
    fn the_commented_lines_give_way_to_the_suggestion() {
        let patch = "@@ -1,3 +1,4 @@\n a\n-b\n+B\n+C\n d";
        let original = lines_on(patch, 2, 3);
        let texts = |ls: &[DiffLine]| {
            ls.iter()
                .map(|l| (l.kind, l.old_line, l.new_line, l.text.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            texts(&change(&original, "X\nY\nZ")),
            [
                (LineKind::Removed, Some(2), None, "B".to_string()),
                (LineKind::Removed, Some(3), None, "C".into()),
                (LineKind::Added, None, Some(2), "X".into()),
                (LineKind::Added, None, Some(3), "Y".into()),
                (LineKind::Added, None, Some(4), "Z".into()),
            ]
        );
        assert_eq!(texts(&change(&original, "")).len(), 2, "a deletion");
    }
}
