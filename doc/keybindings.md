# Keyboard shortcuts and keymap.json

The default shortcuts are listed in the [README](../README.md#keyboard-shortcuts). This page describes how to change them, and lists every command ID.

## The Keyboard shortcuts page

Settings › Keyboard shortcuts lists every command with its ID, keys, context and source, after Zed's keymap editor. Type to filter by command, ID or context, or press the keyboard button and then the keys to find what they run. Double-click a row (or use its pencil) and press the new keys to record them; two strokes pressed in quick succession make a sequence, and Esc stops recording. The panel warns when the keys already run another command. The other row buttons add another binding, remove one, or put a command back to its defaults. Right-click a row to copy the command's name, its ID, or its keys (in keymap.json's spelling, such as `cmd-shift-r`). Rows whose keys also run another command (where one of the two comes from keymap.json) are flagged and can be listed alone with the Conflicts filter. Changes are written to `keymap.json` and take effect at once; "Open keymap.json" opens the file in the editor from Settings. Saving from the page rewrites the file with one section per context; if the file cannot be read, the page shows why and leaves it alone until it is fixed.

## keymap.json

The page writes the same file you can edit by hand: put a `keymap.json` next to `settings.json` (in `~/.config/periscope`, or `$XDG_CONFIG_HOME/periscope`). It is a list of sections in the same shape as Zed's keymap. Each section has an optional `context` and a `bindings` object that maps keystrokes to command IDs:

```json
[
  { "bindings": { "cmd-r": "periscope.list.refresh", "cmd-k cmd-o": "periscope.pr.openInEditor" } },
  { "context": "Panes", "bindings": { "j": "periscope.list.selectNext", "k": "periscope.list.selectPrevious", "down": null } }
]
```

An entry replaces the default with the same keystroke and context; `null` removes the default. Modifiers are `cmd`, `ctrl`, `alt`, `shift` and `fn`, joined with `-`; a space separates the keystrokes of a sequence. Entries that cannot be used (an unknown command, an unreadable keystroke or context) are skipped and listed at the top of the PR list. The file is read at start-up and whenever Settings saves it.

## Command IDs

| Command ID | Command | Default | Context |
|---|---|---|---|
| `periscope.view.showCommands` | Command palette | `shift-cmd-p` |  |
| `periscope.settings.open` | Open Settings | `cmd-,` |  |
| `periscope.settings.close` | Close Settings | `escape` | `Settings` |
| `periscope.settings.close` | Close Settings | `cmd-,` | `Settings` |
| `periscope.pane.focusList` | Move the keyboard to the PR list | `cmd-1` |  |
| `periscope.pane.focusPr` | Move the keyboard to the PR pane | `cmd-2` |  |
| `periscope.pane.focusNote` | Move the keyboard to the note | `cmd-3` |  |
| `periscope.pane.focusAgents` | Move the keyboard to the agent conversations | `cmd-4` |  |
| `periscope.pane.selectPrevious` | In the PR list, the previous PR; in the note, the previous review point; nothing in the other panes | `up`, `k` | `Panes` (`k`: `Panes && !Input && !Settings && !DiagramViewer`) |
| `periscope.pane.selectNext` | In the PR list, the next PR; in the note, the next review point; nothing in the other panes | `down`, `j` | `Panes` (`j`: `Panes && !Input && !Settings && !DiagramViewer`) |
| `periscope.note.commentOnPoint` | Start a draft review comment from the focused review point | `c` | `Panes && !Input && !Settings && !DiagramViewer` |
| `periscope.note.openPoint` | Open the focused review point in the diff, its lines in the middle of the view (from the PR list: move to the note) | `o`, `enter` | `Panes && !Input && !Settings && !DiagramViewer` |
| `periscope.note.openPointInEditor` | Open the focused review point's file at its first line in the editor from Settings | `e` | `Panes && !Input && !Settings && !DiagramViewer` |
| `periscope.list.selectPrevious` | Previous PR, from any pane (a text field keeps the key for the start of its text) | `cmd-up` |  |
| `periscope.list.selectNext` | Next PR, from any pane (a text field keeps the key for the end of its text) | `cmd-down` |  |
| `periscope.list.groupByTopic` | Group the PR list by topic | `cmd-k 1` |  |
| `periscope.list.groupByRepository` | Group the PR list by repository | `cmd-k 2` |  |
| `periscope.list.groupByCreatedOldest` | Group the PR list by creation date, oldest first | `cmd-k 3` |  |
| `periscope.list.groupByCreatedNewest` | Group the PR list by creation date, newest first | `cmd-k 4` |  |
| `periscope.list.refresh` | Refresh the PR list | `shift-cmd-r` |  |
| `periscope.pr.refresh` | Fetch the open PR again | `alt-cmd-r` |  |
| `periscope.review.start` | Review the selected PR | `cmd-r` |  |
| `periscope.review.toggleForm` | Show or hide the review form of the selected PR | `ctrl-shift-g`, `escape` (hides it) | (`escape`: `ReviewPreview`) |
| `periscope.review.comment` | Submit the review as a comment, with the summary in the review form | `cmd-enter` | `ReviewForm` |
| `periscope.review.approve` | Approve the PR, with the summary in the review form | `cmd-y` (asks first) | `ReviewForm` |
| `periscope.review.requestChanges` | Request changes, with the summary in the review form | `alt-cmd-z` (asks first) | `ReviewForm` |
| `periscope.pr.openInEditor` | Open the worktree in the editor | `cmd-o` |  |
| `periscope.pane.find` | Find in the pane last clicked | `cmd-f` |  |
| `periscope.draft.togglePreview` | Switch the draft comment, or the review summary, between writing and preview | `shift-cmd-v` | `DraftEditor`, `ReviewForm` |
| `periscope.draft.insertSuggestion` | Insert a suggestion block with the lines the comment being written is on | `cmd-g` | `(DraftEditor \|\| ReplyBox) > Input` |
| `periscope.draft.addReviewComment` | Add the comment being written to the review | `cmd-enter` | `DraftEditor` |
| `periscope.draft.addSingleComment` | Post the comment being written now, on its own | `shift-cmd-enter` | `DraftEditor` |
| `periscope.draft.discard` | Close the comment being written, dropping its text | `shift-cmd-backspace` | `DraftEditor` |
| `periscope.conversation.addSelection` | Quote the selection in the pane last clicked into the question to the agent | `cmd->` |  |
| `periscope.conversation.focusInput` | Move the keyboard to the question to the agent, opening the agent conversations pane | `cmd-?` |  |
| `periscope.conversation.quoteReviewPoint` | Quote the focused (or last clicked) review point in the note, or the first shown, into the question to the agent | `?` | `Panes && !Input && !Settings && !DiagramViewer` |
| `periscope.pane.findNext` | Next match | `cmd-g` |  |
| `periscope.pane.findPrevious` | Previous match | `shift-cmd-g` |  |
| `periscope.diff.openLineInEditor` | Open the diff line under the pointer, or else the one last clicked, in the editor | `alt-enter` | `Panes && !Input && !Settings && !DiagramViewer` |
| `periscope.diff.previewMarkdown` | Preview the Markdown file of the diff line under the pointer, or else of the one last clicked, or else the diff's first Markdown file; in a preview, go back to the diff | `shift-cmd-v` | `Panes` |
| `periscope.pr.openOnGitHub` | Open the PR on GitHub | `shift-cmd-o` |  |
| `periscope.pr.showDescription` | Description tab | `ctrl-1` |  |
| `periscope.pr.showDiff` | Diff tab | `ctrl-2` |  |
| `periscope.pr.showComments` | Comments tab | `ctrl-3` |  |
| `periscope.pr.showCommits` | Commits tab | `ctrl-4` |  |
| `periscope.pr.showArtifacts` | Artifacts tab | `ctrl-5` |  |
| `periscope.note.previousStep` | Previous diagram step | `left` | `Panes` |
| `periscope.note.nextStep` | Next diagram step | `right` | `Panes` |
| `periscope.diagram.zoomIn` | Zoom in on the enlarged diagram | `cmd-=`, `cmd-+` | `DiagramViewer` |
| `periscope.diagram.zoomOut` | Zoom out of the enlarged diagram | `cmd--` | `DiagramViewer` |
| `periscope.diagram.actualSize` | Show the enlarged diagram at its actual size | `cmd-0` | `DiagramViewer` |
| `periscope.diagram.fit` | Fit the enlarged diagram to the view | `shift-cmd-0` | `DiagramViewer` |
| `periscope.diagram.close` | Close the enlarged diagram | `escape` | `DiagramViewer` |
| `periscope.view.togglePrPane` | Show or hide the PR pane | `cmd-\` |  |
| `periscope.view.toggleAgentPane` | Show or hide the agent conversations pane (in a narrow window, its drawer) | `alt-cmd-b` |  |
| `periscope.view.toggleListPane` | Show or hide the PR list (in a narrow window, its drawer) | `cmd-b` |  |
| `periscope.view.toggleZoom` | Zoom the pane the keyboard is in to fill the window, or put it back | `shift-escape` |  |
| `periscope.view.toggleFileTree` | Show or hide the file list | `shift-cmd-e` |  |
| `periscope.view.toggleChecks` | Show or hide the CI checks under the PR's title | `shift-cmd-m` |  |
| `periscope.view.toggleHideWhitespace` | Show or hide whitespace changes in the diff | `cmd-k w` |  |
| `periscope.app.hide` | Hide periscope | `cmd-h` |  |
| `periscope.app.hideOthers` | Hide the other apps | `alt-cmd-h` |  |
| `periscope.app.showAll` | Show all apps |  |  |
| `periscope.app.openHelp` | Open the help |  |  |
| `periscope.window.minimize` | Minimize the window | `cmd-m` |  |
| `periscope.window.zoom` | Zoom the window |  |  |
| `periscope.app.quit` | Quit | `cmd-q` |  |

## Deprecated action names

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
| `periscope::ToggleReviewForm` | `periscope.review.toggleForm` |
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

## Contexts

`Panes` is the main window outside text fields; `Settings` is the settings panel, which floats above the panes; `DraftEditor` is the comment being written on a diff line; `ReplyBox` is the reply being written to a review thread whose lines can take a suggestion; `ReviewForm` is the review form, and `ReviewPreview` its previewed summary. A binding without a context works everywhere, and wins over one on a context around the keyboard's place.

`cmd-k` is the first stroke of several defaults. Bound alone, it still works, but only after a short wait for the second stroke; remove the defaults that start with it to do away with the wait.
