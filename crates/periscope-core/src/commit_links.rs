//! Commit hashes and GitHub commit URLs in Markdown, made into links that
//! open the commit in the app.

/// A commit on GitHub: the repository it is in and its SHA.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommitRef {
    pub owner: String,
    pub repo: String,
    pub sha: String,
}

/// The fewest hex digits taken as a commit hash, as GitHub does.
const MIN_HASH: usize = 7;
const FULL_HASH: usize = 40;
/// The digits a hash is shown with.
const SHORT: usize = 7;

impl CommitRef {
    pub fn new(owner: impl Into<String>, repo: impl Into<String>, sha: impl Into<String>) -> Self {
        Self {
            owner: owner.into(),
            repo: repo.into(),
            sha: sha.into(),
        }
    }

    /// The commit's page on GitHub, which is also the URL its links carry.
    pub fn html_url(&self) -> String {
        format!(
            "https://github.com/{}/{}/commit/{}",
            self.owner, self.repo, self.sha
        )
    }

    pub fn short_sha(&self) -> &str {
        short(&self.sha)
    }

    /// The commit a GitHub URL points to: `/OWNER/REPO/commit/SHA` or
    /// `/OWNER/REPO/pull/N/commits/SHA`, with any `#anchor` or `?query`.
    pub fn parse_url(url: &str) -> Option<CommitRef> {
        let rest = url.strip_prefix("https://github.com/")?;
        let path = rest.split(['#', '?']).next()?;
        let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
        let (owner, repo, sha) = match parts.as_slice() {
            [owner, repo, "commit", sha] => (owner, repo, sha),
            [owner, repo, "pull", n, "commits", sha] if n.parse::<u64>().is_ok() => {
                (owner, repo, sha)
            }
            _ => return None,
        };
        let name_ok = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                && !matches!(s, "." | "..")
        };
        (name_ok(owner) && name_ok(repo) && is_hash(sha))
            .then(|| CommitRef::new(*owner, *repo, sha.to_ascii_lowercase()))
    }
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(SHORT)]
}

/// 7 to 40 hex digits.
fn is_hash(s: &str) -> bool {
    (MIN_HASH..=FULL_HASH).contains(&s.len()) && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// `markdown` with each commit hash and each bare GitHub commit URL made a
/// link to the commit's GitHub URL, as GitHub shows them: a hash of `repo`
/// as its first seven digits in code, a URL of another repository as
/// `owner/repo@sha`.
///
/// A hash is taken when it is the start of one of `known` (the PR's commits,
/// full SHAs) and of no other, or when it is a full 40-digit SHA; it needs a
/// letter in it, so plain numbers stay as they are. Code, existing links and
/// HTML tags are left alone.
pub fn link_commits(markdown: &str, owner: &str, repo: &str, known: &[String]) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut fenced = false;
    for line in markdown.split_inclusive('\n') {
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            fenced = !fenced;
            out.push_str(line);
            continue;
        }
        if fenced || line.starts_with("    ") || line.starts_with('\t') {
            out.push_str(line);
            continue;
        }
        link_line(line, owner, repo, known, &mut out);
    }
    out
}

fn link_line(line: &str, owner: &str, repo: &str, known: &[String], out: &mut String) {
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        let prev = line[..i].chars().next_back();
        // Inline code: up to the closing run of as many backticks.
        if rest.starts_with('`') {
            let ticks = rest.len() - rest.trim_start_matches('`').len();
            let fence = &rest[..ticks];
            let end = rest[ticks..]
                .find(fence)
                .map_or(ticks, |at| ticks + at + ticks);
            out.push_str(&rest[..end]);
            i += end;
            continue;
        }
        // A Markdown link or image: `[text](url)`, kept whole.
        if rest.starts_with('[')
            && let Some(close) = rest.find("](")
            && let Some(end) = rest[close..].find(')')
        {
            let end = close + end + 1;
            out.push_str(&rest[..end]);
            i += end;
            continue;
        }
        // An autolink or an HTML tag.
        if rest.starts_with('<')
            && let Some(end) = rest.find('>')
        {
            out.push_str(&rest[..=end]);
            i += end + 1;
            continue;
        }
        if (rest.starts_with("https://") || rest.starts_with("http://"))
            && !prev.is_some_and(word_char)
        {
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | ']' | '"' | '\''))
                .unwrap_or(rest.len());
            let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
            match CommitRef::parse_url(url) {
                Some(commit) => out.push_str(&commit_link(&commit, owner, repo, url)),
                None => out.push_str(url),
            }
            i += url.len();
            continue;
        }
        let c = rest.chars().next().unwrap_or_default();
        if c.is_ascii_alphanumeric() && !prev.is_some_and(|p| word_char(p) || joins_word(p)) {
            let len = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let word = &rest[..len];
            let after = &rest[len..];
            let ends = match after.chars().next() {
                None => true,
                Some(n) if joins_word(n) && n != '.' && n != ':' => false,
                // `abc1234.` ends a sentence; `abc1234.png` is a name.
                Some('.' | ':') => !after[1..].starts_with(|n: char| n.is_ascii_alphanumeric()),
                Some(_) => true,
            };
            match ends.then(|| resolve(word, known)).flatten() {
                Some(sha) => {
                    let commit = CommitRef::new(owner, repo, sha);
                    out.push_str(&format!(
                        "[`{}`]({})",
                        commit.short_sha(),
                        commit.html_url()
                    ));
                }
                None => out.push_str(word),
            }
            i += len;
            continue;
        }
        let n = c.len_utf8().max(1);
        out.push_str(&line[i..i + n]);
        i += n;
    }
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Characters that make a hash part of a longer name, path or URL.
fn joins_word(c: char) -> bool {
    matches!(
        c,
        '-' | '.' | '/' | '#' | '@' | '=' | ':' | '&' | '?' | '%' | '+' | '~' | '\\'
    )
}

