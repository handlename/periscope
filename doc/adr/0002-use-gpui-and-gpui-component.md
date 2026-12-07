# 2. Use GPUI and gpui-component

Date: 2026-12-07

## Status

Accepted

## Context

periscope is a macOS (Apple Silicon) desktop app written in Rust. The spec requires GPUI for rendering and gpui-component for UI parts (resizable panes, tabs, Markdown, syntax highlighting, inputs).

gpui-component 0.13.0 (published 2026-12-07) depends on `gpui-pre =0.3.16`, the crates.io build of Zed's GPUI. The upstream repository was renamed from longbridge/gpui-component to longbridge/gpui-kit, which also publishes a single `gpui-kit` crate that re-exports GPUI and the components. The bundled `gpui-kit` skill (ADR 9) recommends depending on `gpui-kit` alone.

## Decision

- Depend on `gpui-component = "=0.13.0"` and `gpui = { package = "gpui-pre", version = "=0.3.16" }`, the same package and version gpui-component uses. Tests enable `gpui/test-support`.
- Add `gpui_platform = { package = "gpui-pre-platform", version = "=0.3.16" }`. gpui-pre 0.3.16 moved app startup (`gpui_platform::application()`) into this crate; it is the same release as gpui-pre, not a new choice.
- Pin all three with `=` and commit `Cargo.lock`. Upgrade them in a dedicated change.
- Keep GPUI-specific code in `crates/periscope/src/ui/` and `theme.rs`.
- Do not switch to the `gpui-kit` crate. The user chose to keep the planned dependencies on 2026-12-07 after the skill review showed the mismatch.

## Consequences

- The skill's code samples use `gpui_kit::...` paths; they are read as `gpui_component::...` and `gpui::...`. The gpui-component 0.13.0 source is the source of truth for APIs.
- A future move to `gpui-kit` touches imports in `ui/` and `theme.rs` only.
- GPUI compiles Metal shaders at build time with `xcrun metal`. Xcode 27 ships without the Metal Toolchain (`xcodebuild -downloadComponent MetalToolchain` adds it), so the build failed on the development machine in M0. periscope enables the `runtime_shaders` feature of `gpui-pre-platform` and compiles shaders at startup instead. This keeps local and CI builds independent of the Metal Toolchain.
- CI runs on `macos-26` with Xcode 26.6 pinned; `macos-14` was retired from GitHub Actions on 2026-11-02.
