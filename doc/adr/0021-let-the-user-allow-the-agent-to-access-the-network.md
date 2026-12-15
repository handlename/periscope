# 21. Let the user allow the agent to access the network

Date: 2026-12-15

## Status

Accepted

Amends [7. Isolate the agent from pull request content](0007-isolate-the-agent-from-pull-request-content.md)

## Context

ADR 7 gives reviews and questions Read, Grep, and Glob only, so the agent cannot open the design documents, specs, or issues that a PR links to. The user asked on 2026-12-15 for a setting, off by default, that lets review sessions access the network for such documents.

ADR 20 already lets the user give the agent Bash, with the user's own Claude Code settings deciding which commands run. A network switch is separate from it: reading a web page should not require letting the agent run commands.

Network access adds one risk the read-only agent does not have: a diff can carry instructions that steer the agent to put what it read (the diff, other files in the worktree) into a URL it fetches.

## Decision

Add `allow_network` to the settings, off by default, as a switch in Settings › Claude next to the commands switch.

While it is on, reviews and questions also get Claude Code's web tools, `WebFetch` and `WebSearch`. Both are added to `--tools` and pre-approved in `--allowedTools`:

- With commands off, the flags of ADR 7 are otherwise unchanged (`--restricted`, `dontAsk`), so the two web tools are the only addition. No settings file is loaded, so pre-approving them is the only way they can run.
- With commands on (ADR 20), the user's settings are loaded; a deny rule there (for example `WebFetch(domain:…)`) still wins over the pre-approval.

Network access writes nothing to the worktree, so the check that the worktree is unchanged after a job stays on while only the network is allowed.

Bash's own network access (`curl`, for example) is not governed by this switch: with commands on, the user's Claude Code settings and sandbox decide it, as ADR 20 says.

Knowledge profile updates keep their no-tool flags. The session log shows the URL of each fetch and the query of each search.

## Consequences

- The agent can read public pages, but not pages that need the user to sign in: WebFetch carries no browser session or credentials. Documents behind a login (Notion, Google Docs, internal wikis) would need MCP servers, which `--strict-mcp-config` keeps off. That is a separate decision.
- A PR can steer the agent to send what it read to a URL. The Settings hint says so and tells the user to turn the switch on only for PRs from people they trust.
- Flag behavior can change with Claude Code releases, as ADR 7 notes.

## Results (2026-12-15, Claude Code 2.1.347)

Run in an empty directory on the user's Mac (haiku):

- Network on, commands off: the init event listed Glob, Grep, Read, WebFetch, and WebSearch in `dontAsk` mode. WebFetch fetched `https://example.com` and WebSearch ran a query, neither denied, so `--restricted` does not remove the web tools when `--tools` names them.
- Network off: the init event listed Glob, Grep, and Read only, and the agent reported that it had no WebFetch.
- Network and commands on: the init event listed Bash and the two web tools, the permission mode was the user's own (`auto`), and WebFetch ran.
