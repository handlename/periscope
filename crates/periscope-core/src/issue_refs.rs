//! Issue and pull request references in Markdown made into links, as GitHub
//! links them in descriptions and comments: `#123`, `GH-123` and
//! `owner/repo#123`.

use markdown::mdast::Node;

/// `markdown` with each issue or pull request reference in its prose made a
/// link to the issue on GitHub. `#123` and `GH-123` point into
/// `owner/repo`, the repository the text belongs to; `other/repo#123` into
/// the repository it names. GitHub sends an issue URL of a pull request on
/// to the pull request. Code, HTML and existing links are left alone.
pub fn link_refs(markdown: &str, owner: &str, repo: &str) -> String {
    if !markdown.contains('#') && !markdown.contains("GH-") {
        return markdown.to_string();
    }
    let Ok(tree) = markdown::to_mdast(markdown, &markdown::ParseOptions::gfm()) else {
        return markdown.to_string();
    };
    let mut found = Vec::new();
    collect(&tree, markdown, &mut found);
    if found.is_empty() {
        return markdown.to_string();
    }
    found.sort_by_key(|r| r.start);
    let mut out = String::with_capacity(markdown.len() + found.len() * 48);
    let mut pos = 0;
    for r in found {
        if r.start < pos {
            continue;
        }
        let (o, n) = match &r.repo {
            Some((o, n)) => (o.as_str(), n.as_str()),
            None => (owner, repo),
        };
        out.push_str(&markdown[pos..r.start]);
        out.push_str(&format!(
            "[{}](https://github.com/{o}/{n}/issues/{})",
            &markdown[r.start..r.end],
            r.number
        ));
        pos = r.end;
    }
    out.push_str(&markdown[pos..]);
    out
}

/// A reference found in the source: its byte range, the repository it
/// names if any, and the number.
#[derive(Debug)]
struct Ref {
    start: usize,
    end: usize,
    repo: Option<(String, String)>,
    number: u64,
}

fn collect(node: &Node, source: &str, found: &mut Vec<Ref>) {
    match node {
        Node::Text(_) => {
            let Some(p) = node.position() else { return };
            let (start, end) = (p.start.offset, p.end.offset.min(source.len()));
            if let Some(run) = source.get(start..end) {
                found.extend(refs_in(run).into_iter().map(|mut r| {
                    r.start += start;
                    r.end += start;
                    r
                }));
            }
        }
        // Their text is shown as written, or already links somewhere.
        Node::Code(_)
        | Node::InlineCode(_)
        | Node::Html(_)
        | Node::Math(_)
        | Node::InlineMath(_)
        | Node::Link(_)
        | Node::LinkReference(_)
        | Node::Definition(_) => {}
        _ => {
            if let Some(children) = node.children() {
                for child in children {
                    collect(child, source, found);
                }
            }
        }
    }
}

/// Whether `c` may stand right before a reference: GitHub does not link
/// `a#1`, `x/#1`, `&#1;` or an escaped `\#1`.
fn boundary_before(c: Option<char>) -> bool {
    match c {
        None => true,
        Some(c) => !(c.is_alphanumeric() || "_/&\\#-.@".contains(c)),
    }
}

/// Whether `c` may stand right after a reference's number.
fn boundary_after(c: Option<char>) -> bool {
    match c {
        None => true,
        Some(c) => !(c.is_alphanumeric() || c == '_'),
    }
}

/// The number starting at byte `at` of `text`, and where it ends. GitHub
/// numbers from 1, so a leading zero is no reference.
fn number_at(text: &str, at: usize) -> Option<(u64, usize)> {
    let digits = text[at..]
        .find(|c: char| !c.is_ascii_digit())
        .map_or(text.len(), |n| at + n);
    let s = &text[at..digits];
    if s.is_empty() || s.starts_with('0') || !boundary_after(text[digits..].chars().next()) {
        return None;
    }
    Some((s.parse().ok()?, digits))
}

/// Where the run of characters matching `keep` at the end of `text`
/// starts. The character before it may be wider than one byte (`修正/#1`),
/// so the run starts after that character, not one byte after its start.
fn start_of_run(text: &str, keep: impl Fn(char) -> bool) -> usize {
    text.char_indices()
        .rev()
        .find(|&(_, c)| !keep(c))
        .map_or(0, |(i, c)| i + c.len_utf8())
}

