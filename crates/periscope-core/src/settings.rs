use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};

use crate::agent::AgentAccess;
use crate::pr::PrKey;

pub const DEFAULT_POLL_INTERVAL_SECS: u64 = 300;
pub const MIN_POLL_INTERVAL_SECS: u64 = 60;
pub const DEFAULT_MAX_AUTO_REVIEWS: usize = 3;
/// The UI font size by default, in points: the size of body text.
pub const DEFAULT_UI_FONT_SIZE: u8 = 14;
/// The code font size by default, in points.
pub const DEFAULT_CODE_FONT_SIZE: u8 = 12;
/// The sizes Settings accepts for the UI font. Every other text size of the
/// UI scales with it.
pub const UI_FONT_SIZES: std::ops::RangeInclusive<u8> = 10..=24;
/// The sizes Settings accepts for the code font.
pub const CODE_FONT_SIZES: std::ops::RangeInclusive<u8> = 8..=32;

/// App settings. The PAT is kept in the Keychain, never here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub query: String,
    pub prompt: String,
    #[serde(deserialize_with = "clamped_poll_interval")]
    poll_interval_secs: u64,
    pub repos: Vec<RepoSetting>,
    pub locale: Locale,
    /// First-pass reviews the poller queues by itself at a time; the rest wait
    /// for a manual start or a free slot.
    pub max_auto_reviews: usize,
    /// Whether the agent conversations pane is shown.
    pub agent_pane: bool,
    /// The command that opens a worktree; the worktree's path is added as its
    /// last argument.
    pub editor: String,
    /// Automatic reviews pause while the plan's 5-hour usage is at or over
    /// this percentage; `None` never pauses.
    pub pause_at_five_hour: Option<u8>,
    /// The same for the 7-day (weekly) usage.
    pub pause_at_seven_day: Option<u8>,
    /// The model of first-pass reviews (`claude --model`); `None` leaves it
    /// to Claude Code.
    #[serde(deserialize_with = "model_id")]
    pub review_model: Option<String>,
    /// The model that answers questions.
    #[serde(deserialize_with = "model_id")]
    pub ask_model: Option<String>,
    /// How the PR list is grouped.
    pub pr_grouping: PrGrouping,
    /// Whether the Diff tab leaves out changes of whitespace alone.
    pub hide_whitespace: bool,
    /// Patterns of files the Diff tab starts collapsed, besides those
    /// `.gitattributes` marks `linguist-generated`. Read as `.gitattributes`
    /// patterns at the repository's root.
    pub collapsed_files: Vec<String>,
    /// Whether questions update the knowledge profile and reviews and
    /// answers are given it.
    pub knowledge_profile: bool,
    /// Light or dark colors, or whichever macOS uses.
    pub appearance: Appearance,
    /// The color theme used in light mode, by name (Zed's `theme.light`).
    /// A name the app does not bundle falls back to the default.
    pub light_theme: String,
    /// The color theme used in dark mode, by name (Zed's `theme.dark`).
    pub dark_theme: String,
    /// Whether the agent gets Bash, with Claude Code's own permission
    /// settings deciding which commands run (ADR 20).
    pub allow_external_commands: bool,
    /// Whether the agent may fetch web pages and search the web, for design
    /// documents and the like linked from the PR (ADR 21).
    pub allow_network: bool,
    /// The font of the UI's text; `None` uses the default (Inter, or the
    /// system font when it is not installed).
    #[serde(deserialize_with = "font_family")]
    pub ui_font_family: Option<String>,
    /// The size of body text in points; every other UI text size scales with it.
    #[serde(deserialize_with = "ui_font_size")]
    pub ui_font_size: u8,
    /// The monospace font of code, diffs, paths and SHAs; `None` uses the
    /// default (JetBrains Mono, or Menlo when it is not installed).
    #[serde(deserialize_with = "font_family")]
    pub code_font_family: Option<String>,
    /// The size of code in diffs, excerpts and review threads, in points.
    #[serde(deserialize_with = "code_font_size")]
    pub code_font_size: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            query: "is:open review-requested:@me".into(),
            prompt: String::new(),
            poll_interval_secs: DEFAULT_POLL_INTERVAL_SECS,
            repos: Vec::new(),
            locale: Locale::En,
            max_auto_reviews: DEFAULT_MAX_AUTO_REVIEWS,
            agent_pane: true,
            editor: "code".into(),
            pause_at_five_hour: None,
            pause_at_seven_day: None,
            review_model: None,
            ask_model: None,
            pr_grouping: PrGrouping::Topic,
            hide_whitespace: false,
            collapsed_files: Vec::new(),
            knowledge_profile: true,
            appearance: Appearance::System,
            light_theme: DEFAULT_LIGHT_THEME.into(),
            dark_theme: DEFAULT_DARK_THEME.into(),
            allow_external_commands: false,
            allow_network: false,
            ui_font_family: None,
            ui_font_size: DEFAULT_UI_FONT_SIZE,
            code_font_family: None,
            code_font_size: DEFAULT_CODE_FONT_SIZE,
        }
    }
}

