use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// GitHub's `side` for a review comment: LEFT is the base, RIGHT is the head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub text: String,
}

impl DiffLine {
    /// The `(line, side)` a review comment on this line is posted with.
    pub fn anchor(&self) -> (u32, Side) {
        match (self.kind, self.old_line, self.new_line) {
            (LineKind::Removed, Some(old), _) => (old, Side::Left),
            (_, _, Some(new)) => (new, Side::Right),
            (_, Some(old), None) => (old, Side::Left),
            (_, None, None) => unreachable!("every parsed line has a number"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    pub old_start: u32,
    pub old_len: u32,
    pub new_start: u32,
    pub new_len: u32,
    /// The text after the second `@@`, usually the enclosing function.
    pub header: String,
    pub lines: Vec<DiffLine>,
}

/// Parses a `files[].patch` from the GitHub API. Lines before the first hunk
/// and lines that do not parse are skipped.
pub fn parse_patch(patch: &str) -> Vec<Hunk> {
    let mut hunks: Vec<Hunk> = Vec::new();
    let (mut old, mut new) = (0, 0);
    for raw in patch.lines() {
        if let Some(hunk) = parse_hunk_header(raw) {
            old = hunk.old_start;
            new = hunk.new_start;
            hunks.push(hunk);
            continue;
        }
        let Some(hunk) = hunks.last_mut() else {
            continue;
        };
        let (kind, text) = match raw.chars().next() {
            Some('+') => (LineKind::Added, &raw[1..]),
            Some('-') => (LineKind::Removed, &raw[1..]),
            Some(' ') => (LineKind::Context, &raw[1..]),
            // "\ No newline at end of file" and anything else.
            _ => continue,
        };
        let (old_line, new_line) = match kind {
            LineKind::Added => (None, Some(new)),
            LineKind::Removed => (Some(old), None),
            LineKind::Context => (Some(old), Some(new)),
        };
        if old_line.is_some() {
            old += 1;
        }
        if new_line.is_some() {
            new += 1;
        }
        hunk.lines.push(DiffLine {
            kind,
            old_line,
            new_line,
            text: text.to_string(),
        });
    }
    hunks
}

/// Whether `line` has the number `n` on `side`.
fn is_line(line: &DiffLine, (side, n): (Side, u32)) -> bool {
    number_on(line, side) == Some(n)
}

fn number_on(line: &DiffLine, side: Side) -> Option<u32> {
    match side {
        Side::Left => line.old_line,
        Side::Right => line.new_line,
    }
}

/// The first and last line on the side of `from` that `patch` shows between
/// `from` and `to`, whichever comes first. `None` when it does not show both.
pub fn lines_between(patch: &str, from: (Side, u32), to: (Side, u32)) -> Option<(u32, u32)> {
    let lines: Vec<DiffLine> = parse_patch(patch)
        .into_iter()
        .flat_map(|h| h.lines)
        .collect();
    let from_ix = lines.iter().position(|l| is_line(l, from))?;
    let to_ix = lines.iter().position(|l| is_line(l, to))?;
    let mut numbers = lines[from_ix.min(to_ix)..=from_ix.max(to_ix)]
        .iter()
        .filter_map(|l| number_on(l, from.0));
    let first = numbers.next()?;
    Some((first, numbers.next_back().unwrap_or(first)))
}

/// Whether the lines from `start` to `end` include the line `at`. A range on
/// one side holds that side's lines alone; one across the sides holds every
/// line `patch` shows between its ends.
pub fn range_includes(patch: &str, start: (Side, u32), end: (Side, u32), at: (Side, u32)) -> bool {
    let lines: Vec<DiffLine> = parse_patch(patch)
        .into_iter()
        .flat_map(|h| h.lines)
        .collect();
    let row = |line| lines.iter().position(|l| is_line(l, line));
    let Some(at) = row(at) else {
        return false;
    };
    if start.0 == end.0 {
        return number_on(&lines[at], start.0).is_some_and(|n| (start.1..=end.1).contains(&n));
    }
    let (Some(start), Some(end)) = (row(start), row(end)) else {
        return false;
    };
    (start.min(end)..=start.max(end)).contains(&at)
}

/// `patch` without changes of whitespace alone, as `git diff -w` shows it: a
/// removed and an added line that differ only in whitespace become one
/// unchanged line with the new text, and hunks left without changes are
/// dropped. Line numbers stay those of the files.
pub fn ignore_whitespace(patch: &str) -> String {
    let mut out = String::new();
    for hunk in parse_patch(patch) {
        let mut lines: Vec<(char, &str)> = Vec::new();
        let all = &hunk.lines;
        let mut i = 0;
        while i < all.len() {
            if all[i].kind == LineKind::Context {
                lines.push((' ', &all[i].text));
                i += 1;
                continue;
            }
            let start = i;
            while i < all.len() && all[i].kind != LineKind::Context {
                i += 1;
            }
            let of = |kind| -> Vec<&str> {
                all[start..i]
                    .iter()
                    .filter(|l| l.kind == kind)
                    .map(|l| l.text.as_str())
                    .collect()
            };
            let (removed, added) = (of(LineKind::Removed), of(LineKind::Added));
            let mut ids = HashMap::new();
            let (rs, as_) = (squashed(&removed, &mut ids), squashed(&added, &mut ids));
            let skip = LcsSkips::new(&rs, &as_);
            let (mut x, mut y) = (0, 0);
            let (mut gone, mut came): (Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new());
            while x < rs.len() || y < as_.len() {
                if x < rs.len() && y < as_.len() && rs[x] == as_[y] {
                    lines.extend(gone.drain(..).map(|t| ('-', t)));
                    lines.extend(came.drain(..).map(|t| ('+', t)));
                    lines.push((' ', added[y]));
                    x += 1;
                    y += 1;
                } else if y == as_.len() || (x < rs.len() && skip.removed(x, y)) {
                    gone.push(removed[x]);
                    x += 1;
                } else {
                    came.push(added[y]);
                    y += 1;
                }
            }
            lines.extend(gone.drain(..).map(|t| ('-', t)));
            lines.extend(came.drain(..).map(|t| ('+', t)));
        }
        if lines.iter().all(|(k, _)| *k == ' ') {
            continue;
        }
        let len = |skip: char| lines.iter().filter(|(k, _)| *k != skip).count();
        let header = if hunk.header.is_empty() {
            String::new()
        } else {
            format!(" {}", hunk.header)
        };
        out.push_str(&format!(
            "@@ -{},{} +{},{} @@{header}\n",
            hunk.old_start,
            len('+'),
            hunk.new_start,
            len('-')
        ));
        for (k, text) in lines {
            out.push(k);
            out.push_str(text);
            out.push('\n');
        }
    }
    out
}

/// `lines` as numbers, equal when they differ only in whitespace. `ids` holds
/// the numbers given so far.
fn squashed(lines: &[&str], ids: &mut HashMap<String, usize>) -> Vec<usize> {
    lines
        .iter()
        .map(|line| {
            let next = ids.len();
            let line = line.chars().filter(|c| !c.is_whitespace()).collect();
            *ids.entry(line).or_insert(next)
        })
        .collect()
}

/// Which side to step over where two lines differ, to walk a longest common
/// subsequence of them. Only the steps are kept, a byte for each pair of
/// lines: a file rewritten whole makes millions of pairs.
struct LcsSkips {
    /// How many lines are equal at the start of both, which need no steps.
    prefix: usize,
    width: usize,
    removed: Vec<bool>,
}

impl LcsSkips {
    fn new(removed: &[usize], added: &[usize]) -> Self {
        let prefix = removed
            .iter()
            .zip(added)
            .take_while(|(r, a)| r == a)
            .count();
        let (rs, as_) = (&removed[prefix..], &added[prefix..]);
        let width = as_.len();
        let mut skips = vec![false; rs.len() * width];
        // The lengths for the lines from `x` on, and from `x + 1` on.
        let mut row = vec![0u32; width + 1];
        let mut below = vec![0u32; width + 1];
        for x in (0..rs.len()).rev() {
            for y in (0..width).rev() {
                row[y] = if rs[x] == as_[y] {
                    below[y + 1] + 1
                } else {
                    skips[x * width + y] = below[y] >= row[y + 1];
                    below[y].max(row[y + 1])
                };
            }
            std::mem::swap(&mut row, &mut below);
        }
        Self {
            prefix,
            width,
            removed: skips,
        }
    }

    /// Whether to step over the removed line `x` rather than the added `y`.
    fn removed(&self, x: usize, y: usize) -> bool {
        self.removed[(x - self.prefix) * self.width + y - self.prefix]
    }
}

/// `@@ -a,b +c,d @@ header`; a missing length means 1.
fn parse_hunk_header(line: &str) -> Option<Hunk> {
    let rest = line.strip_prefix("@@ -")?;
    let (ranges, header) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let range = |r: &str| -> Option<(u32, u32)> {
        match r.split_once(',') {
            Some((start, len)) => Some((start.parse().ok()?, len.parse().ok()?)),
            None => Some((r.parse().ok()?, 1)),
        }
    };
    let (old_start, old_len) = range(old)?;
    let (new_start, new_len) = range(new)?;
    Some(Hunk {
        old_start,
        old_len,
        new_start,
        new_len,
        header: header.trim().to_string(),
        lines: Vec::new(),
    })
}

/// The line of the new file nearest to line `old` of the old file in
/// `patch`: the same line when it is kept, else the next new line of its
/// hunk, else the one before it, else the hunk's start. 1 when the patch
/// does not show the line.
pub fn new_line_for(patch: &str, old: u32) -> u32 {
    for hunk in parse_patch(patch) {
        let Some(at) = hunk.lines.iter().position(|l| l.old_line == Some(old)) else {
            continue;
        };
        let after = hunk.lines[at..].iter().find_map(|l| l.new_line);
        let before = hunk.lines[..at].iter().rev().find_map(|l| l.new_line);
        return after.or(before).unwrap_or(hunk.new_start).max(1);
    }
    1
}

/// The line of the new file to put at the top of a unified diff view `rows`
/// rows tall so that new lines `start..=end` of `patch` sit in its middle.
/// Every line of a hunk is a row, and the fold between two hunks is one; a
/// removed line or a fold has no new line to scroll to, so the top is the
/// first new line below the row reached. `start` itself when the patch does
/// not show it, or when the range does not fit the view.
pub fn centered_top(patch: &str, start: u32, end: u32, rows: usize) -> u32 {
    // The rows as a unified diff shows them: a new line or none.
    let mut flat: Vec<Option<u32>> = Vec::new();
    for (ix, hunk) in parse_patch(patch).into_iter().enumerate() {
        if ix > 0 {
            flat.push(None);
        }
        flat.extend(hunk.lines.iter().map(|l| l.new_line));
    }
    let Some(first) = flat.iter().position(|l| *l == Some(start)) else {
        return start;
    };
    let last = flat
        .iter()
        .position(|l| *l == Some(end.max(start)))
        .unwrap_or(first);
    let shown = last.saturating_sub(first) + 1;
    let above = rows.saturating_sub(shown) / 2;
    flat[first.saturating_sub(above)..first]
        .iter()
        .find_map(|l| *l)
        .unwrap_or(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPLACED: &str = "@@ -1,4 +1,5 @@\n a\n-old\n+new\n+more\n b\n c";

    #[test]
    fn lines_between_are_those_of_the_first_lines_side() {
        use Side::{Left, Right};
        let between = |from, to| lines_between(REPLACED, from, to);
        assert_eq!(between((Right, 1), (Right, 4)), Some((1, 4)));
        assert_eq!(between((Right, 4), (Right, 1)), Some((1, 4)));
        assert_eq!(between((Left, 2), (Right, 3)), Some((2, 2)));
        assert_eq!(between((Right, 3), (Left, 2)), Some((2, 3)));
        assert_eq!(between((Right, 9), (Right, 1)), None);
    }

    #[test]
    fn a_range_includes_the_lines_shown_in_it() {
        use Side::{Left, Right};
        let one_side = |at| range_includes(REPLACED, (Right, 1), (Right, 3), at);
        assert!(one_side((Right, 2)));
        assert!(one_side((Left, 1)), "an unchanged line is on both sides");
        assert!(
            !one_side((Left, 2)),
            "a removed line is not on the new side"
        );
        assert!(!one_side((Right, 4)));
        let across = |at| range_includes(REPLACED, (Left, 2), (Right, 3), at);
        assert!(across((Left, 2)) && across((Right, 2)) && across((Right, 3)));
        assert!(!across((Right, 1)) && !across((Right, 4)));
    }

    #[test]
    fn centered_top_puts_the_range_in_the_middle() {
        // New lines 1..=12 in one hunk, with a removed line before 7.
        let mut patch = String::from("@@ -1,12 +1,12 @@\n");
        for n in 1..=12 {
            if n == 7 {
                patch.push_str("-old\n");
            }
            patch.push_str(&format!(" line {n}\n"));
        }
        // 9 rows, 1 for the range: 4 rows above line 8 are 7, the removed
        // line, 6 and 5.
        assert_eq!(centered_top(&patch, 8, 8, 9), 5);
        // A removed line at the top goes to the new line below it.
        assert_eq!(centered_top(&patch, 8, 8, 5), 7);
        // Near the top there is nothing more above.
        assert_eq!(centered_top(&patch, 2, 2, 20), 1);
        // A range taller than the view starts at the top.
        assert_eq!(centered_top(&patch, 2, 11, 5), 2);
        // Lines the patch does not show.
        assert_eq!(centered_top(&patch, 40, 42, 9), 40);
    }

    #[test]
    fn centered_top_counts_the_fold_between_hunks() {
        let patch = "@@ -1,2 +1,2 @@\n a\n b\n@@ -20,2 +20,2 @@\n c\n d\n";
        // Above line 21: line 20, the fold, line 2.
        assert_eq!(centered_top(patch, 21, 21, 7), 2);
        // Above line 20: the fold, then line 2.
        assert_eq!(centered_top(patch, 20, 20, 3), 20);
    }

    const PATCH: &str = "@@ -10,4 +10,5 @@ fn load() {\n     let a = 1;\n-    let b = 2;\n+    let b = 3;\n+    let c = 4;\n     a + b\n }\n\\ No newline at end of file";

    #[test]
    fn parse_hunk_header() {
        let hunks = parse_patch("@@ -1 +1,2 @@\n-a\n+b\n+c");
        let h = &hunks[0];
        assert_eq!(
            (h.old_start, h.old_len, h.new_start, h.new_len),
            (1, 1, 1, 2)
        );
        assert_eq!(h.header, "");
        let h = &parse_patch(PATCH)[0];
        assert_eq!(
            (h.old_start, h.old_len, h.new_start, h.new_len),
            (10, 4, 10, 5)
        );
        assert_eq!(h.header, "fn load() {");
    }

    #[test]
    fn line_and_side() {
        let lines = &parse_patch(PATCH)[0].lines;
        let anchors: Vec<_> = lines.iter().map(DiffLine::anchor).collect();
        assert_eq!(
            anchors,
            vec![
                (10, Side::Right),
                (11, Side::Left),
                (11, Side::Right),
                (12, Side::Right),
                (13, Side::Right),
                (14, Side::Right),
            ]
        );
        assert_eq!(lines[1].text, "    let b = 2;");
        assert_eq!((lines[5].old_line, lines[5].new_line), (Some(13), Some(14)));
    }

    #[test]
    fn no_newline_marker() {
        let hunks = parse_patch(PATCH);
        assert_eq!(hunks[0].lines.len(), 6);
        assert!(
            hunks[0]
                .lines
                .iter()
                .all(|l| !l.text.contains("No newline"))
        );
    }

    #[test]
    fn malformed_lines_skipped() {
        let lines = &parse_patch("@@ -1 +1 @@\n日本\n\n+a")[0].lines;
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].anchor(), (1, Side::Right));
    }

    #[test]
    fn multiple_hunks() {
        let hunks = parse_patch("@@ -1,1 +1,1 @@\n-a\n+b\n@@ -20,1 +20,1 @@ x\n-c\n+d");
        assert_eq!(hunks.len(), 2);
        assert_eq!(hunks[1].lines[0].anchor(), (20, Side::Left));
    }

    #[test]
    fn removed_lines_map_to_the_nearest_new_line() {
        let patch = "@@ -10,4 +10,3 @@\n a\n-b\n-c\n d\n@@ -30,2 +29,1 @@\n x\n-y";
        assert_eq!(new_line_for(patch, 10), 10);
        assert_eq!(new_line_for(patch, 11), 11);
        assert_eq!(new_line_for(patch, 12), 11);
        assert_eq!(new_line_for(patch, 31), 29);
        assert_eq!(new_line_for(patch, 99), 1);
    }

    #[test]
    fn whitespace_only_changes_are_dropped() {
        let patch = "@@ -1,4 +1,5 @@ fn f\n a\n-  b\n-c\n+    b\n+C\n+new\n d";
        assert_eq!(
            ignore_whitespace(patch),
            "@@ -1,4 +1,5 @@ fn f\n a\n     b\n-c\n+C\n+new\n d\n"
        );
        let lines = &parse_patch(&ignore_whitespace(patch))[0].lines;
        assert_eq!(
            (lines[3].kind, lines[3].new_line),
            (LineKind::Added, Some(3))
        );
        assert_eq!(ignore_whitespace("@@ -1 +1 @@\n-x  = 1\n+x = 1"), "");
    }

    /// The lines of `ignore_whitespace` for one block of changes, from the
    /// textbook table of lengths.
    fn textbook(removed: &[&str], added: &[&str]) -> Vec<String> {
        let squash = |s: &&str| s.split_whitespace().collect::<String>();
        let rs: Vec<String> = removed.iter().map(squash).collect();
        let as_: Vec<String> = added.iter().map(squash).collect();
        let mut lcs = vec![vec![0usize; as_.len() + 1]; rs.len() + 1];
        for x in (0..rs.len()).rev() {
            for y in (0..as_.len()).rev() {
                lcs[x][y] = if rs[x] == as_[y] {
                    lcs[x + 1][y + 1] + 1
                } else {
                    lcs[x + 1][y].max(lcs[x][y + 1])
                };
            }
        }
        let (mut x, mut y) = (0, 0);
        let (mut out, mut came) = (Vec::new(), Vec::new());
        while x < rs.len() || y < as_.len() {
            if x < rs.len() && y < as_.len() && rs[x] == as_[y] {
                out.append(&mut came);
                out.push(format!(" {}", added[y]));
                (x, y) = (x + 1, y + 1);
            } else if y == as_.len() || (x < rs.len() && lcs[x + 1][y] >= lcs[x][y + 1]) {
                out.push(format!("-{}", removed[x]));
                x += 1;
            } else {
                came.push(format!("+{}", added[y]));
                y += 1;
            }
        }
        out.append(&mut came);
        out
    }

    #[test]
    fn whitespace_is_ignored_as_by_the_textbook_table() {
        const LINES: [&str; 6] = ["a", " a", "b", "b  ", "}", ""];
        // A linear congruential generator: the same cases each run.
        let mut seed = 7u32;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % n
        };
        for _ in 0..500 {
            let mut lines = |n: usize| -> Vec<&str> { (0..n).map(|_| LINES[next(6)]).collect() };
            let (removed, added) = (lines(9), lines(12));
            let mut patch = String::from("@@ -1,9 +1,12 @@\n");
            patch.extend(removed.iter().map(|l| format!("-{l}\n")));
            patch.extend(added.iter().map(|l| format!("+{l}\n")));
            let got = ignore_whitespace(&patch);
            let got: Vec<&str> = got.lines().skip(1).collect();
            assert_eq!(got, textbook(&removed, &added), "{patch}");
        }
    }
}
