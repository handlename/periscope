# 19. Adopt a design system for the UI

Date: 2026-12-12

## Status

Accepted

## Context

The user asked on 2026-12-12 for a more consistent UI: a design system for periscope, the current UI moved onto it, and future UI work held to it.

Colors were already tokens in `theme.rs`, but the rest was not. UI code used seven font sizes (10.5 to 19px), three radii, ad hoc opacities, and off-scale spacing, and pieces with the same role were built separately in each file (section headings at 12px in the note and 11px in threads, badges in four places).

The user chose to normalize existing values onto a small scale, accepting small visual changes, over keeping every pixel and only naming the values.

## Decision

- `theme.rs` holds every token: the palette, a six-step type scale (`text`), radii (`radius`), and opacities (`alpha`). Spacing uses gpui's 4px steps, limited to 2, 4, 6, 8, 12, 16, and 24px.
- `ui::kit` holds the shared components (badge, section and group headings, panel, block, meta row, error line, hint). Actions stay gpui-component `Button`s.
- UI_DESIGN.md section 8 documents the tokens, components, and rules. AGENTS.md (read by CLAUDE.md) points agents to it.
- `crates/periscope/tests/design_tokens.rs` fails `cargo test` when a file under `src/ui/` writes a raw color, font size, radius, or opacity, or uses an off-scale spacing step. Files with violations from before the design system are listed in a baseline whose counts may only go down.
- The existing UI moves onto the tokens and kit in a follow-up change, which empties the baseline.

## Consequences

- Visual consistency is checked mechanically instead of by review alone.
- A new visual need means adding a token or component and documenting it, a slightly heavier step than writing a value inline.
- The check is a text scan, not a type-level guarantee; derived values can opt out with a `// design-token: allow` comment.
