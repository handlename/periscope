use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;

use crate::note::{NoteError, ReviewNote, parse_note};

#[derive(Debug, Clone)]
pub struct ReviewRequest {
    pub cwd: PathBuf,
    pub prompt: String,
    pub schema: String,
    pub model: Option<String>,
    pub timeout: Duration,
    /// Where the session's stream is written as it arrives.
    pub log: Option<PathBuf>,
    /// What the agent may do beyond reading the worktree.
    pub access: AgentAccess,
}

#[derive(Debug, Clone)]
pub struct ReviewOutcome {
    pub note: ReviewNote,
    pub session_id: String,
}

#[derive(Debug, Clone)]
pub struct AskRequest {
    pub cwd: PathBuf,
    pub session_id: String,
    pub question: String,
    pub model: Option<String>,
    pub timeout: Duration,
    pub log: Option<PathBuf>,
    pub access: AgentAccess,
}

/// What reviews and questions may do beyond reading the worktree, as the
/// user allows in Settings › Claude. Both are off by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AgentAccess {
    /// Bash, with Claude Code's own settings deciding which commands run (ADR 20).
    pub external_commands: bool,
    /// WebFetch and WebSearch, pre-approved (ADR 21).
    pub network: bool,
}

/// A knowledge profile update: no PR, no session and no tools.
#[derive(Debug, Clone)]
pub struct ProfileRequest {
    /// An empty directory, so the run sees no project files.
    pub cwd: PathBuf,
    pub prompt: String,
    pub model: Option<String>,
    pub timeout: Duration,
    pub log: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct Answer {
    pub markdown: String,
    pub session_id: String,
}

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("agent executable not found: {0}")]
    NotFound(String),
    #[error("agent timed out after {0:?}")]
    Timeout(Duration),
    #[error("agent exited with {status}: {stderr}")]
    Exit { status: String, stderr: String },
    #[error("agent output is not valid JSON: {0}")]
    InvalidOutput(String),
    #[error("agent reported an error: {0}")]
    Reported(String),
    #[error("agent could not produce output matching the schema")]
    MaxStructuredOutputRetries,
    #[error("agent output has no structured_output")]
    MissingStructuredOutput,
    #[error("agent output has no {0}")]
    MissingField(&'static str),
    #[error("review note is invalid: {0}")]
    Note(#[from] NoteError),
}

/// The one abstraction the spec asks for, so another agent CLI can replace Claude Code.
pub trait AgentRunner: Send + Sync {
    fn review(&self, req: &ReviewRequest) -> Result<ReviewOutcome, AgentError>;
    fn ask(&self, req: &AskRequest) -> Result<Answer, AgentError>;
    /// Returns the updated knowledge profile as Markdown.
    fn profile(&self, req: &ProfileRequest) -> Result<String, AgentError>;
}

/// The tools the agent always has, pre-approved.
const READ_TOOLS: &str = "Read,Grep,Glob";

/// The tools that reach the network, pre-approved while the user allows it
/// (ADR 21).
const NETWORK_TOOLS: &str = "WebFetch,WebSearch";

/// Flags that keep the agent read-only and ignore the PR's own Claude Code config.
/// The prompt goes on stdin because `--tools` takes a variable number of values.
///
/// With `external_commands` the agent also gets Bash, and periscope leaves
/// which commands run to the user's own Claude Code settings (ADR 20):
/// `--restricted` gives way to `--safe-mode --setting-sources user`, which
/// still ignores the PR's settings, hooks, MCP servers, skills and
/// `CLAUDE.md`, and no permission mode is forced.
///
/// With `network` the agent also gets WebFetch and WebSearch, pre-approved
/// in either case; a deny rule in the user's settings still wins while
/// those settings are loaded (ADR 21).
fn isolation_args(model: Option<&str>, access: AgentAccess) -> Vec<String> {
    let mut allowed = READ_TOOLS.to_string();
    if access.network {
        allowed = format!("{allowed},{NETWORK_TOOLS}");
    }
    let mut args: Vec<String> = vec!["-p".into()];
    if access.external_commands {
        args.extend(
            [
                "--safe-mode",
                "--setting-sources",
                "user",
                "--strict-mcp-config",
                "--tools",
            ]
            .map(String::from),
        );
        // Bash is available but not pre-approved: the user's rules decide.
        args.extend([format!("{allowed},Bash"), "--allowedTools".into(), allowed]);
    } else {
        args.extend(
            [
                "--restricted",
                "--strict-mcp-config",
                "--settings",
                r#"{"disableAllHooks":true}"#,
                "--tools",
            ]
            .map(String::from),
        );
        args.extend([
            allowed.clone(),
            "--allowedTools".into(),
            allowed,
            "--permission-mode".into(),
            "dontAsk".into(),
        ]);
    }
    args.extend(
        [
            "--disable-slash-commands",
            // One JSON event per line, so a running session can be followed in its log.
            "--output-format",
            "stream-json",
            "--verbose",
        ]
        .map(String::from),
    );
    if let Some(model) = model {
        args.extend(["--model".to_string(), model.to_string()]);
    }
    args
}

pub fn claude_review_args(schema: &str, model: Option<&str>, access: AgentAccess) -> Vec<String> {
    let mut args = isolation_args(model, access);
    args.extend(["--json-schema".to_string(), schema.to_string()]);
    args
}

pub fn claude_ask_args(session_id: &str, model: Option<&str>, access: AgentAccess) -> Vec<String> {
    let mut args = isolation_args(model, access);
    args.extend(["--resume".to_string(), session_id.to_string()]);
    args
}

/// A profile update reads nothing and is never resumed, so it gets no tools
/// and leaves no session behind.
pub fn claude_profile_args(model: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--restricted",
        "--strict-mcp-config",
        "--settings",
        r#"{"disableAllHooks":true}"#,
        "--tools",
        "",
        "--permission-mode",
        "dontAsk",
        "--disable-slash-commands",
        "--no-session-persistence",
        "--max-turns",
        "1",
        "--output-format",
        "stream-json",
        "--verbose",
    ]
    .map(String::from)
    .to_vec();
    if let Some(model) = model {
        args.extend(["--model".to_string(), model.to_string()]);
    }
    args
}

