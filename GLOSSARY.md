# GLOSSARY

Code, documentation, ADRs, and UI copy in periscope use the terms in these tables. "Identifier" is the name used for types, functions, and modules. "UI label (en)" and "UI label (ja)" are the strings shown in the UI for each locale; `—` means the term does not appear in the UI.

## GitHub and pull requests

| Term | Identifier | UI label (en) | UI label (ja) | Definition |
|---|---|---|---|---|
| Pull request (PR) | `PullRequest` | PR | PR | A GitHub pull request; what periscope polls and reviews |
| PR key | `PrKey` | — | — | `{owner, repo, number}`, which identifies a PR. Also used in the stored file name `{owner}__{repo}__{number}.json` |
| PR summary | `PrSummary` | — | — | The PR overview a poll fetches: PR key, head SHA, title, author, updated time |
| Head SHA | `head_sha` | head | head | The commit SHA the PR's head branch points to. Updates are detected only by changes to this value |
| Query | `Query` / `query` | Query | クエリ | The GitHub search query that selects PRs (e.g. `is:open review-requested:@me`). `is:pr` is added when missing |
| Diff | `diff` / `patch` | Diff | 差分 | A PR's changes. The API's `files[].patch` is the patch for one file |
| Hunk | `Hunk` | — | — | One `@@` section of a patch. Each line has `old_line` / `new_line` / `side` |
| Side | `Side` (`Left` / `Right`) | — | — | Whether a diff line is on the old (LEFT) or new (RIGHT) side; same as the GitHub API's `side` |
| Commit | `CommitInfo` / `CommitRef` | Commit | コミット | A commit of the PR, or one a link points to. The Commits tab lists the PR's commits and opens one with its message and diff (`CommitDetail`) |
| Artifact | `Artifact` | Artifacts | アーティファクト | A Markdown or HTML document published to a PR's Artifacts tab on GitHub (a report, screenshots, a walkthrough), possibly tied to a commit. The Artifacts tab lists them and shows a Markdown one rendered |
| Commit link | `link_commits` | — | — | A commit hash or GitHub commit URL in Markdown made a link to the commit's GitHub URL; clicking it opens the commit in the Commits tab |
| Markdown preview | `markdown_preview` / `FileAt` | Preview Markdown | Markdown をプレビュー | A Markdown file of the diff rendered as it is at the head SHA, shown in the Diff tab in place of the diff (as Zed's Markdown preview) |
| Comment | `Comment` | Comment | コメント | A comment on GitHub. Either a review comment on a diff line or an issue comment on the conversation tab |
| Comment thread | `CommentThread` | Thread | スレッド | Review comments grouped by `in_reply_to_id` into one conversation |
| Reply | `reply` | Reply | 返信 | A reply in a comment thread. Issue comments have no reply API, so a new issue comment that quotes the original is posted instead |
| Reaction | `Reaction` | Reaction | リアクション | An emoji reaction on a comment. The Comments tab shows each kind with its count, marks the viewer's own, and adds or takes back the viewer's |
| Draft comment | `DraftComment` | Draft | 下書き | A comment on a diff line that has not been sent yet. Sent with a review submission |
| Draft reply | `DraftReply` | Reply / Draft · reply | 返信 / 下書き · 返信 | A reply written under a draft comment before it is sent. Sent in the draft's thread with the review submission |
| Review submission | `ReviewSubmission` | Submit review | レビューを送信 | Sending draft comments and a review event to GitHub together. Named this way to keep it apart from the agent's first-pass review |
| Review event | `ReviewEvent` (`Comment` / `Approve` / `RequestChanges`) | Comment / Approve / Request changes | コメント / 承認 / 変更を依頼 | The kind of review submission |
| PAT | `pat` | Personal access token | Personal access token | A GitHub personal access token. Stored in the Keychain (service `periscope`, account `github-pat`), never in the settings file |

## Polling and the queue

| Term | Identifier | UI label (en) | UI label (ja) | Definition |
|---|---|---|---|---|
| Poll | `poll` | Poll | 巡回 | Running the query on an interval, fetching the PR list, building a poll plan, and applying it |
| Poll interval | `poll_interval_secs` | Poll interval | 巡回間隔 | Seconds between polls. Default 300, minimum 60 |
| Fetched list | `FetchedList` | — | — | The PR summaries from one poll, plus whether every result was fetched (`complete`) |
| Poll plan | `PollPlan` | — | — | Derived from the fetched list and PR records: PRs to enqueue (`enqueue`), PRs with no clone path (`unconfigured`), PRs whose worktree is removed (`removed`) |
| Clone path not set | `unconfigured` | Clone path not set | クローン先未設定 | A PR in a repository with no clone path. Listed but not reviewed |
| Queue | `ReviewQueue` | Queue | キュー | The serial queue that runs every job touching a worktree, one at a time |
| Job | `ReviewJob` | Job | ジョブ | One unit of work in the queue: a PR key and a job kind |
| Job kind | `JobKind` (`Review` / `Ask` / `RemoveWorktree`) | — | — | First-pass review / question / worktree removal |
| Manual re-review | `manual` | Re-review | 再レビュー | Re-queuing a first-pass review by user action. Only a manual re-review retries a failed head |
| Job state | `JobState` (`Waiting` / `Running` / `Failed` / `Done`) | Waiting / Running / Failed / Done | 待ち / 実行中 / 失敗 / 完了 | The state shown in the PR list |
| Interrupted | — | Failed (interrupted) | 失敗 (中断) | The app quit while a first-pass review was running. Shown as failed after restart |

## First-pass review and the agent

| Term | Identifier | UI label (en) | UI label (ja) | Definition |
|---|---|---|---|---|
| First-pass review | `review` (`JobKind::Review`) | Review | 一次レビュー | The agent reads the worktree and writes a review note; groundwork before a person submits a review |
| Agent | `Agent` | Agent | agent | The external AI that does first-pass reviews and answers questions. The first release supports only the Claude Code CLI (`claude -p`) |
| AgentRunner | `AgentRunner` | — | — | The trait that calls an agent, with `review` and `ask`. The Claude Code implementation is `ClaudeCodeRunner` |
| Session | `Session` / `session_id` | — | — | One agent conversation. Each first-pass review starts a new session; questions resume the latest one with `--resume` |
| Prompt | `prompt` | Review prompt | 一次レビュー用プロンプト | The review instructions edited in Settings. The app adds PR metadata, the commit list, and the diff before passing it to the agent |
| Review note | `ReviewNote` | Note | ノート | The result of a first-pass review: JSON with summary / key_changes / focus / effort / group / depends_on / ci / review_state / review_points / open_threads / diagram |
| Note schema | `review_note.schema.json` | — | — | The JSON Schema (draft-07) for review notes; the agent's output contract |
| Review point | `ReviewPoint` | Review point | 指摘 | One finding in a review note: severity, title, detail, location, code excerpt |
| Severity | `Severity` (`Must` / `Should` / `Question` / `Nit`) | must / should / question / nit | must / should / question / nit | A review point's importance. Colors: must red / should orange / question purple / nit gray |
| Diagram | `Diagram` | Diagram | 図解 | The figure in a review note, made of scenes, nodes, edges, and steps |
| Scene | `Scene` | Scene | シーン | One view of a diagram; the user switches between scenes |
| Node | `Node` | — | — | A box in a diagram |
| Edge | `Edge` | — | — | An arrow between nodes in a diagram |
| Step | `Step` | Step | ステップ | One stage of diagram emphasis; stepping forward highlights stages in order |
| Question | `Question` | Question | 質問 | A question to the agent about a PR, with its answer (Markdown), time, and state |
| Answer | `Answer` | Answer | 回答 | The agent's answer to a question (Markdown) |
| Review point change | `PointEdit` | — | — | A change to a review point (severity, title, detail, withdrawal) that the agent writes in a ` ```periscope-points ` block of an answer when the conversation shows the point does not hold as written. periscope applies it to the note at once |
| Withdrawn | `ReviewPoint::withdrawn` | withdrawn | 取り下げ | A review point the agent took back after a conversation. It stays in the note, struck through, and is left out of the severity counts |
| Edit history | `Revision` | edited / Restore | 編集済み / 戻す | How a review point read before each change made after the review, with the time, the question and the reason. Opened from the point's "edited" mark; Restore puts the point back as it read before a change |
| Agent draft comment | `SuggestedComment` | — | — | A comment on diff lines that the agent writes in a ` ```periscope-comments ` block of an answer when a question asks for it. periscope checks its lines against the diff and adds it as a draft comment |

## Local git and storage

| Term | Identifier | UI label (en) | UI label (ja) | Definition |
|---|---|---|---|---|
| Clone | `clone` | — | — | A local clone of a repository that the user prepared. periscope never clones |
| Clone path | `clone_path` | Clone path | クローン先 | The clone's path, set per repository |
| Repository setting | `RepoSetting` | Repository | リポジトリ | `{repo, clone_path}` |
| Remote | `remote` | — | — | A remote of the clone. The one whose URL matches the PR's repository is used (`pick_remote`) |
| Private ref | `refs/periscope/pr/{n}` | — | — | The ref a PR head is fetched into, so that FETCH_HEAD and the user's branches are untouched |
| Worktree | `Worktree` | — | — | One git worktree per PR, placed under Application Support with a detached HEAD |
| Settings | `Settings` | Settings | 設定 | Query, prompt, poll interval, repository settings, and UI locale. Does not include the PAT |
| UI locale | `locale` (`en` / `ja`) | Language | 言語 | The UI language. Default `en` |
| Model | `review_model` / `ask_model` | Models | モデル | The model passed to `claude --model` for first-pass reviews and for questions. Blank uses Claude Code's default |
| Command ID | `COMMANDS` / `command_id` | — | — | A command's stable name, such as `periscope.pr.showDiff`. keymap.json binds keys to it and the command palette shows it |
| PR record | `PrRecord` | — | — | Stored per PR: review note, session_id, reviewed head, attempted head, whether a worktree exists, question history, last error |
| Reviewed head | `reviewed_head_sha` | — | — | The head SHA of the last successful first-pass review |
| Attempted head | `attempted_head_sha` | — | — | The head SHA the last first-pass review started on. Only PRs whose current head differs from it are queued automatically |
| Worktree present | `worktree_present` | — | — | Whether the worktree has been created and not yet removed |
| Last error | `last_error` | — | — | Why the latest job failed. Cleared on success |
| AppState | `AppState` | — | — | The single GPUI entity that holds app state; the only writer of stored data |

## Screen anatomy

The names for the parts of the main window. Each number in the figure matches a row below. The figure shows demo data, the light theme and the Diff tab of the PR pane.

![The main window of periscope, with the parts numbered](doc/images/screen-anatomy.png)

The figure was taken on macOS from a debug build with `PERISCOPE_PREVIEW=light`, `PERISCOPE_PREVIEW_LOCALE=en`, `PERISCOPE_PREVIEW_TAB=diff` and `PERISCOPE_PREVIEW_WINDOW=1800x1000`, numbered with one-off tooling, and is not generated from the repository, so a part that moves keeps its old place in the figure until it is redrawn. Parts that do not appear in it have no place: the list filter (2) was removed, and the clone path prompt (11) and the stack (20) appear only for some PRs. The diagram in the note pane has no number. Parts that appear only in some states are not in it either: the call tree in the note pane, the draft editor in the diff, the review form, and the Settings view.

| # | Term | Identifier | UI label (en) | UI label (ja) | Definition |
|---|---|---|---|---|---|
| 1 | PR list | `PrListView` | — | — | The left pane: every PR the query found, grouped |
| 2 | List filter | — | — | — | Removed: the command palette finds a PR in the list after `#` |
| 3 | Poll status | `poll-status` | Updated at … / Refresh list | … に更新 / 一覧を再取得 | In the status bar: when the list was last fetched, and the button that polls now (⇧⌘R) |
| 4 | Group | `grouped` | — | — | A heading over PRs whose review notes share a `group`. PRs without a note are under "Other" |
| 5 | PR row | `pr-row-{stem}` | — | — | One PR in the list. Selecting it opens the note pane and the PR pane |
| 6 | Severity badge | — | must 1 / should 1 | must 1 / should 1 | How many must and should review points the note has |
| 7 | CI status | `CiState`, `ci-{stem}` | Check / X / CircleDot icon | Check / X / CircleDot アイコン | The check rollup of the head commit: passed, failed or running |
| 8 | Row status | `age-{stem}`, `ReviewDisplay` | 3h ago · Done · Re-review | 3 時間前 · 完了 · 再レビュー | How long ago the PR was updated, the first-pass review's job state, and the button that starts a review or a re-review |
| 9 | Reviewer | `Reviewer`, `ReviewerState` | Circle / Pencil / Diff / Check icon | Circle / Pencil / Diff / Check アイコン | A requested reviewer or someone who reviewed: review requested, commented, changes requested, approved |
| 10 | Draft | `is_draft` | Draft | ドラフト | A draft PR. Its title is muted |
| 11 | Clone path not set | `unconfigured` | Clone path not set / Set clone path… | クローン先未設定 / クローン先を設定… | A PR whose repository has no clone path, with the button that picks one in Finder |
| 12 | Note pane | `NotePane` | — | — | The review note of the selected PR, between the PR pane and the agent conversations pane |
| 13 | Facts | `pr_pane::meta_line`, `pr_pane::facts` | Author / Base / Files / head / CI / Review state / Effort | 作成者 / ベース / ファイル / head / CI / レビュー状態 / 工数 | The facts about the PR and its note, in the PR pane's header under the title (moved there from the note pane) |
| 14 | Summary | `ReviewNote::summary`, `key_changes` | Summary | 概要 | What the PR does, then its key changes as a list. Rendered as Markdown |
| 15 | Focus | `ReviewNote::focus` | Focus | 注目点 | What a reviewer should check first |
| 16 | Severity filter | `NotePane::filters` | must / should / question / nit | must / should / question / nit | Shows or hides the review points of each severity |
| 17 | Review point | `ReviewPoint` | Show these lines in the diff | 差分でこの行を表示 | One finding: severity, title, location, detail. A location with a file and line links to the diff (`PointTarget`) |
| 18 | Code excerpt | `CodeExcerpt` | — | — | The lines a review point is about, with the line it points at highlighted |
| 19 | PR pane | `PrPane` | — | — | The pane right of the PR list: the PR on GitHub. Hidden and shown with ⌘\\ |
| 20 | Stack | `PrPane::stack_line`, `stack::stack_of` | Stack | スタック | The open PRs stacked with this one (a PR whose base is another's head), bottom first. The listed ones open on click; the others are only shown |
| 21 | Tabs | `PrTab` | Description / Diff / Comments | 説明 / 差分 / コメント | The PR's description, diff and comment threads (⌘1 / ⌘2 / ⌘3) |
| 22 | Submit review | `ReviewSubmission` | Submit review (N) | レビューを送信 (N) | Opens the review form; N is the number of draft comments |
| 23 | Diff view | `diff` | — | — | The PR's diff, file by file. A draft comment starts from the "+" on a line |
| 24 | File list | — | Hide file list | ファイル一覧を隠す | The changed files with their added and removed lines; selecting one scrolls the diff to it |
| 25 | Window buttons | `RootView` | Hide agent pane / Hide PR pane / Command Palette / Settings | 対話ペインを隠す / PR ペインを隠す / コマンドパレット / 設定 | Icon buttons. The status bar has the PR pane toggle on the left and the agent conversations pane toggle on the right; the title bar has the command palette and the Settings view |
| 26 | Agent conversations pane | `AgentPane` | Agent conversations | エージェントとの対話 | The rightmost pane, right of the note pane: the review's session log, then the questions to the agent, each with the latest line of its session's log right under it and its answer below; clicking a log line shows the whole log. The question input stays at the bottom. Hidden and shown with ⌥⌘B; whether it is shown is saved in the settings |
| 27 | Title bar | `TitleBar` | — | — | The top of the window, drawn by the app beside the traffic lights: the selected PR, the command palette button and the Settings button |
| 28 | Status bar | `StatusBar` | — | — | The bottom of the window: the pane toggles and the poll status |
| — | Unread badge | `PrRecord::seen`, `unread-{stem}` | — | — | A dot at the left edge of the PR row: the PR has activity on GitHub or a new note since it was last opened |
| — | Find bar | `FindBar` | Find in this pane | このペインを検索 | Above the content of the note, PR or agent conversations pane, opened with ⌘F in the pane last clicked: matches are highlighted and counted, Enter / ⇧Enter or ⌘G / ⇧⌘G move between them, Escape closes it. On the Diff tab it searches the diff lines |
| — | Single comment | `PrPane::post_comment`, `create_review_comment` | Add single comment | 単発コメントとして送信 | A comment on diff lines posted at once on its own (⇧⌘Enter), rather than added to the review as a draft with "Add review comment" (⌘Enter). One GitHub refuses is kept as a draft |
| — | Unsent comment | `UnsentTarget`, `AppState::unsent` | Unsent comment / Continue / Discard | 未送信のコメント / 続きを書く / 破棄 | What was written in a comment input (a draft comment, an edit of a draft, a reply, the review summary) that was closed without sending. It comes back when the input opens on the same target again; in memory only |
| — | Comment preview | `DraftEditor::preview`, `ReviewForm::preview` | Write / Preview | 編集 / プレビュー | The draft comment or the review summary rendered as Markdown, as GitHub shows it; ⇧⌘V switches between it and the input |
| — | Quote selection | `RootView::add_selection`, `quote::quote` | Conversation: Quote the selection in the question | 対話: 選択範囲を質問に引用 | ⌘> adds the text selected in the pane last clicked to the question to the agent: Markdown text as a block quote naming the pane, diff lines as a fenced block with `path:line`. Opens the agent conversations pane |
| — | Command palette | `CommandPalette` | Command Palette | コマンドパレット | Every command with its command ID and shortcut (⇧⌘P); after `#`, the PRs in the list |
| — | Call tree | `ReviewNote::call_tree`, `CallNode` | Call tree / Added / Changed / Existing | 呼び出しツリー / 追加 / 変更 / 既存 | The functions the PR adds or changes and the calls between them, drawn as boxes. Each box with callees folds. A function the diff shows links to its lines there (`CallNode::target`); the others are greyed out |
