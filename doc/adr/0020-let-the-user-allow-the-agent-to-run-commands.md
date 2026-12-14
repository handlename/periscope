# 20. Let the user allow the agent to run commands

Date: 2026-12-14

## Status

Accepted

Amends [7. Isolate the agent from pull request content](0007-isolate-the-agent-from-pull-request-content.md) and [8. Do not allow the agent to run Bash](0008-do-not-allow-the-agent-to-run-bash.md)

## Context

ADR 8 keeps the agent to Read, Grep, and Glob, and ADR 7 runs it with `--restricted`, which removes the tools that run commands and ignores every settings file. The user asked on 2026-12-14 for a setting, off by default, that lets the agent run external commands such as Bash, with the control over which commands run left to the agent harness (Claude Code) instead of periscope.

The PR's own content must still not configure the agent: its `.claude/settings.json`, hooks, `.mcp.json`, skills, and `CLAUDE.md` stay ignored either way.

## Decision

Add `allow_external_commands` to the settings, off by default, as a switch in Settings › Claude.

While it is off, the flags of ADR 7 are unchanged.

While it is on, reviews and questions run with:

```
claude -p --safe-mode --setting-sources user --strict-mcp-config
  --tools "Read,Grep,Glob,Bash" --allowedTools "Read,Grep,Glob"
  --disable-slash-commands --output-format stream-json --verbose
```

- `--setting-sources user` loads the user's own settings (`~/.claude/settings.json`), so its permission rules and sandbox decide which Bash commands run. The PR's project and local settings are not loaded.
- `--safe-mode` keeps `CLAUDE.md`, skills, hooks, MCP servers, plugins, and custom commands off, while permissions work normally. The user's own hooks do not run either.
- Bash is made available but not pre-approved, and no `--permission-mode` is passed, so the user's `defaultMode` and rules apply. In `-p` mode a command no rule allows is denied.
- `--strict-mcp-config` and `--disable-slash-commands` stay as in ADR 7.
- The check that the worktree is unchanged after a job is skipped, since allowed commands may write (build output, for example). The next job still checks out the head with `--force` and runs `git clean -ffdx` first.
- Knowledge profile updates keep their no-tool flags.

## Consequences

- A user whose `defaultMode` is `auto` gets auto mode: commands no rule allows can still run when Claude Code's classifier allows them. The Settings hint says so.
- With the setting on, what the agent can do is what the user's Claude Code settings allow. A diff can carry instructions that steer the agent, so the Settings hint tells the user to allow only commands they trust.
- File tools are no longer confined to the worktree by `--restricted`; the user's permission rules govern reads outside it.
- Flag behavior can change with Claude Code releases, as ADR 7 notes.

## Results (2026-12-14, Claude Code 2.1.347)

A canary directory had a `CLAUDE.md` with a codeword, `.claude/settings.json` with Bash allow rules, `defaultMode: bypassPermissions` and a SessionStart hook that touches a file, and a `.mcp.json` server that touches a file. Run with the flags above on the user's Mac (haiku):

- The agent did not know the codeword, and neither the hook nor the MCP server ran.
- The init event listed Bash, Glob, Grep, and Read, and the permission mode was the user's own `auto`, not the PR's `bypassPermissions`.
- `echo` and `touch` both ran, allowed by auto mode, with or without an extra allow rule.
