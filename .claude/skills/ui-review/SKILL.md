---
name: ui-review
description: Review a periscope UI change before it is called done, against Zed's UI/UX checklist and periscope's design system, by looking at the running preview in light and dark, English and Japanese, wide and narrow windows. Use after changing anything under crates/periscope/src/ui/ or theme.rs, when asked to review, critique, or polish a screen, or when deciding how a new UI element should look or behave.
---

# periscope UI review

periscope takes Zed as its reference for UI design and behavior. Zed reviews UI
changes with its UI/UX checklist
(https://github.com/zed-industries/zed/blob/main/docs/src/development/ui-checklist.md).
This skill applies the same areas to periscope, together with periscope's own
rules, and ends in a written review with screenshots.

Run it on the change, not the whole app: name the screen, pane, or element under
review first.

## 1. Read the rules that apply

- UI_DESIGN.md section 8 (tokens, `ui::kit`, rules), and the sections for the
  area being changed (section 3 for panes, 5 for states, 6 for the skills, 7 for
  copy).
- GLOSSARY.md for the names of things shown to the user.
- When a choice is not covered there, find how Zed does the same thing and
  follow it. Search a Zed checkout (`zed-industries/zed`), usually under
  `crates/*_ui/`, `crates/workspace/`, and `crates/ui/src/components/`, and name
  the Zed file you followed in the review.

## 2. Run the mechanical checks

- `cargo test -p periscope --test design_tokens` (raw values, off-scale spacing).
- `mise run ci` before the change is finished.

A failure here is fixed before the visual review, not listed in it.

## 3. Look at it

Start a debug build with the preview fixtures (`src/preview.rs`). They do not
poll GitHub. Take the cases the change can affect, at least light and dark:

| Case | Environment |
|---|---|
| Light / dark | `PERISCOPE_PREVIEW=light` / `dark` |
| Language | `PERISCOPE_PREVIEW_LOCALE=en` / `ja` (Japanese is the default and usually longer) |
| PR tab | `PERISCOPE_PREVIEW_TAB=diff` / `comments` / `commits` / `artifacts` |
| Theme | `PERISCOPE_PREVIEW_THEME="Gruvbox Dark"` (or another bundled theme with different contrast) |
| Wide window | `PERISCOPE_PREVIEW_WINDOW=2100x1000` |
| Laptop / narrow | `PERISCOPE_PREVIEW_WINDOW=1280x800`, and the 900pt minimum width |
| Drawer / zoom | `PERISCOPE_PREVIEW_LAYOUT=drawer` / `zoom` |

On macOS, `cargo run -p periscope` with these variables, or `mise run dev-mcp`
and the dev MCP server's `screenshot` tool.

On Linux:

1. `apt-get update && apt-get install -y libxkbcommon-dev libxkbcommon-x11-dev mesa-vulkan-drivers xvfb imagemagick xdotool`
2. Build with `cargo build -p periscope --features gpui_platform/x11`.
3. Run the binary under `xvfb-run` with the variables above, wait about 30
   seconds, and capture with `import -window root out.png` from inside the
   `xvfb-run` script (XAUTHORITY blocks it from outside). `xdotool` can click and
   type to reach states the fixtures do not open.

When a state is missing from the fixtures (drafts, a diagram), add it to the
fixtures only for the screenshot and do not commit it. Fixtures appear in the
README, so keep every name and text made up.

Look at the screenshots yourself before writing the review.

## 4. Check each area

Adapted from Zed's checklist. Answer each line for the change, or mark it as not
affected.

**Keyboard and pointer**
- Every action of the change works from the keyboard, and its shortcut is
  discoverable: in the status bar key hints, a tooltip, the command palette, or a
  menu. New keys follow Zed's keys for the same action and go through the keymap,
  not hard-coded.
- Focus moves where the user expects, Escape closes the topmost overlay and
  returns focus, Return runs the default action.
- Pointer actions work: hover, click targets, drag, scrolling, context menus.
- Hover, focus, selected, disabled, loading, and failed states look as in
  UI_DESIGN.md section 5.

**Themes**
- It reads well in light and dark and in a bundled theme with different
  contrast. Colors come from `theme::palette(cx)`, so nothing assumes the
  default palette.
- Text keeps enough contrast against its background (muted text on `surface`,
  severity colors on soft fills).

**Sizes and layout**
- It stays usable and tidy in a narrow pane, a short window (13" laptop), and
  the narrow-window drawers and zoom. Long titles, paths, and Japanese text
  truncate or wrap on purpose instead of overflowing.
- Overlays stay centered and inside the window. Each pane scrolls on its own.
- The UI font size setting scales it (sizes are rems from `theme::text`), and
  code follows the code font size.

**Responsiveness**
- Every interaction gives feedback at once. Slow work (GitHub calls, an agent
  run) shows that it is in progress and does not block the UI thread.
- Large PRs (many files, long diffs, many threads) still scroll and render
  smoothly. Zed's target is a frame in 8ms.

**Consistency**
- It looks like the rest of periscope and like Zed: the kit components, the
  spacing steps, the type scale, icons from the bundled set, gpui-component
  `Button`s for actions.
- Similar things behave alike: how tabs switch, how overlays dismiss, how
  errors and toasts show.

**Text**
- Every string goes through `t!(...)` with keys in both
  `locales/en.yml` and `locales/ja.yml`.
- Labels are short and name the object and the verb. Terms match GLOSSARY.md.
  No internal names reach the user.

**Unhappy paths**
- Errors stay next to what failed, say what happened, and offer a retry when
  one is possible.
- Empty, missing, delayed, and offline data each have a state (`kit::hint` for
  empty states).

**Learning**
- A first-time user can find and understand it without the README.
- Destructive or lossy actions can be undone or ask first.
- Power features are reachable but do not crowd the default view.

## 5. Write the review

Lead with a one-line verdict, then the findings, most important first:

| Severity | Meaning |
|---|---|
| Blocking | Broken, unreadable, unreachable by keyboard, or against a UI_DESIGN.md rule |
| Should fix | Inconsistent with periscope or Zed, or weak in a case from section 3 |
| Polish | Small visual or wording improvements |

For each finding give the case (theme, language, window size), what is wrong,
why (the rule, the Zed file, or the checklist area), and the fix. Attach the
screenshots that show it, and say what you did not check. Fix Blocking findings
before handing the change over. A new token or component found necessary goes
into UI_DESIGN.md in the same change.
