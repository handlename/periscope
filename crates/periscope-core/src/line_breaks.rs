//! Line breaks as GitHub draws them in comments and descriptions: there a
//! single newline in a paragraph ends the line, where plain Markdown would
//! join the two lines with a space.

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

#[cfg(test)]
mod tests {
    use super::hard_breaks;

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
}
