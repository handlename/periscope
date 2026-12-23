//! Code locations in Markdown made into links to the diff.

use crate::note::{PointTarget, parse_location};

/// The URL scheme of links [`link_locations`] makes.
pub const SCHEME: &str = "periscope-diff:";

/// Added after every question, so the agent writes code locations the way
/// [`link_locations`] finds them.
pub const ANSWER_INSTRUCTIONS: &str = "## Code locations\n\n\
periscope links the code locations in your answer to the PR's diff, but only when the path is complete:\n\n\
- Write each location as inline code holding the file's full path from the repository root and a line number of the new file, such as `src/config/load.rs:42`, or `src/config/load.rs:42-50` for several lines.\n\
- Write the full path every time. Never shorten it to the file name (`load.rs:42`), even when you have already named the file or its directory.\n\
- When you point to a file as a whole, give the line where its relevant part starts.\n\
- Put one location in each inline code, and do not make it a link yourself.\n";

/// `markdown` with each code location of a file `in_diff` shows (`path:12`,
/// `path:10-20`, `path:L10-L20`, `path#L7`, bare or as inline code) made a
/// link to [`SCHEME`] and the location. Fenced code blocks and existing
/// links are left alone.
pub fn link_locations(markdown: &str, in_diff: impl Fn(&str) -> bool) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut fenced = false;
    for line in markdown.split_inclusive('\n') {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            out.push_str(line);
            continue;
        }
        if fenced || line.contains("](") {
            out.push_str(line);
            continue;
        }
        let mut rest = line;
        while let Some(open) = rest.find('`') {
            link_words(&rest[..open], &in_diff, &mut out);
            let after = &rest[open + 1..];
            let Some(close) = after.find('`') else {
                rest = &rest[open..];
                break;
            };
            let code = &after[..close];
            match target(code, &in_diff) {
                Some(t) => out.push_str(&format!("[`{code}`]({})", url(&t))),
                None => out.push_str(&format!("`{code}`")),
            }
            rest = &after[close + 1..];
        }
        link_words(rest, &in_diff, &mut out);
    }
    out
}

/// Where a link made by [`link_locations`] points.
pub fn parse_link(url: &str) -> Option<PointTarget> {
    parse_location(url.strip_prefix(SCHEME)?)
}

fn url(t: &PointTarget) -> String {
    format!("{SCHEME}{}:{}-{}", t.path, t.start, t.end)
}

fn target(text: &str, in_diff: &impl Fn(&str) -> bool) -> Option<PointTarget> {
    if text.contains(char::is_whitespace) {
        return None;
    }
    parse_location(text).filter(|t| in_diff(&t.path))
}

fn link_words(text: &str, in_diff: &impl Fn(&str) -> bool, out: &mut String) {
    let mut rest = text;
    while !rest.is_empty() {
        let start = rest
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(rest.len());
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let word = &rest[..end];
        let core = word
            .trim_start_matches(['(', '[', '<', '"', '\''])
            .trim_end_matches([')', ']', '>', '"', '\'', '.', ',', ';', ':', '!', '?']);
        match target(core, in_diff) {
            Some(t) if !core.is_empty() => {
                let at = word.find(core).unwrap_or(0);
                out.push_str(&word[..at]);
                out.push_str(&format!("[{core}]({})", url(&t)));
                out.push_str(&word[at + core.len()..]);
            }
            _ => out.push_str(word),
        }
        rest = &rest[end..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(text: &str) -> String {
        link_locations(text, |p| p == "src/lib.rs" || p == "src/a b.rs")
    }

    #[test]
    fn locations_in_the_diff_become_links() {
        assert_eq!(
            link("See src/lib.rs:12, and `src/lib.rs:L3-L5`."),
            "See [src/lib.rs:12](periscope-diff:src/lib.rs:12-12), and [`src/lib.rs:L3-L5`](periscope-diff:src/lib.rs:3-5)."
        );
        assert_eq!(
            link("(src/lib.rs#L7)"),
            "(src/lib.rs#L7)".replace(
                "src/lib.rs#L7",
                "[src/lib.rs#L7](periscope-diff:src/lib.rs:7-7)"
            )
        );
        assert_eq!(
            parse_link("periscope-diff:src/lib.rs:3-5").map(|t| (t.start, t.end)),
            Some((3, 5))
        );
    }

    #[test]
    fn the_instructed_forms_become_links() {
        let linked = link_locations(ANSWER_INSTRUCTIONS, |p| p == "src/config/load.rs");
        for (code, lines) in [
            ("src/config/load.rs:42", "42-42"),
            ("src/config/load.rs:42-50", "42-50"),
        ] {
            assert!(linked.contains(&format!(
                "[`{code}`](periscope-diff:src/config/load.rs:{lines})"
            )));
        }
        assert!(linked.contains("(`load.rs:42`)"), "a bare name is no link");
    }

    #[test]
    fn other_text_is_left_alone() {
        for text in [
            "src/other.rs:12 is not in the diff",
            "```\nsrc/lib.rs:12\n```\n",
            "[here](https://example.com/src/lib.rs:12) src/lib.rs:3",
            "at 10:30 and `x:1`",
        ] {
            assert_eq!(link(text), text);
        }
    }
}
