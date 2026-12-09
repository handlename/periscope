//! `:shortcode:` completion with GitHub's emoji names.

use std::ops::Range;

/// The most choices offered at once.
const LIMIT: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub shortcode: &'static str,
    pub emoji: &'static str,
}

/// The choices for the `:name` the cursor is at the end of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    /// The `:name` typed so far, a byte range of the text.
    pub range: Range<usize>,
    pub choices: Vec<Choice>,
    pub selected: usize,
}

impl Completion {
    /// Completion for `text` with the cursor at byte `cursor`, when the cursor
    /// ends a `:` that starts a word, with the name typed so far after it.
    pub fn at(text: &str, cursor: usize) -> Option<Completion> {
        let before = text.get(..cursor)?;
        let name_start = before
            .rfind(|c: char| !is_name_char(c))
            .map_or(0, |i| i + 1);
        let colon = name_start.checked_sub(1)?;
        if before.as_bytes()[colon] != b':' {
            return None;
        }
        if before[..colon]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == ':')
        {
            return None;
        }
        let choices = choices(&before[name_start..]);
        (!choices.is_empty()).then_some(Completion {
            range: colon..cursor,
            choices,
            selected: 0,
        })
    }

    /// Moves the selection by `by`, wrapping around.
    pub fn step(&mut self, by: isize) {
        let n = self.choices.len() as isize;
        self.selected = (self.selected as isize + by).rem_euclid(n) as usize;
    }

    pub fn chosen(&self) -> Choice {
        self.choices[self.selected]
    }
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-')
}

/// Shortcodes that start with `name`, shortest first, then ones that contain it.
pub fn choices(name: &str) -> Vec<Choice> {
    let name = name.to_ascii_lowercase();
    let all = || {
        emojis::iter().flat_map(|e| {
            e.shortcodes().map(move |shortcode| Choice {
                shortcode,
                emoji: e.as_str(),
            })
        })
    };
    let mut prefix: Vec<Choice> = all().filter(|c| c.shortcode.starts_with(&name)).collect();
    prefix.sort_by_key(|c| c.shortcode.len());
    let inner = all().filter(|c| !c.shortcode.starts_with(&name) && c.shortcode.contains(&name));
    prefix.into_iter().chain(inner).take(LIMIT).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(c: &Completion) -> Vec<&str> {
        c.choices.iter().map(|c| c.shortcode).collect()
    }

    #[test]
    fn prefixes_come_before_other_matches() {
        let found = choices("rocket");
        assert_eq!(
            found[0],
            Choice {
                shortcode: "rocket",
                emoji: "🚀"
            }
        );
        let tada = choices("ada");
        assert!(tada.iter().any(|c| c.shortcode == "tada"), "{tada:?}");
        let smile = choices("SMI");
        assert!(smile.iter().all(|c| c.shortcode.contains("smi")));
        assert!(smile.len() <= LIMIT);
        assert!(choices("no_such_emoji_name").is_empty());
    }

    #[test]
    fn a_colon_that_starts_a_word_opens_it() {
        let text = "Looks good :+";
        let c = Completion::at(text, text.len()).unwrap();
        assert_eq!(c.range, 11..13);
        assert_eq!(c.choices[0].shortcode, "+1");
        assert!(Completion::at(":", 1).is_some(), "a lone colon lists some");
        assert_eq!(names(&Completion::at("(:ey", 4).unwrap())[0], "eye");
    }

    #[test]
    fn colons_inside_words_and_finished_names_do_not() {
        assert!(Completion::at("http:", 5).is_none());
        assert!(Completion::at("a::b", 3).is_none());
        assert!(Completion::at(":smile:", 7).is_none());
        assert!(Completion::at(":smile: ", 8).is_none());
        assert!(Completion::at("x :ro ", 6).is_none(), "a space ends it");
        assert!(Completion::at("日本:", "日本:".len()).is_none());
        assert!(Completion::at("日本 :", "日本 :".len()).is_some());
    }

    #[test]
    fn the_selection_wraps() {
        let mut c = Completion::at(":s", 2).unwrap();
        let n = c.choices.len();
        c.step(-1);
        assert_eq!(c.selected, n - 1);
        c.step(1);
        assert_eq!(c.selected, 0);
        assert_eq!(c.chosen(), c.choices[0]);
    }
}
