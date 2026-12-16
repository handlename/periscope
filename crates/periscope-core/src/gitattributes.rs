//! Which files `.gitattributes` marks `linguist-generated`, so the diff can
//! start them collapsed the way GitHub does.

/// The `linguist-generated` rules of one or more `.gitattributes` files.
#[derive(Debug, Default, Clone)]
pub struct Generated {
    rules: Vec<Rule>,
}

#[derive(Debug, Clone)]
struct Rule {
    /// The folder of the `.gitattributes` file, with a trailing `/`, or empty
    /// for the repository's root.
    dir: String,
    pattern: String,
    /// `Some(true)` sets the attribute, `Some(false)` clears it, `None`
    /// (`!linguist-generated`) makes it unspecified again.
    value: Option<bool>,
}

const ATTR: &str = "linguist-generated";

impl Generated {
    /// Adds the lines of the `.gitattributes` in `dir` (`""` for the root).
    /// Add files from the root down: a later line wins over an earlier one,
    /// as a deeper file wins in git.
    pub fn add(&mut self, dir: &str, text: &str) {
        let dir = match dir.trim_matches('/') {
            "" => String::new(),
            d => format!("{d}/"),
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((pattern, attrs)) = split_pattern(line) else {
                continue;
            };
            // Negative patterns are not allowed in attribute files.
            if pattern.starts_with('!') {
                continue;
            }
            for attr in attrs.split_whitespace() {
                let value = if attr == ATTR {
                    Some(true)
                } else if let Some(v) = attr.strip_prefix(ATTR).and_then(|r| r.strip_prefix('=')) {
                    Some(v != "false")
                } else if attr.strip_prefix('-') == Some(ATTR) {
                    Some(false)
                } else if attr.strip_prefix('!') == Some(ATTR) {
                    None
                } else {
                    continue;
                };
                self.rules.push(Rule {
                    dir: dir.clone(),
                    pattern: pattern.clone(),
                    value,
                });
            }
        }
    }

    /// Whether `path`, relative to the repository's root, is generated.
    pub fn is_generated(&self, path: &str) -> bool {
        self.rules
            .iter()
            .rev()
            .find(|r| r.matches(path))
            .and_then(|r| r.value)
            .unwrap_or(false)
    }
}

/// Whether `path`, relative to the repository's root, matches one of
/// `patterns`, read as `.gitattributes` patterns at the root: a pattern
/// without `/` matches a file's name in any folder, one with `/` the path
/// from the root, and `**` any number of folders.
pub fn matches_any(patterns: &[String], path: &str) -> bool {
    patterns.iter().any(|pattern| {
        Rule {
            dir: String::new(),
            pattern: pattern.clone(),
            value: Some(true),
        }
        .matches(path)
    })
}

impl Rule {
    fn matches(&self, path: &str) -> bool {
        let Some(rel) = path.strip_prefix(self.dir.as_str()) else {
            return false;
        };
        // A folder pattern never matches the files inside it.
        if self.pattern.ends_with('/') {
            return false;
        }
        let pattern = self.pattern.strip_prefix('/').unwrap_or(&self.pattern);
        if self.pattern.contains('/') {
            wildmatch(pattern.as_bytes(), rel.as_bytes())
        } else {
            let name = rel.rsplit('/').next().unwrap_or(rel);
            wildmatch(pattern.as_bytes(), name.as_bytes())
        }
    }
}

/// The pattern of a line and the rest, its attributes. A pattern may be
/// double-quoted to hold spaces.
fn split_pattern(line: &str) -> Option<(String, &str)> {
    if let Some(rest) = line.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.char_indices();
        while let Some((i, ch)) = chars.next() {
            match ch {
                '"' => return Some((out, &rest[i + 1..])),
                '\\' => match chars.next()?.1 {
                    't' => out.push('\t'),
                    'n' => out.push('\n'),
                    c => out.push(c),
                },
                c => out.push(c),
            }
        }
        None
    } else {
        let end = line.find(char::is_whitespace).unwrap_or(line.len());
        Some((line[..end].to_string(), &line[end..]))
    }
}

/// git's wildmatch with `WM_PATHNAME`: `*`, `?` and classes stop at `/`,
/// `**/` stands for any number of folders and a trailing `/**` for
/// everything inside.
fn wildmatch(p: &[u8], t: &[u8]) -> bool {
    match p.first() {
        None => t.is_empty(),
        Some(b'*') if p.get(1) == Some(&b'*') => {
            let rest = &p[2..];
            if rest.is_empty() {
                return true;
            }
            if rest[0] == b'/' {
                let rest = &rest[1..];
                if wildmatch(rest, t) {
                    return true;
                }
                return t
                    .iter()
                    .enumerate()
                    .any(|(i, &b)| b == b'/' && wildmatch(rest, &t[i + 1..]));
            }
            star(rest, t)
        }
        Some(b'*') => star(&p[1..], t),
        Some(b'?') => matches!(t.first(), Some(&b) if b != b'/') && wildmatch(&p[1..], &t[1..]),
        Some(b'[') => match (t.first(), class(&p[1..])) {
            (Some(&b), Some((set, len))) if b != b'/' && set(b) => {
                wildmatch(&p[1 + len..], &t[1..])
            }
            (_, Some(_)) => false,
            // An unclosed `[` is a literal.
            (_, None) => t.first() == Some(&b'[') && wildmatch(&p[1..], &t[1..]),
        },
        Some(b'\\') if p.len() > 1 => t.first() == Some(&p[1]) && wildmatch(&p[2..], &t[1..]),
        Some(&c) => t.first() == Some(&c) && wildmatch(&p[1..], &t[1..]),
    }
}

