# 3. Split the workspace into a pure core crate and a GPUI shell

Date: 2026-12-07

## Status

Accepted

## Context

The app's decisions (what to queue after a poll, how to parse notes and diffs, which CLI arguments to pass, which remote to fetch from) should be testable quickly and without GPUI (spec AC-11, functional core / imperative shell).

Options considered:

- A. A Cargo workspace with `periscope-core` (pure logic, no GPUI, no I/O) and `periscope` (GPUI shell and I/O)
- B. One crate with a `core` module

## Decision

Use option A. `crates/periscope-core` depends only on `serde`, `serde_json`, and `thiserror`. `crates/periscope` holds GPUI views, `AppState`, and all I/O (GitHub, git, Keychain, files, child processes).

App state lives in a single `AppState` entity that holds core values and is the only writer of stored data. Panes observe it. A generic Elm-style reducer and per-pane entities were rejected as more machinery than the first release needs.

## Consequences

- The compiler enforces the boundary: core cannot reach GPUI.
- Core tests do not build GPUI and run fast.
- There are two `Cargo.toml` files instead of one.