#[derive(Deserialize)]
struct ClaudeResult {
    #[serde(default)]
    subtype: String,
    #[serde(default)]
    is_error: bool,
    #[serde(default)]
    result: Option<String>,
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    structured_output: Option<serde_json::Value>,
}

/// The `result` event, the last line of a `stream-json` run; a single `json`
/// result is read too.
fn parse_claude_result(stdout: &str) -> Result<ClaudeResult, AgentError> {
    let r = parse_claude_result_any_session(stdout)?;
    if r.session_id.is_empty() {
        return Err(AgentError::MissingField("session_id"));
    }
    Ok(r)
}

fn parse_claude_result_any_session(stdout: &str) -> Result<ClaudeResult, AgentError> {
    let line = stdout
        .lines()
        .rev()
        .find(|l| serde_json::from_str::<serde_json::Value>(l).is_ok_and(|v| v["type"] == "result"))
        .unwrap_or(stdout.trim());
    let r: ClaudeResult =
        serde_json::from_str(line).map_err(|e| AgentError::InvalidOutput(e.to_string()))?;
    if r.subtype == "error_max_structured_output_retries" {
        return Err(AgentError::MaxStructuredOutputRetries);
    }
    if r.is_error || r.subtype.starts_with("error") {
        let reason = r.result.filter(|s| !s.is_empty()).unwrap_or(r.subtype);
        return Err(AgentError::Reported(reason));
    }
    Ok(r)
}

/// Reads the stdout of a review run.
pub fn parse_review_result(stdout: &str) -> Result<ReviewOutcome, AgentError> {
    let r = parse_claude_result(stdout)?;
    let output = r
        .structured_output
        .ok_or(AgentError::MissingStructuredOutput)?;
    Ok(ReviewOutcome {
        note: parse_note(&output)?,
        session_id: r.session_id,
    })
}

/// Reads the stdout of a question (`claude -p --resume ...`).
pub fn parse_ask_result(stdout: &str) -> Result<Answer, AgentError> {
    let r = parse_claude_result(stdout)?;
    let markdown = r
        .result
        .filter(|s| !s.trim().is_empty())
        .ok_or(AgentError::MissingField("result"))?;
    Ok(Answer {
        markdown,
        session_id: r.session_id,
    })
}