/// `*`: any run of characters within one path segment.
fn star(rest: &[u8], t: &[u8]) -> bool {
    for i in 0..=t.len() {
        if wildmatch(rest, &t[i..]) {
            return true;
        }
        if t.get(i) == Some(&b'/') {
            break;
        }
    }
    false
}

/// The class after a `[`: a test for a byte and how many bytes of the
/// pattern it took, `]` included. `None` when it is not closed.
#[allow(clippy::type_complexity)]
fn class(p: &[u8]) -> Option<(Box<dyn Fn(u8) -> bool>, usize)> {
    let mut i = 0;
    let negate = matches!(p.first(), Some(b'!' | b'^'));
    if negate {
        i += 1;
    }
    let mut ranges: Vec<(u8, u8)> = Vec::new();
    let mut first = true;
    loop {
        let &c = p.get(i)?;
        if c == b']' && !first {
            break;
        }
        first = false;
        let c = if c == b'\\' {
            i += 1;
            *p.get(i)?
        } else {
            c
        };
        if p.get(i + 1) == Some(&b'-') && p.get(i + 2).is_some_and(|&e| e != b']') {
            ranges.push((c, p[i + 2]));
            i += 3;
        } else {
            ranges.push((c, c));
            i += 1;
        }
    }
    let test = move |b: u8| ranges.iter().any(|&(lo, hi)| lo <= b && b <= hi) != negate;
    Some((Box::new(test), i + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generated(text: &str) -> Generated {
        let mut g = Generated::default();
        g.add("", text);
        g
    }

    #[test]
    fn set_and_true_mark_files_generated() {
        let g = generated(
            "# comment\n\
             *.pb.go linguist-generated=true\n\
             Cargo.lock linguist-generated\n\
             *.md text\n",
        );
        assert!(g.is_generated("api/v1/user.pb.go"));
        assert!(g.is_generated("Cargo.lock"));
        assert!(g.is_generated("crates/x/Cargo.lock"));
        assert!(!g.is_generated("api/v1/user.go"));
        assert!(!g.is_generated("README.md"));
    }

    #[test]
    fn a_later_line_wins() {
        let g = generated(
            "gen/** linguist-generated\n\
             gen/keep.rs -linguist-generated\n\
             gen/other.rs linguist-generated=false\n\
             gen/unset.rs !linguist-generated\n\
             gen/text.rs text\n",
        );
        assert!(g.is_generated("gen/a/b.rs"));
        assert!(g.is_generated("gen/text.rs"));
        assert!(!g.is_generated("gen/keep.rs"));
        assert!(!g.is_generated("gen/other.rs"));
        assert!(!g.is_generated("gen/unset.rs"));
        assert!(!g.is_generated("src/gen/a.rs"));
    }

    #[test]
    fn patterns_with_a_slash_are_anchored() {
        let g = generated(
            "/schema.rb linguist-generated\n\
             docs/api/*.json linguist-generated\n\
             **/snapshots/*.snap linguist-generated\n\
             a/**/z.txt linguist-generated\n\
             vendor/ linguist-generated\n",
        );
        assert!(g.is_generated("schema.rb"));
        assert!(!g.is_generated("db/schema.rb"));
        assert!(g.is_generated("docs/api/x.json"));
        assert!(!g.is_generated("docs/api/v1/x.json"));
        assert!(!g.is_generated("src/docs/api/x.json"));
        assert!(g.is_generated("snapshots/a.snap"));
        assert!(g.is_generated("src/x/snapshots/a.snap"));
        assert!(g.is_generated("a/z.txt"));
        assert!(g.is_generated("a/b/c/z.txt"));
        assert!(!g.is_generated("vendor/lib.js"));
    }

    #[test]
    fn classes_question_marks_and_quotes() {
        let g = generated(
            "file[0-9].txt linguist-generated\n\
             v?.lock linguist-generated\n\
             [!a]x.gen linguist-generated\n\
             \"with space.txt\" linguist-generated\n",
        );
        assert!(g.is_generated("file3.txt"));
        assert!(!g.is_generated("filex.txt"));
        assert!(g.is_generated("v1.lock"));
        assert!(!g.is_generated("v12.lock"));
        assert!(g.is_generated("bx.gen"));
        assert!(!g.is_generated("ax.gen"));
        assert!(g.is_generated("dir/with space.txt"));
    }

    #[test]
    fn matches_any_reads_root_patterns() {
        let patterns = vec![
            "*.lock".to_string(),
            "docs/**".to_string(),
            "/go.sum".to_string(),
        ];
        assert!(matches_any(&patterns, "Cargo.lock"));
        assert!(matches_any(&patterns, "web/yarn.lock"));
        assert!(matches_any(&patterns, "docs/a/b.md"));
        assert!(!matches_any(&patterns, "src/docs/b.md"));
        assert!(matches_any(&patterns, "go.sum"));
        assert!(!matches_any(&patterns, "sub/go.sum"));
        assert!(!matches_any(&[], "Cargo.lock"));
    }

    #[test]
    fn a_nested_file_applies_below_its_folder_and_wins() {
        let mut g = Generated::default();
        g.add("", "*.json linguist-generated\n");
        g.add(
            "web",
            "*.json -linguist-generated\nout/* linguist-generated\n",
        );
        assert!(g.is_generated("data.json"));
        assert!(!g.is_generated("web/package.json"));
        assert!(g.is_generated("web/out/a.js"));
        assert!(!g.is_generated("out/a.js"));
    }
}
