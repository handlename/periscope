# 6. Abstract the agent behind AgentRunner and rely on session resume for context

Date: 2026-12-07

## Status

Accepted

## Context

The spec asks for the agent call to be abstracted so another CLI or API could replace Claude Code later, while the first release implements Claude Code only. It also says context is left to the agent's session resume; periscope keeps no agent-independent context.

## Decision

- `trait AgentRunner: Send + Sync` with `review(&ReviewRequest) -> Result<ReviewOutcome, AgentError>` and `ask(&AskRequest) -> Result<Answer, AgentError>`. Requests carry the working directory, prompt or question, and timeout; outcomes carry the note or Markdown answer and the session ID. Callers hold `Arc<dyn AgentRunner>`.
- `ClaudeCodeRunner` is the only implementation. Argument building (`claude_review_args`, `claude_ask_args`) and result parsing (`parse_claude_result`) are pure functions in core.
- Every first-pass review starts a new session and overwrites `PrRecord.session_id`. Questions resume the session stored when the job starts, and the returned session ID is saved again. The question history shows a "since the review of head xxxxxxx" divider.
- `AgentRunner` is the only trait the plan adds.

## Consequences

- Replacing the agent means a new `AgentRunner`; earlier sessions do not carry over (a spec Non-Goal).
- Questions about an older head lose that head's session once a newer review runs.
- Tests use a `FakeRunner` in the shell crate's test module.

## Note language

Decided by the user on 2026-12-08: the agent writes review notes in the UI language. `build_review_prompt` takes `Settings.locale` and tells the agent to write every prose field in English or Japanese, keeping code, identifiers and paths as they are. A note written before the language is switched is kept as it is, not rewritten. Answers to questions are not given a language; the agent answers in the language of the question.
