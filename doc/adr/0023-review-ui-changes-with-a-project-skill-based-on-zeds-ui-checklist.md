# 23. Review UI changes with a project skill based on Zed's UI checklist

Date: 2026-12-18

## Status

Accepted

## Context

periscope takes Zed as its reference for UI design and behavior. The bundled skills (ADR 9) cover GPUI Kit and the macOS HIG, and UI_DESIGN.md with `tests/design_tokens.rs` covers the design system, but nothing walks an agent through reviewing a finished UI change as a whole: keyboard use, narrow windows, themes, responsiveness, unhappy paths.

On 2026-12-18 the user asked for agent skills that would improve periscope's desktop UI/UX. A comparison found that the published UI/UX skills (Impeccable, UI UX Pro Max, interface-design, Vercel's web-design-guidelines) target web frontends, several run scripts, and some bring their own design documents that would compete with UI_DESIGN.md. Zed has no UI skill, but reviews UI changes with its UI/UX checklist (`docs/src/development/ui-checklist.md`). The user chose to build a project skill on that checklist.

## Decision

- Add `.claude/skills/ui-review`, written for periscope. It adapts the areas of Zed's checklist (keyboard and pointer, themes, sizes, responsiveness, consistency, text, unhappy paths, learning) to periscope's rules, has the agent look at the change in the preview (`PERISCOPE_PREVIEW*`) across light and dark, English and Japanese, and wide and narrow windows, and ends in a written review with severities and screenshots.
- The skill links to Zed's checklist instead of copying its text.
- AGENTS.md tells agents to run it before calling a UI change done.

## Consequences

- UI review follows one procedure, with Zed as the tie-breaker for choices UI_DESIGN.md does not cover.
- The skill repeats preview and screenshot steps from AGENTS.md and README.md; when those change, the skill changes with them.
- It ships no script and fetches nothing, so it needs no review of the kind ADR 9 records.