/// The `owner/repo` ending right before byte `hash` of `text`, and where
/// it starts.
fn repo_before(text: &str, hash: usize) -> Option<(usize, String, String)> {
    let head = &text[..hash];
    let repo_start = start_of_run(head, |c| c.is_ascii_alphanumeric() || "._-".contains(c));
    let name = &head[repo_start..];
    if name.is_empty() || !head[..repo_start].ends_with('/') {
        return None;
    }
    let slash = repo_start - 1;
    let owner_start = start_of_run(&head[..slash], |c| c.is_ascii_alphanumeric() || c == '-');
    let owner = &head[owner_start..slash];
    if owner.is_empty() || owner.len() > 39 || owner.starts_with('-') {
        return None;
    }
    if !boundary_before(head[..owner_start].chars().next_back()) {
        return None;
    }
    Some((owner_start, owner.to_string(), name.to_string()))
}

/// The references in a run of prose, by their byte ranges in it.
fn refs_in(text: &str) -> Vec<Ref> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices('#') {
        let Some((number, end)) = number_at(text, at + 1) else {
            continue;
        };
        if let Some((start, owner, repo)) = repo_before(text, at) {
            found.push(Ref {
                start,
                end,
                repo: Some((owner, repo)),
                number,
            });
        } else if boundary_before(text[..at].chars().next_back()) {
            found.push(Ref {
                start: at,
                end,
                repo: None,
                number,
            });
        }
    }
    for (at, _) in text.match_indices("GH-") {
        if !boundary_before(text[..at].chars().next_back()) {
            continue;
        }
        if let Some((number, end)) = number_at(text, at + 3) {
            found.push(Ref {
                start: at,
                end,
                repo: None,
                number,
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(text: &str) -> String {
        link_refs(text, "acme", "app")
    }

    #[test]
    fn numbers_link_into_the_repository() {
        assert_eq!(
            link("Fixes #12 and GH-3."),
            "Fixes [#12](https://github.com/acme/app/issues/12) and \
             [GH-3](https://github.com/acme/app/issues/3)."
        );
        assert_eq!(link("(#7)"), "([#7](https://github.com/acme/app/issues/7))");
        assert_eq!(
            link("- [x] #1\n- see #2, #3"),
            "- [x] [#1](https://github.com/acme/app/issues/1)\n- see \
             [#2](https://github.com/acme/app/issues/2), \
             [#3](https://github.com/acme/app/issues/3)"
        );
    }

    #[test]
    fn other_repositories_are_named_before_the_number() {
        assert_eq!(
            link("Needs other-org/lib.rs#45 first"),
            "Needs [other-org/lib.rs#45](https://github.com/other-org/lib.rs/issues/45) first"
        );
        assert_eq!(
            link("**zed-industries/zed#9**"),
            "**[zed-industries/zed#9](https://github.com/zed-industries/zed/issues/9)**"
        );
    }

    #[test]
    fn other_text_is_left_alone() {
        for text in [
            "issue#12 and a/#3 and &#123; and \\#4",
            "#0 and #12a and #",
            "`#12` and\n\n```\n#12\n```\n",
            "[the bug](https://example.com) and [#5](https://example.com/5)",
            "https://github.com/acme/app/pull/3#discussion_r12 and https://example.com/#12",
            "<a href=\"#12\">x</a>",
            "# 12 is a heading",
        ] {
            assert_eq!(link(text), text, "{text}");
        }
    }

    #[test]
    fn non_ascii_text_around_a_reference_is_kept() {
        assert_eq!(
            link("修正: #12 を参照"),
            "修正: [#12](https://github.com/acme/app/issues/12) を参照"
        );
    }

    #[test]
    fn multibyte_text_right_before_a_reference_does_not_panic() {
        assert_eq!(link("修正#12"), "修正#12");
        assert_eq!(link("修正/#12"), "修正/#12");
        assert_eq!(link("修正a/#12"), "修正a/#12");
        assert_eq!(link("修正/app#12"), "修正/app#12");
        assert_eq!(
            link("修正 acme/app#12"),
            "修正 [acme/app#12](https://github.com/acme/app/issues/12)"
        );
        assert_eq!(
            link("「#12」と「other/lib#3」"),
            "「[#12](https://github.com/acme/app/issues/12)」と\
             「[other/lib#3](https://github.com/other/lib/issues/3)」"
        );
        assert_eq!(link("修正GH-12"), "修正GH-12");
        assert_eq!(
            link("（GH-12）"),
            "（[GH-12](https://github.com/acme/app/issues/12)）"
        );
    }
}