/// The full SHA `word` stands for: a lowercase hash with a letter in it
/// that starts exactly one of `known`, or a full SHA.
fn resolve(word: &str, known: &[String]) -> Option<String> {
    if !is_hash(word)
        || word.chars().any(|c| c.is_ascii_uppercase())
        || word.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let mut matches = known.iter().filter(|k| k.starts_with(word));
    match (matches.next(), matches.next()) {
        (Some(sha), None) => Some(sha.clone()),
        (Some(_), Some(_)) => None,
        (None, _) => (word.len() == FULL_HASH).then(|| word.to_string()),
    }
}

fn commit_link(commit: &CommitRef, owner: &str, repo: &str, url: &str) -> String {
    let same = commit.owner.eq_ignore_ascii_case(owner) && commit.repo.eq_ignore_ascii_case(repo);
    if same {
        format!("[`{}`]({url})", commit.short_sha())
    } else {
        format!(
            "[{}/{}@`{}`]({url})",
            commit.owner,
            commit.repo,
            commit.short_sha()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    const B: &str = "a1b2c3dffff60718293a4b5c6d7e8f9012345678";
    const C: &str = "0123456789abcdef0123456789abcdef01234567";

    fn link(text: &str) -> String {
        link_commits(text, "acme", "app", &[A.into(), B.into(), C.into()])
    }

    fn url(sha: &str) -> String {
        format!("https://github.com/acme/app/commit/{sha}")
    }

    #[test]
    fn hashes_of_the_prs_commits_become_links() {
        assert_eq!(
            link("Fixed in a1b2c3d4."),
            format!("Fixed in [`a1b2c3d`]({}).", url(A))
        );
        assert_eq!(
            link("(0123456789a) and 0123456789abcdef"),
            format!("([`0123456`]({})) and [`0123456`]({})", url(C), url(C))
        );
    }

    #[test]
    fn a_full_sha_is_linked_even_when_it_is_not_the_prs() {
        let other = "fedcba9876543210fedcba9876543210fedcba98";
        assert_eq!(
            link(&format!("see {other}")),
            format!("see [`fedcba9`]({})", url(other))
        );
    }

    #[test]
    fn other_words_are_left_alone() {
        for text in [
            // A prefix of two commits.
            "a1b2c3d",
            // Not a commit of the PR, and short.
            "deadbeef",
            // Numbers, upper case, and hashes in names and paths.
            "1234567890",
            "A1B2C3D4",
            "assets/a1b2c3d4.png",
            "v1-a1b2c3d4",
            "#a1b2c3d4",
            "x=a1b2c3d4",
            "a1b2c3d4_x",
            // Code, links, and tags.
            "`a1b2c3d4`",
            "```\na1b2c3d4\n```\n",
            "    a1b2c3d4\n",
            "[a1b2c3d4](https://example.com/a1b2c3d4)",
            "<a href=\"a1b2c3d4\">",
            "https://example.com/a1b2c3d4",
        ] {
            assert_eq!(link(text), text, "{text}");
        }
    }

    #[test]
    fn bare_commit_urls_are_shortened() {
        assert_eq!(
            link(&format!("See {}.", url(A))),
            format!("See [`a1b2c3d`]({}).", url(A))
        );
        let pr = format!("https://github.com/acme/app/pull/3/commits/{A}");
        assert_eq!(link(&pr), format!("[`a1b2c3d`]({pr})"));
        let other = format!("https://github.com/octo/lib/commit/{A}#diff-1");
        assert_eq!(link(&other), format!("[octo/lib@`a1b2c3d`]({other})"));
    }

    #[test]
    fn urls_are_parsed() {
        assert_eq!(
            CommitRef::parse_url(&format!("https://github.com/acme/app/commit/{A}?w=1")),
            Some(CommitRef::new("acme", "app", A))
        );
        assert_eq!(
            CommitRef::parse_url("https://github.com/acme/app/pull/3/commits/ABCDEF1"),
            Some(CommitRef::new("acme", "app", "abcdef1"))
        );
        for url in [
            "https://github.com/acme/app/commit/xyz",
            "https://github.com/acme/app/pull/3",
            "https://github.com/acme/app/blob/a1b2c3d/src/lib.rs",
            "https://github.com/../app/commit/a1b2c3d",
            "https://example.com/acme/app/commit/a1b2c3d",
        ] {
            assert_eq!(CommitRef::parse_url(url), None, "{url}");
        }
    }
}
