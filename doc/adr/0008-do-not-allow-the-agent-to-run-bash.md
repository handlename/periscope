# 8. Do not allow the agent to run Bash

Date: 2026-12-07

## Status

Accepted

## Context

The spec allows Read, Grep, Glob, and read-only Bash such as `git log`, `git diff`, and `git show`. Those git commands can still write files (`--output=<file>`, `-o`, aliases, `-c core.pager=...`), so a deny list would have to enumerate every write path, and one gap breaks AC-8.

Options considered:

- A. Read, Grep, and Glob only. The app computes the git information the agent needs (commit list from REST `/pulls/{n}/commits`, changed files, diff) and puts it in the prompt.
- B. Allow `Bash(git log *)` and similar, and deny write options with rules.

## Decision

Use option A. This is a deliberate narrowing of the spec (spec deviation SD-1). The user approved SD-1 on 2026-12-07.

`build_review_prompt` puts the diff in the prompt up to 200 KB; files past the limit, or without a patch (very large or binary), are listed by name with an instruction to read them with Read.

## Consequences

- No write path through git exists, by construction.
- The agent cannot walk history or blame on its own; note quality depends on what the app provides.

## Follow-ups (M2-1)

Compare note quality on two or three real PRs between option A and a middle option (the app adds a `git log --follow -n 20 -- <file>` summary per changed file). Record the result here. If quality falls short, add more git information to the prompt; do not return to option B. If the middle option is adopted, add `git -C <wt> log --follow` to the git operations table as a read-only companion to fetch and worktree.
