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
}

/// Flags that keep the agent read-only and ignore the PR's own Claude Code config.
/// The prompt goes on stdin because `--tools` takes a variable number of values.
fn isolation_args(model: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--restricted",
        "--strict-mcp-config",
        "--settings",
        r#"{"disableAllHooks":true}"#,
        "--tools",
        "Read,Grep,Glob",
        "--allowedTools",
        "Read,Grep,Glob",
        "--permission-mode",
        "dontAsk",
        "--disable-slash-commands",
        // One JSON event per line, so a running session can be followed in its log.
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

pub fn claude_review_args(schema: &str, model: Option<&str>) -> Vec<String> {
    let mut args = isolation_args(model);
    args.extend(["--json-schema".to_string(), schema.to_string()]);
    args
}

pub fn claude_ask_args(session_id: &str, model: Option<&str>) -> Vec<String> {
    let mut args = isolation_args(model);
    args.extend(["--resume".to_string(), session_id.to_string()]);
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
    if r.session_id.is_empty() {
        return Err(AgentError::MissingField("session_id"));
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
        let args = claude_review_args("{\"type\":\"object\"}", None);
        assert_isolated(&args);
        assert_eq!(
            args.last().map(String::as_str),
            Some("{\"type\":\"object\"}")
        );
        assert!(!args.contains(&"--resume".to_string()));
    }

    #[test]
    fn ask_args_are_isolated() {
        let args = claude_ask_args("s1", None);
        assert_isolated(&args);
        assert!(!args.contains(&"--json-schema".to_string()));
    }

    #[test]
    fn ask_args_include_resume() {
        let args = claude_ask_args("abc-123", None);
        let i = args.iter().position(|a| a == "--resume").unwrap();
        assert_eq!(args[i + 1], "abc-123");
    }

    #[test]
    fn a_model_is_passed_only_when_set() {
        let args = claude_ask_args("s1", Some("sonnet"));
        let i = args.iter().position(|a| a == "--model").unwrap();
        assert_eq!(args[i + 1], "sonnet");
        let args = claude_review_args("{}", Some("claude-opus-5-5"));
        assert_isolated(&args);
        assert_eq!(args.last().map(String::as_str), Some("{}"));
        assert!(args.contains(&"claude-opus-5-5".to_string()));
        assert!(!claude_review_args("{}", None).contains(&"--model".to_string()));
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
