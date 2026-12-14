# 8. Do not allow the agent to run Bash

Date: 2026-12-07

## Status

Accepted

Amended by [20. Let the user allow the agent to run commands](0020-let-the-user-allow-the-agent-to-run-commands.md)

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

### Results (2026-12-08, Claude Code 2.1.339)

Three of the user's own merged PRs in two small repositories (TypeScript and Rust; 5–9 changed files, 9–18 KB of patches, one commit each) were reviewed once with option A and once with the middle option. The middle option added a `git log --follow -n 20` summary on the base commit for each changed file, about 3–4 KB per PR. Both used the isolation flags of ADR 7 and the prompt from `build_review_prompt`.

- All six runs succeeded, and every `structured_output` parsed with `parse_note`. Each run took 33–69 s and cost $0.20–0.36. The middle option was not cheaper or faster.
- The main findings matched between the options on every PR. Each note named the same central risk in its focus, and 4–7 review points per note mostly overlapped. The differences were in which secondary points appeared and in their severity, which looks like run-to-run variance.
- No note from the middle option cited or relied on the history summary. Points that needed context outside the diff (a sibling parser in another language, the supersession chain of the reviewed repository's ADRs) came from the agent reading the worktree with Read and Grep, in both options.
- The worktree stayed clean after every run.

Decision: keep option A, and do not add the middle option. This is a small sample of small PRs. If notes on long-lived or large PRs miss history the reviewer needs, revisit by adding more app-computed git information to the prompt, still without Bash.

