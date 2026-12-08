# 5. Store data as JSON under Application Support

Date: 2026-12-07

## Status

Accepted

## Context

periscope stores settings, one record per PR (note, session ID, reviewed and attempted heads, worktree presence, questions, last error), the GitHub PAT, and one git worktree per PR. The data is tens of PRs.

Options considered: JSON files, SQLite.

## Decision

- Settings: `~/.config/periscope/settings.json` (`$XDG_CONFIG_HOME/periscope` when set), with `keymap.json` beside it, so they can be kept with other dotfiles. Earlier versions kept `settings.json` under Application Support; it is copied on the first start. The PAT is not stored here.
- PR records: `~/Library/Application Support/periscope/prs/{owner}__{repo}__{number}.json`. Records are kept when a PR leaves the query, so question history survives.
- Worktrees: `~/Library/Application Support/periscope/worktrees/{owner}/{repo}/{number}/`, detached. PR heads are fetched into the private ref `refs/periscope/pr/{n}` so FETCH_HEAD and the user's branches are untouched.
- PAT: macOS Keychain, service `periscope`, account `github-pat` (`keyring` 4.x).
- Writes go to a temporary file in the same directory, `sync_all`, then rename. Leftover `*.tmp` files are ignored on load.
- `AppState` is the only writer. Background tasks return values; `AppState` applies them and saves.

SQLite was rejected: schema migrations and a native dependency for data this small.

## Consequences

- Files are readable by hand and need only `serde_json`.
- There is no cross-record query; none is needed.
- An unsigned build asks for Keychain access again after each rebuild.
