//! Line breaks as GitHub draws them in comments and descriptions: there a
//! single newline in a paragraph ends the line, where plain Markdown would
//! join the two lines with a space.
//!
//! Also undoes escaped line breaks: an agent that escapes its JSON twice
//! writes the two characters `\n` where it meant a line break.

use std::borrow::Cow;

use markdown::mdast::Node;

/// `text` with every soft line break in it turned into a hard one, so a
/// Markdown view breaks the line there as GitHub does. Code, HTML and the
/// lines that end a block are left as they are.
pub fn hard_breaks(text: &str) -> String {
    let Ok(tree) = markdown::to_mdast(text, &markdown::ParseOptions::gfm()) else {
        return text.to_string();
    };
    let mut at = Vec::new();
    soft_breaks(&tree, text, &mut at);
    if at.is_empty() {
        return text.to_string();
    }
    at.sort_unstable();
    at.dedup();
    let mut out = String::with_capacity(text.len() + at.len());
    let mut pos = 0;
    for i in at {
        out.push_str(&text[pos..i]);
        out.push('\\');
        pos = i;
    }
    out.push_str(&text[pos..]);
    out
}

/// The byte offsets of the line endings inside the text runs of `node`.
fn soft_breaks(node: &Node, source: &str, at: &mut Vec<usize>) {
    match node {
        Node::Text(_) => {
            let Some(p) = node.position() else { return };
            let (start, end) = (p.start.offset, p.end.offset.min(source.len()));
            let Some(run) = source.get(start..end) else {
                return;
            };
            let bytes = run.as_bytes();
            for (i, b) in bytes.iter().enumerate() {
                if *b == b'\n' {
                    let i = if i > 0 && bytes[i - 1] == b'\r' {
                        i - 1
                    } else {
                        i
                    };
                    at.push(start + i);
                }
            }
        }
        // Their text is shown as written.
        Node::Code(_) | Node::InlineCode(_) | Node::Html(_) | Node::Math(_) => {}
        _ => {
            if let Some(children) = node.children() {
                for child in children {
                    soft_breaks(child, source, at);
                }
            }
        }
    }
}

/// `text` with the escaped line breaks in its prose (the two characters
/// `\n`) turned into real ones. Only the escapes that can only mean a line
/// break are turned: two or more in a row, or one before a list item. Code,
/// HTML and an escaped backslash (`\\n`) are left as they are.
pub fn literal_breaks(text: &str) -> Cow<'_, str> {
    if !text.contains("\\n") {
        return Cow::Borrowed(text);
    }
    let Ok(tree) = markdown::to_mdast(text, &markdown::ParseOptions::gfm()) else {
        return Cow::Borrowed(text);
    };
    let mut runs = Vec::new();
    text_runs(&tree, text.len(), &mut runs);
    let bytes = text.as_bytes();
    // (start, end, breaks) of each escape run to turn into line breaks.
    let mut turn = Vec::new();
    for (start, end) in runs {
        let mut i = start;
        while i + 1 < end {
            if bytes[i] != b'\\' || bytes[i + 1] != b'n' || escaped(bytes, i) {
                i += 1;
                continue;
            }
            let from = i;
            let mut count = 0;
            while i + 1 < end && bytes[i] == b'\\' && bytes[i + 1] == b'n' {
                count += 1;
                i += 2;
            }
            if count >= 2 || starts_list_item(&text[i..]) {
                turn.push((from, i, count));
            }
        }
    }
    if turn.is_empty() {
        return Cow::Borrowed(text);
    }
    turn.sort_unstable();
    turn.dedup();
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for (from, to, count) in turn {
        if from < pos {
            continue;
        }
        out.push_str(&text[pos..from]);
        out.extend(std::iter::repeat_n('\n', count));
        pos = to;
    }
    out.push_str(&text[pos..]);
    Cow::Owned(out)
}

/// Whether the byte at `i` follows an odd number of backslashes.
fn escaped(bytes: &[u8], i: usize) -> bool {
    bytes[..i].iter().rev().take_while(|b| **b == b'\\').count() % 2 == 1
}

