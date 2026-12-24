<img alt="periscope app icon" src="doc/images/icon.png" width="96">

# Periscope

A macOS app for reviewing GitHub pull requests with [Claude Code](https://docs.claude.com/en/docs/claude-code) at your side.

periscope watches a GitHub search query for pull requests, has Claude Code write a first-pass review note for each new head commit, and gives you one window to read the note and the diff, write and submit reviews, reply to threads, and ask Claude Code questions about the PR.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="doc/images/screenshot-dark.png">
  <img alt="The periscope window: the PR list, a question to Claude Code about a review point, the first-pass review note and the PR's diff" src="doc/images/screenshot-light.png">
</picture>

[日本語版 README](README.ja.md)

> [!WARNING]
> periscope is alpha software. Settings, stored data and shortcuts may change between releases without a migration.

## Features

- **First-pass review notes.** For every new head commit, Claude Code reads a worktree of the PR and writes a note: a summary, the key changes, where to focus, a call tree of the changed functions, a diagram of the change, and review points ranked must / should / question / nit with their code.
- **The whole review in one window.** The PR's description, diff and comments sit next to the note. Write draft comments on diff lines (or let the agent draft them), reply to threads, react, and submit the review without opening a browser.
- **Ask about the PR.** Ask Claude Code follow-up questions in the agent conversations pane, quoting review points, diff lines or any selected text.
- **Answers at your level.** An optional knowledge profile, inferred from your questions, tells later reviews and answers what you already know.
- **Made for a queue of PRs.** PRs are grouped by topic, repository or date, stacked PRs stay together, and the list shows unread changes, reviewers and CI at a glance. Automatic reviews are capped and pause before your Claude plan's usage limits.
- **Keyboard first.** A command palette, pane navigation and shortcuts you can change in a Zed-style keymap editor.
- **Light and dark, English and Japanese.**

Claude Code only reads a worktree of the PR. It cannot run commands, edit files or reach GitHub; periscope itself talks to GitHub with your token (see [doc/adr](doc/adr)). Terms follow [GLOSSARY.md](GLOSSARY.md).

## Requirements

- macOS 14 or later on Apple silicon
- [Claude Code](https://docs.claude.com/en/docs/claude-code) (`claude`), signed in
- `git`
- A GitHub personal access token that can read the repositories in your query, and write pull request reviews and comments if you submit them from periscope
- A local clone of each repository you want reviewed

## Install

1. Download `periscope-{version}-aarch64-apple-darwin.zip` from [Releases](https://github.com/handlename/periscope/releases) and unzip it.
2. Move `Periscope.app` to `/Applications`.
3. The app is signed ad hoc, not notarized, so Gatekeeper blocks the first launch. Either remove the quarantine attribute:

   ```sh
   xattr -dr com.apple.quarantine /Applications/Periscope.app
   ```

   or open the app once, then allow it in **System Settings > Privacy & Security**.

Every build has a new ad-hoc signature, so after an update macOS asks again whether Periscope may read its Keychain item. Choose **Always Allow**.

## Setting up

### Personal access token

periscope talks to GitHub with the token only. Fetching a PR into a worktree uses your local git and its own credentials, not the token.

#### Fine-grained token (recommended)

- **Resource owner**: the account or organization that owns the repositories. An organization may have to approve the token.
- **Repository access**: the repositories your query matches.
- **Repository permissions**:

  | Permission | Access | Used for |
  |---|---|---|
  | Pull requests | Read and write | Searching PRs, PR details, commits, files and review comments; submitting reviews, replying in threads, reactions on review comments |
  | Issues | Read and write | Conversation comments: reading, posting quoted replies, reactions |
  | Checks | Read | CI state of the head commit |
  | Commit statuses | Read | CI state of the head commit |
  | Contents | Read | Opening a commit in the Commits tab or from a commit link; the lines a permalink shows; previewing a Markdown file of the diff; showing images kept in a repository |
  | Metadata | Read | Required by GitHub; selected automatically |

  If you only read in periscope and never submit reviews, replies or reactions, Read is enough for Pull requests and Issues.

  The CI state comes from one GraphQL query that also reads the review decision and the unresolved threads for the review prompt. Without Checks or Commit statuses, GitHub may refuse that query, and first-pass reviews then fail. This has not been tested, so grant both.

#### Classic token

- `repo`, or `public_repo` if every repository is public.
- For an organization that uses SAML SSO, authorize the token for that organization.
- `read:org` to list teams among the requested reviewers. Without it the list shows requested users and reviews only.

GitHub search leaves out repositories the token cannot read without an error, so a token without access to an organization finds no PRs there. When the query finds nothing, check the token's resource owner, repository access and SSO authorization.

### Settings

To get started, open **Settings** (⌘,) and:

1. Paste the personal access token.
2. Enter a query, such as `is:open review-requested:@me`.
3. Under **Repositories and clone paths**, add the local clone of each repository the query finds.

periscope then lists the matching PRs and starts first-pass reviews on its own.

All the settings are below. They are grouped into categories, with a search field above them, and apply as you change them: a text field is saved when you leave it or press Return.

- **Personal access token**: stored in the macOS Keychain (service `periscope`).
- **Query**: a GitHub search query, for example `is:open review-requested:@me`. `is:pr` is added for you. periscope does not search with an empty query.
- **Review prompt**: extra instructions for the first-pass review (optional).
- **Poll interval**: in seconds, 60 or more (default 300).
- **Automatic first-pass reviews**: how many first-pass reviews periscope queues by itself at a time (default 3, 0 for none). It starts with the most recently updated PRs and queues the next ones as these finish. PRs not reviewed yet are listed as "Not reviewed"; **Review** in the list, **Start the first-pass review** in the note pane or ⌘R starts one right away.
- **Pause automatic reviews at**: a percentage of your Claude plan's 5-hour and weekly (7-day) usage limits. While either is reached, periscope starts no first-pass review by itself; manual reviews and questions still run, and the status bar says why automatic reviews are paused. The usage is what Claude Code reported in periscope's last review or question, so usage from elsewhere shows up at the next run. Leave a field blank to never pause on it. With an API key instead of a plan, Claude Code reports no usage and nothing is paused.
- **Models**: the model for first-pass reviews and the model for questions, each passed to `claude --model`. Pick an alias (`opus`, `sonnet`, `haiku`) or a model ID (`claude-opus-5-5`, `claude-sonnet-5-5`, `claude-haiku-5-5`) from the menu, or type another model ID. Leave a field blank to use Claude Code's default. A value with spaces or one that starts with `-` is refused, so it can never be read as a flag. The agent conversations pane shows the model each session started with.
- **Knowledge profile**: on by default. After every 3 answered questions, periscope has Claude Code fold them into a short Markdown profile of what you know well and less well, and hands that profile to later first-pass reviews and answers so they explain at your level. The profile is `knowledge.md` next to `settings.json`; edit it in Settings or in any editor. The update uses the question model, runs with no tools in an empty directory, and waits while automatic reviews are paused. Turn it off to stop both the updates and their use.
- **Repositories and clone paths**: **Add repository…** asks for the folder of a local clone and takes `owner/repo` from its git remote on github.com (`origin` first). PRs from a repository without a clone path are listed as "Clone path not set" and are not reviewed; **Set clone path…** on such a PR asks for the clone in Finder.
- **Appearance**, **Light theme** and **Dark theme**: the appearance is System (follows the macOS appearance, the default), Light, or Dark; the light and dark themes are the color themes used in each mode, as in Zed's `theme` setting. Besides the defaults (Periscope Light and Periscope Dark), periscope bundles One, Ayu, Gruvbox, Solarized and Catppuccin. The diff's syntax colors and Mermaid diagrams follow the theme. They are saved as `appearance`, `light_theme` and `dark_theme`.
- **UI font** and **Code font**: a family from the installed fonts and a size, each set apart, as in Zed's UI and buffer fonts. The UI font is used for labels and text; every other text size, and the spacing, follow its size (default: Inter at 14pt, or the system font when Inter is not installed). The code font is the monospace font of code, paths and SHAs; its size applies to the diff, code excerpts and review threads and does not follow the UI font size (default: JetBrains Mono at 12pt, or Menlo). **Default** at the top of a font menu goes back to the default family. They are saved as `ui_font_family`, `ui_font_size`, `code_font_family` and `code_font_size`.
- **Language**: English or Japanese. Review notes and answers are written in this language.
- **Diff**: **Hide whitespace changes** leaves changes of whitespace alone out of the Diff tab, as `git diff -w` does: a line whose only change is whitespace shows as unchanged, with its new text. **PR pane: Show or hide whitespace changes in the diff** in the command palette switches it too. **Collapsed files in the diff** lists patterns of files the Diff tab starts collapsed, one a line, besides the files `.gitattributes` marks `linguist-generated`. Patterns are read as in `.gitattributes`: `*.lock` matches in any folder, `/go.sum` only at the root, and `docs/**` everything under `docs`. Lines starting with `#` are ignored.
- **Editor command**: what the **Open in editor** button (`</>`, ⌘O) in the PR pane runs on the PR's worktree, with the worktree's path added as the last argument (default `code`). The command is split at spaces, with double quotes keeping a word together, and run without a shell, for example `cursor`, `zed`, `open -a Xcode` or `open -a "Visual Studio Code"`. It is looked up in the same `PATH` as `claude` and `git`. A PR has a worktree once its first-pass review has run.

  Point at a line in the Diff tab and click the button that appears in the line's row, between its line numbers and its code, to open that file of the worktree at that line. **Diff: Open the line in the editor** in the command palette opens the line under the pointer, or else the line last clicked. A removed line opens at the nearest line of the new file. The line is passed as each editor reads it: `--goto file:line` for VS Code, Cursor, Windsurf and VSCodium, `file:line` for Zed, Sublime Text and Helix, `+line file` for Vim and Emacs, `--line line file` for JetBrains IDEs, and the file alone for anything else. To pass it another way, put `{file}`, `{line}` and `{worktree}` in the command, for example `myeditor --open {file} --line {line}`; then nothing else is added.

Changing the query or the poll interval also refreshes the list right away.

## Using periscope

### The window

The title bar shows the selected PR and has buttons for the command palette and Settings. The status bar at the bottom has the PR list and PR pane toggles and the poll status on the left, and the zoom and agent conversations pane toggles on the right. The menu bar has every command too, with its shortcut.

The panes go from the PR list on the left, through the PR pane and the note, to the agent conversations on the right: from all your PRs, to one PR, to the review of it, to your questions about the review. Drag the dividers between the panes to resize them. Double-clicking a divider puts the pane beside it back at its default width: 340 pt for the PR list, 560 pt for the PR pane and 280 pt for the agent conversations pane. The note pane takes the rest.

When the window is too narrow for the open panes at those widths (with the note at 480 pt), as on a laptop, the PR list and the agent conversations leave the columns, so the PR pane and the note stay side by side. They open as drawers instead, the PR list from the left edge and the agent conversations from the right: ⌘1 / ⌘4, ⌘B / ⌥⌘B or their status bar buttons open one, and a click outside it, ⌘2 / ⌘3 or Enter in the PR list closes it. Widen the window and the columns come back.

⇧Esc zooms the pane the keyboard is in to fill the window, as in Zed; press it again, or move to another pane, to put it back.

### The PR list

The PR list is grouped by the topic of each PR's first-pass note (PRs without a note go to Other), by repository, or by the day each PR was created, oldest or newest first. Pick one under **Group by** above the list or in the command palette; the choice is saved as `pr_grouping` (`topic`, `repository`, `created_oldest`, `created_newest`) in the settings. A stack of PRs stays together in the group of its first PR, ordered by that PR's creation date.

A blue dot before a PR's key marks it unread: it has new commits, comments or reviews, or a new first-pass note, since you last opened it. Opening it clears the dot; a PR you have never opened counts as unread.

Each PR in the list shows its reviewers as avatars, with the login in a tooltip (a team shows its initial), each followed by an icon: an open circle for review requested, a pencil for commented, a diff mark for changes requested, a check for approved. A reviewer asked again after reviewing counts as requested. Next to the PR number are the head commit's checks: a check when they passed, a cross when one failed, a dot while they run. The clipboard after it is the first-pass review: with a check when it is done, with a cross when it failed.

PRs stacked on each other (a PR whose base branch is another open PR's head branch, in the same repository) stay together in the list, bottom first, indented by their place in the stack and marked with a layers icon. A stack starts folded: the list shows its first PR, with the number of PRs folded under it on its layers icon, and the selected one; click the layers icon of the first PR to show or fold the rest (clicking the rest of the row opens the PR). The PR pane lists the whole stack, including open PRs the search does not match, under a folded **Stack** heading; click it to show the stack, and a listed PR in it to open it. Which stacks are shown is kept until periscope quits.

### The note

Clicking a review point's location (`src/config.rs:42`, or a range such as `src/config.rs:40-44`) opens the Diff tab at those lines of the new version and marks them. A review point without a file and line has no link. Lines the diff does not show are marked "not in the diff" next to the location, and the point offers no **Comment** (GitHub refuses review comments outside the diff); opening one shows the top of its file instead. A point whose file is not in the diff offers no **Open in the diff** either.

In the note's call tree, the location of a function whose file is in the PR's diff is a link to its lines in the Diff tab. As with review points, a function whose lines the diff does not show is marked "not in the diff" next to its location. The arrow button at the end of each function's header opens its file at that line in the editor, whether or not the diff shows it.

**Conversation: Quote the review point in the question** (`?`, or the command palette) quotes the focused review point, or the one last clicked; it adds the point to the question to the agent with its severity, title, detail and location.

### The PR pane

Under the PR's title, the **Checks** line shows the head commit's CI as a bar of its checks colored by state (failed, running, passed, skipped) with their counts, as GitHub's checks summary does. Click it (or run *PR pane: Show or hide the CI checks*) to list the workflows and their jobs, failed first; each workflow and job links to its run or log on GitHub, and a commit status from another service links to its page. While CI runs, the checks are fetched again with each poll. If the token cannot read a job's workflow run, the job is listed on its own.

The Diff tab's file list is a tree of folders, a folder holding only one folder shown joined with it (`src/ui`); clicking a folder folds or unfolds it, clicking a file scrolls to it. The box above it narrows the list to the paths containing its text, case ignored, keeping their folders; Esc clears it.

A Markdown file in the Diff tab (`.md`, `.markdown`) has an eye button in its header, as in Zed's Markdown preview: it shows the file rendered as it is at the PR's head, with Mermaid diagrams drawn, and a link to the file on GitHub. The back arrow (or the Diff tab again, or ⇧⌘V) goes back to the diff. A removed file has no preview.

The Diff tab shows each review thread under the line it is on, on the old or new side, with its comments and reactions; a thread whose line is gone from the diff (outdated) shows at the top of its file. A resolved thread starts folded. Click a thread's header to fold or unfold it, and **Reply** under it to answer there as in the Comments tab. In the Comments tab, a thread's location (`src/lib.rs:12`) opens the Diff tab at its lines, marks them and unfolds the thread there; an outdated thread has no link. Hover a comment or review to show two buttons at the end of its header: one opens its permalink on GitHub in the browser, the other copies the permalink.

To comment on a line in the Diff tab, point at it and click the "+" button on its row. For several lines, first drag over them (or click the first and ⇧click the last), on the line numbers or on the code, then click "+" on one of the selected lines; the comment is shown under the last.

A draft comment in the Diff tab is shown rendered, as GitHub will show it, and has an edit button (a pencil), which opens it again in the comment editor, and a remove button (a trash can). **Reply** under it writes a draft reply in its box: replies stay with the draft, each with its own edit and remove buttons, and are sent in the draft's thread when you submit the review (removing the draft removes its replies). A reply, or a draft that has replies, cannot be posted as a single comment.

The ± button at the top right of the comment editor (⌘G, as on GitHub) inserts a ` ```suggestion ` block with the lines the comment is on, ready to edit into the change you propose. A reply to a review thread has it too, at the end of its buttons. It is not offered where GitHub takes no suggestion: on deleted lines, on a whole file, or in an outdated thread.

Closing a comment input without sending keeps what you wrote. **Close** in the comment editor (or opening the editor on another line) leaves the comment under its line as an unsent comment, with **Continue** and **Discard**; opening the editor on that line again brings the text back. **Discard** in the editor drops it. An edit of a draft closed unsaved leaves the draft as it was, marked "Unsaved edit", and its edit button brings the edit back. A reply closed with **Close** comes back when you reply to the same comment again (its button reads **Continue reply**), and the review summary comes back when the review form of that PR opens again. Unsent text lives in memory only, like drafts.

 The review form lists the drafts rendered the same way, each with a remove button. **Preview** above its summary (or ⇧⌘V) shows the summary rendered as well, before you send it; **Write** goes back to editing. Drafts stay in periscope until the review is submitted. Once a review is sent, the review form closes, a toast at the bottom of the window says so (with **Show comments**, which opens the PR's Comments tab), and the review threads are reloaded to show its comments. The toast goes away after 10 seconds, or stays while the pointer is on it. **Submit review** in the PR pane is a toggle: it opens the review form with the cursor in its summary and, pressed again (or Escape), closes it. Approving while the note still has must points asks first: the form shows how many stand, with **Approve anyway** and **Cancel**. In the form, ⌘Enter sends the review as a comment, and ⌘Y (approve) and ⌥⌘Z (request changes) ask first: ⌘Enter confirms, Escape goes back. These keys do nothing outside the form. Comment, Approve and Request changes are also commands in the command palette and the PR menu; a command that submits opens the form first, so a failure shows there.

In the Comments tab, the conversation lists the submitted reviews among the comments, in the order they were written, each with its verdict (Approved, Changes requested, Commented, Dismissed) and summary; a review that only carries line comments is left to the review threads. In the Comments tab, a review thread shows the code it is on above its comments: only the lines the comment is on, from the hunk GitHub keeps with it, so an outdated comment shows the code it was written on. A ` ```suggestion ` block in a review comment, a reply to one or a comment preview is shown as GitHub shows a suggested change: the lines the comment is on taken out and the suggestion put in, with their line numbers.

The **Commits** tab lists the PR's commits, oldest first as on GitHub, each with its subject, author, time and short SHA. Click one to open it in the tab: its full message, author, time, SHA (with a button that copies the full SHA), a link to it on GitHub, and its diff. The back arrow (or the Commits tab again) goes back to the list.

The **Artifacts** tab lists the PR's [pull request artifacts](https://docs.github.com/en/pull-requests/reference/pull-request-artifacts): reports, screenshots and walkthroughs that people, workflows and agents published to the PR's Artifacts tab on GitHub. Each shows its name, whether it is Markdown or HTML, who published it, when, and the commit it describes, marked "older commit" when that is not the PR's head. Click one to read it in the tab. A Markdown artifact is shown rendered, like the description; GitHub renders HTML artifacts itself, so one opens there with **Open on GitHub**. The back arrow (or the Artifacts tab again) goes back to the list.

A commit hash in a PR description, a comment or a commit message is a link, as on GitHub: a hash of seven digits or more that starts one of the PR's commits (and no other), or any full 40-digit SHA. Hashes in code, in existing links and plain numbers are left alone. A bare GitHub commit URL (`https://github.com/OWNER/REPO/commit/SHA`, or a PR's `/pull/N/commits/SHA`) is shortened to its SHA, or to `OWNER/REPO@SHA` for another repository. Clicking any of these, or any Markdown link to a commit URL, opens the commit in the Commits tab instead of the browser; a commit of another repository opens there too, marked as not one of the PR's.

A GitHub permalink to lines of a file (`https://github.com/OWNER/REPO/blob/REV/PATH#L10` or `#L10-L20`) in a PR description, a comment, a draft comment, its preview or the conversation shows those lines under it, up to 50, with the repository, path and revision, as GitHub does. periscope fetches the file through the GitHub API with your token; a file it cannot fetch leaves the link as it is.

An issue or pull request reference (`#123`, `GH-123` or `OWNER/REPO#123`) in a PR description, a comment, a draft comment or its preview is a link, as on GitHub; clicking it opens the issue or pull request in your browser. A bare number points into the PR's repository. Inline code, code blocks and existing links are left as they are.

Avatars and images in PR descriptions and comments are fetched without your token, except images kept in a repository (`https://github.com/OWNER/REPO/blob/REV/PATH`, its `/raw/` form, or `raw.githubusercontent.com`): periscope reads those through the GitHub API with your token, so that images in private repositories show too.

A `<details>` section in a PR description or comment is shown as its summary with an arrow; click it to unfold the rest. Sections start folded, except those whose tag has `open`, as on GitHub.

### Agent conversations

Ask the agent in a question to comment on the diff (for example "leave the first two points as comments on their lines") and it adds draft comments to those lines. They show in the Diff tab like drafts you write, to edit, remove or send with the review you submit; nothing is posted until then. The answer lists the comments added and any it could not put on the diff, such as a line outside the PR's changes, with the comment's text.

When a conversation shows that a review point does not hold as written (you explain context that settles it, or the agent finds on a second look that it is wrong, already handled, or over- or understated), the agent updates the note itself: it changes the point's severity, rewrites its title or detail, or withdraws it, and says so at the end of its answer with the reason. A withdrawn point stays in the note, struck through and marked "withdrawn", and no longer counts toward the severity counts in the PR list, the note, or the diff gutter. A changed point shows a small "edited" mark next to its location; click it to see each change with its time, the question it came from, the reason, and the old severity, title or detail. **Restore** on a change puts the point back as it read before it; the restore is kept in the history too.

In the agent conversations, a code location in a question or an answer (`src/config.rs:42`, `src/config.rs:L40-L44`, `src/config.rs#L7`, bare or as inline code) is a link that opens the Diff tab at those lines, when the PR's diff has the file; a location of a file outside the diff stays plain text.

### Diagrams

A fenced ` ```mermaid ` block in a note, a PR description, a comment, an answer or a comment preview is drawn as a diagram in the colors of the theme in use; the code button (`<>`) above it shows the block's text, and the picture button in its place switches back. A block that cannot be drawn shows its text with the reason under it.

A fenced ` ```svg ` block holding an `<svg>` element is drawn the same way, as an image in its own colors. The agent is told about both, so when a diagram or a figure explains an answer better than text, it draws one in the conversation.

A diagram wider than its pane is shrunk to fit, keeping its proportions. Click it (or the enlarge button above it) to open it over the window, as in Zed's image viewer: it opens fitted to the view; scroll or drag to move around, ⌘-scroll or pinch to zoom at the pointer, ⌘= / ⌘- to zoom in and out, ⌘0 for the actual size (or click the percentage), ⇧⌘0 to fit it again, and Esc or a click outside to close it.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| ⇧⌘P | Command palette |
| ⌘, | Open Settings; in Settings, close it |
| Esc | Close settings (clicking outside them does too) |
| ⌘1 / ⌘2 / ⌘3 / ⌘4 | Move the keyboard to the PR list / PR pane / note / agent conversations, left to right. The pane's name at its top is underlined; a click in a pane moves it there too |
| ↑ / ↓ (or K / J) | In the PR list, previous / next PR; in the note, previous / next review point (the focused point is outlined and shows its actions with their keys; each can also be clicked); nothing in the other panes |
| C | In the note: start a draft review comment on the focused point's lines, written in with the point |
| ? | In the note: quote the focused point into the question to the agent |
| O / Enter | In the note: open the focused point's lines in the diff. From the PR list, Enter moves to the note |
| E | In the note: open the focused point's file at its first line in the editor |
| ← / → | Previous / next diagram step |
| ⌘= / ⌘- / ⌘0 / ⇧⌘0 | In an enlarged diagram: zoom in / zoom out / actual size / fit; Esc closes it |
| ⌘R | Review the selected PR (first or again) |
| ⌘O | Open the selected PR's worktree in the editor |
| ⇧⌘O | Open the selected PR on GitHub |
| ⇧⌘R | Refresh the PR list now |
| ⌥⌘R | Fetch the open PR again: description, files, comments, reactions and stack (also the ↻ button by its number) |
| ⌃1 / ⌃2 / ⌃3 / ⌃4 / ⌃5 | Description / Diff / Comments / Commits / Artifacts tab |
| ⌘F | Find in the pane last clicked (note, PR or agent conversations); Enter / ⇧Enter or ⌘G / ⇧⌘G move between matches, Esc closes the find bar |
| ⌘\\ | Show or hide the PR pane |
| ⌥⌘B | Show or hide the agent conversations pane (in a narrow window, its drawer) |
| ⌘B | Show or hide the PR list (in a narrow window, its drawer) |
| ⇧Esc | Zoom the pane the keyboard is in to fill the window, or put it back |
| ⌘? | Move the keyboard to the question to the agent, opening the agent conversations pane if it is hidden |
| ⇧⌘E | Show or hide the file list of the diff |
| ⇧⌘M | Show or hide the CI checks |
| ⌘K W | Show or hide whitespace changes in the diff |
| ⌘K 1 / ⌘K 2 / ⌘K 3 / ⌘K 4 | Group the PR list by topic / repository / creation date, oldest first / newest first |
| ⌥Enter | Outside text fields: open the diff line under the pointer (or last clicked) in the editor |
| ⌃⇧G | Show or hide the review form |
| ⌘> | Quote the text or diff lines selected in the pane last clicked into the question to the agent. Code selected in the diff is quoted with the lines it was dragged across |
| ⌃P / ⌃N | In a text field: move the cursor up / down a line (keymap.json can rebind them in the `Input` context) |
| ⇧⌘V | In a draft comment or the review summary: switch between writing and preview |
| ⌘G | In a comment on the diff or a reply to a review thread: insert a suggestion block with the lines it is on |
| ⇧⌘V | Elsewhere: preview the Markdown file of the diff line under the pointer (or last clicked, or else the diff's first Markdown file); again, back to the diff |
| ⌘Enter / ⇧⌘Enter | In a draft comment: add it to the review / post it now as a single comment |
| ⇧⌘⌫ | In a draft comment: discard it |
| ⌘Enter / ⌘Y / ⌥⌘Z | In the review form: comment / approve / request changes. Approving and requesting changes ask first; ⌘Enter confirms |
| `:` | In a draft comment or the review summary: offer emoji by GitHub shortcode as you type (`:rocket` → 🚀); ↑ / ↓ choose, Enter or Tab inserts, Esc closes |
| ⌘Enter | Ask the question you typed |
| ⌘Enter | In a reply: send it now |
| ⌘H / ⌥⌘H | Hide periscope / hide the other apps |
| ⌘M | Minimize the window |
| ⌘Q | Quit |

### Command palette

⇧⌘P opens the command palette. It lists every command with its command ID and current shortcut; type to narrow it down by title or ID (letters only have to appear in order, so `opgh` finds "Open on GitHub" and `pr.diff` finds `periscope.pr.showDiff`), then press Enter. Start with `#` to find a PR in the list by number, title or repository instead.

### Changing the shortcuts

Settings › Keyboard shortcuts lists every command with its ID, keys and context, after Zed's keymap editor: filter it, record new keys for a command, or put a command back to its defaults. The changes are saved to `keymap.json` next to `settings.json`, which you can also edit by hand. See [doc/keybindings.md](doc/keybindings.md) for the page, the file format and every command ID.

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

### Previewing the UI

A debug build started with `PERISCOPE_PREVIEW=light` or `PERISCOPE_PREVIEW=dark` shows made-up PRs from `crates/periscope/src/preview.rs` instead of polling GitHub. `PERISCOPE_PREVIEW_LOCALE=en` or `ja` picks the UI language (Japanese by default), and `PERISCOPE_PREVIEW_TAB=diff`, `comments`, `commits` or `artifacts` opens that tab of the PR pane. `PERISCOPE_PREVIEW_WINDOW=2100x1000` sets the window's size in points. `PERISCOPE_PREVIEW_LAYOUT=drawer` opens the PR list's drawer (in a window too narrow for the columns) and `zoom` zooms the PR pane. The screenshots in this README are taken this way.

```sh
PERISCOPE_PREVIEW=dark PERISCOPE_PREVIEW_LOCALE=en PERISCOPE_PREVIEW_TAB=diff cargo run -p periscope
```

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

## Acknowledgements

The icons are from [Lucide](https://lucide.dev) (ISC License), bundled by gpui-kit-assets. The GitHub mark on the buttons that open GitHub, also bundled there, is a trademark of GitHub, Inc. The emoji shortcodes are GitHub's, from the [emojis](https://crates.io/crates/emojis) crate (MIT or Apache-2.0; its Unicode data under the Unicode License v3). The bundled color themes take their colors from One (Atom), Ayu, Gruvbox (via Zed's bundled themes), Solarized and Catppuccin, all under the MIT License; see [THEME_LICENSES.md](THEME_LICENSES.md). Mermaid diagrams are drawn by [Pele](https://pele.run) 1.13.0 (MIT License), bundled in `crates/periscope-core/vendor/pele` with its license, running in [QuickJS](https://bellard.org/quickjs/) (MIT License) through the [rquickjs](https://crates.io/crates/rquickjs) crate (MIT License).

## License

periscope is released under the [MIT License](LICENSE).
