//! `<details>` sections in GitHub Markdown, which the Markdown view draws
//! only as raw HTML.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Markdown(String),
    Details {
        /// The `<summary>` text without its tags; empty when there is none.
        summary: String,
        /// Whether the tag has the `open` attribute.
        open: bool,
        body: Vec<Block>,
    },
}

enum Tag {
    Open { open: bool },
    Close,
}

/// Splits `text` at its `<details>` sections, nested ones included. Tags in
/// fenced code blocks are text; a section left open runs to the end, and a
/// stray `</details>` stays as text.
pub fn split_details(text: &str) -> Vec<Block> {
    struct Frame {
        open: bool,
        blocks: Vec<Block>,
    }
    let mut stack = vec![Frame {
        open: false,
        blocks: Vec::new(),
    }];
    let mut pos = 0;
    for (start, end, tag) in tags(text) {
        match tag {
            Tag::Open { open } => {
                push_markdown(&mut stack.last_mut().unwrap().blocks, &text[pos..start]);
                stack.push(Frame {
                    open,
                    blocks: Vec::new(),
                });
            }
            Tag::Close if stack.len() > 1 => {
                push_markdown(&mut stack.last_mut().unwrap().blocks, &text[pos..start]);
                let frame = stack.pop().unwrap();
                let section = details(frame.open, frame.blocks);
                stack.last_mut().unwrap().blocks.push(section);
            }
            Tag::Close => continue,
        }
        pos = end;
    }
    push_markdown(&mut stack.last_mut().unwrap().blocks, &text[pos..]);
    while stack.len() > 1 {
        let frame = stack.pop().unwrap();
        let section = details(frame.open, frame.blocks);
        stack.last_mut().unwrap().blocks.push(section);
    }
    stack.pop().unwrap().blocks
}

fn push_markdown(blocks: &mut Vec<Block>, text: &str) {
    if !text.trim().is_empty() {
        blocks.push(Block::Markdown(text.trim_matches('\n').to_string()));
    }
}

/// A section from what was between its tags: a leading `<summary>` becomes
/// its summary.
fn details(open: bool, mut body: Vec<Block>) -> Block {
    let mut summary = String::new();
    if let Some(Block::Markdown(first)) = body.first() {
        let lead = first.trim_start();
        if lead.len() >= 9 && lead[..9].eq_ignore_ascii_case("<summary>") {
            let inner = &lead[9..];
            let lower = inner.to_ascii_lowercase();
            let (text, rest) = match lower.find("</summary>") {
                Some(i) => (&inner[..i], &inner[i + 10..]),
                None => (inner, ""),
            };
            summary = strip_tags(text);
            let rest = rest.trim_matches('\n').to_string();
            if rest.trim().is_empty() {
                body.remove(0);
            } else {
                body[0] = Block::Markdown(rest);
            }
        }
    }
    Block::Details {
        summary,
        open,
        body,
    }
}

fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The `<details …>` and `</details>` tags outside fenced code blocks, as
/// byte ranges.
fn tags(text: &str) -> Vec<(usize, usize, Tag)> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut fence: Option<&str> = None;
    let mut line_start = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|m| trimmed.starts_with(m));
        match (fence, marker) {
            (None, Some(m)) => fence = Some(m),
            (Some(f), Some(m)) if f == m => fence = None,
            (None, None) => {
                let lower_line = &lower[line_start..line_start + line.len()];
                let mut from = 0;
                while let Some(i) = lower_line[from..].find('<') {
                    let at = from + i;
                    let rest = &lower_line[at..];
                    let close = rest.find('>');
                    match close {
                        Some(c) if rest.starts_with("<details") => {
                            let attrs = &rest[8..c];
                            if attrs.is_empty() || attrs.starts_with(char::is_whitespace) {
                                let open = attrs
                                    .split_whitespace()
                                    .any(|a| a == "open" || a.starts_with("open="));
                                out.push((
                                    line_start + at,
                                    line_start + at + c + 1,
                                    Tag::Open { open },
                                ));
                            }
                        }
                        Some(c) if rest[..c].trim_end() == "</details" => {
                            out.push((line_start + at, line_start + at + c + 1, Tag::Close));
                        }
                        _ => {}
                    }
                    from = at + 1;
                }
            }
            _ => {}
        }
        line_start += line.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(s: &str) -> Block {
        Block::Markdown(s.into())
    }

    #[test]
    fn text_without_details_is_one_block() {
        assert_eq!(
            split_details("# Title\n\nbody"),
            vec![md("# Title\n\nbody")]
        );
        assert_eq!(split_details("  \n"), vec![]);
    }

    #[test]
    fn a_section_has_its_summary_and_body() {
        let text = "Before\n\n<details>\n<summary>Logs <b>here</b></summary>\n\n```\nline\n```\n\n</details>\n\nAfter";
        assert_eq!(
            split_details(text),
            vec![
                md("Before"),
                Block::Details {
                    summary: "Logs here".into(),
                    open: false,
                    body: vec![md("```\nline\n```")],
                },
                md("After"),
            ]
        );
    }

    #[test]
    fn sections_nest_and_keep_the_open_attribute() {
        let text = "<DETAILS open><summary>Outer</summary>\na\n<details><summary>Inner</summary>b</details>\nc\n</details>";
        assert_eq!(
            split_details(text),
            vec![Block::Details {
                summary: "Outer".into(),
                open: true,
                body: vec![
                    md("a"),
                    Block::Details {
                        summary: "Inner".into(),
                        open: false,
                        body: vec![md("b")],
                    },
                    md("c"),
                ],
            }]
        );
    }

    #[test]
    fn code_fences_unclosed_and_stray_tags() {
        let fenced = "```html\n<details>\n```";
        assert_eq!(split_details(fenced), vec![md(fenced)]);
        assert_eq!(
            split_details("<details>\nno summary"),
            vec![Block::Details {
                summary: String::new(),
                open: false,
                body: vec![md("no summary")],
            }]
        );
        assert_eq!(split_details("a </details> b"), vec![md("a </details> b")]);
        assert_eq!(split_details("<detailsx>"), vec![md("<detailsx>")]);
    }
}
