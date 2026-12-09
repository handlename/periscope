//! A selection quoted into a question to the agent.

/// Where a quoted selection comes from.
pub enum Source<'a> {
    /// Text of a pane, by its name.
    Pane(&'a str),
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
    match source {
        Source::Pane(name) => {
            let body: Vec<String> = text
                .lines()
                .map(|l| {
                    if l.is_empty() {
                        ">".into()
                    } else {
                        format!("> {l}")
                    }
                })
                .collect();
            format!("From the {name}:\n\n{}\n\n", body.join("\n"))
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
