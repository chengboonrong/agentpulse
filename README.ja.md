<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/icon-dark.png">
    <img src="assets/logo/icon-light.png" width="128" height="128" alt="AgentPulse のアイコン：下端から顔をのぞかせるドット絵のネコ">
  </picture>
</p>

# AgentPulse

[English](README.md) · [简体中文](README.zh-Hans.md) · [繁體中文](README.zh-Hant.md) · 日本語 · [Bahasa Melayu](README.ms.md) · [AgentPulse 日本語サイト](https://agentpulse.snitco.com/ja/)

エージェントの働きぶりを見守るネイティブ macOS アプリ。この Mac 上で動作している AI コーディングエージェントの
現在の状況（トークン、推定コスト、稼働時間、CPU、メモリ）を表示します。エージェントごとに 1 匹のドット絵のネコが割り当てられ、
実際の活動に合わせて動きます。

<p align="center">
  <a href="https://agentpulse.snitco.com/video/agentpulse-en.mp4">
    <img src="site/video/agentpulse-en.png" width="640" alt="作業中、対応待ち、アイドルの各セッションを示す 3 匹のドット絵ネコ"><br>
    <strong>▶ 24 秒の AgentPulse デモを見る（英語）</strong>
  </a>
</p>

本アプリは初期ビルドです。**Claude Code**、**Codex CLI**、**OpenCode**、**Grok CLI**、
**Qwen Code**、**Gemini CLI** のセッションに対応し、5 つの画面（概要、セッションおよび各セッションの詳細、
使用量、クリーンアップ、外観）、メニューバーのネコ、Dock の上の 8 ビットデスクトップストリップ、デスクトップウィジェットを備えています。
実装済みおよび未実装の機能については [docs/roadmap.md](docs/roadmap.md) をご覧ください。

![概要（ダーク）](docs/screenshots/dark/overview.png)

## スクリーンショット

アプリのスクリーンショットモードにより、Claude Code と Codex のサンプルセッションで Mac ウィンドウを描画しています。ウィジェット表示にもサンプルデータを使用しています。

### ウィンドウ

| 概要（ライト） | セッション |
|---|---|
| ![概要（ライト）](docs/screenshots/light/overview.png) | ![セッション](docs/screenshots/dark/sessions.png) |
| **最小サイズ 880 × 560。** 列数を減らし、横スクロールなしで表示。 | **エージェントなし。** 空状態の表示。 |
| ![最小サイズの概要](docs/screenshots/light/overview-min.png) | ![空の概要](docs/screenshots/light/overview-empty.png) |
| **使用量。** 日別推定コスト、キャッシュ効率、今日のタイムライン。 | **セッション詳細。** リクエストごとのコンテキストサイズと累積コスト。 |
| ![使用量](docs/screenshots/light/usage.png) | ![セッション詳細](docs/screenshots/light/session-detail.png) |
| **外観。** スプリントの表示、毛色、目の色を選択。 | |
| ![外観](docs/screenshots/dark/cats.png) | |

### メニューバー

稼働中のエージェント数の隣で、ネコが全体の状況に合わせてポーズを変えます。初期設定では、アップデート後もポーズが変わるまで静止します。**設定 → アニメーション → メニューバーのネコを動かす** をオンにすると、保存した速度で走ったりスプリントしたりします。助走と急停止はアニメーション時のみ表示されます。下のプレビューはライトとダークのバーでの表示を 8 倍に拡大したものです。

| 睡眠 | 座る | 見回す | 走行 | 助走 | スプリント | 急停止 |
|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| ![睡眠](docs/screenshots/menubar/sleeping.png) | ![座る](docs/screenshots/menubar/sitting.png) | ![見回す](docs/screenshots/menubar/lookingaround.png) | ![走行](docs/screenshots/menubar/running.png) | ![助走](docs/screenshots/menubar/windup.png) | ![スプリント](docs/screenshots/menubar/sprinting.png) | ![急停止](docs/screenshots/menubar/skid.png) |
| エージェントなし | アイドル | 対応待ち | 作業中 | スプリント前 | 大量出力 | 停止中 |

### デスクトップストリップ

Dock の上にドッキングできるオプションの 8 ビットストリップ。稼働中の各エージェントにデスク上のドット絵ネコが 1 匹ずつ表示され、
作業中はタイピング、大量出力時はスプリント、対応待ちは「!」、アイドル時は居眠りします。スリム（76 pt）とフル（176 pt、レンガ壁とサーバーラック付き）から選べ、右側の HUD に今日の数値を表示します。ネコにカーソルを合わせるかクリックすると、プロジェクト、モデル、トークン、コストを確認できます。

![デスクトップストリップ（スリム・ポップオーバー表示）](docs/screenshots/strip/slim.png)
![デスクトップストリップ（フル・ポップオーバー表示）](docs/screenshots/strip/full.png)

### ウィジェット

<p>
  <img src="docs/screenshots/widgets/data-small-light.png" alt="小ウィジェット（ライト）" height="170">
  <img src="docs/screenshots/widgets/data-small-dark.png" alt="小ウィジェット（ダーク）" height="170">
  <img src="docs/screenshots/widgets/data-small-accented.png" alt="小ウィジェット（ティント）" height="170">
</p>
<p>
  <img src="docs/screenshots/widgets/data-medium-light.png" alt="中ウィジェット（ライト）" height="170">
  <img src="docs/screenshots/widgets/data-medium-dark.png" alt="中ウィジェット（ダーク）" height="170">
</p>
<p>
  <img src="docs/screenshots/widgets/stale-medium-light.png" alt="データが古い中ウィジェット" height="170">
  <img src="docs/screenshots/widgets/not-running-medium-light.png" alt="AgentPulse 未起動時の中ウィジェット" height="170">
</p>

小・中サイズのライト／ダーク／ティント表示、続いてデータが古い状態（75 分間更新なし）とアプリ未起動時の表示です。

### ネコのアニメーション

実際のフレームタイミングでループするスプライトを、ライトとダークの半面背景で表示しています。スプリントは大量出力時にのみ現れ、開始時の助走と停止時の急停止が付きます。

**外観 → スプリントの表示**を開くと、ネコ、イヌ、ウサギ、自転車、バイクをプレビューできます。各選択肢には保存される 3 色のカラーバリエーションがあります。選んだランナーはスプリント中に Mac、ペアリング済みスマートフォン、Apple Watch でアニメーション表示されます（ウィジェットは静止画）。[Apple Watch の設定](ios/README.md#apple-watch)

| 走行 | 助走 | スプリント | 急停止 |
|:-:|:-:|:-:|:-:|
| <img src="assets/cats/anim-running.png" alt="走行サイクル" width="128"> | <img src="assets/cats/anim-windup.png" alt="助走" width="128"> | <img src="assets/cats/anim-sprinting.png" alt="スプリント" width="128"> | <img src="assets/cats/anim-skid.png" alt="急停止" width="128"> |

## 主な機能

- Claude Code、Codex、OpenCode、Grok CLI、Qwen Code、Gemini CLI のセッション（サブエージェントを含む）を検出し、ログをリアルタイムに追跡します（OpenCode は SQLite ストアから読み取り）。各行に対象エージェントが表示されます。
- トークンは API 応答ごとに 1 回だけ集計します（Claude Code は同じ応答を複数回記録するため）。Codex のロールアウトからはメタデータのみを保持し、メッセージ・ツール・推論の内容は破棄します。
- 編集可能な価格表からコストを推定します。コストには常に推定値であることを明記します。
- 実行中の各セッションを PID と開始時刻でプロセスに紐づけ（Codex ではロールアウトを開いているプロセスを特定）、プロセスツリー全体の CPU と常駐メモリを計測します。複数のセッションをホストする Codex プロセスの場合は分割せず「利用不可」と表示します。
- 各エージェント自身の状態（作業中、対応待ち、アイドル、完了、失敗）を表示します（Codex は実行中、作業中とアイドルのみを報告します）。
- 履歴をローカルの SQLite データベースに保存します。
- 使用量画面：過去 30 日間のエージェント別・日別推定コスト、キャッシュ効率と節約額、今日のセッションタイムライン、各エージェントのプラン上限（Claude Code は [Claude Code のプラン上限](#claude-code-のプラン上限) のステータスラインコマンドが必要）を表示。セッションをクリックするとリクエストごとのコンテキストサイズと累積推定コストを確認できます。保存データがない日はゼロではなく空白として描画されます。
- 各エージェントのネコを着せ替え可能：**外観 → エージェントのネコ**で 47 種類の毛色（タビー、三毛、ポイントカラー、ギャラクシーなど）と 7 種類の目の色を選べます。ウィジェットにも選択した外観が反映されます。
- 稼働中のエージェントごとに 1 匹のネコをアニメーション表示：アイドル時は座り、対応待ちで見回し、作業中に走り、大量出力時はカートゥーン調のスプリント（回転する足、スピード線、土煙）を行います。
- Dock の上に配置できるオプションのデスクトップストリップ（メニューバーまたは**設定 → デスクトップストリップ**：オフ、スリム、フル、およびウインドウの前面／背面）。すべての操作スペースに表示され、Dock の移動・非表示に追従し、空の部分のクリックは下のウインドウに届きます。
- メニューバーに常駐：全体の動きを表すネコ、稼働中エージェント数、セッション・今日の数値・プラン上限のメニューを表示。ウィンドウを閉じても（⌘W）バックグラウンドでデータ収集とペアリング済みスマートフォンへの同期を継続します。メニューバーまたは Dock からウィンドウを再度開けます。終了（⌘Q）で収集と同期が停止します。
- 小・中サイズのデスクトップウィジェット（[macos/README.md](macos/README.md) 参照）。ウィジェットのネコは対象エージェントの毛色を引き継ぐため、初期設定では Codex を追うウィジェットは茶トラではなく Codex のダークなネコを表示します。

スマートフォンをペアリングしない限り（後述）、AgentPulse は自身のデータをこの Mac 内に保持します。プロンプト、応答、ファイル本文を保存、表示、送信することはありません。ログを読み取る際、行全体をメモリに読み込むことがありますが、必要なメタデータのみを保持し、残りは破棄します。スマートフォン連携の通信（後述）を除き、アプリが自動的に行うネットワーク通信はアップデート確認の 1 種類のみで、HTTPS による
`GET https://api.github.com/repos/chengboonrong/agentpulse/releases?per_page=10` を送信します。
ヘッダーは `User-Agent: AgentPulse/<version>`、`Accept: application/vnd.github+json`、`Accept-Language: en`、および macOS が付加する標準の `Accept-Encoding` です。Cookie、識別子、あなたやエージェントに関する情報は送信しません（一般的な接続と同様、IP アドレスは GitHub 側に通知されます）。GitHub は公開リリース一覧を返し、AgentPulse は各バージョン、日付、ノート、ページリンクを読み取ります。デフォルトでは 2 時間ごとに確認します。設定の「アップデートを自動確認」をオフにすれば停止でき、「今すぐ確認」はどちらの場合も動作します。新しいリリースが見つかるとアプリ内に通知を表示し、システム通知が許可されていれば macOS 通知を 1 回表示します。通知や設定の「アップデートをインストール」、またはメニューの「更新あり」項目をクリックしたときにのみインストーラー（[Sparkle](https://sparkle-project.org)）が起動し、GitHub の
`https://github.com/chengboonrong/agentpulse/releases/latest/download/appcast.xml` を取得して、確認ウィンドウで承認後に該当リリースの `AgentPulse-<version>.zip` をダウンロードします（GitHub はどちらも `release-assets.githubusercontent.com` にリダイレクトします）。これらの通信には `User-Agent: AgentPulse/<version>`、`Accept-Language: en`、`Accept`、標準の `Accept-Encoding` のみが含まれ、Cookie やシステムプロファイルは送信されません。プレリリースは Sparkle に渡されず、ボタンから GitHub のリリースページが開きます。Sparkle は署名が検証できた場合のみアップデートをインストールし、失敗した場合は現在のバージョンを維持します。AgentPulse が計測できない値はゼロではなく「利用不可」と表示します。

スマートフォン連携（サイドバー、オプトイン、[docs/mobile.md](docs/mobile.md) 参照）は、スマートフォンのペアリングを開始するまで通信を行いません。ペアリングが削除またはキャンセルされるか、ペアリングコードの期限が切れると、Mac はリレーにペアリングの削除を要求します。成功しない場合は、リレーが削除を確認するか、ペアリングのトークンを受け付けなくなるまで、アプリの実行中に再試行し、再起動後も続けます。独自のリレーアドレスを指定しない限り、ペアリングは `relay.snitco.com` の AgentPulse リレー経由で行われます。ペアリング済みスマートフォンにはウィジェット用メタデータ（稼働中セッションとプロジェクトのフォルダ名、今日のトークンとコスト、出力速度、ネコ情報）および報告された各プラン期間の使用量・リセット時刻が、そのスマートフォン向けにエンドツーエンド暗号化されて送信されます。AgentPulse がフルパス、プロンプト、コードを送信することはありません。リレーはその暗号文を保持し、スマートフォンからの暗号化応答を中継するだけで、どちらの内容も読めません。デフォルトで有効な「直接接続」は同じネットワーク上のスマートフォンへ直接送信します。ペアリング中は Mac が Bonjour の `_agentpulse._tcp` をアドバタイズし、通信はペアリング鍵で暗号化されます。

## インストール

AgentPulse には Apple シリコン搭載 Mac と macOS 14 以降が必要です。以下のいずれかの方法で公証済みリリースをインストールし、「アプリケーション」から AgentPulse を開いてください。

### 0.0.19 以前からアップグレードする前に

このビルドを初めて起動すると、履歴と保存済みの金額を保持したまま、ローカルデータベースがスキーマ 7 に更新されます。
**この更新は元に戻せません。AgentPulse 0.0.19 以前では更新後のデータベースを開けません。**

初回起動時（`--dump`、`--bench` を含む）、古いデータベースの更新前に、単独で復元できる自分専用のバックアップを `agentpulse.db` と同じフォルダに保存します。
`agentpulse-schema-6-<id>.db` の「6」は更新前のスキーマ番号です。データベース約 1 個分と一時ファイル用の空き容量が必要です。
完成したバックアップは自分で削除するまで残ります。更新が中断すると複数残る場合があります。バックアップに失敗した場合は、表示された問題を解決してから開き直してください。新規インストール時は作成しません。
このフォルダに書き込める人は履歴もバックアップも変更できるため、自分だけが使えるフォルダのほうが安全です。

フォルダを共有または同期している場合、更新や復元の前に**すべての Mac** で AgentPulse をすべて終了し、同期が完了するまで待ちます。SQLite のロックは別々の同期コピーには効きません。フォルダやデータベースがリンクの場合、以下の手順ではリンク先の実際の場所、ファイル名、関連ファイルを使います。最終的なリンク先が `history` なら、復元時も含め、以下の `agentpulse.db` は `history`、`agentpulse.db-wal` は `history-wal` のように読み替えてください。各リンクの場所でファイルの競合がないか先に確認し、ハードリンクは使わないでください。

データベースが見つからないか空で、復旧用ファイルが残っている場合は、どのファイルも削除しないでください。すべての AgentPulse を終了したまま、元のデータベースと対応する関連ファイルを一緒に復元してから起動してください。対応が不明なファイルを組み合わせないでください。

exFAT と FAT32 では、既存ファイルを上書きせずに自分専用のバックアップを安全に保存できません。すべて終了してから、実際のデータベースと関連ファイルを含むデータフォルダ全体を、この Mac の自分専用の APFS フォルダにコピーします。コピーを確認し、AgentPulse の保存先をそこに変更してから開き直します。元のファイルは残してください。

1. 更新前にメニューバーから **AgentPulse を終了** を選びます。ウィンドウを閉じてもアプリは動作し続けます。コマンドラインから起動した AgentPulse もすべて終了してください。
2. Finder で **移動 → フォルダへ移動** を選び、`~/Library/Application Support/AgentPulse` を入力します。`AGENTPULSE_DATA_DIR` を設定している場合は、そのディレクトリを開きます。
3. **手動バックアップ（任意）** データディレクトリの外に、自分だけがアクセスできる新しいフォルダを作ります。`agentpulse.db` と、存在するすべての関連ファイル（`agentpulse.db-wal`、`agentpulse.db-shm`、`agentpulse.db-journal`）をまとめてコピーします。更新前に、コピー元とコピー先で各ファイルの名前とサイズが一致することを確認してください。

以前のバージョンに戻すには、すべての AgentPulse を終了したまま、更新後の `agentpulse.db` と上記の関連ファイルをまとめて**別のフォルダ**に移します。
自動バックアップの場合は、選んだバックアップだけをデータディレクトリにコピーし、コピーの名前を `agentpulse.db` に変更します。元のバックアップは残してください。
手動バックアップの場合は、一式を元の名前でコピーして戻します。異なるバックアップを混ぜないでください。更新前に使用していたバージョンを再インストールして起動します。バックアップ後の記録は失われることがあります。

0.0.19 のバックアップには [AgentPulse 0.0.19 のリリースページ](https://github.com/chengboonrong/agentpulse/releases/tag/v0.0.19) から DMG または ZIP をダウンロードしてください。
インストールスクリプトと Homebrew Cask では旧バージョンを選べません。

**中断した場合**はすべて終了し、同期を待ちます。Finder で **Command-Shift-.** を押して隠し項目を表示します。履歴が残っていることを確認してから、隣に残った一時フォルダ `.agentpulse-<id>.tmp`（中の `copy.db` と関連ファイルを含む）だけを削除できます。以前のプレビュー版では、同じ一時名のファイルと末尾が `-journal`、`-wal`、`-shm` の関連ファイルが残る場合があります。ID は 16 進数 24 桁です。使用中のデータベース、関連ファイル、完成した `agentpulse-schema-…` は削除せず、不明な場合はすべて残してください。

### 未計算の料金を補うには

起動時に、ゼロを含む保存済みの金額は変えずに、未計算の料金について推定を試みます。古い Claude Code と Codex の応答には、追跡済みのログ内に一致する記録が必要です。
データベースのロックで処理が止まっても保存済みのデータは失われません。そのままでは自動的に再試行されないため、ロックが解除されたら AgentPulse を終了して起動し直してください。
アクセスできないサブフォルダは、メッセージが表示されないままスキップされることがあります。起動し直す前にフォルダへのアクセス権を復旧してください。[既知の制限](docs/telemetry-spec.md#known-pricing-and-recovery-limits)もご覧ください。

データディレクトリのカスタム `pricing.toml` は組み込み価格表全体を置き換えます。初回起動前に内容を確認してください。ファイルが有効な場合、不足している単価は補われません。
ファイルが無効な場合はエラーが表示され、組み込み単価が使われます。後から修正しても、補完時に保存された推定額は変わりません。

0.0.19 の価格表には Claude Opus 5.6、Claude Sonnet 5.6、GPT-6.2 Sol、GPT-6.2 Astra、GPT-6.3 Astra がありません。
[組み込み価格表](crates/agentpulse-cost/pricing.toml)から、不足している各モデルの `[[model]]` 項目全体を、`[model.long_context]` があればその部分も含めてコピーしてください。
既存の GPT モデルには、各モデルと、該当する場合は長文用のセクションにも、それぞれ対応する `cache_write_30m` の単価を追加します。
該当する単価がないと、キャッシュ書き込みを含む Codex の応答の料金は計算されません。保存後、AgentPulse を終了して起動し直してください。

### Homebrew

```sh
brew install --cask chengboonrong/tap/agentpulse
```

Homebrew で管理している場合は `brew upgrade --cask chengboonrong/tap/agentpulse` で更新できます。
以前の tap からインストールした場合は、引き続き `brew upgrade --cask chengboonrong/agentpulse/agentpulse` で更新してください。

### Shell

```sh
curl -fsSLo install-agentpulse.sh https://raw.githubusercontent.com/chengboonrong/agentpulse/main/scripts/install.sh &&
  sh install-agentpulse.sh
```

スクリプトはリリースを検証し、`/Applications` にインストールします。自分のアカウント専用にインストールする場合は、代わりに
`sh install-agentpulse.sh "$HOME/Applications"` を実行してください。選択したディレクトリにすでに AgentPulse がある場合、インストーラーは停止します。シェルでインストールした環境はアプリ内のアップデート機能で更新してください。

## ソースからビルド

[安定版 Rust](https://rustup.rs/)、[Xcode 26 以降](https://developer.apple.com/xcode/)、および XcodeGen をインストールしてください。フル版の Xcode を選択し、初回起動セットアップを完了します。[Metal Toolchain](https://developer.apple.com/documentation/Xcode/downloading-and-installing-additional-xcode-components) が未導入の場合は、Xcode の設定（Components）からインストールしてください。

```sh
brew install xcodegen
git clone https://github.com/chengboonrong/agentpulse.git
cd agentpulse
scripts/bundle.sh --local
open target/bundle/AgentPulse.app
```

これによりウィジェットと Swift ブリッジを含むアプリバンドルがビルドされ、自分の Mac で実行するためのアドホック署名が付与されます。証明書署名の開発ビルドや公証済みリリースについては [macos/README.md](macos/README.md) を参照してください。

初回ビルドでは Zed リポジトリの固定コミットから GPUI を取得するため、数分かかります。

開発中は、バンドル済みの Swift コンポーネントなしで Rust アプリを直接実行することもできます。

```sh
cargo run --release -p agentpulse-app             # アプリウィンドウ
cargo run --release -p agentpulse-app -- --dump    # スナップショットを 1 回 JSON 出力
cargo run --release -p agentpulse-app -- --bench   # 20 秒間のコレクター負荷を計測
cargo test --workspace
```

## 設定

| 設定項目 | 方法 |
|---|---|
| データディレクトリ | `AGENTPULSE_DATA_DIR`（既定：`~/Library/Application Support/AgentPulse`） |
| Claude Code ディレクトリ | `CLAUDE_CONFIG_DIR`（既定：`~/.claude`） |
| Codex ディレクトリ | `CODEX_HOME`（既定：`~/.codex`） |
| OpenCode ストア | `XDG_DATA_HOME`（既定：`~/.local/share`）配下の `opencode/opencode.db` |
| Grok CLI ディレクトリ | `GROK_HOME`（既定：`~/.grok`） |
| Qwen Code ディレクトリ | `QWEN_RUNTIME_DIR`（既定：`~/.qwen`） |
| Gemini CLI ディレクトリ | `GEMINI_CLI_HOME` 配下の `.gemini`（既定：`~/.gemini`） |
| 価格表 | データディレクトリの有効な `pricing.toml` は[組み込み価格表](crates/agentpulse-cost/pricing.toml)全体を置き換えます。無効な場合は組み込み単価が使われ、後から修正しても補完時に保存された推定額は変わりません。編集後はアプリを終了して起動し直してください。 |
| アニメーションのオン／オフ | `AGENTPULSE_ANIMATION=on` または `off` で「アニメーションを再生」を上書きできます。メニューバーと Touch Bar で動かすには「メニューバーのネコを動かす」もオンにします。macOS の「視差効果を減らす」が有効な場合はすべてのネコが静止します。 |
| アニメーション速度 | 設定画面で変更。`AGENTPULSE_ANIMATION_SPEED=1.5`（0.25〜3）で上書き可能 |
| ログレベル | `AGENTPULSE_LOG=debug` |
| ネコの毛色 | **外観 → エージェントのネコ**でエージェント、毛色、目の色を選択。設定は `settings.json` に保存されます |

### Claude Code のプラン上限

Claude Code は 5 時間および週間のプラン使用量をディスクに書き出しません。Pro、Max、Ultra プランにおいて、[ステータスラインコマンド](https://code.claude.com/docs/en/statusline)にのみ渡されます。AgentPulse はあなたの Claude Code 設定を変更しません。上限を表示するには、Claude Code の `settings.json`（`CLAUDE_CONFIG_DIR` を指定していない場合は `~/.claude`）に `statusLine` を手動で設定してください。

```json
"statusLine": {
  "type": "command",
  "command": "p=$(cat); case $p in *'\"rate_limits\"'*) f=\"${CLAUDE_CONFIG_DIR:-$HOME/.claude}/agentpulse-rate-limits.json\"; printf %s \"$p\" > \"$f.$$\" && mv \"$f.$$\" \"$f\";; esac; printf %s \"$p\" | { YOUR_STATUS_LINE; }"
}
```

`YOUR_STATUS_LINE` には現在の `statusLine.command` の値を `settings.json` の記述どおりに貼り付けてください。未設定の場合は `; printf %s \"$p\" | { YOUR_STATUS_LINE; }` を削除してください。このコマンドは Claude Code のステータスラインデータを `agentpulse-rate-limits.json` に保存し、そのまま後続へ渡します。AgentPulse がこのファイルを Mac の外に送信することはありません。含まれるのはモデル、作業ディレクトリ、コストなどのセッションメタデータです。セッションのタイトル（自分で付けた名前、または最初のプロンプトの短い要約など Claude Code が生成したもの）が含まれることもあります。AgentPulse が使用するのはその中の `rate_limits` のみです。表示される値は Claude Code が最後にステータスラインを更新した時点のものです。停止するには元の `statusLine` に戻し、そのファイルを削除して AgentPulse を開き直してください。

## ドキュメント

- [docs/repository-audit.md](docs/repository-audit.md)：関連プロジェクトおよび GPUI から得られた知見。
- [docs/architecture.md](docs/architecture.md)：クレート構成、データフロー、設計判断。
- [docs/telemetry-spec.md](docs/telemetry-spec.md)：読み取るデータ、各数値の算出方法と確度。
- [docs/roadmap.md](docs/roadmap.md)：現状と次のステップ。

## ライセンス

[Apache License, Version 2.0](LICENSE-APACHE) または [MIT license](LICENSE-MIT) のいずれかを選択して利用できます。