/// Reads the stdout of a profile update; it has no session to keep.
pub fn parse_profile_result(stdout: &str) -> Result<String, AgentError> {
    parse_claude_result_any_session(stdout)?
        .result
        .map(|s| crate::knowledge::clean_profile(&s))
        .filter(|s| !s.is_empty())
        .ok_or(AgentError::MissingField("result"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::tests::SAMPLE;

    fn assert_isolated(args: &[String]) {
        let pos = |flag: &str| args.iter().position(|a| a == flag);
        let value = |flag: &str| pos(flag).map(|i| args[i + 1].as_str());
        for flag in [
            "-p",
            "--restricted",
            "--strict-mcp-config",
            "--disable-slash-commands",
        ] {
            assert!(pos(flag).is_some(), "missing {flag}");
        }
        assert_eq!(value("--tools"), Some("Read,Grep,Glob"));
        assert_eq!(value("--allowedTools"), Some("Read,Grep,Glob"));
        assert_eq!(value("--permission-mode"), Some("dontAsk"));
        assert_eq!(value("--settings"), Some(r#"{"disableAllHooks":true}"#));
        assert_eq!(value("--output-format"), Some("stream-json"));
        assert!(pos("--verbose").is_some());
        assert!(!args.iter().any(|a| a.contains("Bash")));
        assert!(!args.iter().any(|a| a.contains("bypassPermissions")));
    }

    #[test]
    fn review_args_are_isolated() {
        let args = claude_review_args("{\"type\":\"object\"}", None, AgentAccess::default());
        assert_isolated(&args);
        assert_eq!(
            args.last().map(String::as_str),
            Some("{\"type\":\"object\"}")
        );
        assert!(!args.contains(&"--resume".to_string()));
    }

    #[test]
    fn ask_args_are_isolated() {
        let args = claude_ask_args("s1", None, AgentAccess::default());
        assert_isolated(&args);
        assert!(!args.contains(&"--json-schema".to_string()));
    }

    const COMMANDS: AgentAccess = AgentAccess {
        external_commands: true,
        network: false,
    };
    const NETWORK: AgentAccess = AgentAccess {
        external_commands: false,
        network: true,
    };

    #[test]
    fn external_commands_leave_permissions_to_claude_code() {
        for args in [
            claude_review_args("{}", None, COMMANDS),
            claude_ask_args("s1", None, COMMANDS),
        ] {
            let pos = |flag: &str| args.iter().position(|a| a == flag);
            let value = |flag: &str| pos(flag).map(|i| args[i + 1].as_str());
            for flag in [
                "-p",
                "--safe-mode",
                "--strict-mcp-config",
                "--disable-slash-commands",
            ] {
                assert!(pos(flag).is_some(), "missing {flag}");
            }
            // Only the user's settings: never the PR's project or local ones.
            assert_eq!(value("--setting-sources"), Some("user"));
            assert_eq!(value("--tools"), Some("Read,Grep,Glob,Bash"));
            // Bash is not pre-approved: the user's rules decide.
            assert_eq!(value("--allowedTools"), Some("Read,Grep,Glob"));
            assert!(pos("--restricted").is_none());
            assert!(pos("--permission-mode").is_none());
            assert!(!args.iter().any(|a| a.contains("bypassPermissions")));
        }
    }

    #[test]
    fn network_tools_are_added_and_pre_approved() {
        let pos = |args: &[String], flag: &str| args.iter().position(|a| a == flag);
        let value = |args: &[String], flag: &str| pos(args, flag).map(|i| args[i + 1].clone());
        // Still restricted: only the web tools are added.
        let args = claude_review_args("{}", None, NETWORK);
        assert!(pos(&args, "--restricted").is_some());
        assert_eq!(
            value(&args, "--permission-mode").as_deref(),
            Some("dontAsk")
        );
        assert_eq!(
            value(&args, "--tools").as_deref(),
            Some("Read,Grep,Glob,WebFetch,WebSearch")
        );
        assert_eq!(
            value(&args, "--allowedTools").as_deref(),
            Some("Read,Grep,Glob,WebFetch,WebSearch")
        );
        assert!(!args.iter().any(|a| a.contains("Bash")));

        let both = AgentAccess {
            external_commands: true,
            network: true,
        };
        let args = claude_ask_args("s1", None, both);
        assert_eq!(value(&args, "--setting-sources").as_deref(), Some("user"));
        assert_eq!(
            value(&args, "--tools").as_deref(),
            Some("Read,Grep,Glob,WebFetch,WebSearch,Bash")
        );
        assert_eq!(
            value(&args, "--allowedTools").as_deref(),
            Some("Read,Grep,Glob,WebFetch,WebSearch")
        );
    }

    #[test]
    fn isolated_args_have_no_network_tools() {
        for args in [
            claude_review_args("{}", None, AgentAccess::default()),
            claude_ask_args("s1", None, COMMANDS),
        ] {
            assert!(
                !args
                    .iter()
                    .any(|a| a.contains("WebFetch") || a.contains("WebSearch"))
            );
        }
    }

    #[test]
    fn profile_args_have_no_tools_and_no_session() {
        let args = claude_profile_args(Some("haiku"));
        let pos = |flag: &str| args.iter().position(|a| a == flag);
        let value = |flag: &str| pos(flag).map(|i| args[i + 1].as_str());
        for flag in [
            "-p",
            "--restricted",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--no-session-persistence",
        ] {
            assert!(pos(flag).is_some(), "missing {flag}");
        }
        assert_eq!(value("--tools"), Some(""));
        assert_eq!(value("--settings"), Some(r#"{"disableAllHooks":true}"#));
        assert_eq!(value("--max-turns"), Some("1"));
        assert_eq!(value("--model"), Some("haiku"));
        assert!(pos("--allowedTools").is_none());
        assert!(pos("--resume").is_none());
    }

    #[test]
    fn parse_profile_needs_no_session() {
        let out = r#"{"type":"result","subtype":"success","is_error":false,"result":"```md\n## Familiar\n- Rust\n```"}"#;
        assert_eq!(parse_profile_result(out).unwrap(), "## Familiar\n- Rust");
        let empty = r#"{"type":"result","subtype":"success","is_error":false,"result":"  "}"#;
        assert!(matches!(
            parse_profile_result(empty),
            Err(AgentError::MissingField("result"))
        ));
    }

    #[test]
    fn ask_args_include_resume() {
        let args = claude_ask_args("abc-123", None, AgentAccess::default());
        let i = args.iter().position(|a| a == "--resume").unwrap();
        assert_eq!(args[i + 1], "abc-123");
    }

    #[test]
    fn a_model_is_passed_only_when_set() {
        let args = claude_ask_args("s1", Some("sonnet"), AgentAccess::default());
        let i = args.iter().position(|a| a == "--model").unwrap();
        assert_eq!(args[i + 1], "sonnet");
        let args = claude_review_args("{}", Some("claude-opus-5-5"), AgentAccess::default());
        assert_isolated(&args);
        assert_eq!(args.last().map(String::as_str), Some("{}"));
        assert!(args.contains(&"claude-opus-5-5".to_string()));
        assert!(
            !claude_review_args("{}", None, AgentAccess::default())
                .contains(&"--model".to_string())
        );
    }

    fn stdout(fields: &str) -> String {
        format!(r#"{{"type":"result","session_id":"s1",{fields}}}"#)
    }

    #[test]
    fn parse_result_from_a_stream() {
        let note = serde_json::from_str::<serde_json::Value>(SAMPLE).unwrap();
        let out = format!(
            "{}\n{}\n{}\n",
            r#"{"type":"system","subtype":"init","session_id":"s1"}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Looking"}]}}"#,
            stdout(&format!(
                r#""subtype":"success","is_error":false,"structured_output":{note}"#
            ))
        );
        let outcome = parse_review_result(&out).unwrap();
        assert_eq!(outcome.session_id, "s1");
    }

    #[test]
    fn parse_result_success() {
        let out = stdout(&format!(
            r#""subtype":"success","is_error":false,"result":"","structured_output":{SAMPLE}"#
        ));
        let outcome = parse_review_result(&out).unwrap();
        assert_eq!(outcome.session_id, "s1");
        assert!(!outcome.note.review_points.is_empty());

        let answer = parse_ask_result(&stdout(
            r#""subtype":"success","is_error":false,"result":"**Yes**""#,
        ))
        .unwrap();
        assert_eq!(answer.markdown, "**Yes**");
        assert_eq!(answer.session_id, "s1");
    }

    #[test]
    fn parse_result_is_error() {
        let out = stdout(r#""subtype":"success","is_error":true,"result":"API error""#);
        assert!(
            matches!(parse_review_result(&out), Err(AgentError::Reported(r)) if r == "API error")
        );
        assert!(matches!(
            parse_ask_result(&out),
            Err(AgentError::Reported(_))
        ));
        assert!(matches!(
            parse_review_result("not json"),
            Err(AgentError::InvalidOutput(_))
        ));
    }

    #[test]
    fn parse_result_missing_structured_output() {
        let out = stdout(r#""subtype":"success","is_error":false,"result":"done""#);
        assert!(matches!(
            parse_review_result(&out),
            Err(AgentError::MissingStructuredOutput)
        ));
        let bad =
            stdout(r#""subtype":"success","is_error":false,"structured_output":{"summary":1}"#);
        assert!(matches!(
            parse_review_result(&bad),
            Err(AgentError::Note(_))
        ));
    }

    #[test]
    fn parse_result_without_session_keeps_reason() {
        let out = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"Invalid API key"}"#;
        assert!(
            matches!(parse_ask_result(out), Err(AgentError::Reported(r)) if r == "Invalid API key")
        );
        let ok = r#"{"type":"result","subtype":"success","is_error":false,"result":"hi"}"#;
        assert!(matches!(
            parse_ask_result(ok),
            Err(AgentError::MissingField("session_id"))
        ));
    }

    #[test]
    fn parse_ask_result_empty_fails() {
        let out = stdout(r#""subtype":"success","is_error":false"#);
        assert!(matches!(
            parse_ask_result(&out),
            Err(AgentError::MissingField("result"))
        ));
    }

    #[test]
    fn parse_result_max_retries() {
        let out = stdout(r#""subtype":"error_max_structured_output_retries","is_error":true"#);
        assert!(matches!(
            parse_review_result(&out),
            Err(AgentError::MaxStructuredOutputRetries)
        ));
    }
}
