# GLOSSARY

periscope のコード・ドキュメント・ADR・UI 文言は、この表の語を使う。日本語の語は UI とドキュメントで、英語の識別子は型名・関数名・モジュール名で使う。

## GitHub と PR

| 日本語 | 英語の識別子 | 定義 |
|---|---|---|
| PR (プルリクエスト) | `PullRequest` | GitHub の Pull Request。periscope が巡回・レビューする対象 |
| PR キー | `PrKey` | PR を一意に指す `{owner, repo, number}` の組。永続化のファイル名 `{owner}__{repo}__{number}.json` にも使う |
| PR 概要 | `PrSummary` | 巡回の一覧取得で得る PR の要約 (PR キー・head SHA・タイトル・作者・更新日時) |
| head SHA | `head_sha` | PR の head ブランチが指すコミットの SHA。更新の判定はこの値の変化だけで行う |
| クエリ | `Query` / `query` | 対象 PR を抽出する GitHub の検索クエリ文字列 (例: `is:open review-requested:@me`)。`is:pr` が無ければ付けて使う |
| 差分 | `diff` / `patch` | PR の変更内容。API の `files[].patch` が 1 ファイル分の patch |
| ハンク | `Hunk` | patch の `@@` で区切られた 1 区画。各行は `old_line` / `new_line` / `side` を持つ |
| サイド | `Side` (`Left` / `Right`) | 差分の行が変更前 (LEFT) と変更後 (RIGHT) のどちら側にあるか。GitHub API の `side` と同じ |
| コメント | `Comment` | GitHub 上のコメント。差分の行に付く review comment と、会話タブの issue comment の 2 種がある |
| コメントスレッド | `CommentThread` | review comment を `in_reply_to_id` でまとめた 1 本の会話 |
| 返信 | `reply` | コメントスレッドへの返信。issue comment には返信 API が無いので、引用付きの新しい issue comment で代える |
| リアクション | `Reaction` | コメントに付ける絵文字リアクション。periscope は追加だけを行う |
| 下書きコメント | `DraftComment` | 差分の行に付けた、まだ送信していないコメント。レビュー送信で GitHub に送る |
| レビュー送信 | `ReviewSubmission` | 下書きコメントとレビューイベントをまとめて GitHub に送る操作 (submit)。agent の一次レビューと区別するため「レビュー送信」と呼ぶ |
| レビューイベント | `ReviewEvent` (`Comment` / `Approve` / `RequestChanges`) | レビュー送信の種類 |
| PAT | `pat` | GitHub の Personal Access Token。Keychain (service `periscope`, account `github-pat`) に保存し、設定ファイルには書かない |

## 巡回とキュー

| 日本語 | 英語の識別子 | 定義 |
|---|---|---|
| 巡回 | `poll` | 設定した間隔でクエリを実行し、PR 一覧を取得して巡回計画を立て、適用する一連の処理 |
| 巡回間隔 | `poll_interval_secs` | 巡回の間隔 (秒)。既定 300、下限 60 |
| 取得結果 | `FetchedList` | 1 回の巡回で取得した PR 概要の列と、全件を取得できたか (`complete`) |
| 巡回計画 | `PollPlan` | 取得結果と PR 記録から導く、キューに積む PR (`enqueue`)・クローン先未設定の PR (`unconfigured`)・worktree を削除する PR (`removed`) |
| クローン先未設定 | `unconfigured` | クローン先が設定されていないリポジトリの PR。一覧には出すがレビューしない |
| キュー | `ReviewQueue` | worktree に触るジョブをすべて 1 件ずつ実行する直列のキュー |
| ジョブ | `ReviewJob` | キューに入る 1 件の作業。PR キーとジョブ種別を持つ |
| ジョブ種別 | `JobKind` (`Review` / `Ask` / `RemoveWorktree`) | 一次レビュー / 質問 / worktree の削除 |
| 手動再レビュー | `manual` | ユーザーの操作で一次レビューをキューに積み直すこと。失敗した head の再試行は手動再レビューだけが行う |
| ジョブ状態 | `JobState` (`Waiting` / `Running` / `Failed` / `Done`) | UI では「待ち / 実行中 / 失敗 / 完了」と表示する |
| 中断 | — | 一次レビューの実行中にアプリが終了したこと。再起動後は「失敗 (中断)」と表示する |