/// Whether `rest` starts with a list item marker (`- `, `* `, `+ `, `1. `).
fn starts_list_item(rest: &str) -> bool {
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let marker = match rest.as_bytes().first() {
        Some(b'-' | b'*' | b'+') => 1,
        _ if (1..=9).contains(&digits) => match rest.as_bytes().get(digits) {
            Some(b'.' | b')') => digits + 1,
            _ => return false,
        },
        _ => return false,
    };
    rest.as_bytes().get(marker) == Some(&b' ')
}

/// The byte ranges of the text runs of `node`, outside code and HTML.
fn text_runs(node: &Node, len: usize, runs: &mut Vec<(usize, usize)>) {
    match node {
        Node::Text(_) => {
            if let Some(p) = node.position() {
                runs.push((p.start.offset, p.end.offset.min(len)));
            }
        }
        Node::Code(_) | Node::InlineCode(_) | Node::Html(_) | Node::Math(_) => {}
        _ => {
            if let Some(children) = node.children() {
                for child in children {
                    text_runs(child, len, runs);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{hard_breaks, literal_breaks};

    #[test]
    fn single_newlines_become_hard_breaks() {
        assert_eq!(hard_breaks("a\nb\nc"), "a\\\nb\\\nc");
    }

    #[test]
    fn crlf_breaks_keep_their_line_ending() {
        assert_eq!(hard_breaks("a\r\nb"), "a\\\r\nb");
    }

    #[test]
    fn paragraph_gaps_are_untouched() {
        assert_eq!(hard_breaks("a\n\nb\n"), "a\n\nb\n");
    }

    #[test]
    fn existing_hard_breaks_are_untouched() {
        assert_eq!(hard_breaks("a  \nb"), "a  \nb");
        assert_eq!(hard_breaks("a\\\nb"), "a\\\nb");
    }

    #[test]
    fn code_blocks_and_inline_code_are_untouched() {
        let fenced = "```rust\nlet a = 1;\nlet b = 2;\n```";
        assert_eq!(hard_breaks(fenced), fenced);
        assert_eq!(hard_breaks("`a\nb`"), "`a\nb`");
    }

    #[test]
    fn html_is_untouched() {
        let html = "<details>\n<summary>x</summary>\n\nbody\n</details>";
        assert_eq!(hard_breaks(html), html);
    }

    #[test]
    fn breaks_inside_lists_quotes_and_emphasis() {
        assert_eq!(hard_breaks("- a\n  b\n- c"), "- a\\\n  b\n- c");
        assert_eq!(hard_breaks("> a\n> b"), "> a\\\n> b");
        assert_eq!(hard_breaks("*a\nb*"), "*a\\\nb*");
        assert_eq!(hard_breaks("*a*\nb"), "*a*\\\nb");
    }

    #[test]
    fn block_ends_are_untouched() {
        assert_eq!(hard_breaks("# Title\nbody"), "# Title\nbody");
        assert_eq!(hard_breaks("a\n- b"), "a\n- b");
        assert_eq!(hard_breaks("| a |\n| - |\n| b |"), "| a |\n| - |\n| b |");
    }

    #[test]
    fn multibyte_text() {
        assert_eq!(hard_breaks("改行\nです"), "改行\\\nです");
    }

    #[test]
    fn escaped_paragraph_breaks_become_real() {
        assert_eq!(literal_breaks(r"a。\n\n最も重要"), "a。\n\n最も重要");
        assert_eq!(literal_breaks(r"a.\n\n**b**"), "a.\n\n**b**");
        assert_eq!(literal_breaks(r"a\n\n\nb"), "a\n\n\nb");
    }

    #[test]
    fn escaped_breaks_before_list_items_become_real() {
        assert_eq!(literal_breaks(r"a:\n- b\n- c"), "a:\n- b\n- c");
        assert_eq!(literal_breaks(r"a:\n1. b\n2) c"), "a:\n1. b\n2) c");
    }

    #[test]
    fn lone_escapes_and_code_are_untouched() {
        for text in [
            r"split on \n here",
            r"a\nb",
            r"use `\n\n` to split",
            "```\nlet s = \"\\n\\n\";\n```",
            r"an escaped \\n\\n stays",
            r"C:\new\n-dir",
        ] {
            assert_eq!(literal_breaks(text), text);
        }
    }
}