/// A font size as typed in Settings, kept within `sizes`. `None` when it is
/// not a number.
pub fn parse_font_size(text: &str, sizes: std::ops::RangeInclusive<u8>) -> Option<u8> {
    let size: f32 = text.trim().trim_end_matches("pt").trim().parse().ok()?;
    if !size.is_finite() {
        return None;
    }
    Some((size.round().clamp(0., 255.) as u8).clamp(*sizes.start(), *sizes.end()))
}

/// A blank family in settings.json is the default font.
fn font_family<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(d)?
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty()))
}

fn ui_font_size<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let size = f32::deserialize(d)?;
    Ok(parse_font_size(&size.to_string(), UI_FONT_SIZES).unwrap_or(DEFAULT_UI_FONT_SIZE))
}

fn code_font_size<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let size = f32::deserialize(d)?;
    Ok(parse_font_size(&size.to_string(), CODE_FONT_SIZES).unwrap_or(DEFAULT_CODE_FONT_SIZE))
}

/// A usage limit as typed in Settings: blank is `Some(None)` (off), a
/// percentage from 1 to 100 is `Some(Some(n))`, anything else `None`.
pub fn parse_usage_limit(text: &str) -> Option<Option<u8>> {
    let text = text.trim().trim_end_matches('%').trim();
    if text.is_empty() {
        return Some(None);
    }
    match text.parse::<u8>() {
        Ok(n @ 1..=100) => Some(Some(n)),
        _ => None,
    }
}

/// File patterns as typed in Settings, one a line: blank lines and lines
/// starting with `#` are left out.
pub fn parse_patterns(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// The models Settings offers; any other model ID can be typed.
pub const MODEL_CHOICES: &[&str] = &[
    "opus",
    "sonnet",
    "haiku",
    "claude-opus-5-5",
    "claude-sonnet-5-5",
    "claude-haiku-5-5",
];

/// A model as typed in Settings: blank is `Some(None)` (Claude Code's
/// default), a plain model identifier is `Some(Some(id))`, and anything that
/// could be read as more than one argument or as a flag is `None`.
pub fn parse_model(text: &str) -> Option<Option<String>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    let plain = !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._:[]/@".contains(c));
    plain.then(|| Some(text.to_string()))
}

/// A hand-edited settings.json cannot pass a flag as a model.
fn model_id<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(d)?.and_then(|m| parse_model(&m).flatten()))
}

/// Splits an editor command into its program and arguments. Words are split
/// at spaces, and double quotes keep spaces in a word, as in
/// `open -a "Visual Studio Code"`. No shell is involved.
pub fn editor_command(command: &str) -> Option<(String, Vec<String>)> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    for ch in command.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_with(String::new);
            }
            c if c.is_whitespace() && !quoted => words.extend(word.take()),
            c => word.get_or_insert_with(String::new).push(c),
        }
    }
    words.extend(word);
    let mut words = words.into_iter();
    Some((words.next()?, words.collect()))
}

