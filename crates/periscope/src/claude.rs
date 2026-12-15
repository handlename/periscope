use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use periscope_core::agent::{
    AgentError, AgentRunner, Answer, AskRequest, ProfileRequest, ReviewOutcome, ReviewRequest,
    claude_ask_args, claude_profile_args, claude_review_args, parse_ask_result,
    parse_profile_result, parse_review_result,
};

use crate::process::{self, Output, ProcessError};

/// Runs Claude Code (`claude -p`) with the isolation flags of ADR 7.
/// The prompt or question goes on stdin.
pub struct ClaudeCodeRunner {
    bin: Option<PathBuf>,
    path_env: OsString,
}

impl ClaudeCodeRunner {
    pub fn new(bin: Option<PathBuf>, path_env: impl Into<OsString>) -> Self {
        Self {
            bin,
            path_env: path_env.into(),
        }
    }

    /// Logged at startup, because the isolation flags were verified against one version.
    pub fn version(&self) -> Option<String> {
        let out = self
            .run(
                &["--version".to_string()],
                None,
                Vec::new(),
                Duration::from_secs(10),
                None,
            )
            .ok()?;
        out.status.success().then(|| out.stdout.trim().to_string())
    }

    fn run(
        &self,
        args: &[String],
        cwd: Option<&std::path::Path>,
        stdin: Vec<u8>,
        timeout: Duration,
        log: Option<&std::path::Path>,
    ) -> Result<Output, AgentError> {
        let bin = self
            .bin
            .as_ref()
            .ok_or_else(|| AgentError::NotFound("claude".into()))?;
        let mut cmd = Command::new(bin);
        cmd.args(args).env("PATH", &self.path_env);
        if let Some(cwd) = cwd {
            cmd.current_dir(cwd);
        }
        process::run_logged(cmd, stdin, timeout, log).map_err(|e| match e {
            ProcessError::Timeout(t) => AgentError::Timeout(t),
            ProcessError::Spawn { program, source } => {
                AgentError::NotFound(format!("{program}: {source}"))
            }
            ProcessError::Wait(e) => AgentError::Exit {
                status: "unknown".into(),
                stderr: e.to_string(),
            },
        })
    }
}

/// claude prints its JSON result even when it exits non-zero, so the result is
/// parsed first and the exit status only explains output that is not JSON.
fn parse_or_exit<T>(
    out: Output,
    parse: impl Fn(&str) -> Result<T, AgentError>,
) -> Result<T, AgentError> {
    match parse(&out.stdout) {
        Err(AgentError::InvalidOutput(_)) if !out.status.success() => Err(AgentError::Exit {
            status: out.status.to_string(),
            stderr: out.stderr.trim().to_string(),
        }),
        other => other,
    }
}

impl AgentRunner for ClaudeCodeRunner {
    fn review(&self, req: &ReviewRequest) -> Result<ReviewOutcome, AgentError> {
        let out = self.run(
            &claude_review_args(&req.schema, req.model.as_deref(), req.access),
            Some(&req.cwd),
            req.prompt.clone().into_bytes(),
            req.timeout,
            req.log.as_deref(),
        )?;
        parse_or_exit(out, parse_review_result)
    }

    fn ask(&self, req: &AskRequest) -> Result<Answer, AgentError> {
        let out = self.run(
            &claude_ask_args(&req.session_id, req.model.as_deref(), req.access),
            Some(&req.cwd),
            req.question.clone().into_bytes(),
            req.timeout,
            req.log.as_deref(),
        )?;
        parse_or_exit(out, parse_ask_result)
    }

    fn profile(&self, req: &ProfileRequest) -> Result<String, AgentError> {
        let out = self.run(
            &claude_profile_args(req.model.as_deref()),
            Some(&req.cwd),
            req.prompt.clone().into_bytes(),
            req.timeout,
            req.log.as_deref(),
        )?;
        parse_or_exit(out, parse_profile_result)
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use super::*;
    use periscope_core::agent::AgentAccess;
    use periscope_core::note::REVIEW_NOTE_SCHEMA;

    /// A stand-in for `claude` that records its args, stdin and cwd, then prints `body`.
    fn stub(dir: &Path, body: &str, exit: i32) -> PathBuf {
        let script = dir.join("claude");
        let out = dir.join("out.json");
        std::fs::write(&out, body).unwrap();
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > {d}/args\ncat > {d}/stdin\npwd > {d}/cwd\ncat {out}\nexit {exit}\n",
                d = dir.display(),
                out = out.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    fn sample_note() -> String {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../periscope-core/fixtures/review_note.json"
        ))
        .unwrap()
    }

