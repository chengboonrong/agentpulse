<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/icon-dark.png">
    <img src="assets/logo/icon-light.png" width="128" height="128" alt="AgentPulse 圖示：一隻從底邊探出頭的像素貓">
  </picture>
</p>

# AgentPulse

[English](README.md) · [简体中文](README.zh-Hans.md) · 繁體中文 · [日本語](README.ja.md) · [Bahasa Melayu](README.ms.md) · [AgentPulse 繁體中文官網](https://agentpulse.snitco.com/zh-hant/)

隨時掌握代理程式的工作動態。AgentPulse 是一款原生 macOS 應用程式，即時呈現這台 Mac 上
AI 程式設計代理程式的狀態：Token、預估費用、執行時間、CPU 與記憶體，並為每個代理程式配上一隻
像素貓，其動作會反映代理程式的實際活動。

<p align="center">
  <a href="https://agentpulse.snitco.com/video/agentpulse-en.mp4">
    <img src="site/video/agentpulse-en.png" width="640" alt="三隻像素貓分別表示工作階段正在工作、等待你回應或處於閒置狀態"><br>
    <strong>▶ 觀看 24 秒 AgentPulse 示範影片（英文）</strong>
  </a>
</p>

此為早期版本，支援 **Claude Code**、**Codex CLI**、**OpenCode**、**Grok CLI**、
**Qwen Code** 與 **Gemini CLI** 工作階段，包含五個畫面（總覽、工作階段及個別工作階段詳情、
用量、清理、外觀）、選單列貓咪、位於 Dock 上方的 8 位元桌面條，以及桌面小工具。
已完成與規劃中的功能請見 [docs/roadmap.md](docs/roadmap.md)。

![深色模式下的總覽](docs/screenshots/dark/overview.png)

## 截圖

應用程式的截圖模式會以 Claude Code 與 Codex 的範例工作階段繪製這些 Mac 視窗。小工具同樣使用範例資料。

### 視窗

| 淺色模式下的總覽 | 工作階段 |
|---|---|
| ![淺色模式下的總覽](docs/screenshots/light/overview.png) | ![工作階段](docs/screenshots/dark/sessions.png) |
| **最小視窗尺寸 880 × 560。** 減少欄數，無需橫向捲動。 | **沒有執行中的代理程式。** 空狀態畫面。 |
| ![最小視窗尺寸下的總覽](docs/screenshots/light/overview-min.png) | ![空狀態總覽](docs/screenshots/light/overview-empty.png) |
| **用量。** 每日預估費用、快取效率、今日時間軸。 | **工作階段詳情。** 每次請求的上下文大小與累計費用。 |
| ![用量](docs/screenshots/light/usage.png) | ![工作階段詳情](docs/screenshots/light/session-detail.png) |
| **外觀。** 選擇衝刺角色、毛色與眼睛顏色。 | |
| ![外觀](docs/screenshots/dark/cats.png) | |

### 選單列

選單列會顯示活躍代理程式數量，旁邊的貓咪會隨整體活動狀態改變姿勢。預設情況下，狀態不變時貓咪會保持靜止，升級後也是如此。開啟**設定 → 動畫 → 讓選單列貓咪動起來**後，貓咪會依照已儲存的速度跑步和衝刺。蓄力和急停只在開啟動畫時出現。每張預覽圖分別展示淺色與深色選單列上的範本圖示（放大 8 倍）。

| 睡覺 | 坐著 | 四處張望 | 跑步 | 蓄力 | 衝刺 | 急停 |
|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| ![睡覺](docs/screenshots/menubar/sleeping.png) | ![坐著](docs/screenshots/menubar/sitting.png) | ![四處張望](docs/screenshots/menubar/lookingaround.png) | ![跑步](docs/screenshots/menubar/running.png) | ![蓄力](docs/screenshots/menubar/windup.png) | ![衝刺](docs/screenshots/menubar/sprinting.png) | ![急停](docs/screenshots/menubar/skid.png) |
| 沒有代理程式 | 閒置 | 等待你 | 工作中 | 衝刺前 | 大量輸出 | 煞車停止 |

### 桌面條

可選擇啟用停駐在 Dock 上方的 8 位元桌面條，每個執行中的代理程式都會有一隻像素貓坐在書桌前：
工作時打字、大量輸出時衝刺、等待你時冒出「!」、閒置時睡覺。提供精簡（76 pt）與完整（176 pt，附磚牆與伺服器機架）兩種模式；右側 HUD 顯示今日數據。將游標移到貓咪上或點按牠，即可查看專案、模型、Token 與費用。

![精簡版桌面條，已展開貓咪資訊彈出視窗](docs/screenshots/strip/slim.png)
![完整版桌面條，已展開貓咪資訊彈出視窗](docs/screenshots/strip/full.png)

### 小工具

<p>
  <img src="docs/screenshots/widgets/data-small-light.png" alt="淺色小型小工具" height="170">
  <img src="docs/screenshots/widgets/data-small-dark.png" alt="深色小型小工具" height="170">
  <img src="docs/screenshots/widgets/data-small-accented.png" alt="著色樣式小型小工具" height="170">
</p>
<p>
  <img src="docs/screenshots/widgets/data-medium-light.png" alt="淺色中型小工具" height="170">
  <img src="docs/screenshots/widgets/data-medium-dark.png" alt="深色中型小工具" height="170">
</p>
<p>
  <img src="docs/screenshots/widgets/stale-medium-light.png" alt="資料過期的中型小工具" height="170">
  <img src="docs/screenshots/widgets/not-running-medium-light.png" alt="AgentPulse 未執行時的中型小工具" height="170">
</p>

小型與中型小工具的淺色、深色與著色樣式，最後一列分別為資料過期狀態（75 分鐘無新資料）與應用程式未執行狀態。

### 貓咪動態

以下動態精靈按真實影格時序循環播放，背景為半淺半深。衝刺只會在大量輸出時出現，開始前有蓄力，結束時有急停。

開啟**外觀 → 衝刺角色**即可預覽貓、狗、兔子、自行車或摩托車。每個替代角色都有三種儲存的配色選項。所選角色會在衝刺時於 Mac、已配對的手機和 Apple Watch 上播放動畫，小工具則顯示靜止畫面。[Apple Watch 設定說明](ios/README.md#apple-watch)

| 跑步 | 蓄力 | 衝刺 | 急停 |
|:-:|:-:|:-:|:-:|
| <img src="assets/cats/anim-running.png" alt="跑步循環" width="128"> | <img src="assets/cats/anim-windup.png" alt="蓄力" width="128"> | <img src="assets/cats/anim-sprinting.png" alt="衝刺" width="128"> | <img src="assets/cats/anim-skid.png" alt="急停" width="128"> |

## 功能

- 自動尋找 Claude Code、Codex、OpenCode、Grok CLI、Qwen Code 與 Gemini CLI 的工作階段（包含子代理程式），並即時追蹤其紀錄檔（OpenCode 則從其 SQLite 資料庫讀取）。每一列都會標示對應的代理程式。
- 每次 API 回應僅計算一次 Token（即使 Claude Code 會多次寫入同一筆回應）。針對 Codex 的 rollout 檔案，只會保留中繼資料，並捨棄訊息、工具呼叫與推理內容。
- 依可編輯的價格表估算費用，並始終將費用標示為預估值。
- 依 PID 與啟動時間將每個執行中的工作階段對應至其程序（Codex 則比對開啟該 rollout 檔案的程序），並量測整個程序樹的 CPU 與常駐記憶體。若單一 Codex 程序同時承載多個工作階段，會顯示為無法取得，而不會平分。
- 依代理程式自身狀態顯示工作中、等待你、閒置、已完成或失敗（Codex 執行期間只會回報工作中與閒置）。
- 在本機 SQLite 資料庫中保留歷史紀錄。
- 用量畫面：依代理程式顯示近 30 天的每日預估費用、快取效率與快取節省費用、今日工作階段時間軸，以及各代理程式的方案用量上限（Claude Code 需先設定 [Claude Code 方案用量上限](#claude-code-方案用量上限) 的狀態列命令）。點選工作階段可查看每次請求的上下文大小與累計預估費用。沒有已儲存資料的日期會以空缺呈現，絕不記為零。
- 自由裝扮每個代理程式的貓咪：在**外觀 → 代理貓咪**中提供 47 種毛色（虎斑、三花、重點色、星系等）與 7 種眼睛顏色。小工具也會採用所選貓咪外觀。
- 為每個執行中的代理程式繪製動畫貓咪：閒置時坐著、等待你時四處張望、工作時奔跑，大量輸出時則呈現卡通風格的衝刺（飛轉的腿、速度線與揚塵）。
- 可選配停駐在 Dock 上方的桌面條（從選單列或**設定 → 桌面條**切換關閉、精簡或完整，並可設定置於視窗上方或視窗下方）。它會在每個桌面空間顯示，跟隨 Dock 移動或隱藏，且點按空白天空處會穿透到下方視窗。
- 常駐選單列：一隻反映整體活動狀態的貓咪、活躍代理程式數量，以及包含工作階段、今日數據與方案用量上限的選單。關閉視窗（⌘W）後仍會在背景繼續收集資料並與已配對手機同步；可從選單列或 Dock 重新開啟視窗。結束應用程式（⌘Q）則會停止收集與同步。
- 小型與中型桌面小工具（見 [macos/README.md](macos/README.md)）。小工具中的貓咪會穿上它所追蹤代理程式的毛色，因此在預設設定下，追蹤 Codex 的小工具顯示的是 Codex 的深色貓，而非橘貓。

除非你選擇配對手機（見下文），AgentPulse 會將其資料保留在這台 Mac 上。它絕不儲存、顯示或傳送提示詞、回覆或檔案內容。讀取紀錄檔時，可能會將整行載入記憶體，AgentPulse 只保留所需的中繼資料，其餘內容隨即捨棄。除手機功能的請求（見下文）外，它唯一會自行發起的網路請求是更新檢查：透過 HTTPS 發出
`GET https://api.github.com/repos/chengboonrong/agentpulse/releases?per_page=10`，
標頭為 `User-Agent: AgentPulse/<version>`、`Accept: application/vnd.github+json`、`Accept-Language: en`，以及 macOS 自動附加的標準 `Accept-Encoding`。請求不帶任何 Cookie、識別碼或與你及代理程式有關的資訊；與一般連線一樣，GitHub 會看到你的 IP 位址。GitHub 會回傳公開的 AgentPulse 版本清單，供 AgentPulse 讀取各版本號碼、日期、更新說明與頁面連結。預設每 2 小時檢查一次，你可在設定中關閉「自動檢查更新」，無論開啟與否皆可使用「立即檢查」。有新版本時會在應用程式內顯示通知，並在系統允許時觸發一次 macOS 通知。只有按下通知或設定中的「安裝更新」，或選單中的「有可用更新」時，才會啟動 [Sparkle](https://sparkle-project.org) 安裝程式；Sparkle 會向 GitHub 請求
`https://github.com/chengboonrong/agentpulse/releases/latest/download/appcast.xml`，
待你在其視窗中確認後再下載該版本的 `AgentPulse-<version>.zip`（GitHub 會將兩者重新導向至 `release-assets.githubusercontent.com`）。這些請求只帶 `User-Agent: AgentPulse/<version>`、`Accept-Language: en`、`Accept` 與標準 `Accept-Encoding`，不帶 Cookie 或系統概況。預先發行版本不會交由 Sparkle 安裝，按下按鈕會開啟對應的 GitHub 發行頁面。Sparkle 僅在簽章驗證通過時安裝更新，否則保留目前執行中的版本。AgentPulse 無法量測的數值一律顯示為無法取得，絕不顯示為零。

「手機」功能位於側邊欄，採完全自願啟用（見 [docs/mobile.md](docs/mobile.md)），在你開始配對手機前不會發出任何請求。配對被移除或取消，或配對碼過期後，Mac 會要求中繼刪除該配對；若未成功，會在應用程式執行期間重試，重新啟動後也會繼續，直到中繼確認已刪除，或不再接受該配對的權杖。除非自行指定中繼位址，否則配對會透過位於 `relay.snitco.com` 的 AgentPulse 中繼進行。已配對手機會收到小工具的中繼資料（執行中工作階段及其專案資料夾名稱、今日 Token 與費用、輸出速率、貓咪資訊）以及各回報方案時段的用量與重設時間，並針對該手機進行端對端加密。AgentPulse 絕不傳送完整路徑、提示詞或程式碼。中繼僅儲存密文並轉送手機的加密回覆，無法讀取任何一方的內容。預設開啟的「直接連線」也會在同一網路下將資料直接傳送給手機：有手機配對時，Mac 會透過 Bonjour 廣播 `_agentpulse._tcp`，連線同樣以配對金鑰加密。

## 安裝

AgentPulse 需要搭載 Apple 晶片的 Mac，並執行 macOS 14 或以上版本。選擇下列任一方式安裝已公證的發行版本，再從「應用程式」開啟 AgentPulse。

### 從 0.0.19 或更早版本升級之前

首次開啟此版本時，AgentPulse 會將本機資料庫升級至結構版本 7，保留歷史記錄和已記錄的費用。
**升級後無法還原為舊版結構。AgentPulse 0.0.19 及更早版本無法開啟升級後的資料庫。**

首次開啟時（包括執行 `--dump` 或 `--bench`），AgentPulse 會在升級舊資料庫前，在 `agentpulse.db` 旁儲存一份只有自己能存取、可單獨回復的備份。
例如，`agentpulse-schema-6-<id>.db` 中的 6 是升級前的結構版本。請額外預留約一個資料庫大小的空間，並留出暫存檔所需的空間。
所有完成的備份都會保留，直到你手動刪除。升級中斷後可能會多出一份備份。若備份失敗，請依提示解決問題並重新開啟 AgentPulse。全新安裝不會產生備份。
任何能寫入此檔案夾的人都能變更歷史記錄和備份，因此使用私人檔案夾更安全。

如果共用或同步檔案夾，升級或回復前，請在**每台 Mac** 上結束所有執行中的 AgentPulse，等同步完成。SQLite 鎖定無法協調不同的同步副本。若檔案夾或資料庫是符號連結，以下操作均應使用目標資料庫的實際位置、檔名及附屬檔案。例如，如果最終目標檔名為 `history`，請將下文中的 `agentpulse.db` 換成 `history`，包括回復時的檔名和 `history-wal` 等附屬檔名。請先檢查每個連結旁是否有檔案衝突，不要使用硬連結。

若資料庫遺失或為空，但復原檔案仍在，請保留所有檔案。結束所有 AgentPulse 程序，將原始資料庫與相符的附屬檔案一併回復，再開啟 App。無法確認檔案是否相符時，請勿混用。

在 exFAT 和 FAT32 上，AgentPulse 無法保證安全儲存私人備份且不覆寫現有檔案。全部結束後，將整個資料檔案夾（含實際資料庫及其附屬檔案）拷貝到本機私人的 APFS 檔案夾。核對副本，指定 AgentPulse 使用新位置後再開啟。請保留原件。

1. 更新前，從選單列選擇 **結束 AgentPulse**。僅關閉視窗時，應用程式仍會在背景執行。也請停止所有從命令列啟動的 AgentPulse 程序。
2. 在 Finder 中選擇 **前往 → 前往檔案夾**，輸入 `~/Library/Application Support/AgentPulse`。如果設定了 `AGENTPULSE_DATA_DIR`，請開啟該目錄。
3. **手動備份（選用）。** 在資料目錄之外新增一個只有自己能存取的檔案夾。將 `agentpulse.db` 和所有現有的附屬檔案（`agentpulse.db-wal`、`agentpulse.db-shm`、`agentpulse.db-journal`）一起拷貝進去。更新前，逐一核對備份檔案的名稱和大小是否與原始檔一致。

若要回到先前的版本，請結束所有 AgentPulse 程序，讓應用程式保持關閉。將升級後的 `agentpulse.db` 和上述所有附屬檔案一起移到**另一個檔案夾**中。
使用自動備份時，只需將選定的備份拷貝到資料目錄，並將複本重新命名為 `agentpulse.db`，保留原備份。使用手動備份時，請依原始檔名拷貝回整組檔案。
請勿混用不同備份中的檔案。重新安裝並開啟升級前使用的版本。備份之後的活動記錄可能會遺失。

如果備份來自 0.0.19，請從 [AgentPulse 0.0.19 發行頁面](https://github.com/chengboonrong/agentpulse/releases/tag/v0.0.19) 下載 DMG 或 ZIP。安裝指令稿和 Homebrew Cask 均無法選擇舊版本。

**若操作中斷**，全部結束並等同步完成。在 Finder 中按 **Command-Shift-.** 顯示隱藏項目。確認歷史記錄仍在後，只清理旁邊遺留的暫存檔案夾 `.agentpulse-<id>.tmp`（含其中的 `copy.db` 及其附屬檔案）。早期預覽版可能留下同名暫存檔案及副檔名尾端為 `-journal`、`-wal` 或 `-shm` 的附屬檔案。ID 為 24 位十六進位數。請勿刪除使用中的資料庫、附屬檔案或已完成的 `agentpulse-schema-…` 備份。不確定時請保留檔案。

### 補算缺漏的費用

啟動時，AgentPulse 會嘗試補算缺漏的費用，保留已記錄的金額，包括零。較早的 Claude Code 和 Codex 回應需要在先前追蹤的工作階段記錄中找到相符的資料。
資料庫鎖定可能導致補算停止，已儲存的資料不會遺失。本次執行期間不會自動重試。解除鎖定後，請結束並重新開啟 AgentPulse。
AgentPulse 可能會略過無法存取的子檔案夾而不顯示訊息。請先恢復檔案夾的存取權限，再重新開啟應用程式。詳見[已知限制](docs/telemetry-spec.md#known-pricing-and-recovery-limits)。

資料目錄中的自訂 `pricing.toml` 會取代整份內建價格表。首次啟動前，請檢查檔案內容。檔案有效時，缺少的費率不會自動補齊。
檔案無效時，AgentPulse 會顯示錯誤並使用內建費率。之後修正檔案也不會改變補算時已儲存的估算金額。

0.0.19 的價格表缺少 Claude Opus 5.6、Claude Sonnet 5.6、GPT-6.2 Sol、GPT-6.2 Astra 和 GPT-6.3 Astra。
請從[內建價格表](crates/agentpulse-cost/pricing.toml)拷貝各缺漏模型的完整 `[[model]]` 項目，包括其 `[model.long_context]` 區段（若有）。
針對現有的 GPT 模型，請在模型項目及其長上下文區段（若有）分別加入對應的 `cache_write_30m` 費率。缺少適用費率時，含快取寫入的 Codex 回應仍無法計價。儲存後，請結束並重新開啟 AgentPulse。

### Homebrew

```sh
brew install --cask chengboonrong/tap/agentpulse
```

若以 Homebrew 管理，請執行 `brew upgrade --cask chengboonrong/tap/agentpulse` 進行更新。
若先前從舊版 tap 安裝，請繼續使用 `brew upgrade --cask chengboonrong/agentpulse/agentpulse` 升級。

### Shell

```sh
curl -fsSLo install-agentpulse.sh https://raw.githubusercontent.com/chengboonrong/agentpulse/main/scripts/install.sh &&
  sh install-agentpulse.sh
```

此指令碼會驗證發行版本並安裝到 `/Applications`。若只想為目前使用者帳號安裝，請改執行
`sh install-agentpulse.sh "$HOME/Applications"`。若所選目錄中已存在 AgentPulse，安裝程式會停止。透過 Shell 安裝的版本請使用應用程式內建的更新功能升級。

## 從原始碼建置

請安裝 [穩定版 Rust](https://rustup.rs/)、[Xcode 26 或以上版本](https://developer.apple.com/xcode/) 與 XcodeGen，選取完整的 Xcode 安裝路徑並完成首次啟動設定。若缺少 [Metal 工具鏈](https://developer.apple.com/documentation/Xcode/downloading-and-installing-additional-xcode-components)，請於 Xcode 設定的 Components 頁面安裝。

```sh
brew install xcodegen
git clone https://github.com/chengboonrong/agentpulse.git
cd agentpulse
scripts/bundle.sh --local
open target/bundle/AgentPulse.app
```

上述命令會建置包含小工具與 Swift 橋接元件的應用程式套件，並以 ad hoc 簽章供你在本機使用。以憑證簽署的開發建置與公證發行版本請參閱 [macos/README.md](macos/README.md)。

首次建置會從 Zed 儲存庫的固定提交擷取 GPUI，需要幾分鐘時間。

開發時也可直接執行 Rust 應用程式，不載入套件中的 Swift 元件。

```sh
cargo run --release -p agentpulse-app             # 應用程式視窗
cargo run --release -p agentpulse-app -- --dump    # 以 JSON 輸出單次快照
cargo run --release -p agentpulse-app -- --bench   # 量測收集器 20 秒內的開銷
cargo test --workspace
```

## 設定

| 設定項目 | 設定方式 |
|---|---|
| 資料目錄 | `AGENTPULSE_DATA_DIR`（預設 `~/Library/Application Support/AgentPulse`） |
| Claude Code 目錄 | `CLAUDE_CONFIG_DIR`（預設 `~/.claude`） |
| Codex 目錄 | `CODEX_HOME`（預設 `~/.codex`） |
| OpenCode 資料庫 | `XDG_DATA_HOME`（預設 `~/.local/share`）下的 `opencode/opencode.db` |
| Grok CLI 目錄 | `GROK_HOME`（預設 `~/.grok`） |
| Qwen Code 目錄 | `QWEN_RUNTIME_DIR`（預設 `~/.qwen`） |
| Gemini CLI 目錄 | `GEMINI_CLI_HOME` 下的 `.gemini`（預設 `~/.gemini`） |
| 價格表 | 資料目錄中有效的 `pricing.toml` 會取代整份[內建價格表](crates/agentpulse-cost/pricing.toml)。檔案無效時會使用內建費率，之後修正檔案也不會改變補算時已儲存的估算金額。編輯後，請結束並重新開啟 AgentPulse。 |
| 動畫開關 | `AGENTPULSE_ANIMATION=on` 或 `off` 可覆寫「播放動畫」設定。若要在選單列和觸控列播放動畫，還需開啟「讓選單列貓咪動起來」。macOS 開啟「減少動態效果」後，所有貓咪動畫都會停止。 |
| 動畫速度 | 在「設定」畫面中調整。`AGENTPULSE_ANIMATION_SPEED=1.5`（範圍 0.25 至 3）可覆寫 |
| 紀錄層級 | `AGENTPULSE_LOG=debug` |
| 貓咪毛色 | 在**外觀 → 代理貓咪**選擇代理程式、毛色與眼睛顏色。設定會儲存到 `settings.json` |

### Claude Code 方案用量上限

Claude Code 不會將每 5 小時與每週的方案用量寫入磁碟，僅在 Pro、Max 與 Ultra 方案中透過[狀態列命令](https://code.claude.com/docs/en/statusline)傳遞。AgentPulse 不會修改你的 Claude Code 設定。若要顯示這些上限，請自行在 Claude Code 的 `settings.json`（位於 `~/.claude`，除非設定了 `CLAUDE_CONFIG_DIR`）中設定 `statusLine`：

```json
"statusLine": {
  "type": "command",
  "command": "p=$(cat); case $p in *'\"rate_limits\"'*) f=\"${CLAUDE_CONFIG_DIR:-$HOME/.claude}/agentpulse-rate-limits.json\"; printf %s \"$p\" > \"$f.$$\" && mv \"$f.$$\" \"$f\";; esac; printf %s \"$p\" | { YOUR_STATUS_LINE; }"
}
```

將 `YOUR_STATUS_LINE` 替換為你目前的 `statusLine.command` 值，請照 `settings.json` 中的內容原樣貼上。若原本沒有設定，請刪除 `; printf %s \"$p\" | { YOUR_STATUS_LINE; }`。此命令會把 Claude Code 的狀態列資料儲存到 `agentpulse-rate-limits.json`，再原封不動傳給下一個命令。AgentPulse 絕不會將該檔案傳送到你的 Mac 之外。檔案內容是模型、工作目錄、費用等工作階段中繼資料。其中可能包含工作階段標題，即你設定的名稱，或由 Claude Code 產生的標題，例如對你第一則提示詞的簡短摘要。AgentPulse 僅使用其中的 `rate_limits`。讀數的新舊程度取決於 Claude Code 上一次更新狀態列的時間。若要停用，請還原原本的 `statusLine`、刪除該檔案並重新開啟 AgentPulse。

## 文件

- [docs/repository-audit.md](docs/repository-audit.md)：從相關專案與 GPUI 汲取的經驗。
- [docs/architecture.md](docs/architecture.md)：各 crate、資料流與架構決策。
- [docs/telemetry-spec.md](docs/telemetry-spec.md)：讀取哪些資料、各項數字如何推導及其可靠度。
- [docs/roadmap.md](docs/roadmap.md)：目前狀態與下一步計畫。

## 授權條款

依你選擇，本專案採用 [Apache License, Version 2.0](LICENSE-APACHE) 或 [MIT license](LICENSE-MIT) 授權。