/// The program and arguments that open `worktree`, or `file` at `line` in
/// it. A command with `{file}`, `{line}` or `{worktree}` in it gets those
/// filled in and nothing added. Otherwise the file goes in the form the
/// editor named by the program reads: `--goto file:line` for VS Code and its
/// forks, `file:line` for Zed, Sublime Text and Helix, `+line file` for Vim
/// and Emacs, `--line line file` for JetBrains IDEs, the file alone for
/// anything else.
pub fn editor_args(
    command: &str,
    worktree: &str,
    target: Option<(&str, u32)>,
) -> Option<(String, Vec<String>)> {
    let (program, mut args) = editor_command(command)?;
    if args.iter().any(|a| {
        ["{file}", "{line}", "{worktree}"]
            .iter()
            .any(|t| a.contains(t))
    }) {
        let (file, line) = target.unwrap_or((worktree, 1));
        for a in &mut args {
            *a = a
                .replace("{worktree}", worktree)
                .replace("{file}", file)
                .replace("{line}", &line.to_string());
        }
        return Some((program, args));
    }
    let Some((file, line)) = target else {
        args.push(worktree.into());
        return Some((program, args));
    };
    let name = program.rsplit('/').next().unwrap_or(&program);
    let at = format!("{file}:{line}");
    let tail: Vec<String> = match name {
        "code" | "code-insiders" | "codium" | "cursor" | "windsurf" => {
            vec![worktree.into(), "--goto".into(), at]
        }
        "zed" | "subl" => vec![worktree.into(), at],
        "hx" | "helix" => vec![at],
        "vim" | "nvim" | "vi" | "mvim" | "gvim" | "emacs" | "emacsclient" | "nano" => {
            vec![format!("+{line}"), file.into()]
        }
        "idea" | "goland" | "rustrover" | "webstorm" | "pycharm" | "clion" | "phpstorm"
        | "rubymine" => vec!["--line".into(), line.to_string(), file.into()],
        _ => vec![file.into()],
    };
    args.extend(tail);
    Some((program, args))
}

impl Settings {
    pub fn poll_interval_secs(&self) -> u64 {
        self.poll_interval_secs
    }

    /// Values under the minimum are raised to it.
    pub fn set_poll_interval_secs(&mut self, secs: u64) {
        self.poll_interval_secs = secs.max(MIN_POLL_INTERVAL_SECS);
    }

    /// What reviews and questions may do beyond reading the worktree.
    pub fn agent_access(&self) -> AgentAccess {
        AgentAccess {
            external_commands: self.allow_external_commands,
            network: self.allow_network,
        }
    }

    pub fn clone_path(&self, key: &PrKey) -> Option<&Path> {
        let full = key.repo_full_name();
        self.repos
            .iter()
            .find(|r| r.repo.eq_ignore_ascii_case(&full))
            .map(|r| r.clone_path.as_path())
    }
}

fn clamped_poll_interval<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    Ok(u64::deserialize(d)?.max(MIN_POLL_INTERVAL_SECS))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoSetting {
    /// `owner/repo`
    pub repo: String,
    pub clone_path: PathBuf,
}

/// How the PR list is grouped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrGrouping {
    /// By the first-pass note's topic.
    #[default]
    Topic,
    Repository,
    /// By the day the PR was created, oldest first.
    CreatedOldest,
    CreatedNewest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    #[default]
    En,
    Ja,
}

/// The theme used in light mode until another is chosen.
pub const DEFAULT_LIGHT_THEME: &str = "Periscope Light";
/// The theme used in dark mode until another is chosen.
pub const DEFAULT_DARK_THEME: &str = "Periscope Dark";

/// The color scheme of the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Follows the macOS appearance and switches with it.
    #[default]
    System,
    Light,
    Dark,
}

