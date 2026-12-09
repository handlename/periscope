//! Finding text in a pane, ignoring case.

use std::ops::Range;

use crate::diff::{LineKind, parse_patch};

/// The byte ranges of `text` where `query` occurs, ignoring case, without
/// overlaps. None for an empty query.
pub fn find_all(text: &str, query: &str) -> Vec<Range<usize>> {
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    // Each lowercased char with the byte range of the char it came from.
    let hay: Vec<(char, Range<usize>)> = text
        .char_indices()
        .flat_map(|(i, c)| {
            let range = i..i + c.len_utf8();
            c.to_lowercase().map(move |l| (l, range.clone()))
        })
        .collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()]
            .iter()
            .zip(&needle)
            .all(|((h, _), n)| h == n)
        {
            out.push(hay[i].1.start..hay[i + needle.len() - 1].1.end);
            i += needle.len();
        } else {
            i += 1;
        }
    }
    out
}

/// A match in a diff: the file, whether the line is of the old file, the
/// line's number, and the byte range in the line's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffMatch {
    pub path: String,
    pub old: bool,
    pub line: u32,
    pub span: Range<usize>,
}

/// The matches of `query` in the patches of `files` (path and patch), in the
/// order the diff shows them.
pub fn find_in_diff<'a>(
    files: impl IntoIterator<Item = (&'a str, &'a str)>,
    query: &str,
) -> Vec<DiffMatch> {
    let mut out = Vec::new();
    for (path, patch) in files {
        for hunk in parse_patch(patch) {
            for line in &hunk.lines {
                let (old, number) = match (line.kind, line.old_line, line.new_line) {
                    (LineKind::Removed, Some(n), _) => (true, n),
                    (_, _, Some(n)) => (false, n),
                    _ => continue,
                };
                out.extend(
                    find_all(&line.text, query)
                        .into_iter()
                        .map(|span| DiffMatch {
                            path: path.to_string(),
                            old,
                            line: number,
                            span,
                        }),
                );
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_ignore_case_and_keep_byte_offsets() {
        assert_eq!(find_all("Foo foo FOO", "foo"), vec![0..3, 4..7, 8..11]);
        assert_eq!(find_all("aaaa", "aa"), vec![0..2, 2..4]);
        assert_eq!(find_all("日本語のÄpfel", "äp"), vec![12..15]);
        assert_eq!(find_all("anything", ""), Vec::<Range<usize>>::new());
        assert_eq!(
            find_all("short", "longer than it"),
            Vec::<Range<usize>>::new()
        );
    }

    #[test]
    fn diff_matches_name_their_side_and_line() {
        let patch = "@@ -10,2 +10,2 @@\n keep Foo\n-old foo\n+new FOO";
        let found = find_in_diff([("src/a.rs", patch)], "foo");
        let at: Vec<_> = found
            .iter()
            .map(|m| (m.old, m.line, m.span.clone()))
            .collect();
        assert_eq!(
            at,
            vec![(false, 10, 5..8), (true, 11, 4..7), (false, 11, 4..7)]
        );
        assert!(found.iter().all(|m| m.path == "src/a.rs"));
    }
}
