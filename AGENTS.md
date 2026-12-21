# AGENTS.md

Guidance for coding agents working in this repository. Terms follow [GLOSSARY.md](GLOSSARY.md); architecture decisions are in [doc/adr](doc/adr).

## Layout

- `crates/periscope-core`: pure logic (no GPUI).
- `crates/periscope`: the macOS app shell (GPUI + gpui-component). UI code lives in `src/ui/`.

## Checks

`mise run ci` runs formatting, clippy, and tests. Most of `cargo test --workspace` also runs on Linux.

## UI work

[UI_DESIGN.md](UI_DESIGN.md) is the design system. Read its section 8 before changing anything under `crates/periscope/src/ui/`:

- Take colors, font sizes, radii, and opacities from `crates/periscope/src/theme.rs` (`palette`, `text`, `radius`, `alpha`). Never write raw values.
- Use only the spacing steps of the scale (`0p5`, `1`, `1p5`, `2`, `3`, `4`, `6`).
- Build with the shared components in `crates/periscope/src/ui/kit.rs` (badges, headings, panels, blocks, meta rows, error lines) and gpui-component `Button`s. Add a component to the kit when the same styled element appears twice.
- A new token or component is documented in UI_DESIGN.md in the same change.
- `crates/periscope/tests/design_tokens.rs` enforces these rules in `cargo test`.
- To look at the UI without GitHub, run a debug build with `PERISCOPE_PREVIEW=light` or `PERISCOPE_PREVIEW=dark`: it shows fixture PRs (`src/preview.rs`) and does not poll. `PERISCOPE_PREVIEW_LOCALE=en|ja` and `PERISCOPE_PREVIEW_TAB=diff|comments|commits|artifacts` pick its language and PR tab, and `PERISCOPE_PREVIEW_THEME` a bundled theme by name (such as `Gruvbox Dark`). The fixtures are published in README screenshots, so keep every repository, person and text in them made up. On Linux, add `--features gpui_platform/x11` and run it under `xvfb-run` to take screenshots.
- Before calling a UI change done, run the `ui-review` skill (`.claude/skills/ui-review`): Zed's UI/UX checklist applied to periscope, with preview screenshots in light and dark, English and Japanese, and wide and narrow windows.
- User-facing strings go through `t!(...)` with keys in `crates/periscope/locales/{en,ja}.yml` (UI_DESIGN.md section 7).

## Documentation

All documentation in the repository is written in English. The one exception is README.ja.md, the Japanese translation of README.md: when README.md changes, change README.ja.md the same way.

## Pull requests and releases

Releases are cut by [tagpr](https://github.com/Songmu/tagpr), which reads the labels of the merged pull requests to pick the next version.

- Label every pull request that changes behavior (a feature, a fix, a removal) `minor`.
- Do not use `major` while the version is 0.x. Periscope is alpha, so changes that break compatibility are expected and still go out as `minor`.
- A pull request that only touches documentation, tests, or tooling needs no label (a patch release).
