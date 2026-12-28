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
**Qwen Code**、**Gemini CLI** のセッション、**GitHub Copilot CLI** の終了履歴、**Goose** のトークン履歴に対応し、5 つの画面（概要、セッションおよび各セッションの詳細、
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

稼働中のエージェント数の隣で、1 匹のネコが全体の動きを表現します。各プレビューはライトとダークのバー上のテンプレート画像を 8 倍に拡大したものです。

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
- 完了および失敗したセッションの [GitHub Copilot CLI 終了サマリー](docs/telemetry-spec.md#github-copilot-cli) を取り込みます。トークン増加分は終了日に計上され、ヒューリスティックな差分計算により算出されます。サマリーの欠落、サブエージェント記録のスキップ、再開・分割セッションでのカウンターリセットにより少なく集計される場合がある一方、カウンター補正が新しい区間とみなされると多く集計される場合もあります（キャッシュ書き込みは入力に含まれます）。リアルタイムの状態、リクエストのタイミング、コストは利用できません。
- CLI とデスクトップ版で共有される SQLite の [使用量台帳](docs/telemetry-spec.md#goose)（スキーマ 18、v1.64.0 で検証済み）から Goose のトークン履歴を読み取り専用で取得します。チェックポイント済みの状態でのみ読み取るため、Goose を閉じるまで履歴が表示されない場合があります。リアルタイム状態、クライアント種別、クリーンアップ、プロセス・CPU・メモリ、稼働時間、アクティビティレーン、出力速度、リクエストチャート、モデル名、パス、コストは利用できません（キャッシュ書き込みは入力に含まれます）。**Goose を Claude Code や Codex CLI と併用している場合：** 両方が同じ使用量を記録すると、ウィジェットやスマートフォンを含む合計トークンで二重計上されます（Goose はコストを加算しません）。**設定 → エージェント** で **Goose** をオフにすると合計からすべての Goose 使用量を除外できます。収集は継続し、再度オンにすると重複分を含めた全履歴が戻ります。
- Claude Code のログ内で重複して記録された同じ応答は 1 回だけ集計します。Codex のロールアウトからはメタデータ行のみを読み取り、メッセージ・ツール・推論の行はパースせずスキップします。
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

スマートフォンをペアリングしない限り（後述）、すべてのデータはこの Mac 内にとどまります。AgentPulse がプロンプト、応答、ファイル本文を読み取ったり保存したりすることはありません。スマートフォンをペアリングしていない状態でアプリが自動的に行うネットワーク通信はアップデート確認の 1 種類のみで、HTTPS による
`GET https://api.github.com/repos/chengboonrong/agentpulse/releases?per_page=10` を送信します。
ヘッダーは `User-Agent: AgentPulse/<version>`、`Accept: application/vnd.github+json`、`Accept-Language: en`、および macOS が付加する標準の `Accept-Encoding` です。Cookie、識別子、あなたやエージェントに関する情報は送信しません（一般的な接続と同様、IP アドレスは GitHub 側に通知されます）。GitHub は公開リリース一覧を返し、AgentPulse は各バージョン、日付、ノート、ページリンクを読み取ります。デフォルトでは 2 時間ごとに確認します。設定の「アップデートを自動確認」をオフにすれば停止でき、「今すぐ確認」はどちらの場合も動作します。新しいリリースが見つかるとアプリ内に通知を表示し、システム通知が許可されていれば macOS 通知を 1 回表示します。通知や設定の「アップデートをインストール」、またはメニューの「更新あり」項目をクリックしたときにのみインストーラー（[Sparkle](https://sparkle-project.org)）が起動し、GitHub の
`https://github.com/chengboonrong/agentpulse/releases/latest/download/appcast.xml` を取得して、確認ウィンドウで承認後に該当リリースの `AgentPulse-<version>.zip` をダウンロードします（GitHub はどちらも `release-assets.githubusercontent.com` にリダイレクトします）。これらの通信には `User-Agent: AgentPulse/<version>`、`Accept-Language: en`、`Accept`、標準の `Accept-Encoding` のみが含まれ、Cookie やシステムプロファイルは送信されません。プレリリースは Sparkle に渡されず、ボタンから GitHub のリリースページが開きます。Sparkle は署名が検証できた場合のみアップデートをインストールし、失敗した場合は現在のバージョンを維持します。AgentPulse が計測できない値はゼロではなく「利用不可」と表示します。

スマートフォン連携（サイドバー、オプトイン、[docs/mobile.md](docs/mobile.md) 参照）は、ペアリング中またはペアリング済みのスマートフォンがない限り通信を行いません。独自のリレーアドレスを指定しない限り、ペアリングは `relay.snitco.com` の AgentPulse リレー経由で行われます。ペアリング済みスマートフォンにはウィジェット用メタデータ（稼働中セッションとプロジェクトのフォルダ名、今日のトークンとコスト、出力速度、ネコ情報）および報告された各プラン期間の使用量・リセット時刻が、そのスマートフォン向けにエンドツーエンド暗号化されて送信されます。フルパス、プロンプト、コードは Mac にとどまります。リレーはその暗号文を保持し、スマートフォンからの暗号化応答を中継するだけで、どちらの内容も読めません。デフォルトで有効な「直接接続」は同じネットワーク上のスマートフォンへ直接送信します。ペアリング中は Mac が Bonjour の `_agentpulse._tcp` をアドバタイズし、通信はペアリング鍵で暗号化されます。

## インストール

AgentPulse には Apple シリコン搭載 Mac と macOS 14 以降が必要です。以下のいずれかの方法で公証済みリリースをインストールし、「アプリケーション」から AgentPulse を開いてください。

### Shell

```sh
curl -fsSLo install-agentpulse.sh https://raw.githubusercontent.com/chengboonrong/agentpulse/main/scripts/install.sh &&
  sh install-agentpulse.sh
```

スクリプトはリリースを検証し、`/Applications` にインストールします。自分のアカウント専用にインストールする場合は、代わりに
`sh install-agentpulse.sh "$HOME/Applications"` を実行してください。選択したディレクトリにすでに AgentPulse がある場合、インストーラーは停止します。シェルでインストールした環境はアプリ内のアップデート機能で更新してください。

### Homebrew

```sh
brew tap chengboonrong/agentpulse https://github.com/chengboonrong/agentpulse.git
brew install --cask chengboonrong/agentpulse/agentpulse
```

Homebrew で管理している場合は `brew upgrade --cask chengboonrong/agentpulse/agentpulse` で更新できます。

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
| Goose ストア | `$GOOSE_PATH_ROOT/data/sessions/sessions.db` または `$XDG_DATA_HOME/goose/sessions/sessions.db`（既定：`~/.local/share/goose/sessions/sessions.db`） |
| GitHub Copilot CLI ディレクトリ | `COPILOT_HOME`（既定：`~/.copilot`） |
| 価格表 | データディレクトリに `pricing.toml` を置くと組み込み価格表を置き換えます。形式：[crates/agentpulse-cost/pricing.toml](crates/agentpulse-cost/pricing.toml) |
| アニメーションのオン／オフ | 設定画面で変更。`AGENTPULSE_ANIMATION=on` または `off` で上書き可能。macOS の「視差効果を減らす」が有効な場合は常に停止します |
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

`YOUR_STATUS_LINE` には現在の `statusLine.command` の値を `settings.json` の記述どおりに貼り付けてください。未設定の場合は `; printf %s \"$p\" | { YOUR_STATUS_LINE; }` を削除してください。このコマンドは Claude Code のステータスラインデータを `agentpulse-rate-limits.json` に保存し、そのまま後続へ渡します。データに含まれるのはモデル、作業ディレクトリ、コストなどのセッションメタデータであり、プロンプトや応答ではありません。AgentPulse はその中の `rate_limits` のみをデシリアライズします。表示される値は Claude Code が最後にステータスラインを更新した時点のものです。停止するには元の `statusLine` に戻し、そのファイルを削除して AgentPulse を開き直してください。

## ドキュメント

- [docs/repository-audit.md](docs/repository-audit.md)：関連プロジェクトおよび GPUI から得られた知見。
- [docs/architecture.md](docs/architecture.md)：クレート構成、データフロー、設計判断。
- [docs/telemetry-spec.md](docs/telemetry-spec.md)：読み取るデータ、各数値の算出方法と確度。
- [docs/roadmap.md](docs/roadmap.md)：現状と次のステップ。

## ライセンス

[Apache License, Version 2.0](LICENSE-APACHE) または [MIT license](LICENSE-MIT) のいずれかを選択して利用できます。
