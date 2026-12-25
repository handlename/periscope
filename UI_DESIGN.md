# UI_DESIGN

Look-and-feel rules for periscope. The reference is the artifact "レビュー待ち PR ノート" (https://claude.ai/artifact/BRjERcu2vjcg3SfPoE5pRA). Anything not written here follows the artifact's look and behavior. Terms follow [GLOSSARY.md](GLOSSARY.md).

This document is periscope's design system: the tokens (color, type, spacing, radius, opacity), the shared components in `ui::kit`, and the rules for using them. Section 8 is the short version to read before any UI change.

`theme.rs` holds the tokens and maps them onto the gpui-component `Theme`. When a value changes, change this document and `theme.rs` in the same change.

## 1. Color tokens

Light / dark is chosen in Settings, after Zed's `theme` setting (`mode`, `light`, `dark`): the **Appearance** is System (follows the macOS appearance and switches with it, the default), Light, or Dark, and a **Light theme** and a **Dark theme** each pick one of the bundled themes for that mode. They are saved as `Settings.appearance`, `light_theme` and `dark_theme` (theme names; an unknown name falls back to the default). `theme::apply` maps the chosen palette onto the gpui-component theme; `theme::set_theme` switches it at runtime. There is no loading of custom themes.

Every theme is a `Palette` in `theme::THEMES`, with the same tokens. The defaults, Periscope Light and Periscope Dark, are the tables below. The bundled ones are One, Ayu and Gruvbox (with the colors of the themes Zed bundles), Solarized and Catppuccin; their licenses are in [THEME_LICENSES.md](THEME_LICENSES.md). A bundled theme takes `bg` from the editor background, `surface` from the elevated surface, `fg`, `muted`, `line` (the subtle border), `accent`, `ok` (created) and the must and should colors (error, warning) from its source, and a purple of the theme for question; the nit color is `muted`. Its soft colors and `accent_soft` are mixed onto `bg` (soft 12% light / 16% dark, `accent_soft` 10% / 14%). Text on an accent fill (primary buttons) is `bg` or `fg`, whichever contrasts more with `accent` (`theme::on_accent`). The header row of a Markdown table is semibold `fg` on `fg` at `alpha::TINT`, after Zed's. Text fields and code editors sit on the lighter of `bg` and `surface` in a light theme and on `bg` in a dark one.

Code that needs the colors calls `theme::palette(cx)`; it never assumes the default palettes, so every view, the diff and its syntax colors, and Mermaid diagrams follow the theme.

The palette follows the "Pro Tool" direction: near-neutral grays, one indigo accent, and hairline rules instead of boxes.

| Token | Used for | Periscope Light | Periscope Dark |
|---|---|---|---|
| `bg` | Window background, PR list background, code headers | `#fbfbfc` | `#0e0e10` |
| `surface` | Panels, cards, inputs, selected and hovered rows | `#ffffff` | `#1c1c21` |
| `fg` | Body text | `#18181b` | `#e6e6e9` |
| `muted` | Secondary text, metadata, line numbers, section labels | `#5b5b63` | `#8a8a93` |
| `line` | Rules, borders, pane boundaries, the outline of a selected row | `#e4e4e7` | `#26262b` |
| `accent` | Focus ring, links, primary buttons, the selected tab | `#4f56e8` | `#7c83ff` |
| `accent_soft` | Focus box background, hunk header background, `store` nodes in diagrams | `#eef0ff` | `#1a1b33` |
| `ok` | Success, added lines, Approve | `#1d7a46` | `#5fd394` |

### Severity

Each severity has a text color and a soft color for badges and backgrounds.

| Severity | Color (light) | Soft (light) | Color (dark) | Soft (dark) |
|---|---|---|---|---|
| must | `#c62f2f` | `#fbe9e9` | `#ff7b7b` | `#33191c` |
| should | `#a35f00` | `#fcf1dd` | `#f0b45a` | `#332816` |
| question | `#6b4fc7` | `#efebfb` | `#b5a2ff` | `#241f3d` |
| nit | `#5b5b63` | `#efeff2` | `#8a8a93` | `#1f1f24` |

The must color is also used for failures, deleted lines, Request changes, and `bad` in diagrams. The should color is also used for warnings such as draft comments and "the head has changed".

### Diff lines

- Added line background: `ok` mixed at 12%
- Deleted line background: `must` mixed at 12%
- Selected line: `accent` mixed at 20%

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
| Body (`sans`) | Inter | System font (`.SystemUIFont`); Hiragino Sans for Japanese |
| Code, SHAs, paths (`mono`) | JetBrains Mono | Menlo |

Fonts are not bundled. If they are not installed, the fallback is used.

Settings has a **UI font** and a **Code font**, after Zed's UI and buffer fonts: each is a family from the installed fonts (or Default, the table above) and a size. They are saved as `ui_font_family`, `ui_font_size` (10 to 24, default 14), `code_font_family` and `code_font_size` (8 to 32, default 12); `theme::set_fonts` applies them at runtime. A family that is not installed falls back to the defaults.

Every font size comes from the type scale in `theme::text`. No other size appears in UI code; when an element sits between two steps, it takes the step of the role it plays.

The scale is in rems. gpui-component makes the window's rem the theme's font size, which is the UI font size, so every step (and the rem-based spacing) follows that setting; the sizes below are at the default 14px. Code in the diff, code excerpts and review threads is the exception: it takes `theme::code_font(cx)`, the code font size, which does not follow the UI font size. Mono labels (paths, SHAs, headings) use the code font's family at their step of the scale.

| Token | Size | Used for |
|---|---|---|
| `text::XXS` | 9px | Only the number in a `kit::count_badge` over an icon |
| `text::XS` | 11px | Badges, `owner/repo#n` in the list, group and section headings, severity tags, captions, diagram sublabels and edge labels |
| `text::SM` | 12px | Metadata, buttons, locations |
| `theme::code_font(cx).size` | 12px (Settings) | Code in the diff, code excerpts and review threads |
| `text::MD` | 13px | PR title in the list, diagram node labels, dialog headings |
| `text::BASE` | 14px | Body (line height 1.65) |
| `text::LG` | 15px | PR title in the right pane's sticky header |
| `text::TITLE` | 19px | PR title at the top of the note, page titles |

## 3. Layout

### Panes

```
┌ PR list (340px) ┬ PR (560px)                ┬ Note (480px)  ┬ Agent conversations (280px) ┐
│ search          │ title, meta, facts        │ summary       │ review session log          │
│ group headings  │ [Description] [Diff]      │ focus         │ questions and answers       │
│ PRs ...         │ [Comments] [Commits]      │ review_points │                             │
│                 │ [Artifacts] tabs          │               │                             │
│                 │ body / diff + file list   │ call tree     │                             │
│                 │                           │ diagram       │ question input              │
└─────────────────┴───────────────────────────┴───────────────┴─────────────────────────────┘
```

- The panes go from the coarsest information to the finest, left to right: the PRs, one PR as GitHub has it, the review note drawn from it, and the conversations about the note. Each pane sits next to the one it leads to: a review point opens its lines in the diff on its left, and a question about it goes to the agent conversations on its right. This follows Zed's classic layout of project panel, editor and agent panel
- Initial widths are 340px / 560px / 480px / 280px (the PR list can be dragged between 240px and 480px); the panes share a resized window in those proportions. The boundaries can be dragged with gpui-component's `h_resizable`. Widths are not saved to settings (they reset on restart)
- Each pane scrolls on its own
- The PR list (⌘B, a `PanelLeft` toggle at the left of the status bar) and the PR pane (⌘\\, a `FileDiff` toggle beside it) can be hidden, as Zed's left dock. The agent conversations (⌥⌘B, a `Bot` toggle at the right end of the status bar) can be hidden as Zed's right dock; whether they are shown is saved in the settings

### Narrow windows and zoom

Wide displays keep the panes as columns. Laptops get the same panes without squeezing the note and the diff, after Zed's docks and zoom:

- Narrow window: when the window is narrower than the open panes at their default widths (PR list 340px, PR pane 560px when open, note 480px, agent conversations 280px when on; `root::is_compact`), the PR list and the agent conversations leave the columns and the PR pane and the note share the width. If the keyboard was in a pane that left, it moves to the PR pane (the note when the PR pane is hidden), so one pane label stays marked. Widening the window puts the columns back
- Drawers: there the PR list opens as a drawer over the left edge of the body and the agent conversations over the right edge, each on its column's side, at its default width: `bg`, `shadow_lg`, a `line` hairline on its open edge (a shadow alone does not show in dark themes), no scrim, the columns under it staying put. ⌘1 / ⌘4, ⌘B / ⌥⌘B and the status bar toggles open one (one at a time); a click outside it (except in the status bar, whose toggles handle it), ⌘2 / ⌘3 or Enter in the PR list closes it. The agent conversations setting is not changed by its drawer
- Zoom: ⇧Esc (Zed's key) draws the pane the keyboard is in over the whole body, in `bg`, as Zed's zoomed pane; ⇧Esc again or moving to another pane puts it back. A `Maximize` / `Minimize` toggle at the right of the status bar, before the agent conversations toggle, is selected while a pane is zoomed
- The minimum window width is 900px

### Keyboard focus

- Each pane has its name at its top (`kit::pane_label`: mono `XS` uppercase). The pane the keyboard works in (⌘1–⌘4, or the last one clicked) has it in `fg` with a 2px `accent` underline, like a selected tab; the others are `muted`
- In the note, the focused review point is a filled `surface` with an `accent` outline at `alpha::SOFT_BORDER` and the `MD` radius, and shows its keys (`kit::key_hint`: comment, ask Claude, open in diff) under its detail. Moving with the keyboard scrolls it into view. Points have no hairlines between them
- There is no colored bar on an edge for focus or selection

### Title bar and status bar

- Title bar: "periscope" and the selected PR's key and title on the left; a command field centered in the bar (an outline button a quarter of the window wide, from 200px up to 360px, so a narrow window keeps room for the title; a search icon, "Run a command, or # to find a PR…" and the ⇧⌘P key) that opens the command palette; the settings button on the right
- Status bar (28px, `bg`, mono `text::XS`, `muted`): the PR list and PR pane toggles, refresh and poll time, and usage on the left; key hints (`kit::key_hint`: next PR, review, diff, editor, taken from the active keymap so user rebinding shows) and the zoom and agent conversations toggles on the right, so each pane's toggle is on its side. Key hints are hidden in Settings

### Toasts

- Like Zed's status toast: one short message centered over the bottom of the panes, 12px above the status bar (`kit::toast`), for the outcome of something whose own view has closed, such as a submitted review (the review form closes once it is sent)
- A `CircleCheck` icon in `ok`, the text naming what happened and to which PR ("Approved acme/app#12"), an optional ghost action ("Show comments"), and a ghost close button
- It goes away after 10 seconds (Zed's default); the pointer on it keeps it. A new toast replaces the shown one. Failures are not toasts: they stay next to what failed (the review form stays open with its error and drafts)

### Text fields

- Fields where GitHub Markdown is written (the draft comment editor, the review summary) complete `:shortcode` emoji: the choices are listed under the field (`ui::emoji::choices`), and ↑ / ↓, Enter or Tab, and Esc pick among them before the field sees those keys

### PR list pane

- No search field: the command palette finds a PR (`#` followed by a number, title, `owner/repo#n` or author). At the top, the Group by menu
- Before PRs can show, the list says what is missing (a token, a search query) with `kit::hint` and an **Open Settings** button; a query that finds nothing is a `kit::hint` too
- Group headings come from the note's `group` ("Other" when absent): 11px, uppercase, `muted`
- Each row is exactly two lines. The unread dot has a 16px column of its own at the left edge, kept when the PR is read, so the text of read and unread rows starts at the same place. A row in a stack has a `kit::stack_rail` column between the dot and the text, spanning both lines: rows of a stack are not indented but share one left edge, joined by the rail's line as in GitHub's stack menu. The rail's icon is `GitPullRequest` in `muted`; on the row that heads a stack it is the `Layers` toggle that shows or folds the rest (`muted`, `accent` while open, `bg` on hover, with the number of PRs folded under the row in a `kit::count_badge` on it). First line: the draft badge when it applies, the title (`text::MD`, one line, truncated), and the age (mono, `muted`) on the right. Second line (`text::XS`, `muted`, no wrapping): on the left `repo#n` (mono; the full `owner/repo#n` is in its tooltip), CI mark, the job state as an icon, and severity counts (`kit::count_tag`, must / should); on the right the actions and the reviewers' avatars with their state badges
- Row actions: the Review button (primary) on PRs never reviewed; Re-review (a ghost icon button, its name in the tooltip) only on the selected row; a folder icon button when the clone path is not set (its tooltip says so)
- Selected row: `surface` background, a `line` outline, and the `MD` radius, inset 6px from the pane's edges. Hovered rows (not the selected one) get `theme::hover_fill` (`line` mixed half onto `bg`) and no outline, so hover and selection read apart, as Zed's `ghost_element_hover` and `ghost_element_selected` do. There is no colored bar on the edge
- CI mark: passed `Check` (`ok`), failed `X` (must), running `CircleDot` (should)
- Job state (the first-pass review): waiting `Circle`, running `LoaderCircle` (`accent`), failed `ClipboardX` (must), done `ClipboardCheck` (`ok`), not reviewed `Minus`. A bare check or cross is CI's, so the two marks read apart side by side. The words are in the icon's tooltip after "First-pass review:", with the reason for a failure
- A poll error is shown as one line in the must color at the top of the list

### Note pane

- A flat panel (`kit::panel`): no fill or border, sitting on the pane's `bg`. Groups are separated by section headings and hairlines, not boxes
- The note has no header of its own: the PR's title, meta line and facts are in the PR pane's header, so they are not shown twice
- Focus: an `accent_soft` box with an `accent` border at `alpha::SOFT_BORDER`
- Review points: the severity as an uppercase mono word in its color, with no fill (`kit::severity_tag`, in a 72px column); on the right the title (semibold), location (mono `text::SM`, `muted`), detail, and code excerpt. The severity filters sit in the section heading: `REVIEW POINTS · MUST 1 · SHOULD 2 …` (mono uppercase). A click toggles a severity; one that is on is in its color, one that is off is `muted` at `alpha::DIMMED`
- A review point changed after the review (ADR 22) has `kit::edited_tag` after its location, like the "edited" mark of a chat message: quiet, and the history opens only on a click. The history sits under the point's detail, newest first, separated by `line` hairlines: time and source (`XS`, `muted`), the reason, the severity change as two severity tags with an arrow, the old title struck through and the old detail with a `line` rule on its left, and a ghost `xsmall` **Restore** button
- A withdrawn point keeps its place: its severity word at `alpha::DIMMED` with a `Neutral` "withdrawn" badge under it, its title struck through in `muted`, and its detail at `alpha::SETTLED`
- Call tree: one box per function, colored by its change. A location whose file is in the diff is an `accent` link to its lines; lines the diff does not show get `kit::not_in_diff_tag`. Each box with a location ends its header with a ghost `xsmall` `CodeXml` button that opens it in the editor (as Zed's "open file" icon buttons)
- Code excerpt: a bordered block with the path as its header. The target line has `accent` rules above and below
- On failure: the panel shows the reason and a re-review button
- A footer note: "Notes written by Claude Code from the diff. Use the points as starting places and decide on them yourself."

### PR pane: PR body

- Sticky header: title, then a mono `XS` `muted` meta line `owner/repo#n · author → base · head` (short SHA, with the author's avatar), then a row with the facts on the left and the refresh (`RefreshCw`), "open on GitHub" (`Github`, the GitHub mark) and "open in editor" (`CodeXml`) icon buttons on the right, then the CI checks line, the stack (one row per PR, bottom first, joined by a `kit::stack_rail`), and tabs (Description / Diff / Comments / Commits / Artifacts). The selected tab has a 2px `accent` underline. Comments, Commits and Artifacts follow their label with how many items they hold, `kit::tab_count` (the number in `XS` on a `line` fill, `fg` on the selected tab and `muted` on the others), once the list has loaded and not at zero. Tabs that do not fit the pane move, in order, to a ghost `Ellipsis` menu at the end of the strip (as Zed's overflow menus) that lists them with their counts; the selected tab always stays in the strip. Selecting another PR shows its Description, whichever tab was open; an action that opens a PR at a tab (the review toast's "Show comments") shows that tab. Comments counts every review comment and reply, conversation comment, and submitted review
- Facts: `kit::fact_chip`s (hairline `line` outline, mono `XS`, `muted`), wrapping. Only parts that carry a state are colored: the file count with `+n` in `ok` and `−n` in the must color, CI as `● CI passed` in `ok` / must / should for passed / failed / running (only when the PR has no checks line, which shows CI itself), then the note's review state and effort
- Description: Markdown (gpui-component `TextView`)
- Diff: one collapsible block per file, with a 230px file list fixed on the right (a `ListTree` icon button right of the tabs hides and shows it; it is `accent` while the list is shown). Hunk headers use the `accent_soft` background
- Review points in the diff: each point the diff shows has a marker in the gutter lane at its first shown line, always visible: its severity's icon (must `CircleAlert`, should `TriangleAlert`, question `CircleQuestionMark`, nit `Info`) in the severity color. Clicking it focuses the point in the note and marks its lines. The lines of the point last opened are marked with `accent` at `alpha::SELECTED`, and opening a point scrolls its lines to the middle of the view
- Hovering a line shows a "+" button to add a draft comment. It takes the place of the line's change sign and is as wide as the sign column, so it never covers the code (as Zed keeps its review button in the gutter); the editor button or point marker sits to its left. On a line of a selection, made on the line numbers or the code, it comments on all the selected lines. Draft comments have a dashed border in the should color, with `Pencil` (edit) and `Trash` (remove) icon buttons at the right of their label. While a comment on several lines is being written, its lines keep the selection fill (`accent` at `alpha::SELECTED`) until it is saved or cancelled, as on GitHub; saved drafts of several lines mark their lines with the should soft color
- The draft comment editor has a ghost `Diff` icon button at the right end of its Write / Preview row that inserts a suggestion block with the commented lines (`ui::suggest`), as in GitHub's comment toolbar; the reply box of a review thread has it at the right end of its buttons. It is left out, not disabled, where GitHub takes no suggestion (deleted lines, a whole file, an outdated thread) and while previewing
- A comment input closed unsent (Close, not Discard) keeps its text. A line or file comment shows as a one-line row under its line or file header in the annotation box with a hairline `line` dashed border instead of the should color: "Unsent comment" (`XS`, `muted`), its first line (`muted`, truncated), and ghost **Continue** / **Discard** buttons
- Threads appear below their line. The review submission form opens from a button to the right of the tabs, with the keyboard in its summary (as Zed's commit modal); Escape closes it (keeping the summary) and gives the keyboard back to the panes
- The form's actions are Comment (outline), Approve (`ok` outline, gpui-component `success`) and Request changes (must outline, `danger`). None is primary, so nothing pushes toward approving. Approving while the note still has standing must points first shows, in place of the actions, the count in the must color with **Approve anyway** and **Cancel**; the approve command run again confirms. Their keys (⌘Y, ⌥⌘Z), which act only in the form, always ask this way first, since a sent review cannot be taken back: ⌘Enter confirms, as a key hint beside the buttons says, and Escape goes back
- Comments and commits show their time as the PR list writes ages ("3h ago", a date past 30 days), with the full local time in a tooltip (`pr_list::time_ago`)
- Under a comment: its reactions as outline chips with counts (the viewer's own outlined in `accent`), then one ghost `FaceGrinning` button whose menu lists the reaction kinds, as GitHub's smiley

### Settings

- A floating panel (`kit::modal`, 960px wide at most, 85% of the window's height) over the panes. Escape, a click outside, or the ghost `Close` button at its top right closes it
- Left: a search field (with a `Search` icon) and the categories (General, GitHub, Automatic reviews, Claude, Repositories, Tools). The selected category uses the list selection style (section 5). Typing in the search field lists every setting whose label or hint matches, grouped by category
- Right: the category's title (`text::TITLE`), then one row per setting separated by `line` hairlines: the label (medium) and its hint (`kit::hint`) on the left, the control (300px) on the right. Wide controls (textareas, the repository list, models) sit under the label
- Settings apply as they change: buttons, switches and menus save at once; a text field saves when it loses focus or on Return; a textarea when it loses focus. There is no Save button. A footer line (mono `text::XS`) shows the last result or a failure in the must color
- UI font and Code font are each a searchable menu of the installed families (Default first) beside a size field with − and + steppers
- Appearance is three cards, each a small picture of the window in the chosen light or dark theme (System is half light, half dark) above its name; the chosen card has a 2px `accent` outline. Light theme and Dark theme are each a menu of the bundled themes for that mode. Language is segmented outline buttons, the chosen one selected with an `accent` outline; on/off settings are gpui-component `Switch`es

## 4. Diagram

Nodes are absolutely positioned elements; edges are drawn with canvas `PathBuilder` (plan D5-B). Coordinates use the scene's `w` / `h` as the base and scale to the pane width (minimum 640px wide; narrower panes scroll horizontally). The frame keeps only the rows that hold nodes and edges, with 32px above and below, instead of the scene's whole height.

| Node `kind` | Look |
|---|---|
| `svc` (default) | `surface` background, 1.5px `line` border |
| `store` | `accent_soft` background |
| `ext` | Dashed border |
| `note` | No background, dotted border |
| `gate` | Should soft background, should border |
| `data` | Nit soft background |

Node labels are `text::MD` bold; `sub` is `text::XS` `muted`. Edges are 1.6px `line` with an arrowhead; labels are `text::XS` `muted`. `dashed` edges are dashed.

Interaction:

- Scene switch: a row of ghost scene-name buttons above the diagram. The selected one has the selected fill
- Step navigation: `ChevronLeft` / `ChevronRight` outline icon buttons (previous and next step) under the scene switch and above the diagram and its caption (so they stay put while the caption's height changes), plus one dot per step (current in `accent`; steps containing `bad` get a must outline). The ←/→ keys also step
- Step emphasis: the diagram enters a "focus" state where other nodes drop to 0.38 opacity and other edges to 0.35
  - `on` nodes: 2.5px `accent` border
  - `bad` nodes: 2.5px must border, must soft background
  - `flow` edges: 2.2px dashed `accent`, animated in the direction of flow
  - `bad` edges: dashed must
  - `set`: rewrites the node's `sub` and briefly flashes it in `accent`
- Caption: the step number (mono, `muted`) and text. Steps containing `bad` render the text in the must color
- When the system "Reduce motion" setting is on, all animation stops

### Diagrams in Markdown

` ```mermaid ` and ` ```svg ` blocks are drawn in a `kit::block` on `bg`, as wide as the pane allows up to the drawing's own width and as tall as its proportions make it (no empty space under a shrunk diagram). Above it, right-aligned, a ghost `xsmall` `Expand` icon button (enlarge) and a toggle between the source and the diagram, whose icon is what a click shows (`Code` / `Image`). A click on the diagram also enlarges it.

The enlarged diagram follows Zed's image viewer: a `kit::modal` 92% wide and 90% tall over the scrim, with a toolbar (`MD` title on the left; zoom out `Minus`, the zoom percentage as a ghost button that goes to the actual size, zoom in `Plus`, fit `Maximize`, close `Close`) above a stage on `bg`. It opens fitted to the stage, never past the actual size. The wheel or a drag pans (open / closed hand cursor); ⌘-wheel or a pinch zooms at the pointer, 10% to 2000%. Keys: ⌘= / ⌘+ zoom in, ⌘- zoom out, ⌘0 actual size, ⇧⌘0 fit, Esc closes, as does a click on the scrim. The drawing is rasterized again at the next power of two of the zoom, so it stays sharp when zoomed in.

## 5. State styling

| State | Look |
|---|---|
| Hover | List rows: `theme::hover_fill`, no outline. Other rows and buttons: background becomes `surface` or `bg` (inside a pane) |
| Focus | 2px `accent` ring |
| Selected | List: `surface` fill with a `line` outline and rounded corners (never a colored edge bar). Tabs: underline. Toggles: `accent_soft` background |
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
- Light / dark follows the OS appearance unless Settings picks Light or Dark. Colors are used only through tokens
- The list, tabs, and diagram are fully keyboard operable. Buttons and icons have accessibility labels
- Context menu on PR list rows: re-review, open on GitHub, copy URL

Not adopted:

- Toolbar customization, multiple windows, Spotlight, Quick Look, Share, Services, AppleScript, Dock badges (out of scope for the first release)
- SwiftUI / AppKit code samples (translated to GPUI instead)

### gpui-kit / gpui-kit-design-guides

- UI code never writes raw colors, font sizes, radii, opacities, or off-scale spacing; it goes through the `theme.rs` tokens, the `ui::kit` components, and the gpui-component `Theme` (section 8)
- In-app actions use `Button` (ghost / outline when it should read quietly). `Link` is only for external URLs such as GitHub
- An action is an icon alone (`kit::icon_button`), as in Zed, when the icon is well known and a wrong click is cheap: edit, remove, open, back, previous / next, show / hide. Its name is always in the tooltip, with the shortcut when it has one. An action keeps its label when it sends or confirms something (Approve, Send reply, Save), when it ends an input (Close keeps the text, Discard drops it), when the label carries a state or count (Submit review (n), Continue reply), or when it is the next step the view asks for (Start review, Open Settings)
- One icon means one thing: `CodeXml` opens the editor, `Github` (the GitHub mark) opens GitHub, `Trash` removes, `ChevronLeft` alone goes back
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

## 8. Design system

The rules in this section apply to every change under `crates/periscope/src/ui/`. `cargo test` enforces the mechanical ones (`crates/periscope/tests/design_tokens.rs`).

### Tokens

| Kind | Where | Values |
|---|---|---|
| Color | `theme::palette(cx)` → `Palette` fields, `theme::c`, `theme::severity_colors`, `theme::hover_fill` (a hovered list row) | Section 1 |
| Type | `theme::text` (rems of the UI font size); `theme::code_font(cx)` for code | `XS` 11, `SM` 12, `MD` 13, `BASE` 14, `LG` 15, `TITLE` 19 at the default size; code 12 (section 2) |
| Spacing | gpui's spacing methods (`gap_*`, `p*_*`, `m*_*`), steps of 4px | `0p5` 2px, `1` 4px, `1p5` 6px, `2` 8px, `3` 12px, `4` 16px, `6` 24px |
| Radius | `theme::radius` | `SM` 4px (badges, chips, inline buttons), `MD` 6px (code excerpts, cards, diagram nodes), `LG` 8px (panels, overlays); `rounded_full()` for avatars and dots |
| Opacity | `theme::alpha` | `TINT` 0.12, `SELECTED` 0.20, `SCRIM` 0.30, `DIMMED` 0.38, `SOFT_BORDER` 0.45, `DISABLED` 0.55, `SETTLED` 0.75 |

Spacing guide: 4px between an icon and its label or inside a badge, 8px between items in a row and between stacked lines, 12px between a list row's parts and inside a card, 16px between groups in a pane, 24px inside panels.

Sizes that are layout, not style (pane widths, the 72px severity column, the diagram's stroke widths) stay as `px(...)` next to the code that uses them, named as a `const` when used more than once.

### Components (`ui::kit`)

| Function | Use it for |
|---|---|
| `badge(p, Tone, label)` | A state or count: severity, "draft", "resolved". `Tone::Severity(s)`, `Ok`, `Accent`, `Neutral` |
| `section_heading(p, title)` | The heading above a group inside a pane (Focus, Review points, Threads, Questions): mono, uppercase, `XS`; the caller sets the space around it |
| `group_heading(p, title)` | The heading of a list group (PR list groups) |
| `pane_label(p, label, focused)` | A pane's name at its top; underlined in `accent` on the pane the keyboard works in |
| `panel(p)` | A top-level group in a pane: flat, no fill or border |
| `severity_tag(p, severity)` | A review point's severity as a colored uppercase word, no fill |
| `block(p)` | A bordered block inside a panel: code excerpt, card, preview |
| `meta_row(p)` | A row of secondary facts |
| `fact_chip(p)` | One fact about a PR (diff size, CI, effort) as a quiet outlined mono chip; the caller adds the content and colors only its state |
| `count_tag(p, severity, n)` | A compact severity count such as `M2` in dense rows (PR list), where a full badge would crowd the title |
| `tab_count(p, n, selected)` | How many items a tab holds, after its label: the number in `XS` on a `line` fill, `SM` radius; `fg` when selected, else `muted`; left out while unknown or zero |
| `count_badge(p, n)` | A count laid over an icon's bottom right corner, as Zed's `CountBadge`: `XXS` `bg` on a `muted` pill, "99+" past 99; the parent is `relative()` and keeps room for it |
| `stack_rail(p, icon, joined, lead)` | The column at the left of a PR in a stack (PR list, PR pane): the PR's icon on a 2px line (`muted` at `alpha::SOFT_BORDER`) that joins it to the rows above and below |
| `key_hint(p, kbd, label)` | A keyboard shortcut and what it does, in the status bar |
| `icon_button(id, icon, name)` | An action shown as an icon alone (section 6): a ghost `xsmall` `Button` with its name in the tooltip |
| `error_line(p, message)` | A one-line failure in the must color |
| `scrim()` | The backdrop color behind a modal overlay |
| `modal(p)` | A panel floating over the window on the scrim (Settings, the diagram viewer): `bg`, `line` border, `LG` radius, large shadow; the caller sets its size |
| `action_keys(action, window, cx)` | The keys bound to a command, one `Kbd` per stroke, where a sequence such as ⌘K W may show (the command palette, the PR list's grouping menu) |
| `write_preview(prefix, context, previewing, on_toggle)` | The **Write** / **Preview** switch above a comment input (the draft editor, the review summary): two ghost buttons, the shown one selected, the shortcut in their tooltip |
| `hint(p, message)` | An empty state or footer note |
| `toast(p)` | A short message floating at the bottom of the window (see Toasts below): `surface` card, `line` border, `LG` radius, large shadow, `MD` text |
| `edited_tag(p, id, open)` | "edited" (`Pencil`, `XS`, `muted`, hoverable) after the location of a review point changed since the review; a click opens its edit history, and `open` keeps it in `fg` while the history shows |
| `not_in_diff_tag(p, id)` | "not in the diff" (`EyeOff`, `XS`, `muted`, with a tooltip) next to a location the PR's diff does not show: review points and call tree functions |

Multi-line text fields grow with their text: create the `TextareaState` with `.auto_grow(min_rows, ui::GROWN_ROWS)` and give the `Textarea` no fixed height.

Actions are gpui-component `Button`s (section 6), inputs are gpui-component inputs, and Markdown goes through `ui::markdown`. Each kit function returns a styled element, so callers can still add an id, a `debug_selector`, or handlers.

### Rules

1. Never write a raw color (`rgb(...)`, `0x...`, `gpui::black()`), font size (`text_size(px(...))`, `text_xs()`), radius (`rounded(px(...))`, `rounded_lg()`), or opacity (`.opacity(0.4)`) in `ui/`. Use the tokens above.
2. Use only the spacing steps above. A gap that needs a value off the scale means the layout wants a different structure, not a new step.
3. Before styling a `div` by hand, look for a kit function. If the same styled element appears in two places, add it to `ui::kit` and use it in both.
4. A new token or component is a design-system change: add it to `theme.rs` or `ui::kit`, document it in this file in the same change, and say why in the PR.
5. A value that is derived rather than chosen (a font size computed from an avatar's size) may stay raw with a `// design-token: allow <reason>` comment on its line.
6. `tests/design_tokens.rs` keeps a baseline of files allowed to hold violations. It is empty: keep it that way instead of adding entries.