    #[test]
    fn review_passes_prompt_on_stdin_in_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let wt = tempfile::tempdir().unwrap();
        let body = format!(
            r#"{{"type":"result","subtype":"success","is_error":false,"session_id":"s9","structured_output":{}}}"#,
            sample_note()
        );
        let runner = ClaudeCodeRunner::new(Some(stub(dir.path(), &body, 0)), "/usr/bin:/bin");
        let outcome = runner
            .review(&ReviewRequest {
                cwd: wt.path().to_path_buf(),
                prompt: "Review this".into(),
                schema: REVIEW_NOTE_SCHEMA.into(),
                model: None,
                timeout: Duration::from_secs(10),
                log: Some(dir.path().join("logs/review.log")),
                access: AgentAccess::default(),
            })
            .unwrap();
        assert_eq!(outcome.session_id, "s9");
        let log = std::fs::read_to_string(dir.path().join("logs/review.log")).unwrap();
        let (ms, event) = log.lines().next().unwrap().split_once('\t').unwrap();
        assert!(ms.parse::<u64>().is_ok());
        assert!(event.contains(r#""session_id":"s9""#));
        let read = |f: &str| std::fs::read_to_string(dir.path().join(f)).unwrap();
        assert_eq!(read("stdin"), "Review this");
        assert!(read("args").lines().any(|a| a == "--restricted"));
        assert_eq!(
            Path::new(read("cwd").trim()).canonicalize().unwrap(),
            wt.path().canonicalize().unwrap()
        );
    }

    #[test]
    fn ask_resumes_session() {
        let dir = tempfile::tempdir().unwrap();
        let body = r#"{"type":"result","subtype":"success","is_error":false,"session_id":"s1","result":"Because."}"#;
        let runner = ClaudeCodeRunner::new(Some(stub(dir.path(), body, 0)), "/usr/bin:/bin");
        let answer = runner
            .ask(&AskRequest {
                cwd: dir.path().to_path_buf(),
                session_id: "s1".into(),
                question: "Why?".into(),
                model: Some("sonnet".into()),
                timeout: Duration::from_secs(10),
                log: None,
                access: AgentAccess::default(),
            })
            .unwrap();
        assert_eq!(answer.markdown, "Because.");
        let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
        assert!(args.contains("--resume\ns1\n"));
        assert!(args.contains("--model\nsonnet\n"));
    }

    #[test]
    fn broken_output_and_exit_status() {
        let dir = tempfile::tempdir().unwrap();
        let req = ReviewRequest {
            cwd: dir.path().to_path_buf(),
            prompt: String::new(),
            schema: "{}".into(),
            model: None,
            timeout: Duration::from_secs(10),
            log: None,
            access: AgentAccess::default(),
        };
        let runner = ClaudeCodeRunner::new(Some(stub(dir.path(), "not json", 0)), "/usr/bin:/bin");
        assert!(matches!(
            runner.review(&req),
            Err(AgentError::InvalidOutput(_))
        ));
        let runner = ClaudeCodeRunner::new(Some(stub(dir.path(), "boom", 2)), "/usr/bin:/bin");
        assert!(matches!(runner.review(&req), Err(AgentError::Exit { .. })));
        let error = r#"{"type":"result","subtype":"success","is_error":true,"session_id":"s","result":"Credit balance is too low"}"#;
        let runner = ClaudeCodeRunner::new(Some(stub(dir.path(), error, 1)), "/usr/bin:/bin");
        assert!(
            matches!(runner.review(&req), Err(AgentError::Reported(r)) if r.contains("Credit"))
        );
    }

    #[test]
    fn missing_binary() {
        let runner = ClaudeCodeRunner::new(None, "");
        let req = AskRequest {
            cwd: "/".into(),
            session_id: "s".into(),
            question: "q".into(),
            model: None,
            timeout: Duration::from_secs(1),
            log: None,
            access: AgentAccess::default(),
        };
        assert!(matches!(runner.ask(&req), Err(AgentError::NotFound(_))));
        assert_eq!(runner.version(), None);
    }
}
