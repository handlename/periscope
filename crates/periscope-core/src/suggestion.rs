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

#[cfg(test)]
mod tests {
    use super::*;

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