impl Locale {
    pub fn code(self) -> &'static str {
        match self {
            Locale::En => "en",
            Locale::Ja => "ja",
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn models_are_blank_or_a_plain_identifier() {
        use super::{Settings, parse_model};
        assert_eq!(parse_model("  "), Some(None));
        assert_eq!(parse_model(" opus "), Some(Some("opus".into())));
        assert_eq!(
            parse_model("claude-opus-5-5[1m]"),
            Some(Some("claude-opus-5-5[1m]".into()))
        );
        assert_eq!(
            parse_model("us.anthropic.claude-sonnet-5-5-v1:0"),
            Some(Some("us.anthropic.claude-sonnet-5-5-v1:0".into()))
        );
        assert_eq!(parse_model("opus --dangerously-skip-permissions"), None);
        assert_eq!(parse_model("--help"), None);
        assert_eq!(parse_model("opus;rm"), None);
        let s: Settings =
            serde_json::from_str(r#"{"review_model":"--help","ask_model":"sonnet"}"#).unwrap();
        assert_eq!(s.review_model, None);
        assert_eq!(s.ask_model.as_deref(), Some("sonnet"));
    }

    #[test]
    fn patterns_are_one_a_line() {
        assert_eq!(
            super::parse_patterns("*.lock\n\n  # lockfiles\n docs/** \n"),
            vec!["*.lock".to_string(), "docs/**".to_string()]
        );
        assert!(super::parse_patterns(" \n").is_empty());
    }

    #[test]
    fn usage_limits_are_blank_or_a_percentage() {
        assert_eq!(parse_usage_limit(" "), Some(None));
        assert_eq!(parse_usage_limit("80"), Some(Some(80)));
        assert_eq!(parse_usage_limit("80 %"), Some(Some(80)));
        assert_eq!(parse_usage_limit("100"), Some(Some(100)));
        assert_eq!(parse_usage_limit("0"), None);
        assert_eq!(parse_usage_limit("101"), None);
        assert_eq!(parse_usage_limit("lots"), None);
    }

    #[test]
    fn editor_args_put_the_line_where_each_editor_reads_it() {
        use super::editor_args;
        let run = |command: &str, target| {
            editor_args(command, "/wt", target).map(|(p, a)| format!("{p} {}", a.join(" ")))
        };
        let at = Some(("/wt/src/a.rs", 7));
        assert_eq!(
            run("code --new-window", None).unwrap(),
            "code --new-window /wt"
        );
        assert_eq!(run("code", at).unwrap(), "code /wt --goto /wt/src/a.rs:7");
        assert_eq!(
            run("/usr/local/bin/zed", at).unwrap(),
            "/usr/local/bin/zed /wt /wt/src/a.rs:7"
        );
        assert_eq!(run("nvim", at).unwrap(), "nvim +7 /wt/src/a.rs");
        assert_eq!(run("idea", at).unwrap(), "idea --line 7 /wt/src/a.rs");
        assert_eq!(
            run(r#"open -a "Visual Studio Code""#, at).unwrap(),
            "open -a Visual Studio Code /wt/src/a.rs"
        );
        assert_eq!(
            run("myedit {worktree} -l {line} {file}", at).unwrap(),
            "myedit /wt -l 7 /wt/src/a.rs"
        );
        assert_eq!(run("myedit {file}:{line}", None).unwrap(), "myedit /wt:1");
        assert_eq!(run(" ", at), None);
    }

    #[test]
    fn editor_commands_split_without_a_shell() {
        use super::editor_command;
        let w =
            |p: &str, a: &[&str]| Some((p.to_string(), a.iter().map(|s| s.to_string()).collect()));
        assert_eq!(editor_command("code"), w("code", &[]));
        assert_eq!(editor_command("  zed  --new "), w("zed", &["--new"]));
        assert_eq!(
            editor_command(r#"open -a "Visual Studio Code""#),
            w("open", &["-a", "Visual Studio Code"])
        );
        assert_eq!(
            editor_command("code; rm -rf ~"),
            w("code;", &["rm", "-rf", "~"])
        );
        assert_eq!(editor_command("   "), None);
    }

    use super::*;

    #[test]
    fn roundtrip() {
        let mut s = Settings {
            query: "is:open author:@me".into(),
            prompt: "Review carefully.".into(),
            repos: vec![RepoSetting {
                repo: "acme/app".into(),
                clone_path: "/src/app".into(),
            }],
            locale: Locale::Ja,
            appearance: Appearance::Dark,
            ..Settings::default()
        };
        s.set_poll_interval_secs(120);
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), s);
    }

    #[test]
    fn poll_interval_clamped() {
        let s: Settings = serde_json::from_str(r#"{"poll_interval_secs": 10}"#).unwrap();
        assert_eq!(s.poll_interval_secs(), MIN_POLL_INTERVAL_SECS);
        let mut s = Settings::default();
        s.set_poll_interval_secs(0);
        assert_eq!(s.poll_interval_secs(), MIN_POLL_INTERVAL_SECS);
    }

    #[test]
    fn fonts_default_and_stay_in_range() {
        let s = Settings::default();
        assert_eq!((s.ui_font_family, s.ui_font_size), (None, 14));
        assert_eq!((s.code_font_family, s.code_font_size), (None, 12));
        let s: Settings = serde_json::from_str(
            r#"{"ui_font_family":" Avenir ","ui_font_size":40,"code_font_family":"","code_font_size":13.4}"#,
        )
        .unwrap();
        assert_eq!(s.ui_font_family.as_deref(), Some("Avenir"));
        assert_eq!(s.ui_font_size, 24);
        assert_eq!(s.code_font_family, None);
        assert_eq!(s.code_font_size, 13);
        assert_eq!(parse_font_size(" 16 ", UI_FONT_SIZES), Some(16));
        assert_eq!(parse_font_size("3", CODE_FONT_SIZES), Some(8));
        assert_eq!(parse_font_size("13pt", CODE_FONT_SIZES), Some(13));
        assert_eq!(parse_font_size("big", UI_FONT_SIZES), None);
    }

    #[test]
    fn themes_default_to_periscope_and_keep_their_names() {
        let s: Settings = serde_json::from_str(r#"{"dark_theme": "Gruvbox Dark"}"#).unwrap();
        assert_eq!(s.dark_theme, "Gruvbox Dark");
        assert_eq!(s.light_theme, DEFAULT_LIGHT_THEME);
        assert_eq!(Settings::default().dark_theme, DEFAULT_DARK_THEME);
    }

    #[test]
    fn appearance_is_lowercase_in_json() {
        let s: Settings = serde_json::from_str(r#"{"appearance": "light"}"#).unwrap();
        assert_eq!(s.appearance, Appearance::Light);
        assert_eq!(Settings::default().appearance, Appearance::System);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn clone_path_matches_repo_case_insensitively() {
        let s = Settings {
            repos: vec![RepoSetting {
                repo: "Acme/App".into(),
                clone_path: "/src/app".into(),
            }],
            ..Settings::default()
        };
        assert_eq!(
            s.clone_path(&PrKey::new("acme", "app", 1)),
            Some(Path::new("/src/app"))
        );
        assert_eq!(s.clone_path(&PrKey::new("acme", "other", 1)), None);
    }
}

/// `owner/repo` of the GitHub remote in a `.git/config`: `origin` when it points
/// at github.com, otherwise the first remote that does.
pub fn github_repo_from_git_config(config: &str) -> Option<String> {
    let mut remotes: Vec<(String, String)> = Vec::new();
    let mut section: Option<String> = None;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line
                .strip_prefix("[remote \"")
                .and_then(|rest| rest.strip_suffix("\"]"))
                .map(str::to_string);
        } else if let Some(name) = &section
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == "url"
            && let Some(repo) = github_repo_from_url(v.trim())
        {
            remotes.push((name.clone(), repo));
        }
    }
    remotes
        .iter()
        .find(|(name, _)| name == "origin")
        .or(remotes.first())
        .map(|(_, repo)| repo.clone())
}

fn github_repo_from_url(url: &str) -> Option<String> {
    let path = [
        "https://github.com/",
        "http://github.com/",
        "ssh://git@github.com/",
        "git@github.com:",
    ]
    .iter()
    .find_map(|prefix| url.strip_prefix(prefix))?;
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, repo) = path.split_once('/')?;
    (!owner.is_empty() && !repo.is_empty() && !repo.contains('/'))
        .then(|| format!("{owner}/{repo}"))
}

#[cfg(test)]
mod git_config_tests {
    use super::*;

    #[test]
    fn origin_wins_over_other_github_remotes() {
        let config = r#"[core]
	bare = false
[remote "upstream"]
	url = https://github.com/acme/app.git
[remote "origin"]
	url = git@github.com:me/app.git
	fetch = +refs/heads/*:refs/remotes/origin/*
"#;
        assert_eq!(
            github_repo_from_git_config(config).as_deref(),
            Some("me/app")
        );
    }

    #[test]
    fn first_github_remote_when_origin_is_elsewhere() {
        let config = "[remote \"origin\"]\n\turl = https://gitlab.com/me/app.git\n[remote \"gh\"]\n\turl = ssh://git@github.com/acme/app\n";
        assert_eq!(
            github_repo_from_git_config(config).as_deref(),
            Some("acme/app")
        );
    }

    #[test]
    fn none_without_github_remote() {
        assert_eq!(
            github_repo_from_git_config("[core]\n\tbare = false\n"),
            None
        );
        assert_eq!(github_repo_from_url("https://github.com/acme"), None);
    }
}
