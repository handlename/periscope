<img alt="periscope アプリアイコン" src="doc/images/icon.png" width="96">

# Periscope

[Claude Code](https://docs.claude.com/ja/docs/claude-code) と一緒に GitHub の Pull Request をレビューするための macOS アプリです。

periscope は GitHub の検索クエリに当てはまる Pull Request を巡回し、新しい head コミットごとに Claude Code に一次レビューのノートを書かせます。ノートと差分を読む、レビューを書いて送信する、スレッドに返信する、PR について Claude Code に質問する、といった作業を 1 つのウィンドウで行えます。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="doc/images/screenshot-dark.png">
  <img alt="periscope のウィンドウ。PR 一覧、指摘について Claude Code に質問している対話、一次レビューのノート、PR の差分" src="doc/images/screenshot-light.png">
</picture>

[English README](README.md)

> [!WARNING]
> periscope はアルファ版です。設定、保存データ、ショートカットはリリース間で移行処理なしに変わることがあります。

この文書は [README.md](README.md)（英語）の翻訳です。内容が食い違う場合は英語版が正です。

## 特長

- **一次レビューのノート**: 新しい head コミットごとに、Claude Code が PR の worktree を読んでノートを書きます。概要、主な変更、注目点、must / should / question / nit に分けた指摘（該当コード付き）、変更の図解、変更された関数の呼び出しツリーが含まれます。
- **レビューが 1 つのウィンドウで完結**: PR の説明・差分・コメントがノートの隣に並びます。差分の行に下書きコメントを書き（エージェントに書かせることもできます）、スレッドに返信し、リアクションを付け、ブラウザを開かずにレビューを送信できます。
- **PR について質問**: エージェントとの対話ペインで Claude Code に追加で質問できます。指摘、差分の行、選択したテキストを引用できます。
- **あなたに合わせた説明**: 質問から推定する知識プロファイル（任意）を、その後のレビューと回答に渡し、あなたの知識に合わせて説明させます。
- **たくさんの PR をさばくために**: PR はトピック・リポジトリ・作成日でまとめられ、スタックになった PR はまとまって並びます。一覧で未読、レビュアー、CI の状態がひと目でわかります。自動レビューは同時実行数に上限があり、Claude のプランの利用上限に近づくと止まります。
- **キーボード中心**: コマンドパレット、ペイン間の移動、Zed 風のキーマップエディタで変更できるショートカット。
- **ライト / ダーク、英語 / 日本語に対応。**

Claude Code は PR の worktree を読むだけです。コマンドの実行、ファイルの編集、GitHub へのアクセスはできません。GitHub とはあなたのトークンを使って periscope 自身が通信します（[doc/adr](doc/adr) を参照）。用語は [GLOSSARY.md](GLOSSARY.md) に従います。

## 動作環境

- Apple silicon の macOS 14 以降
- サインイン済みの [Claude Code](https://docs.claude.com/ja/docs/claude-code)（`claude`）
- `git`
- クエリ対象のリポジトリを読める GitHub の personal access token（periscope からレビューやコメントを送信する場合は書き込み権限も）
- レビューしたい各リポジトリのローカルクローン

## インストール

1. [Releases](https://github.com/handlename/periscope/releases) から `periscope-{version}-aarch64-apple-darwin.zip` をダウンロードして展開します。
2. `Periscope.app` を `/Applications` に移動します。
3. アプリはアドホック署名で公証（notarize）されていないため、初回起動は Gatekeeper に止められます。quarantine 属性を外すか:

   ```sh
   xattr -dr com.apple.quarantine /Applications/Periscope.app
   ```

   一度アプリを開いてから **システム設定 > プライバシーとセキュリティ** で許可してください。

ビルドごとにアドホック署名が変わるため、アップデート後は Periscope が Keychain の項目を読んでよいか macOS が再度確認します。**常に許可** を選んでください。

## セットアップ

### Personal access token

periscope はトークンだけを使って GitHub と通信します。PR を worktree に取得するときは、トークンではなくローカルの git とその認証情報を使います。

#### Fine-grained token（推奨）

- **Resource owner**: リポジトリを所有するアカウントまたは Organization。Organization ではトークンの承認が必要な場合があります。
- **Repository access**: クエリに当てはまるリポジトリ。
- **Repository permissions**:

  | 権限 | アクセス | 用途 |
  |---|---|---|
  | Pull requests | Read and write | PR の検索、PR の詳細・コミット・ファイル・レビューコメントの取得、レビューの送信、スレッドへの返信、レビューコメントへのリアクション |
  | Issues | Read and write | 会話コメントの取得、引用返信の投稿、リアクション |
  | Checks | Read | head コミットの CI の状態 |
  | Commit statuses | Read | head コミットの CI の状態 |
  | Metadata | Read | GitHub が必須としているもの（自動で選択されます） |

  periscope で読むだけで、レビュー・返信・リアクションを送らないなら、Pull requests と Issues は Read で足ります。

  CI の状態は 1 つの GraphQL クエリで取得しており、同じクエリでレビュー判定と、レビュー用プロンプトに渡す未解決スレッドも読んでいます。Checks か Commit statuses がないと GitHub がこのクエリを拒否し、一次レビューが失敗する可能性があります。未検証のため、両方を付与してください。

#### Classic token

- `repo`。すべてのリポジトリが public なら `public_repo`。
- SAML SSO を使う Organization では、その Organization に対してトークンを承認してください。
- レビュー依頼先のチームを一覧に出すには `read:org`。ない場合は、依頼されたユーザーと送信済みのレビューだけが表示されます。

GitHub の検索は、トークンで読めないリポジトリをエラーなしに除外します。そのため、Organization へのアクセス権がないトークンではそこにある PR が 1 件も見つかりません。クエリで何も見つからないときは、トークンの Resource owner、Repository access、SSO の承認を確認してください。

### 設定

まず **設定**（⌘,）を開いて、次の 3 つを行います。

1. Personal access token を貼り付ける。
2. `is:open review-requested:@me` のようなクエリを入力する。
3. **リポジトリとクローン先** で、クエリで見つかる各リポジトリのローカルクローンを追加する。

これで periscope が該当する PR を一覧にし、自動で一次レビューを始めます。

設定項目の一覧です。設定はカテゴリに分かれ、上部の検索欄で絞り込めます。変更はすぐに反映され、テキスト欄はフォーカスを外したときか Return を押したときに保存されます。

- **Personal access token**: macOS の Keychain（サービス名 `periscope`）に保存されます。
- **クエリ**: GitHub の検索クエリ。例: `is:open review-requested:@me`。`is:pr` は自動で付きます。クエリが空のときは検索しません。
- **一次レビュー用プロンプト**: 一次レビューへの追加の指示（任意）。
- **巡回間隔**: 秒単位、60 以上（既定は 300）。
- **自動で行う一次レビュー**: periscope が自分でキューに入れる一次レビューの同時件数（既定は 3、0 で手動のみ）。最近更新された PR から始め、終わるたびに次をキューに入れます。まだレビューしていない PR は「未レビュー」と表示されます。一覧の **レビュー**、ノートペインの **一次レビューを開始**、または ⌘R ですぐに始められます。
- **自動レビューを止める利用率**: Claude のプランの 5 時間枠と週間（7 日）枠の利用率（%）。どちらかに達している間、periscope は自分からは一次レビューを始めません。手動のレビューと質問は実行でき、自動レビューが止まっている理由はステータスバーに表示されます。利用率は periscope の直近のレビューか質問で Claude Code が報告した値なので、ほかでの利用は次の実行時に反映されます。空欄にするとその枠では止めません。プランではなく API キーを使う場合、Claude Code は利用率を報告しないため止まりません。
- **モデル**: 一次レビュー用と質問用のモデル。それぞれ `claude --model` に渡されます。メニューから別名（`opus`、`sonnet`、`haiku`）かモデル ID（`claude-opus-5-5`、`claude-sonnet-5-5`、`claude-haiku-5-5`）を選ぶか、別のモデル ID を入力します。空欄なら Claude Code の既定のモデルを使います。空白を含む値や `-` で始まる値はフラグと解釈されないよう拒否されます。エージェントとの対話ペインには、各セッションが使ったモデルが表示されます。
- **知識プロファイル**: 既定でオン。回答済みの質問が 3 件たまるごとに、periscope は Claude Code にそれらをまとめさせ、あなたが詳しいこと・詳しくないことを短い Markdown のプロファイルにします。このプロファイルをその後の一次レビューと回答に渡し、あなたの知識に合わせて説明させます。プロファイルは `settings.json` と同じ場所の `knowledge.md` で、設定画面でも任意のエディタでも編集できます。更新には質問用のモデルを使い、ツールなしで空のディレクトリで実行し、自動レビューが止まっている間は待機します。オフにすると更新も利用も止まります。
- **リポジトリとクローン先**: **リポジトリを追加…** でローカルクローンのフォルダを選ぶと、github.com の git remote（`origin` を優先）から `owner/repo` を取り出します。クローン先が設定されていないリポジトリの PR は「クローン先未設定」と表示され、レビューされません。その PR の **クローン先を設定…** から Finder でクローンを選べます。
- **テーマ**: システム（macOS の外観に従う。既定）、ライト、ダーク。
- **言語**: 英語か日本語。レビューノートと回答もこの言語で書かれます。
- **差分**: **空白の変更を隠す** をオンにすると、`git diff -w` と同じく空白だけの変更を差分タブから除きます。空白だけが変わった行は変更なしとして新しい内容で表示されます。コマンドパレットの **PR pane: Show or hide whitespace changes in the diff** でも切り替えられます。
- **エディタのコマンド**: PR ペインの **エディタで開く**（⌘O）が PR の worktree に対して実行するコマンド。worktree のパスを最後の引数に足して実行します（既定は `code`）。コマンドは空白で区切られ（ダブルクォートで囲むと 1 語）、シェルを通さずに実行されます。例: `cursor`、`zed`、`open -a Xcode`、`open -a "Visual Studio Code"`。`claude` や `git` と同じ `PATH` から探します。worktree は PR の一次レビューを一度実行すると作られます。

  差分タブの行にポインタを合わせると、行番号とコードの間にボタンが出ます。クリックすると、worktree のそのファイルをその行で開きます。コマンドパレットの **Diff: Open the line in the editor** は、ポインタの下の行、なければ最後にクリックした行を開きます。削除された行は、新しいファイルの最も近い行で開きます。行番号は各エディタが読める形で渡します: VS Code、Cursor、Windsurf、VSCodium には `--goto file:line`、Zed、Sublime Text、Helix には `file:line`、Vim と Emacs には `+line file`、JetBrains IDE には `--line line file`、それ以外にはファイルだけを渡します。別の形で渡したいときは、コマンドに `{file}`、`{line}`、`{worktree}` を書きます（例: `myeditor --open {file} --line {line}`）。この場合は何も追加しません。

クエリや巡回間隔を変えると、一覧もすぐに更新されます。

## 使い方

### ウィンドウ

タイトルバーには選択中の PR と、コマンドパレットと設定のボタンがあります。下部のステータスバーには、左にエージェントとの対話ペインの切り替えと巡回の状態、右に PR ペインの切り替えがあります。メニューバーにもすべてのコマンドがショートカット付きで並んでいます。

ペインの間の仕切りをドラッグすると幅を変えられます。仕切りをダブルクリックすると、隣のペインが既定の幅に戻ります（PR 一覧 260 pt、エージェントとの対話ペイン 340 pt、PR ペイン 600 pt。残りはノートペイン）。

### PR 一覧

PR 一覧は、一次レビューのノートのトピック（ノートがない PR は「その他」）、リポジトリ、または作成日（古い順か新しい順）でまとめられます。一覧の上の **まとめ方** かコマンドパレットで選びます。選択は設定の `pr_grouping`（`topic`、`repository`、`created_oldest`、`created_newest`）に保存されます。スタックになった PR は、最初の PR のグループに、その PR の作成日の順でまとまって並びます。

PR のキーの前の青い点は未読を表します。最後に開いたあとに新しいコミット、コメント、レビュー、または新しい一次レビューのノートがあった PR です。開くと点は消えます。一度も開いていない PR は未読扱いです。

一覧の各 PR には、レビュアーがアバターで表示されます（ツールチップにログイン名。チームは頭文字）。アバターのあとのアイコンは状態を表します: 白抜きの円はレビュー依頼中、鉛筆はコメント済み、差分マークは変更要求、チェックは承認。レビュー後に再度依頼されたレビュアーは依頼中として扱います。PR 番号の隣には head コミットのチェックの状態が出ます: 成功ならチェック、失敗があればバツ、実行中なら点。

互いにスタックになった PR（同じリポジトリで、ベースブランチが別のオープンな PR の head ブランチである PR）は、一覧で下から順にまとまって並び、スタック内の位置に応じて字下げされ、レイヤーのアイコンが付きます。スタックは最初は折りたたまれており、最初の PR（その下に折りたたまれた PR の数付き）と選択中の PR だけが表示されます。最初の PR の横の山形をクリックすると残りを表示・折りたたみできます。PR ペインには、検索に当てはまらないオープンな PR も含めてスタック全体が、折りたたまれた **スタック** の見出しの下に並びます。見出しをクリックすると表示され、PR をクリックするとその PR を開きます。どのスタックを開いているかは periscope を終了するまで保持されます。

### ノート

指摘の位置（`src/config.rs:42` や `src/config.rs:40-44` のような範囲）をクリックすると、差分タブで新しい版のその行を開いて印を付けます。ファイルと行のない指摘にはリンクがありません。差分に表示されない行には位置の横に「差分外」と表示され、**コメント** は出ません（GitHub は差分外へのレビューコメントを受け付けないため）。開くとファイルの先頭を表示します。ファイル自体が差分にない指摘には **差分で開く** も出ません。

ノートの呼び出しツリーでは、PR の差分に含まれる関数の位置が差分タブのその行へのリンクになります。差分外の関数は薄く表示されます。

**Conversation: Quote the review point in the question**（`?`、またはコマンドパレット）は、フォーカス中か最後にクリックした指摘を、重要度・タイトル・詳細・位置とともにエージェントへの質問に引用します。

### PR ペイン

差分タブのファイル一覧はフォルダのツリーです。フォルダを 1 つだけ含むフォルダはまとめて表示されます（`src/ui`）。フォルダをクリックすると折りたたみ・展開、ファイルをクリックするとそこまでスクロールします。上の入力欄に文字を入れると、その文字を含むパス（大文字・小文字を区別しない）とそのフォルダだけに絞り込みます。Esc で解除します。

差分タブでは、各レビュースレッドが対象の行（旧側か新側）の下に、コメントとリアクション付きで表示されます。対象の行が差分からなくなったスレッド（outdated）はファイルの先頭に表示されます。解決済みのスレッドは折りたたまれた状態で始まります。スレッドの見出しをクリックすると折りたたみ・展開でき、下の **返信** からコメントタブと同じように返信できます。コメントタブでスレッドの位置（`src/lib.rs:12`）をクリックすると、差分タブでその行を開いて印を付け、スレッドを展開します。outdated のスレッドにはリンクがありません。

差分タブの下書きコメントは GitHub での表示と同じようにレンダリングされ、**編集**（コメントエディタで開き直す。キャンセルすると元のまま）と **削除** があります。レビューフォームにも下書きが同じ形で **削除** 付きで並びます。下書きはレビューを送信するまで periscope の中にだけ残ります。レビューを送信すると、レビューフォームの本文は次のために空になり、レビュースレッドが再読み込みされて送ったコメントが表示されます。

コメントタブの会話には、送信済みのレビューがコメントと一緒に書かれた順に並び、それぞれ判定（承認済み・変更を要求・コメント済み・却下済み）とまとめが表示されます。行コメントだけのレビューはレビュースレッドの側に表示されます。コメントタブでは、レビュースレッドのコメントの上に対象のコードが表示されます。GitHub がコメントと一緒に保持している hunk から、コメント対象の行だけを表示するので、outdated のコメントでは書かれた時点のコードが見えます。レビューコメント、その返信、コメントのプレビュー内の ` ```suggestion ` ブロックは、GitHub の suggested change と同じく、対象の行を取り除いて提案を入れた形で行番号付きで表示されます。

PR の説明、コメント、下書きコメントとそのプレビュー、エージェントとの対話の中にある、ファイルの行への GitHub のパーマリンク（`https://github.com/OWNER/REPO/blob/REV/PATH#L10` や `#L10-L20`）は、GitHub と同じく、その下に該当行（最大 50 行）をリポジトリ、パス、リビジョン付きで表示します。ファイルはあなたのトークンで GitHub API から取得します。取得できないファイルのリンクはそのまま残ります。

PR の説明とコメント内のアバターと画像は、トークンを使わずに取得します。

PR の説明やコメント内の `<details>` セクションは、矢印付きの要約として表示されます。クリックすると残りが展開されます。GitHub と同じく、タグに `open` があるもの以外は折りたたまれた状態で始まります。

### エージェントとの対話

質問の中でエージェントに差分へのコメントを頼むと（例:「最初の 2 つの指摘をその行にコメントして」）、その行に下書きコメントを追加します。自分で書いた下書きと同じく差分タブに表示され、編集、削除、送信するレビューへの同梱ができます。送信するまでは何も投稿されません。回答には、追加したコメントと、PR の変更範囲外の行など差分に置けなかったコメントがその本文付きで一覧されます。

エージェントとの対話では、質問や回答の中のコードの位置（`src/config.rs:42`、`src/config.rs:L40-L44`、`src/config.rs#L7`。そのままでもインラインコードでも）が、PR の差分にそのファイルがあれば差分タブのその行を開くリンクになります。差分外のファイルの位置はただのテキストのままです。

### 図

ノート、PR の説明、コメント、回答、コメントのプレビュー内の ` ```mermaid ` のフェンスブロックは、ライト / ダークの外観に合わせた色で図として描画されます。上の **ソース** でブロックのテキストを表示し、**図** で戻ります。描画できないブロックは、テキストとその理由を表示します。

## キーボードショートカット

| キー | 操作 |
|---|---|
| ⌘K | コマンドパレット |
| ⌘, | 設定を開く。設定の中では閉じる |
| Esc | 設定を閉じる（設定の外をクリックしても閉じます） |
| ⌘1 / ⌘2 / ⌘3 / ⌘4 | キーボードの操作先を PR 一覧 / エージェントとの対話 / ノート / PR ペインに移す。操作先のペインは上部の名前に下線が付きます。ペインをクリックしても移ります |
| ↑ / ↓（または K / J） | PR 一覧では前 / 次の PR、ノートでは前 / 次の指摘（フォーカス中の指摘は枠で囲まれ、操作がキー付きで表示されます。クリックでも操作できます）。ほかのペインでは何もしません |
| C | ノート: フォーカス中の指摘の行に、指摘を書き込んだ下書きレビューコメントを作る |
| ? | ノート: フォーカス中の指摘をエージェントへの質問に引用する |
| O / Enter | ノート: フォーカス中の指摘の行を差分で開く。PR 一覧では Enter でノートに移る |
| E | ノート: フォーカス中の指摘のファイルを、その最初の行でエディタで開く |
| ← / → | 図解の前 / 次のステップ |
| ⌘R | 選択中の PR をレビュー（初回または再レビュー） |
| ⌘O | 選択中の PR の worktree をエディタで開く |
| ⇧⌘R | PR 一覧をすぐに更新 |
| ⌥⌘R | 開いている PR を取得し直す: 説明、ファイル、コメント、リアクション、スタック（番号の横の ↻ ボタンでも可） |
| ⌃1 / ⌃2 / ⌃3 | 説明 / 差分 / コメントタブ |
| ⌘F | 最後にクリックしたペイン（ノート、PR、エージェントとの対話）で検索。Enter / ⇧Enter または ⌘G / ⇧⌘G で一致箇所を移動、Esc で検索バーを閉じる |
| ⌘\\ | PR ペインを表示 / 非表示 |
| ⌥⌘\\ | エージェントとの対話ペインを表示 / 非表示 |
| ⌘? | キーボードの操作先をエージェントへの質問欄に移す（対話ペインが非表示なら開く） |
| ⌘> | 最後にクリックしたペインで選択したテキストや差分の行を、エージェントへの質問に引用する。差分で選択したコードは、ドラッグした範囲の行とともに引用されます |
| ⌃P / ⌃N | テキスト欄: カーソルを 1 行上 / 下に移動（keymap.json の `Input` コンテキストで割り当て直せます） |
| ⇧⌘P | 下書きコメントの編集とプレビューを切り替える |
| ⌘Enter / ⇧⌘Enter | 下書きコメント: レビューに追加する / 単発のコメントとしてすぐに送信する |
| `:` | 下書きコメント: 入力中に GitHub のショートコードで絵文字を候補表示（`:rocket` → 🚀）。↑ / ↓ で選択、Enter か Tab で挿入、Esc で閉じる |
| ⌘Enter | 入力した質問を送る |
| ⌘Enter | 返信: すぐに送信する |
| ⌘H / ⌥⌘H | periscope を隠す / ほかのアプリを隠す |
| ⌘M | ウィンドウをしまう |
| ⌘Q | 終了 |

### コマンドパレット

⌘K でコマンドパレットが開きます。すべてのコマンドがコマンド ID と現在のショートカット付きで並びます。タイトルか ID を入力して絞り込み（文字は順番どおりに含まれていればよいので、`opgh` で「Open on GitHub」、`pr.diff` で `periscope.pr.showDiff` が見つかります）、Enter で実行します。`#` で始めると、番号・タイトル・リポジトリで一覧の PR を探せます。

### ショートカットの変更

設定 › キーボードショートカット には、Zed のキーマップエディタにならって、すべてのコマンドが ID、キー、コンテキスト付きで並びます。絞り込み、コマンドへの新しいキーの記録、既定への復元ができます。変更は `settings.json` と同じ場所の `keymap.json` に保存され、このファイルは手で編集することもできます。画面の詳細、ファイルの形式、すべてのコマンド ID は [doc/keybindings.md](doc/keybindings.md)（英語）を参照してください。

## periscope が `claude` と `git` を探す方法

Finder から開いたアプリはシェルの `PATH` を引き継ぎません。periscope は次の順にツールを探します。

1. `PERISCOPE_CLAUDE_BIN` / `PERISCOPE_GIT_BIN`（設定されている場合）
2. 対話ログインシェルの `PATH`（`$SHELL -l -i -c`）
3. `~/.local/bin`、`/opt/homebrew/bin`、`~/.nix-profile/bin`、`/usr/local/bin`

見つかったパスは設定画面の下部に表示されます。

## データ

設定は `~/.config/periscope/settings.json`（`XDG_CONFIG_HOME` が設定されていれば `$XDG_CONFIG_HOME/periscope`）に保存されます。periscope を閉じている間は手で編集できます。personal access token がここに書かれることはありません。古いバージョンが `~/Library/Application Support/periscope` に残した `settings.json` は、初回起動時にコピーされます（元のファイルはそのまま残ります）。

レビューノート、質問の履歴、セッションのログは `~/Library/Application Support/periscope` に JSON で保存されます。レビュー用の worktree もここに作られ、GitHub が PR のクローズを報告したあとで削除されます。

## 開発

ツールのバージョンは `mise.toml` で固定しています。

```sh
mise run ci       # fmt-check、clippy、テスト（macOS）
mise run ci-core  # periscope-core だけの fmt-check、clippy、テスト（OS を問わない）
mise run bundle      # dist/Periscope.app と dist/periscope-{version}-aarch64-apple-darwin.zip
mise run bundle-dev  # dist/Periscope Dev.app（変更をローカルで試すためのデバッグビルド）
```

`Periscope Dev.app` は `dev-mcp` フィーチャ付きのデバッグビルドで、名前は Periscope Dev、バンドル ID は `me.handlena.periscope.dev` です。そのため、インストール済みの Periscope.app を置き換えずに並べて置けます。設定、記録、Keychain のトークンはリリース版と共通です（署名が違うため、トークンを読んでよいか macOS が一度確認します）。MCP サーバー（後述）は `PERISCOPE_DEV_MCP` が設定されているときだけ起動します。例: `open --env PERISCOPE_DEV_MCP=47800 "dist/Periscope Dev.app"`。Finder から開いた場合は起動しません。リリースビルドと `mise run bundle` には影響しません。

GitHub Actions は、Pull Request では Linux で `ci-core` を実行し、macOS での完全な `ci` は `main` への push 時（または手動実行時）だけ実行します。macOS のランナーは費用がずっと高いためです。`crates/periscope` を変更したら、push する前にローカルで `mise run ci` を実行してください。リリースビルドは tagpr がリリースのタグを付けたときだけ macOS で実行されます。

`PERISCOPE_GITHUB_TOKEN` を設定すると Keychain のトークンの代わりに使われます。Keychain に触れずに開発ビルドを動かすためのものです。

### UI のプレビュー

デバッグビルドを `PERISCOPE_PREVIEW=light` か `PERISCOPE_PREVIEW=dark` 付きで起動すると、GitHub を巡回する代わりに `crates/periscope/src/preview.rs` の架空の PR を表示します。`PERISCOPE_PREVIEW_LOCALE=en` / `ja` で UI の言語（既定は日本語）を、`PERISCOPE_PREVIEW_TAB=diff` / `comments` で PR ペインのタブを、`PERISCOPE_PREVIEW_WINDOW=2100x1000` でウィンドウの大きさ（pt）を選べます。この README のスクリーンショットもこの方法で撮っています。

```sh
PERISCOPE_PREVIEW=dark PERISCOPE_PREVIEW_LOCALE=ja PERISCOPE_PREVIEW_TAB=diff cargo run -p periscope
```

### 開発用 MCP サーバー

`dev-mcp` フィーチャ付きのデバッグビルドは 127.0.0.1 で MCP サーバーを提供し、エージェントがアプリの状態を読んだり操作したりできます（ADR 15）。リリースビルドと `mise run bundle` には含まれません。

```sh
mise run dev-mcp   # PERISCOPE_DEV_MCP=47800 cargo run -p periscope --features dev-mcp
```

Claude Code から接続するには:

```sh
claude mcp add --transport http periscope-dev http://127.0.0.1:47800/mcp
```

ツール: `get_state`（トークンを除く設定、巡回の状態、エラー、選択中の PR、各 PR のレビューの状態）、`refresh`、`select_pr`、`start_review`、`set_clone_path`、`update_settings`、`open_settings`、`close_settings`、`screenshot`。いずれも UI と同じ `AppState` のメソッドを呼びます。`start_review` は Claude Code を実行します。`screenshot` はウィンドウを前面に出し、アプリを起動したターミナルに画面収録の権限が必要です。実際の設定や記録に触れないよう、`HOME` を作業用のディレクトリにしてください。

リリースは [tagpr](https://github.com/Songmu/tagpr) で行います。リリース用の Pull Request をマージするとバージョンのタグが付き、ワークフローが zip をリリースにアップロードします。

## 謝辞

アイコンは [Lucide](https://lucide.dev)（ISC License）のもので、gpui-kit-assets に同梱されています。絵文字のショートコードは GitHub のもので、[emojis](https://crates.io/crates/emojis) クレート（MIT または Apache-2.0。Unicode のデータは Unicode License v3）から取得しています。Mermaid の図は [Pele](https://pele.run) 1.13.0（MIT License）で描画しています。Pele はライセンスとともに `crates/periscope-core/vendor/pele` に同梱され、[rquickjs](https://crates.io/crates/rquickjs) クレート（MIT License）を通じて [QuickJS](https://bellard.org/quickjs/)（MIT License）上で動きます。

## ライセンス

periscope は [MIT License](LICENSE) で公開しています。
