//! GitHub permalinks to lines of a file, as found in Markdown.

/// `https://github.com/OWNER/REPO/blob/REV/PATH#L10` or `#L10-L20`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Permalink {
    pub owner: String,
    pub repo: String,
    /// The commit, branch or tag; a branch or tag with a `/` in its name
    /// cannot be told from the path and is read as its first part.
    pub rev: String,
    pub path: String,
    pub start: u32,
    pub end: u32,
}

/// The most lines a permalink shows.
pub const MAX_LINES: u32 = 50;

impl Permalink {
    pub fn parse(url: &str) -> Option<Permalink> {
        let rest = url.strip_prefix("https://github.com/")?;
        let (path, anchor) = rest.split_once('#')?;
        let mut parts = path.splitn(5, '/');
        let (owner, repo, blob, rev, path) = (
            parts.next()?,
            parts.next()?,
            parts.next()?,
            parts.next()?,
            parts.next()?,
        );
        let line = |s: &str| s.strip_prefix('L')?.parse::<u32>().ok().filter(|n| *n > 0);
        let (start, end) = match anchor.split_once('-') {
            Some((a, b)) => (line(a)?, line(b)?),
            None => (line(anchor)?, line(anchor)?),
        };
        // The parts go into an API URL, so none may step out of the file's
        // place there.
        let ok = |s: &str| {
            !s.is_empty()
                && !s.contains(['?', ' ', '%', '\\'])
                && s.split('/').all(|seg| !matches!(seg, "" | "." | ".."))
        };
        (blob == "blob" && [owner, repo, rev, path].into_iter().all(ok)).then(|| Permalink {
            owner: owner.into(),
            repo: repo.into(),
            rev: rev.into(),
            path: path.into(),
            start: start.min(end),
            end: start.max(end).min(start.min(end) + MAX_LINES - 1),
        })
    }

    /// Lines `start..=end` of `text`, numbered; `None` when the file is
    /// shorter.
    pub fn lines<'a>(&self, text: &'a str) -> Option<Vec<(u32, &'a str)>> {
        let lines: Vec<(u32, &str)> = text
            .lines()
            .enumerate()
            .map(|(i, l)| (i as u32 + 1, l))
            .skip(self.start as usize - 1)
            .take((self.end - self.start + 1) as usize)
            .collect();
        (!lines.is_empty()).then_some(lines)
    }
}

/// The permalinks in `markdown`, each once, in order.
pub fn find(markdown: &str) -> Vec<Permalink> {
    let mut found: Vec<Permalink> = Vec::new();
    for (i, _) in markdown.match_indices("https://github.com/") {
        let url = &markdown[i..];
        let end = url
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | ']' | '"' | '\'' | '`'))
            .unwrap_or(url.len());
        if let Some(p) = Permalink::parse(&url[..end])
            && !found.contains(&p)
        {
            found.push(p);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permalinks_are_found_with_their_lines() {
        let text = "See https://github.com/acme/app/blob/62ac2e6/internal/x.go#L104 and \
                    [this](https://github.com/acme/app/blob/main/a.rs#L3-L1). \
                    Not https://github.com/acme/app/blob/main/a.rs or https://example.com/a/b/blob/c/d#L1.";
        let found = find(text);
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[0],
            Permalink {
                owner: "acme".into(),
                repo: "app".into(),
                rev: "62ac2e6".into(),
                path: "internal/x.go".into(),
                start: 104,
                end: 104,
            }
        );
        assert_eq!((found[1].start, found[1].end), (1, 3));
        for url in [
            "https://github.com/a/b/blob/c/../../../user#L1",
            "https://github.com/a/b/blob/c/x/%2e%2e/y#L1",
            "https://github.com/a/b/blob/c/x//y#L1",
        ] {
            assert_eq!(Permalink::parse(url), None, "{url}");
        }
        assert_eq!(
            Permalink::parse("https://github.com/a/b/blob/c/d.rs#L1-L500").map(|p| p.end),
            Some(MAX_LINES)
        );
    }

    #[test]
    fn lines_are_numbered() {
        let p = find("https://github.com/a/b/blob/c/d.rs#L2-L3").remove(0);
        assert_eq!(
            p.lines("one\ntwo\nthree\n"),
            Some(vec![(2, "two"), (3, "three")])
        );
        assert_eq!(p.lines("one"), None);
    }
}
