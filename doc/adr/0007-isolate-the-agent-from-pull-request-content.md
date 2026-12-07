# 7. Isolate the agent from pull request content

Date: 2026-12-07

## Status

Accepted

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
- After every job the app checks that `git status --porcelain --ignored` in the worktree is empty and marks the job failed otherwise.
- Argument building is fixed by tests in core.

## Consequences

- `CLAUDE.md` in the PR may still be read (unless `--safe-mode` can be combined). With no write or execution tools, the risk is limited to prompt injection degrading the note.
- `git status` cannot see writes outside the worktree; file tools are confined to it and there are no execution tools.
- Flag behavior can change with Claude Code releases. The CLI version is logged at startup and the canary experiment is repeated after upgrades.

## Follow-ups (M2-1)

The canary experiment (a worktree with hooks, `.mcp.json`, skills, and `CLAUDE.md` that each write a canary file if run) confirms nothing runs. It also settles: whether the `disableAllHooks` key is valid, whether `CLAUDE.md` is read under `--restricted`, whether `--safe-mode` can be combined, and whether `-p --resume` returns the same session ID. Results are appended here.
