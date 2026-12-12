# PeRiscope

A macOS app that helps you review GitHub pull requests. It polls a search query, has Claude Code write a first-pass review note for each new head, and lets you read the diff, write draft comments, submit reviews, reply to threads and ask Claude Code questions about the PR.

Claude Code only reads a worktree of the PR. It cannot run commands, edit files or reach GitHub (see [doc/adr](doc/adr)). Terms follow [GLOSSARY.md](GLOSSARY.md).

## Requirements

- macOS 14 or later on Apple silicon
- [Claude Code](https://docs.claude.com/en/docs/claude-code) (`claude`), signed in
- `git`
- A GitHub personal access token that can read the repositories in your query, and write pull request reviews and comments if you submit them from periscope
- A local clone of each repository you want reviewed

## Personal access token

periscope talks to GitHub with the token only. Fetching a PR into a worktree uses your local git and its own credentials, not the token.

### Fine-grained token (recommended)

- **Resource owner**: the account or organization that owns the repositories. An organization may have to approve the token.
- **Repository access**: the repositories your query matches.
- **Repository permissions**:

  | Permission | Access | Used for |
  |---|---|---|
  | Pull requests | Read and write | Searching PRs, PR details, commits, files and review comments; submitting reviews, replying in threads, reactions on review comments |
  | Issues | Read and write | Conversation comments: reading, posting quoted replies, reactions |
  | Checks | Read | CI state of the head commit |
  | Commit statuses | Read | CI state of the head commit |
  | Metadata | Read | Required by GitHub; selected automatically |

  If you only read in periscope and never submit reviews, replies or reactions, Read is enough for Pull requests and Issues.

  The CI state comes from one GraphQL query that also reads the review decision and the unresolved threads for the review prompt. Without Checks or Commit statuses, GitHub may refuse that query, and first-pass reviews then fail. This has not been tested, so grant both.

### Classic token

- `repo`, or `public_repo` if every repository is public.
- For an organization that uses SAML SSO, authorize the token for that organization.
- `read:org` to list teams among the requested reviewers. Without it the list shows requested users and reviews only.

GitHub search leaves out repositories the token cannot read without an error, so a token without access to an organization finds no PRs there. When the query finds nothing, check the token's resource owner, repository access and SSO authorization.

## Install

1. Download `periscope-{version}-aarch64-apple-darwin.zip` from [Releases](https://github.com/handlename/periscope/releases) and unzip it.
2. Move `Periscope.app` to `/Applications`.
3. The app is signed ad hoc, not notarized, so Gatekeeper blocks the first launch. Either remove the quarantine attribute:

   ```sh
   xattr -dr com.apple.quarantine /Applications/Periscope.app
   ```

   or open the app once, then allow it in **System Settings > Privacy & Security**.

## First run

Open **Settings** (⌘,) and fill in the settings below. They are grouped into categories, with a search field above them, and apply as you change them: a text field is saved when you leave it or press Return.

- **Personal access token**: stored in the macOS Keychain (service `periscope`).
- **Query**: a GitHub search query, for example `is:open review-requested:@me`. `is:pr` is added for you. periscope does not search with an empty query.
- **Review prompt**: extra instructions for the first-pass review (optional).
- **Poll interval**: in seconds, 60 or more (default 300).
- **Automatic first-pass reviews**: how many first-pass reviews periscope queues by itself at a time (default 3, 0 for none). It starts with the most recently updated PRs and queues the next ones as these finish. PRs not reviewed yet are listed as "Not reviewed"; **Review** in the list, **Start the first-pass review** in the note pane or ⌘R starts one right away.
- **Pause automatic reviews at**: a percentage of your Claude plan's 5-hour and weekly (7-day) usage limits. While either is reached, periscope starts no first-pass review by itself; manual reviews and questions still run, and the status bar says why automatic reviews are paused. The usage is what Claude Code reported in periscope's last review or question, so usage from elsewhere shows up at the next run. Leave a field blank to never pause on it. With an API key instead of a plan, Claude Code reports no usage and nothing is paused.
- **Models**: the model for first-pass reviews and the model for questions, each passed to `claude --model`. Pick an alias (`opus`, `sonnet`, `haiku`) or a model ID (`claude-opus-5-5`, `claude-sonnet-5-5`, `claude-haiku-5-5`) from the menu, or type another model ID. Leave a field blank to use Claude Code's default. A value with spaces or one that starts with `-` is refused, so it can never be read as a flag. The agent conversations pane shows the model each session started with.
- **Knowledge profile**: on by default. After every 3 answered questions, periscope has Claude Code fold them into a short Markdown profile of what you know well and less well, and hands that profile to later first-pass reviews and answers so they explain at your level. The profile is `knowledge.md` next to `settings.json`; edit it in Settings or in any editor. The update uses the question model, runs with no tools in an empty directory, and waits while automatic reviews are paused. Turn it off to stop both the updates and their use.
- **Repositories and clone paths**: **Add repository…** asks for the folder of a local clone and takes `owner/repo` from its git remote on github.com (`origin` first). PRs from a repository without a clone path are listed as "Clone path not set" and are not reviewed; **Set clone path…** on such a PR asks for the clone in Finder.
- **Theme**: System (follows the macOS appearance, the default), Light, or Dark.
- **Language**: English or Japanese. Review notes and answers are written in this language.
- **Diff**: **Hide whitespace changes** leaves changes of whitespace alone out of the Diff tab, as `git diff -w` does: a line whose only change is whitespace shows as unchanged, with its new text. **PR pane: Show or hide whitespace changes in the diff** in the command palette switches it too.
- **Editor command**: what **Open in editor** (⌘O) in the PR pane runs on the PR's worktree, with the worktree's path added as the last argument (default `code`). The command is split at spaces, with double quotes keeping a word together, and run without a shell, for example `cursor`, `zed`, `open -a Xcode` or `open -a "Visual Studio Code"`. It is looked up in the same `PATH` as `claude` and `git`. A PR has a worktree once its first-pass review has run.

  Point at a line in the Diff tab and click the button that appears in the line's row, between its line numbers and its code, to open that file of the worktree at that line. **Diff: Open the line in the editor** in the command palette opens the line under the pointer, or else the line last clicked. A removed line opens at the nearest line of the new file. The line is passed as each editor reads it: `--goto file:line` for VS Code, Cursor, Windsurf and VSCodium, `file:line` for Zed, Sublime Text and Helix, `+line file` for Vim and Emacs, `--line line file` for JetBrains IDEs, and the file alone for anything else. To pass it another way, put `{file}`, `{line}` and `{worktree}` in the command, for example `myeditor --open {file} --line {line}`; then nothing else is added.

Every build is a new ad-hoc signature, so after an update macOS asks again whether Periscope may read its Keychain item. Choose **Always Allow**.

The bundle identifier is `me.handlena.periscope` (it was `net.handlename.periscope`). The settings, the records and the Keychain item are found by the name `periscope`, not by the identifier, so they stay where they are; only macOS's own per-app state, such as the size of the folder picker, starts over.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| ⌘K | Command palette |
| ⌘, | Open Settings; in Settings, close it |
| Esc | Close settings (clicking outside them does too) |
| ⌘1 / ⌘2 / ⌘3 / ⌘4 | Move the keyboard to the PR list / agent conversations / note / PR pane. The pane's name at its top is underlined; a click in a pane moves it there too |
| ↑ / ↓ (or K / J) | In the PR list, previous / next PR; in the note, previous / next review point (the focused point is outlined and shows its actions with their keys; each can also be clicked); nothing in the other panes |
| C | In the note: start a draft review comment on the focused point's lines, written in with the point |
| ? | In the note: quote the focused point into the question to the agent |
| O / Enter | In the note: open the focused point's lines in the diff. From the PR list, Enter moves to the note |
| ← / → | Previous / next diagram step |
| ⌘R | Review the selected PR (first or again) |
| ⌘O | Open the selected PR's worktree in the editor |
| ⇧⌘R | Refresh the PR list now |
| ⌥⌘R | Fetch the open PR again: description, files, comments, reactions and stack (also the ↻ button by its number) |
| ⌃1 / ⌃2 / ⌃3 | Description / Diff / Comments tab |
| ⌘F | Find in the pane last clicked (note, PR or agent conversations); Enter / ⇧Enter or ⌘G / ⇧⌘G move between matches, Esc closes the find bar |
| ⌘\\ | Show or hide the PR pane |
| ⌥⌘\\ | Show or hide the agent conversations pane |
| ⌘? | Move the keyboard to the question to the agent, opening the agent conversations pane if it is hidden |
| ⌘> | Quote the text or diff lines selected in the pane last clicked into the question to the agent. Code selected in the diff is quoted with the lines it was dragged across |
| ⌃P / ⌃N | In a text field: move the cursor up / down a line (keymap.json can rebind them in the `Input` context) |
| ⇧⌘P | Switch the draft comment between writing and preview |
| ⌘Enter / ⇧⌘Enter | In a draft comment: add it to the review / post it now as a single comment |
| `:` | In a draft comment: offer emoji by GitHub shortcode as you type (`:rocket` → 🚀); ↑ / ↓ choose, Enter or Tab inserts, Esc closes |
| ⌘Enter | Ask the question you typed |
| ⌘Enter | In a reply: send it now |
| ⌘H / ⌥⌘H | Hide periscope / hide the other apps |
| ⌘M | Minimize the window |
| ⌘Q | Quit |

### Command palette

⌘K opens the command palette. It lists every command with its command ID and current shortcut; type to narrow it down by title or ID (letters only have to appear in order, so `opgh` finds "Open on GitHub" and `pr.diff` finds `periscope.pr.showDiff`), then press Enter. Start with `#` to find a PR in the list by number, title or repository instead.

### Changing the shortcuts

Settings › Keyboard shortcuts lists every command with its ID, keys, context and source, after Zed's keymap editor. Type to filter by command, ID or context, or press the keyboard button and then the keys to find what they run. Double-click a row (or use its pencil) and press the new keys to record them; two strokes pressed in quick succession make a sequence, and Esc stops recording. The panel warns when the keys already run another command. The other row buttons add another binding, remove one, or put a command back to its defaults. Right-click a row to copy the command's name, its ID, or its keys (in keymap.json's spelling, such as `cmd-shift-r`). Rows whose keys also run another command (where one of the two comes from keymap.json) are flagged and can be listed alone with the Conflicts filter. Changes are written to `keymap.json` and take effect at once; "Open keymap.json" opens the file in the editor from Settings. Saving from the page rewrites the file with one section per context; if the file cannot be read, the page shows why and leaves it alone until it is fixed.

The page writes the same file you can edit by hand: put a `keymap.json` next to `settings.json` (in `~/.config/periscope`, or `$XDG_CONFIG_HOME/periscope`). It is a list of sections in the same shape as Zed's keymap. Each section has an optional `context` and a `bindings` object that maps keystrokes to command IDs:

```json
[
  { "bindings": { "cmd-r": "periscope.list.refresh", "cmd-k cmd-o": "periscope.pr.openInEditor" } },
  { "context": "Panes", "bindings": { "j": "periscope.list.selectNext", "k": "periscope.list.selectPrevious", "down": null } }
]
```

An entry replaces the default with the same keystroke and context; `null` removes the default. Modifiers are `cmd`, `ctrl`, `alt`, `shift` and `fn`, joined with `-`; a space separates the keystrokes of a sequence. Entries that cannot be used (an unknown command, an unreadable keystroke or context) are skipped and listed at the top of the PR list. The file is read at start-up and whenever Settings saves it.

| Command ID | Command | Default | Context |
|---|---|---|---|
| `periscope.view.showCommands` | Command palette | `cmd-k` |  |
| `periscope.settings.open` | Open Settings | `cmd-,` |  |
| `periscope.settings.close` | Close Settings | `escape` | `Settings` |
| `periscope.settings.close` | Close Settings | `cmd-,` | `Settings` |
| `periscope.pane.focusList` | Move the keyboard to the PR list | `cmd-1` |  |
| `periscope.pane.focusAgents` | Move the keyboard to the agent conversations | `cmd-2` |  |
| `periscope.pane.focusNote` | Move the keyboard to the note | `cmd-3` |  |
| `periscope.pane.focusPr` | Move the keyboard to the PR pane | `cmd-4` |  |
| `periscope.pane.selectPrevious` | In the PR list, the previous PR; in the note, the previous review point; nothing in the other panes | `up`, `k` | `Panes` (`k`: `Panes && !Input && !Settings`) |
| `periscope.pane.selectNext` | In the PR list, the next PR; in the note, the next review point; nothing in the other panes | `down`, `j` | `Panes` (`j`: `Panes && !Input && !Settings`) |
| `periscope.note.commentOnPoint` | Start a draft review comment from the focused review point | `c` | `Panes && !Input && !Settings` |
| `periscope.note.openPoint` | Open the focused review point in the diff, its lines in the middle of the view (from the PR list: move to the note) | `o`, `enter` | `Panes && !Input && !Settings` |
| `periscope.note.openPointInEditor` | Open the focused review point's file at its first line in the editor from Settings | `e` | `Panes && !Input && !Settings` |
| `periscope.list.selectPrevious` | Previous PR, from any pane (a text field keeps the key for the start of its text) | `cmd-up` |  |
| `periscope.list.selectNext` | Next PR, from any pane (a text field keeps the key for the end of its text) | `cmd-down` |  |
| `periscope.list.groupByTopic` | Group the PR list by topic |  |  |
| `periscope.list.groupByRepository` | Group the PR list by repository |  |  |
| `periscope.list.groupByCreatedOldest` | Group the PR list by creation date, oldest first |  |  |
| `periscope.list.groupByCreatedNewest` | Group the PR list by creation date, newest first |  |  |
| `periscope.list.refresh` | Refresh the PR list | `shift-cmd-r` |  |
| `periscope.pr.refresh` | Fetch the open PR again | `alt-cmd-r` |  |
| `periscope.review.start` | Review the selected PR | `cmd-r` |  |
| `periscope.review.openForm` | Open the review form |  |  |
| `periscope.pr.openInEditor` | Open the worktree in the editor | `cmd-o` |  |
| `periscope.pane.find` | Find in the pane last clicked | `cmd-f` |  |
| `periscope.draft.togglePreview` | Switch the draft comment between writing and preview | `shift-cmd-p` |  |
| `periscope.draft.addReviewComment` | Add the comment being written to the review | `cmd-enter` | `DraftEditor` |
| `periscope.draft.addSingleComment` | Post the comment being written now, on its own | `shift-cmd-enter` | `DraftEditor` |
| `periscope.conversation.addSelection` | Quote the selection in the pane last clicked into the question to the agent | `cmd->` |  |
| `periscope.conversation.focusInput` | Move the keyboard to the question to the agent, opening the agent conversations pane | `cmd-?` |  |
| `periscope.conversation.quoteReviewPoint` | Quote the focused (or last clicked) review point in the note, or the first shown, into the question to the agent | `?` | `Panes && !Input && !Settings` |
| `periscope.pane.findNext` | Next match | `cmd-g` |  |
| `periscope.pane.findPrevious` | Previous match | `shift-cmd-g` |  |
| `periscope.diff.openLineInEditor` | Open the diff line under the pointer, or else the one last clicked, in the editor |  |  |
| `periscope.pr.openOnGitHub` | Open the PR on GitHub |  |  |
| `periscope.pr.showDescription` | Description tab | `ctrl-1` |  |
| `periscope.pr.showDiff` | Diff tab | `ctrl-2` |  |
| `periscope.pr.showComments` | Comments tab | `ctrl-3` |  |
| `periscope.note.previousStep` | Previous diagram step | `left` | `Panes` |
| `periscope.note.nextStep` | Next diagram step | `right` | `Panes` |
| `periscope.view.togglePrPane` | Show or hide the PR pane | `cmd-\` |  |
| `periscope.view.toggleAgentPane` | Show or hide the agent conversations pane | `alt-cmd-\` |  |
| `periscope.view.toggleFileTree` | Show or hide the file list |  |  |
| `periscope.view.toggleHideWhitespace` | Show or hide whitespace changes in the diff |  |  |
| `periscope.app.hide` | Hide periscope | `cmd-h` |  |
| `periscope.app.hideOthers` | Hide the other apps | `alt-cmd-h` |  |
| `periscope.app.showAll` | Show all apps |  |  |
| `periscope.app.openHelp` | Open the help |  |  |
| `periscope.window.minimize` | Minimize the window | `cmd-m` |  |
| `periscope.window.zoom` | Zoom the window |  |  |
| `periscope.app.quit` | Quit | `cmd-q` |  |

The action names used before command IDs still work in keymap.json but are deprecated:

| Deprecated action name | Command ID |
|---|---|
| `periscope::ToggleCommandPalette` | `periscope.view.showCommands` |
| `periscope::OpenSettings` | `periscope.settings.open` |
| `periscope::CloseSettings` | `periscope.settings.close` |
| `periscope::SelectPrevPr` | `periscope.list.selectPrevious` |
| `periscope::SelectNextPr` | `periscope.list.selectNext` |
| `periscope::RefreshList` | `periscope.list.refresh` |
| `periscope::Rereview` | `periscope.review.start` |
| `periscope::OpenReviewForm` | `periscope.review.openForm` |
| `periscope::OpenInEditor` | `periscope.pr.openInEditor` |
| `periscope::OpenOnGitHub` | `periscope.pr.openOnGitHub` |
| `periscope::ShowDescription` | `periscope.pr.showDescription` |
| `periscope::ShowDiff` | `periscope.pr.showDiff` |
| `periscope::ShowComments` | `periscope.pr.showComments` |
| `periscope::PrevStep` | `periscope.note.previousStep` |
| `periscope::NextStep` | `periscope.note.nextStep` |
| `periscope::ToggleRightPane` | `periscope.view.togglePrPane` |
| `periscope::ToggleAgentPane` | `periscope.view.toggleAgentPane` |
| `periscope::ToggleFileTree` | `periscope.view.toggleFileTree` |
| `periscope::ToggleHideWhitespace` | `periscope.view.toggleHideWhitespace` |
| `periscope::Hide` | `periscope.app.hide` |
| `periscope::HideOthers` | `periscope.app.hideOthers` |
| `periscope::ShowAll` | `periscope.app.showAll` |
| `periscope::OpenHelp` | `periscope.app.openHelp` |
| `periscope::Minimize` | `periscope.window.minimize` |
| `periscope::Zoom` | `periscope.window.zoom` |
| `periscope::Quit` | `periscope.app.quit` |

`Panes` is the main window outside text fields; `Settings` is the settings panel, which floats above the panes; `DraftEditor` is the comment being written on a diff line. A binding without a context works everywhere.

Changing the query or the poll interval in Settings also refreshes the list right away.

The title bar shows the selected PR and has buttons for the command palette and Settings. The status bar at the bottom has the agent conversations pane toggle and the poll status on the left, and the PR pane toggle on the right. The menu bar has every command too, with its shortcut.

Drag the dividers between the panes to resize them. Double-clicking a divider puts the pane beside it back at its default width: 260 pt for the PR list, 340 pt for the agent conversations pane and 600 pt for the PR pane. The note pane takes the rest.

The Diff tab's file list is a tree of folders, a folder holding only one folder shown joined with it (`src/ui`); clicking a folder folds or unfolds it, clicking a file scrolls to it. The box above it narrows the list to the paths containing its text, case ignored, keeping their folders; Esc clears it.

A draft comment in the Diff tab is shown rendered, as GitHub will show it, and has **Edit**, which opens it again in the comment editor (Cancel leaves it as it was), and **Remove**. The review form lists the drafts rendered the same way, each with **Remove**. Drafts stay in periscope until the review is submitted. Once a review is sent, the review form's text is cleared for the next one and the review threads are reloaded to show its comments.

A GitHub permalink to lines of a file (`https://github.com/OWNER/REPO/blob/REV/PATH#L10` or `#L10-L20`) in a PR description, a comment, a draft comment, its preview or the conversation shows those lines under it, up to 50, with the repository, path and revision, as GitHub does. periscope fetches the file through the GitHub API with your token; a file it cannot fetch leaves the link as it is.

In the Comments tab, a review thread shows the code it is on above its comments: only the lines the comment is on, from the hunk GitHub keeps with it, so an outdated comment shows the code it was written on. A ` ```suggestion ` block in a review comment, a reply to one or a comment preview is shown as GitHub shows a suggested change: the lines the comment is on taken out and the suggestion put in, with their line numbers.

The Diff tab shows each review thread under the line it is on, on the old or new side, with its comments and reactions; a thread whose line is gone from the diff (outdated) shows at the top of its file. A resolved thread starts folded. Click a thread's header to fold or unfold it, and **Reply** under it to answer there as in the Comments tab. In the Comments tab, a thread's location (`src/lib.rs:12`) opens the Diff tab at its lines, marks them and unfolds the thread there; an outdated thread has no link.

**Conversation: Quote the review point in the question** (`?`, or the command palette) quotes the focused review point, or the one last clicked; it adds the point to the question to the agent with its severity, title, detail and location.

Ask the agent in a question to comment on the diff (for example "leave the first two points as comments on their lines") and it adds draft comments to those lines. They show in the Diff tab like drafts you write, to edit, remove or send with the review you submit; nothing is posted until then. The answer lists the comments added and any it could not put on the diff, such as a line outside the PR's changes, with the comment's text.

In the agent conversations, a code location in a question or an answer (`src/config.rs:42`, `src/config.rs:L40-L44`, `src/config.rs#L7`, bare or as inline code) is a link that opens the Diff tab at those lines, when the PR's diff has the file; a location of a file outside the diff stays plain text.

Clicking a review point's location (`src/config.rs:42`, or a range such as `src/config.rs:40-44`) opens the Diff tab at those lines of the new version and marks them. A review point without a file and line has no link. Lines the diff does not show are marked "not in the diff" next to the location, and the point offers no **Comment** (GitHub refuses review comments outside the diff); opening one shows the top of its file instead. A point whose file is not in the diff offers no **Open in the diff** either.

The PR list is grouped by the topic of each PR's first-pass note (PRs without a note go to Other), by repository, or by the day each PR was created, oldest or newest first. Pick one under **Group by** above the list or in the command palette; the choice is saved as `pr_grouping` (`topic`, `repository`, `created_oldest`, `created_newest`) in the settings. A stack of PRs stays together in the group of its first PR, ordered by that PR's creation date.

A blue dot before a PR's key marks it unread: it has new commits, comments or reviews, or a new first-pass note, since you last opened it. Opening it clears the dot; a PR you have never opened counts as unread.

Each PR in the list shows its reviewers as avatars, with the login in a tooltip (a team shows its initial), each followed by an icon: an open circle for review requested, a pencil for commented, a diff mark for changes requested, a check for approved. A reviewer asked again after reviewing counts as requested. Next to the PR number are the head commit's checks: a check when they passed, a cross when one failed, a dot while they run.

A fenced ` ```mermaid ` block in a note, a PR description, a comment, an answer or a comment preview is drawn as a diagram in the colors of the light or dark appearance; **Source** above it shows the block's text and **Diagram** switches back. A block that cannot be drawn shows its text with the reason under it.

The icons are from [Lucide](https://lucide.dev) (ISC License), bundled by gpui-kit-assets. The emoji shortcodes are GitHub's, from the [emojis](https://crates.io/crates/emojis) crate (MIT or Apache-2.0; its Unicode data under the Unicode License v3). Mermaid diagrams are drawn by [Pele](https://pele.run) 1.13.0 (MIT License), bundled in `crates/periscope-core/vendor/pele` with its license, running in [QuickJS](https://bellard.org/quickjs/) (MIT License) through the [rquickjs](https://crates.io/crates/rquickjs) crate (MIT License).

In the note's call tree, the location of a function the PR's diff shows is a link to its lines in the Diff tab. Functions outside the diff are greyed out.

PRs stacked on each other (a PR whose base branch is another open PR's head branch, in the same repository) stay together in the list, bottom first, indented by their place in the stack and marked with a layers icon. A stack starts folded: the list shows its first PR, with the number of PRs folded under it, and the selected one; click the chevron by the first PR to show or fold the rest. The PR pane lists the whole stack, including open PRs the search does not match, under a folded **Stack** heading; click it to show the stack, and a listed PR in it to open it. Which stacks are shown is kept until periscope quits.

Avatars and images in PR descriptions and comments are fetched without your token.

A `<details>` section in a PR description or comment is shown as its summary with an arrow; click it to unfold the rest. Sections start folded, except those whose tag has `open`, as on GitHub.

## How periscope finds `claude` and `git`

An app opened from Finder does not get your shell's `PATH`. periscope looks for each tool in this order:

1. `PERISCOPE_CLAUDE_BIN` / `PERISCOPE_GIT_BIN`, when set
2. The `PATH` of your interactive login shell (`$SHELL -l -i -c`)
3. `~/.local/bin`, `/opt/homebrew/bin`, `~/.nix-profile/bin`, `/usr/local/bin`

The resolved paths are shown at the bottom of Settings.

## Data

Settings are stored in `~/.config/periscope/settings.json` (`$XDG_CONFIG_HOME/periscope` when `XDG_CONFIG_HOME` is set). The file can be edited by hand while periscope is closed; the personal access token is never written there. A `settings.json` left in `~/Library/Application Support/periscope` by an older version is copied there on the first start and stays where it was.

Review notes, question history and session logs are stored as JSON under `~/Library/Application Support/periscope`. Worktrees for reviews are created there too, and removed once GitHub reports the PR as closed.

## Development

Tools are pinned in `mise.toml`.

```sh
mise run ci       # fmt-check, clippy and tests (macOS)
mise run ci-core  # fmt-check, clippy and tests of periscope-core only (any OS)
mise run bundle      # dist/Periscope.app and dist/periscope-{version}-aarch64-apple-darwin.zip
mise run bundle-dev  # dist/Periscope Dev.app, a debug build for trying changes locally
```

`Periscope Dev.app` is a debug build with the `dev-mcp` feature, named Periscope Dev with the bundle ID `me.handlena.periscope.dev`, so it sits beside an installed Periscope.app instead of replacing it. It reads and writes the same settings, records and Keychain token as the release app; macOS asks once whether it may read the token, since it is signed differently. Its MCP server (below) starts only when `PERISCOPE_DEV_MCP` is set, for example `open --env PERISCOPE_DEV_MCP=47800 "dist/Periscope Dev.app"`; opened from Finder it has none. The release build and `mise run bundle` are unchanged.

GitHub Actions runs `ci-core` on Linux for pull requests, and the full `ci` on macOS only for pushes to `main` (or when started by hand), because macOS runners cost far more. Run `mise run ci` locally before pushing changes to `crates/periscope`. The release build runs on macOS only when tagpr tags a release.

`PERISCOPE_GITHUB_TOKEN` overrides the Keychain token, for running a development build without touching the Keychain.

### Development MCP server

A debug build with the `dev-mcp` feature serves an MCP server on 127.0.0.1, so an agent can read the app's state and drive it (ADR 15). Release builds and `mise run bundle` never contain it.

```sh
mise run dev-mcp   # PERISCOPE_DEV_MCP=47800 cargo run -p periscope --features dev-mcp
```

Connect Claude Code to it:

```sh
claude mcp add --transport http periscope-dev http://127.0.0.1:47800/mcp
```

Tools: `get_state` (settings without the token, poll state, errors, the selected PR, each PR's review state), `refresh`, `select_pr`, `start_review`, `set_clone_path`, `update_settings`, `open_settings`, `close_settings` and `screenshot`. They call the same `AppState` methods as the UI. `start_review` runs Claude Code. `screenshot` brings the window to the front and needs Screen Recording permission for the terminal that started the app. Set `HOME` to a scratch directory to keep the build away from your real settings and records.

Releases are made with [tagpr](https://github.com/Songmu/tagpr): merging the release pull request tags the version, and the workflow uploads the zip to the release.
