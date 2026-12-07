# UI_DESIGN

Look-and-feel rules for periscope. The reference is the artifact "レビュー待ち PR ノート" (https://claude.ai/artifact/BRjERcu2vjcg3SfPoE5pRA). Anything not written here follows the artifact's look and behavior. Terms follow [GLOSSARY.md](GLOSSARY.md).

`theme.rs` maps the tokens in this document onto the gpui-component `Theme`. When a value changes, change this document and `theme.rs` in the same change.

## 1. Color tokens

Light / dark follows the OS appearance. There is no in-app switch.

| Token | Used for | Light | Dark |
|---|---|---|---|
| `bg` | Window background, PR list background, code headers | `#f6f7f9` | `#12151b` |
| `surface` | Panels, cards, inputs, right pane background | `#ffffff` | `#1a1f28` |
| `fg` | Body text | `#1b2230` | `#e3e7ee` |
| `muted` | Secondary text, metadata, line numbers, section labels | `#5d6779` | `#9aa4b5` |
| `line` | Rules, borders, pane boundaries | `#dde1e8` | `#2c3340` |
| `accent` | Selection, focus ring, links, primary buttons | `#2f5fd0` | `#7ea2ff` |
| `accent_soft` | Focus box background, hunk header background, `store` nodes in diagrams | `#e6edfb` | `#222d45` |
| `ok` | Success, added lines, Approve | `#1d7a46` | `#5fd394` |

### Severity

Each severity has a text color and a soft color for badges and backgrounds.

| Severity | Color (light) | Soft (light) | Color (dark) | Soft (dark) |
|---|---|---|---|---|
| must | `#c62f2f` | `#fbe9e9` | `#ff7b7b` | `#3a1e22` |
| should | `#b86e00` | `#fcf1dd` | `#f0b45a` | `#3a2e1a` |
| question | `#6b4fc7` | `#efebfb` | `#b5a2ff` | `#2a2442` |
| nit | `#5d6779` | `#eceef2` | `#9aa4b5` | `#252b36` |

The must color is also used for failures, deleted lines, Request changes, and `bad` in diagrams. The should color is also used for warnings such as draft comments and "the head has changed".

### Diff lines

- Added line background: `ok` mixed at 12%
- Deleted line background: `must` mixed at 12%
- Selected line: `accent` mixed at 20%, with a 3px `accent` bar on the left edge

### Syntax highlighting

| Token | Target | Light | Dark |
|---|---|---|---|
| `hl_kw` | Keywords | `#a8327a` | `#ff8ac4` |
| `hl_str` | Strings | `#1f7a3f` | `#8fd99a` |
| `hl_num` | Numbers, literals | `#b05a00` | `#f5b26b` |
| `hl_cm` | Comments (italic) | `#6e7781` | `#8b95a7` |
| `hl_fn` | Function names, headings | `#5a3fc0` | `#b9a4ff` |
| `hl_type` | Types, built-ins, attributes | `#0b6e99` | `#6fc6ec` |
| `hl_meta` | Meta, variables, parameters | `#7a5c00` | `#e3c36b` |

Assign these seven colors to the gpui-component highlighter theme. A color with no matching capture may go unused.

## 2. Fonts

| Use | First choice | Fallback |
|---|---|---|
| Body (`sans`) | IBM Plex Sans JP | System font (`.SystemUIFont`); Hiragino Sans for Japanese |
| Code, SHAs, paths (`mono`) | JetBrains Mono | Menlo |

Fonts are not bundled. If they are not installed, the fallback is used.

| Element | Size |
|---|---|
| Body | 14px (line height 1.65) |
| PR title (note heading) | 19px |
| Section heading (uppercase, letter spacing 0.06em, `muted`) | 12px |
| PR title in the list | 13px |
| Metadata, buttons | 12px |
| Code, diffs | 12px |
| `owner/repo#n` in the list, group headings, badges | 11px |

## 3. Layout

### Three panes

```
┌ PR list (260px) ┬ Note (1fr)    ┬ PR body (1.15fr)          ┐
│ search          │ facts         │ title, state              │
│ group headings  │ summary       │ [Description] [Diff] tabs │
│ PRs ...         │ focus         │ body / diff + file list   │
│                 │ review_points │                           │
│                 │ diagram       │                           │
│                 │ questions     │                           │
└─────────────────┴───────────────┴───────────────────────────┘
```

- Initial widths are 260px / 1fr / 1.15fr. The boundaries can be dragged with gpui-component's `h_resizable`. Widths are not saved to settings (they reset on restart)
- Each pane scrolls on its own
- The right pane can be collapsed (the artifact's "wide" view). Collapsed, the layout becomes two panes (260px / 1fr). It is toggled from a toolbar button and from the View menu; the shortcut is fixed in M3
- There is no layout switch for narrow windows (a spec Non-Goal). The minimum window width is 900px so the three panes do not collapse

### Left pane: PR list

- A search field at the top (sticky). It filters by title, `owner/repo#n`, and author
- Group headings come from the note's `group` ("Other" when absent): 11px, uppercase, `muted`
- Each row: `owner/repo#n` (mono, `muted`), severity count badges (must / should), title (clamped to two lines), review status, job state
- Selected row: `surface` background with a 3px `accent` bar on the left edge
- Job state: waiting `○`, running `…` (`accent`), failed `✗` (must), done `✓` (`ok`). A failure shows its reason in a tooltip
- "Clone path not set" is shown as a `muted` label
- A poll error is shown as one line in the must color at the top of the list

### Center pane: note

- A panel (`surface`, `line` border, 8px radius, 24px padding)
- Facts: author, base, head (short SHA), file count and +/-, CI, review_state, effort, laid out in a row (`muted`, values in `fg`)
- Focus: highlighted with an `accent_soft` background
- Review points: a severity badge on the left (72px wide, 4px radius, soft background with colored text); on the right the title (bold), location (mono 11.5px, `muted`), detail, and code excerpt. Per-severity filters (checkboxes) at the top
- Code excerpt: a bordered block with the path as its header. The target line has `accent` rules above and below
- On failure: the panel shows the reason and a re-review button
- A footer note: "Notes written by Claude Code from the diff. Use the points as starting places and decide on them yourself."

### Right pane: PR body

- Sticky header: title, state, an "open on GitHub" link, and tabs (Description / Diff). The selected tab has a 2px `accent` underline
- Description: Markdown (gpui-component `TextView`)
- Diff: one collapsible block per file, with a 230px file list fixed on the right (can be hidden). Hunk headers use the `accent_soft` background
- Hovering a line shows a "+" button to add a draft comment. Draft comments have a dashed border in the should color
- Threads appear below their line. The review submission form opens from a button to the right of the tabs

## 4. Diagram

Nodes are absolutely positioned elements; edges are drawn with canvas `PathBuilder` (plan D5-B). Coordinates use the scene's `w` / `h` as the base and scale to the pane width (minimum 640px wide; narrower panes scroll horizontally).

| Node `kind` | Look |
|---|---|
| `svc` (default) | `surface` background, 1.5px `line` border |
| `store` | `accent_soft` background |
| `ext` | Dashed border |
| `note` | No background, dotted border |
| `gate` | Should soft background, should border |
| `data` | Nit soft background |

Node labels are 13px bold; `sub` is 11px `muted`. Edges are 1.6px `line` with an arrowhead; labels are 10.5px `muted`. `dashed` edges are dashed.

Interaction:

- Scene switch: a row of scene-name buttons above the diagram. The selected one has an `accent` background
- Step navigation: "previous" / "next" buttons below, plus one dot per step (current in `accent`; steps containing `bad` get a must outline). The ←/→ keys also step
- Step emphasis: the diagram enters a "focus" state where other nodes drop to 0.38 opacity and other edges to 0.35
  - `on` nodes: 2.5px `accent` border
  - `bad` nodes: 2.5px must border, must soft background
  - `flow` edges: 2.2px dashed `accent`, animated in the direction of flow
  - `bad` edges: dashed must
  - `set`: rewrites the node's `sub` and briefly flashes it in `accent`
- Caption: the step number (mono, `muted`) and text. Steps containing `bad` render the text in the must color
- When the system "Reduce motion" setting is on, all animation stops

## 5. State styling

| State | Look |
|---|---|
| Hover | Row/button background becomes `surface` (list) or `bg` (inside a pane) |
| Focus | 2px `accent` ring |
| Selected | List: `accent` bar on the left edge. Tabs: underline. Toggles: `accent_soft` background |
| Disabled | 0.55 opacity |
| Loading | gpui-component `Spinner`. Buttons are disabled and their label changes to the in-progress form |
| Failed | Must-colored text with the reason, plus a retry button when retry is possible |
| Draft | Dashed border in the should color |
| Head changed | "A newer head is available" in the should color |

## 6. Applying the skills

### macos-design-guidelines

Adopted:

- Standard menus (periscope, Edit, View, Window, Help). The app menu has About, Settings… (⌘,), Hide, and Quit. There is no File menu because periscope does not handle documents
- Frequent actions get shortcuts and appear in menus: re-review, previous/next PR (↑/↓), Description/Diff switch, collapse right pane, poll now
- The window is resizable with a minimum size. Position and size are left to OS state restoration
- Escape closes open forms and dialogs. Return triggers the default action (such as submit)
- Light / dark follows the OS appearance. Colors are used only through tokens
- The list, tabs, and diagram are fully keyboard operable. Buttons and icons have accessibility labels
- Context menu on PR list rows: re-review, open on GitHub, copy URL

Not adopted:

- Toolbar customization, multiple windows, Spotlight, Quick Look, Share, Services, AppleScript, Dock badges (out of scope for the first release)
- SwiftUI / AppKit code samples (translated to GPUI instead)

### gpui-kit / gpui-kit-design-guides

- UI code never writes raw colors, spacing, or radii; it goes through the `theme.rs` tokens and the gpui-component `Theme`
- In-app actions use `Button` (ghost / outline when it should read quietly). `Link` is only for external URLs such as GitHub
- States (hover, focus, selected, disabled, loading, failed, destructive) look distinct (section 5)
- Overlays (dialogs, popovers) close topmost-first on Escape and return focus to the element that opened them
- Copy names the object and the verb, e.g. "Re-review PR #123", "Submit review". No bare "OK" or "Are you sure?"
- `ElementId`s of repeated elements derive from domain values such as the PR key or file name, never list indexes
- Dependencies stay as planned: `gpui-component` and `gpui-pre`. The skills' code samples use `gpui_kit::`; read them as `gpui_component::` and `gpui::`. The gpui-component 0.13.0 source is the source of truth for APIs

## 7. UI language

- The UI is in English by default and can be switched to Japanese in Settings. The choice is saved as `Settings.locale` (`en` / `ja`) and applies immediately, without a restart
- Every user-facing string goes through a message key; UI code never writes literal copy. English and Japanese strings live in `crates/periscope/locales/{en,ja}.yml`. ADR 10 (doc/adr/0010-localize-the-ui-with-rust-i18n.md) records the mechanism
- The English and Japanese labels of domain terms come from the "UI label" columns in [GLOSSARY.md](GLOSSARY.md). A new term gets both labels in GLOSSARY first
- Japanese copy follows the same rule as English: name the object and the verb ("PR #123 を再レビュー", "レビューを送信")
- Strings inside gpui-component follow the same locale (gpui-component uses the same mechanism)
- Text that the agent writes (review notes, answers) and text from GitHub (PR descriptions, comments) is shown as is, not translated
