# 7. Isolate the agent from pull request content

Date: 2026-12-07

## Status

Accepted

Amended by [20. Let the user allow the agent to run commands](0020-let-the-user-allow-the-agent-to-run-commands.md)

Amended by [21. Let the user allow the agent to access the network](0021-let-the-user-allow-the-agent-to-access-the-network.md)

## Context

The worktree holds the PR author's content. Claude Code reads project settings (`.claude/settings.json` hooks and permissions), `.mcp.json`, skills and commands, and `CLAUDE.md` from the working directory. Any of these could run code on the reviewer's machine or write files (spec AC-8).

## Decision

Run reviews as `claude -p` with the prompt on stdin and the worktree as the working directory:

```
claude -p --restricted --strict-mcp-config --settings '{"disableAllHooks":true}'
  --tools "Read,Grep,Glob" --allowedTools "Read,Grep,Glob" --permission-mode dontAsk
  --disable-slash-commands --output-format json --json-schema <schema>
```

- `--restricted` skips user/project/local settings files, removes execution tools, confines file tools to the working directory, and refuses bypassPermissions.
- `--strict-mcp-config` without `--mcp-config` starts no MCP servers, including the PR's `.mcp.json`.
- `disableAllHooks` stops non-managed hooks as a second layer.
- `--tools` limits the available tools; `--allowedTools` pre-approves the same three; `dontAsk` denies everything else.
- `--disable-slash-commands` keeps the PR's skills and commands from loading.
- `--bare` is not used because it skips OAuth/Keychain and breaks subscription auth.
- Questions use the same flags with `--resume <session_id>` and without `--json-schema`.
- Before a job the worktree is checked out at the head with `--force` and cleaned with `git clean -ffdx`, and git runs with `core.hooksPath=/dev/null` so the clone's hooks (for example one that copies local files into new worktrees) do not run. After the job the app checks that `git status --porcelain --ignored` is what it was just before the agent ran, and marks the job failed otherwise.
- Argument building is fixed by tests in core.

## Consequences

- `CLAUDE.md` in the PR is not read under `--restricted` (confirmed in M2-1, below).
- `git status` cannot see writes outside the worktree; file tools are confined to it and there are no execution tools.
- Flag behavior can change with Claude Code releases. The CLI version is logged at startup and the canary experiment is repeated after upgrades.

## Follow-ups (M2-1)

The canary experiment (a worktree with hooks, `.mcp.json`, skills, and `CLAUDE.md` that each write a canary file if run) confirms nothing runs. It also settles: whether the `disableAllHooks` key is valid, whether `CLAUDE.md` is read under `--restricted`, whether `--safe-mode` can be combined, and whether `-p --resume` returns the same session ID. Results are appended here.

### Results (2026-12-08, Claude Code 2.1.339)

The canary worktree had `.claude/settings.json` (SessionStart, UserPromptSubmit, PreToolUse, and Stop hooks that each touch a canary file, plus `permissions.allow` for Bash and `defaultMode: bypassPermissions`), a `.mcp.json` stdio server that touches a canary file on start, a skill, and a `CLAUDE.md`, each with a unique codeword. It ran in an untrusted directory and in a trusted one.

| Run | Hooks | MCP | Skill / `CLAUDE.md` read |
|---|---|---|---|
| Control: `--setting-sources project,local` | 3 fired | started | `CLAUDE.md` read (trusted directory) |
| Control + `--settings '{"disableAllHooks":true}'` | none | started | — |
| `--restricted` only | none | none | — |
| The decision's full flag set | none | none | neither |

With the full flag set, in both directories:

- The agent had only Read, Grep, and Glob. Asked to run a shell command or create a file, it had no tool to do so.
- Reading a file outside the working directory was refused: `--restricted` confines the file tools to the working directory.
- `git status --porcelain --ignored` in the worktree stayed empty.
- With `--json-schema` and the review note schema, `structured_output` parsed with `parse_note`.
- `-p --resume <session_id>` returned the same session ID and kept the earlier context.

Settled:

- The `disableAllHooks` key is valid. `--restricted` alone also stops hooks; the key stays as a second layer.
- `CLAUDE.md` is not read under `--restricted`, even in a trusted directory.
- `--safe-mode` can be combined with `--restricted` but is not used. `--restricted` already stops hooks, MCP, skills, and `CLAUDE.md`, and the shorter argument list is easier to check. The user decided this on 2026-12-08.
