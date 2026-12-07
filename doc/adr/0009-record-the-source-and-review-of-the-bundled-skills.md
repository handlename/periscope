# 9. Record the source and review of the bundled skills

Date: 2026-12-07

## Status

Accepted

## Context

The spec asks for the `macos-design-guidelines` skill and the longbridge/gpui-component skills (`gpui` / `gpui-style-guide`) under `.claude/skills`, after reading each SKILL.md and bundled script and confirming the source.

The review on 2026-12-07 found:

- longbridge/gpui-component was renamed to longbridge/gpui-kit. The `gpui-style-guide` and other `gpui-*` skills were merged in #2405 (2026-05-28) and later replaced by `skills/gpui-kit` and `skills/gpui-kit-design-guides`. The names `gpui` and `gpui-style-guide` no longer exist upstream.
- All three skills are Markdown (plus one JSON file). None ships a script.
- The gpui-kit skills tell the reader to fetch pages from `gpui-kit.com` for API details. Nothing asks for credentials or runs commands.

## Decision

Install, pinned to these commits:

| Skill | Source | Commit | License |
|---|---|---|---|
| `macos-design-guidelines` | https://github.com/ehmo/platform-design-skills `skills/macos/` | `38dad6e1e3c7f0c430a87903b3237f52922e0f4c` | MIT |
| `gpui-kit` | https://github.com/longbridge/gpui-kit `skills/gpui-kit/` | `c9fbc41e6511c38f98579d2b9f778d3b6896142f` | Apache-2.0 (docs also CC BY 4.0) |
| `gpui-kit-design-guides` | https://github.com/longbridge/gpui-kit `skills/gpui-kit-design-guides/` | `c9fbc41e6511c38f98579d2b9f778d3b6896142f` | Apache-2.0 (docs also CC BY 4.0) |

`gpui-kit` and `gpui-kit-design-guides` replace the spec's `gpui` and `gpui-style-guide`. The user approved these three on 2026-12-07. Upstream license files are copied into each skill directory.

## Consequences

- The skills assume the `gpui-kit` crate; periscope keeps gpui-component and gpui-pre (ADR 2). UI_DESIGN.md says how to read the samples.
- `macos-design-guidelines` targets SwiftUI/AppKit. UI_DESIGN.md lists which principles are adopted.
- Pages fetched from `gpui-kit.com` may be newer than the pinned commit; the gpui-component 0.13.0 source wins.
- Updating a skill means reviewing the new commit the same way and updating this table.