## 一次レビューと agent

| 日本語 | 英語の識別子 | 定義 |
|---|---|---|
| 一次レビュー | `review` (`JobKind::Review`) | agent が worktree を読んでレビューノートを作ること。人がレビュー送信する前の下調べ |
| agent | `Agent` | 一次レビューと質問応答を行う外部の AI。初版は Claude Code CLI (`claude -p`) だけ |
| AgentRunner | `AgentRunner` | agent を呼び出す trait。`review` と `ask` を持つ。Claude Code の実装は `ClaudeCodeRunner` |
| セッション | `Session` / `session_id` | agent の会話の単位。一次レビューごとに新しく作り、質問は最新のセッションを `--resume` で再開する |
| プロンプト | `prompt` | 設定画面で編集する一次レビュー用の指示文。アプリが PR のメタデータ・コミット一覧・差分を足して agent に渡す |
| レビューノート | `ReviewNote` | 一次レビューの結果。summary / key_changes / focus / effort / group / depends_on / ci / review_state / review_points / open_threads / diagram を持つ JSON |
| ノートスキーマ | `review_note.schema.json` | レビューノートの JSON Schema (draft-07)。agent の出力契約 |
| レビューポイント | `ReviewPoint` | レビューノート内の指摘 1 件。severity・title・detail・location・コード抜粋を持つ |
| 重要度 | `Severity` (`Must` / `Should` / `Question` / `Nit`) | レビューポイントの重要度。色は must 赤 / should 橙 / question 紫 / nit 灰 |
| 図解 | `Diagram` | レビューノート内の図。シーン・ノード・エッジ・ステップから成る |
| シーン | `Scene` | 図解の 1 画面。切り替えて表示する |
| ノード | `Node` | 図解の箱 |
| エッジ | `Edge` | 図解のノード間の矢印 |
| ステップ | `Step` | 図解の強調表示の 1 段階。ステップ送りで順に強調する |
| 質問 | `Question` | PR について agent に尋ねた質問と、その回答 (Markdown)・日時・状態 |
| 回答 | `Answer` | 質問に対する agent の回答 (Markdown) |

## ローカルの git と永続化

| 日本語 | 英語の識別子 | 定義 |
|---|---|---|
| クローン | `clone` | ユーザーが手で用意したリポジトリのローカルクローン。periscope は clone を行わない |
| クローン先 | `clone_path` | リポジトリごとに設定するクローンのパス |
| リポジトリ設定 | `RepoSetting` | `{repo, clone_path}` の組 |
| remote | `remote` | クローンの remote。URL が PR のリポジトリと一致するものを選ぶ (`pick_remote`) |
| 専用 ref | `refs/periscope/pr/{n}` | PR の head を fetch する先の ref。FETCH_HEAD とユーザーのブランチに触れないために使う |
| worktree | `Worktree` | PR ごとに 1 つ作る git worktree。Application Support 配下に detached HEAD で置く |
| 設定 | `Settings` | クエリ・プロンプト・巡回間隔・リポジトリ設定の一覧。PAT は含めない |
| PR 記録 | `PrRecord` | PR ごとに保存するデータ。レビューノート・session_id・レビュー済み head・試行済み head・worktree の有無・質問の履歴・最後のエラー |
| レビュー済み head | `reviewed_head_sha` | 一次レビューが成功した head SHA |
| 試行済み head | `attempted_head_sha` | 最後に一次レビューを始めた head SHA。これと現在の head SHA が異なる PR だけを自動でキューに積む |
| worktree の有無 | `worktree_present` | worktree を作成済みで、まだ削除していないか |
| 最後のエラー | `last_error` | 直近のジョブの失敗理由。成功時に消す |
| AppState | `AppState` | アプリの状態を持つ単一の GPUI Entity。永続化の唯一の書き手 |
