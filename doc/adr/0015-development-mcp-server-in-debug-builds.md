# 15. Development MCP server in debug builds

Date: 2026-12-08

## Status

Accepted

## Context

Checking UI changes needed a person: an agent could run the unit and GPUI tests, but could not see the real app, click its buttons or read its state. macOS accessibility permission for scripted clicks is not available in every environment. The user proposed an MCP server inside the app to read and control its state.

## Decision

- Add an MCP server behind the `dev-mcp` cargo feature, compiled only when `debug_assertions` is on. `packaging/bundle.sh` fails when the release binary contains the server's name.
- It starts only when `PERISCOPE_DEV_MCP` is set, listens on 127.0.0.1, and answers JSON-RPC over HTTP POST (MCP Streamable HTTP with JSON responses, no SSE). Requests with an `Origin` other than localhost are refused.
- Tools are a thin layer over the `AppState` methods the UI calls: refresh, select a PR, start a review, set a clone path, change settings, open or close settings. There is no separate code path for testing.
- `get_state` returns settings, the poll state, errors and each PR's review state. The token is never returned: it is not part of the settings, and only `has_pat` is reported.
- `screenshot` brings the window to the front and captures its screen region with `screencapture`.
- The server uses only the standard library, `serde_json` and, for the image, `base64`, which is an optional dependency of the feature.

## Consequences

- Agents can verify UI changes in the running app, for example that a button appears after a clone path is set.
- The feature build must be linted and tested too; `mise run lint` and `mise run test` include it.
- `screenshot` steals focus and needs Screen Recording permission for the process that launched the app.
- Anything on 127.0.0.1 can call the server while it runs, including `start_review`, which spends Claude Code tokens. It is meant for a scratch `HOME`.
