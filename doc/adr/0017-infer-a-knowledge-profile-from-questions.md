# 17. Infer a knowledge profile from questions

Date: 2026-12-10

## Status

Accepted

## Context

The user wants first-pass reviews and answers to fit what they already know, inferred from the questions they ask in the agent conversations. Two ways were weighed.

Claude Code's auto memory lets Claude write notes, including a `user` kind about the user's expertise, under `~/.claude/projects/<project>/memory/` and loads `MEMORY.md` at the start of each session. It does not fit periscope: the agent runs with `--restricted` and only `Read,Grep,Glob` (ADR 7, ADR 8), so it cannot write memory without giving a PR-reading agent a write tool; the memory directory is per git repository, so what the user knows would be split across the reviewed repositories; and whether and what Claude saves is up to Claude. The memory of the claude.ai apps is not reachable from `claude -p`.

## Decision

- periscope keeps its own profile, `knowledge.md` in the config directory beside `settings.json`, as Markdown the user may edit. `knowledge.json` in the data directory records the `asked_at` of the newest question folded in.
- Once three answered questions are newer than that mark, periscope runs one profile update: `claude -p --restricted --tools "" --no-session-persistence --max-turns 1` in an empty directory, with the current profile and the new questions (with their `owner/repo`) on stdin, and saves the Markdown it returns. It uses the question model, runs outside the job queue because it touches no worktree, and does not start while automatic reviews are paused (ADR 16).
- The profile, cut to 2000 characters, is added after the user's review prompt in a first-pass review, and before the question text of each question. Questions resume the review session, whose system prompt is fixed at its first request, so `--append-system-prompt` would not reach them.
- A `knowledge_profile` setting, on by default, turns off both the updates and the use of the profile.

## Consequences

- Each update is one more Claude Code run on the user's plan, about one per three questions.
- The profile is only as good as the questions; the update is told not to mark a topic as unfamiliar from a single question, and the user can correct the file.
- An update that finishes while the user is editing the profile in Settings is kept unless the user changed the text; then the user's text wins.
- Questions of PRs whose records were removed before an update are not folded in.
