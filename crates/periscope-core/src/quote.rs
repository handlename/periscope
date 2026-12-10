//! A selection quoted into a question to the agent.

/// Where a quoted selection comes from.
pub enum Source<'a> {
    /// Text of a pane, by its name.
    Pane(&'a str),
    /// A review point of the note, by its severity and location (empty
    /// when it has none).
    ReviewPoint {
        severity: &'a str,
        location: &'a str,
    },
    /// Lines of a file, `old` when they are of the base side of the diff.
    Lines {
        path: &'a str,
        start: u32,
        end: u32,
        old: bool,
    },
}

/// `text` as Markdown naming its source: a block quote for pane text, a
/// fenced block for lines of code. Ends with a blank line.
pub fn quote(source: &Source, text: &str) -> String {
    let text = text.trim_end_matches('\n');
    let block_quote = || {
        text.lines()
            .map(|l| {
                if l.is_empty() {
                    ">".into()
                } else {
                    format!("> {l}")
                }
            })
            .collect::<Vec<String>>()
            .join("\n")
    };
    match source {
        Source::Pane(name) => format!("From the {name}:\n\n{}\n\n", block_quote()),
        Source::ReviewPoint { severity, location } => {
            let at = if location.is_empty() {
                String::new()
            } else {
                format!(" at `{location}`")
            };
            format!("Review point ({severity}){at}:\n\n{}\n\n", block_quote())
        }
        Source::Lines {
            path,
            start,
            end,
            old,
        } => {
            let lines = if start == end {
                start.to_string()
            } else {
                format!("{start}-{end}")
            };
            let side = if *old { " (before the change)" } else { "" };
            let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
            let fence = "`".repeat(longest.max(2) + 1);
            format!("`{path}:{lines}`{side}:\n\n{fence}\n{text}\n{fence}\n\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_review_point_is_quoted_with_its_severity_and_location() {
        let point = |location| Source::ReviewPoint {
            severity: "must",
            location,
        };
        assert_eq!(
            quote(&point("src/lib.rs:12"), "**Lock held**\n\nRelease it."),
            "Review point (must) at `src/lib.rs:12`:\n\n> **Lock held**\n>\n> Release it.\n\n"
        );
        assert_eq!(
            quote(&point(""), "**Naming**"),
            "Review point (must):\n\n> **Naming**\n\n"
        );
    }

    #[test]
    fn pane_text_becomes_a_block_quote() {
        assert_eq!(
            quote(&Source::Pane("note"), "one\n\ntwo\n"),
            "From the note:\n\n> one\n>\n> two\n\n"
        );
    }

    #[test]
    fn lines_become_a_fenced_block_with_their_place() {
        let lines = |start, end, old| Source::Lines {
            path: "src/a.rs",
            start,
            end,
            old,
        };
        assert_eq!(
            quote(&lines(3, 4, false), "let a = 1;\nlet b = 2;"),
            "`src/a.rs:3-4`:\n\n```\nlet a = 1;\nlet b = 2;\n```\n\n"
        );
        assert_eq!(
            quote(&lines(7, 7, true), "x"),
            "`src/a.rs:7` (before the change):\n\n```\nx\n```\n\n"
        );
        assert!(quote(&lines(1, 1, false), "a ```` b").contains("\n`````\n"));
    }
}
