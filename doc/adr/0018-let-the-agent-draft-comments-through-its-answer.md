# 18. Let the agent draft comments through its answer

Date: 2026-12-11

## Status

Accepted

## Context

The user wants to ask the agent, from the agent conversations, to put comments on lines of the diff. The agent cannot reach periscope or GitHub: it runs with `--restricted`, `--strict-mcp-config` and only `Read,Grep,Glob` (ADR 7, ADR 8). Ways weighed:

- An MCP server in periscope with an "add draft comment" tool. It would be the first MCP server the agent starts, next to a worktree whose content the PR author controls; ADR 7's isolation is easier to keep with none.
- `--json-schema` on questions, with the answer and the comments as fields. Every answer would become structured output, the schema with `--resume` was never part of the M2-1 canary, and a question that asks for no comments would pay for it too.
- A fenced block in the Markdown answer, which periscope reads.

## Decision

- Each question ends with short instructions (`agent_comments::instructions`): only when the reviewer asks for comments on the diff, end the answer with a ` ```periscope-comments ` block holding a JSON array of `{path, line, start_line?, side?, start_side?, body}`. They go with every question because questions resume sessions that may predate them.
- periscope takes the last such block out of the answer. Each comment is checked against the PR's files from GitHub (fetched only when the block has comments): the file must have a patch, the lines must be in it on their side, and the first and last line of a range must be in one hunk, in order. Comments that pass are added as draft comments on the head the question was answered on. They go out only when the user submits a review, as drafts written by hand do.
- The stored answer ends with a list of the comments added and of those left out with the reason, each body quoted, so nothing the agent wrote is lost.
- A block that is not a JSON array of comments, or a diff that cannot be fetched, leaves the answer whole and adds no drafts; the answer says why.

## Consequences

- Nothing new reaches the agent's process: no tool, no MCP server, no flag.
- The instructions cost a few hundred characters per question.
- The lines are checked against the PR's current diff while the agent read the reviewed head. When the head moved since the review, a comment may land on the wrong line; such drafts count as written on an older head, which the review form already warns about.
- Drafts live in memory, as before; the list in the answer stays in the question history after a restart.
