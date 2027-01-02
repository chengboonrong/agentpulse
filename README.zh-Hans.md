<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/icon-dark.png">
    <img src="assets/logo/icon-light.png" width="128" height="128" alt="AgentPulse 图标，一只从底边探出头的像素猫">
  </picture>
</p>

# AgentPulse

[English](README.md) · 简体中文 · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [Bahasa Melayu](README.ms.md) · [AgentPulse 中文官网](https://agentpulse.snitco.com/zh/)

AgentPulse 是一款原生 macOS 应用，让你一眼看出 Mac 上的 AI 编程助手正在做什么。
每个会话都有一只像素猫，动作随助手的工作状态变化。你还可以查看 Token 用量、预估费用、运行时长以及 CPU 和内存占用。

<p align="center">
  <a href="https://agentpulse.snitco.com/video/agentpulse-zh.mp4">
    <img src="site/video/agentpulse-zh.png" width="640" alt="三只像素猫分别表示会话正在工作、等你回应或处于空闲状态"><br>
    <strong>▶ 观看 AgentPulse 中文演示（24 秒）</strong>
  </a>
</p>

当前的早期版本支持 **Claude Code**、**Codex CLI**、**OpenCode**、**Grok CLI**、
**Qwen Code** 和 **Gemini CLI**。应用有五个主要页面，分别是概览、会话（可查看单个会话的详情）、用量、清理和外观。
你也可以通过菜单栏里的猫咪、程序坞上方的 8 位像素风桌面条和桌面小组件查看动态。
已实现和计划中的功能见[开发路线图](docs/roadmap.md)。

![深色模式下的概览](docs/screenshots/dark/overview.png)

## 截图

以下 Mac 窗口由应用的截图模式生成，使用 Claude Code 和 Codex 的示例会话。小组件也使用示例数据。

### 应用窗口

| 浅色模式下的概览 | 会话 |
|---|---|
| ![浅色模式下的概览](docs/screenshots/light/overview.png) | ![会话列表](docs/screenshots/dark/sessions.png) |
| **最小窗口尺寸为 880 × 560。** 窗口变窄时会减少列数，无需横向滚动。 | **没有助手运行时**，概览显示空状态。 |
| ![最小窗口尺寸下的概览](docs/screenshots/light/overview-min.png) | ![没有会话时的概览](docs/screenshots/light/overview-empty.png) |
| **用量。** 查看每日预估费用、缓存效率和今天的会话时间线。 | **会话详情。** 查看每次请求的上下文大小和累计预估费用。 |
| ![用量](docs/screenshots/light/usage.png) | ![会话详情](docs/screenshots/light/session-detail.png) |
| **外观。** 选择冲刺角色、毛色和眼睛颜色。 | |
| ![外观设置](docs/screenshots/dark/cats.png) | |

### 菜单栏

菜单栏显示活跃助手的数量，旁边的猫咪会随整体工作状态改变姿势。默认情况下，状态不变时猫咪保持静止，升级后也是如此。启用**设置 → 动画 → 让菜单栏猫咪动起来**后，猫咪会按已保存的速度跑步和冲刺。蓄力和急停只在开启动画时出现。下图将菜单栏图标放大了 8 倍，分别展示浅色和深色背景下的效果。

| 睡觉 | 坐着 | 四处张望 | 跑步 | 蓄力 | 冲刺 | 急停 |
|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| ![睡觉](docs/screenshots/menubar/sleeping.png) | ![坐着](docs/screenshots/menubar/sitting.png) | ![四处张望](docs/screenshots/menubar/lookingaround.png) | ![跑步](docs/screenshots/menubar/running.png) | ![蓄力](docs/screenshots/menubar/windup.png) | ![冲刺](docs/screenshots/menubar/sprinting.png) | ![急停](docs/screenshots/menubar/skid.png) |
| 没有助手运行 | 空闲 | 等你回应 | 工作中 | 即将冲刺 | 大量输出 | 刚刚停下 |

### 桌面条

开启桌面条后，程序坞上方会出现一排像素风书桌。每个运行中的助手都有一只猫咪。
工作时它会打字，大量输出时会冲刺，等你回应时头顶会出现“!”，空闲时则会睡觉。

桌面条有精简版（高 76 pt）和完整版（高 176 pt，带砖墙和服务器机架）。右侧面板显示今天的用量。
将指针移到猫咪上或点按它，就能查看项目、模型、Token 用量和预估费用。

![精简版桌面条，已展开一只猫咪的会话信息](docs/screenshots/strip/slim.png)
![完整版桌面条，已展开一只猫咪的会话信息](docs/screenshots/strip/full.png)

### 桌面小组件

<p>
  <img src="docs/screenshots/widgets/data-small-light.png" alt="浅色小号小组件" height="170">
  <img src="docs/screenshots/widgets/data-small-dark.png" alt="深色小号小组件" height="170">
  <img src="docs/screenshots/widgets/data-small-accented.png" alt="着色样式的小号小组件" height="170">
</p>
<p>
  <img src="docs/screenshots/widgets/data-medium-light.png" alt="浅色中号小组件" height="170">
  <img src="docs/screenshots/widgets/data-medium-dark.png" alt="深色中号小组件" height="170">
</p>
<p>
  <img src="docs/screenshots/widgets/stale-medium-light.png" alt="数据已过期的中号小组件" height="170">
  <img src="docs/screenshots/widgets/not-running-medium-light.png" alt="AgentPulse 未运行时的中号小组件" height="170">
</p>

前两行展示小号和中号小组件的浅色、深色及着色样式。最后一行分别展示数据已过期（75 分钟没有新数据）和应用未运行时的状态。

### 猫咪动画

下方动画按实际帧间隔循环播放，背景一半浅色、一半深色。只有在大量输出时，猫咪才会冲刺。冲刺前会蓄力，结束时会急停。

在**外观 → 冲刺角色**中，可以预览猫、狗、兔子、自行车和摩托车。每种替代角色都有三种预设配色。
冲刺时，Mac、已配对的手机和 Apple Watch 都会播放所选角色的动画，小组件则显示静止画面。
详见 [Apple Watch 设置说明](ios/README.md#apple-watch)。

| 跑步 | 蓄力 | 冲刺 | 急停 |
|:-:|:-:|:-:|:-:|
| <img src="assets/cats/anim-running.png" alt="循环跑步" width="128"> | <img src="assets/cats/anim-windup.png" alt="蓄力" width="128"> | <img src="assets/cats/anim-sprinting.png" alt="冲刺" width="128"> | <img src="assets/cats/anim-skid.png" alt="急停" width="128"> |

## 功能

- **发现会话。** 自动识别 Claude Code、Codex、OpenCode、Grok CLI、Qwen Code 和 Gemini CLI 的会话，包括子智能体。
  AgentPulse 持续跟踪会话记录的新增内容，OpenCode 的记录则从其 SQLite 数据库读取。列表中的每一行都标明对应的助手。
- **统计 Token。** 每次 API 响应只计一次，即使 Claude Code 为同一次响应写入多条记录。
  对于 Codex 的 rollout 文件，AgentPulse 只保留元数据，丢弃消息、工具调用和推理内容。
- **估算费用。** 根据可编辑的价格表计算费用，并明确标注为预估值。
- **测量资源占用。** 根据进程 ID（PID）和启动时间找到每个运行中会话对应的进程，再测量整棵进程树的 CPU 占用和常驻内存。
  对于 Codex，AgentPulse 会查找保持该会话 rollout 文件打开的进程。如果多个会话共用一个 Codex 进程，各会话的资源占用会显示为不可用，不会平摊。
- **显示会话状态。** 根据助手自身的记录显示工作中、等待回应、空闲、已完成或失败。Codex 运行期间只报告工作中和空闲两种状态。
- **保存历史记录。** 历史数据存放在本机的 SQLite 数据库中。
- **查看用量。** 按助手查看近 30 天的每日预估费用、缓存效率和缓存节省的费用，还能查看今天的会话时间线和各助手的套餐额度。
  显示 Claude Code 的额度需要先[配置状态栏命令](#claude-code-套餐额度)。点按会话可查看每次请求的上下文大小和累计预估费用。
  没有记录的日期会在图表中留空，不会记为零。
- **自定义猫咪。** 在**外观 → 代理猫咪**中为每个助手选择毛色和眼睛颜色。共有 47 种毛色（虎斑、三花、重点色、银河等）和 7 种眼睛颜色。
  小组件也会使用你选定的外观。
- **用动作表示状态。** 每个运行中的助手都有一只猫咪。猫咪空闲时坐着，等你回应时四处张望，工作时跑步，大量输出时则会像动画片里那样迈着飞快的步子冲刺，身后带着速度线和扬起的灰尘。
- **在桌面上查看进度。** 从菜单栏或**设置 → 桌面条**选择关闭、精简或完整模式。桌面条可以置于窗口上方或后方，
  在每个桌面空间中都会显示，并随程序坞移动或隐藏。点按空白的天空区域，仍能操作下方的窗口。
- **在后台运行。** 菜单栏里的猫咪反映整体工作状态，旁边显示活跃助手的数量。打开菜单可查看今天的用量。
  关闭窗口（⌘W）后，应用仍会在后台采集数据并与已配对的手机同步。可从菜单栏或程序坞重新打开窗口。退出应用（⌘Q）会停止采集和同步。
- **使用桌面小组件。** 提供小号和中号两种尺寸，详见 [macOS 说明](macos/README.md)。
  小组件里的猫咪会沿用对应助手的毛色。例如，默认设置下，跟踪 Codex 的小组件显示的是深色猫咪。

### 本地数据与更新

除非你选择配对手机（见下文），AgentPulse 会将其数据保留在这台 Mac 上。它从不存储、展示或发送提示词、回复或文件正文。
读取日志时，可能会将整行载入内存，AgentPulse 只保留所需的元数据，其余内容随即丢弃。
除手机功能的请求（见下文）外，应用主动发起的网络请求仅用于检查更新。它通过 HTTPS 向 GitHub 发送
`GET https://api.github.com/repos/chengboonrong/agentpulse/releases?per_page=10`，
请求头包括 `User-Agent: AgentPulse/<version>`、`Accept: application/vnd.github+json`、
`Accept-Language: en`，以及 macOS 自动添加的标准 `Accept-Encoding`。
请求不含 Cookie、标识符或任何与你或助手有关的数据。和其他网络连接一样，GitHub 可以看到你的 IP 地址。

GitHub 返回 AgentPulse 的公开版本列表。应用从中读取每个版本的版本号、日期、更新说明和发布页链接。
默认每两小时检查一次。你可以在设置中关闭“自动检查更新”，无论是否开启，都可点按“立即检查”。
发现新版本时，应用内会显示提示。如果系统允许发送通知，macOS 还会显示一次通知。

只有点按提示或设置中的“安装更新”，或选择菜单中的“有可用更新”，才会启动 [Sparkle](https://sparkle-project.org) 安装程序。
Sparkle 会先向 GitHub 请求 `https://github.com/chengboonrong/agentpulse/releases/latest/download/appcast.xml`，
等你在安装窗口中确认后，再下载该版本的 `AgentPulse-<version>.zip`。GitHub 会将这两个请求都重定向到 `release-assets.githubusercontent.com`。
请求头包括 `User-Agent: AgentPulse/<version>`、`Accept-Language: en`、`Accept` 和标准的 `Accept-Encoding`，
不发送 Cookie 或系统概况信息。预发布版本不通过 Sparkle 安装，点按按钮会打开对应的 GitHub 发布页。
Sparkle 只在签名验证通过后安装更新，否则保留当前版本。

AgentPulse 无法测量的指标会显示为不可用，不会显示为零。

### 手机配对

侧边栏中的“手机”功能由你选择是否启用，详见[移动端说明](docs/mobile.md)。在你开始配对手机之前，这项功能不会发起网络请求。
配对被移除或取消，或者配对码过期后，Mac 会请求中继服务删除该配对。如果未成功，应用会在运行期间重试，重启后也会继续，直到中继服务确认已删除，或不再接受该配对的令牌。
默认通过 AgentPulse 中继服务 `relay.snitco.com` 配对，你也可以设置自己的中继地址。

配对后，手机会收到小组件使用的元数据，包括当前会话及其项目文件夹名、今天的 Token 用量和预估费用、输出速率和猫咪信息。
手机还会收到助手上报的各个套餐用量统计周期的用量和重置时间。这些数据会针对该手机进行端到端加密。AgentPulse 从不发送完整路径、提示词或代码。

中继服务存储上述密文，并转发手机发回的加密回复，无法读取任何一方的内容。
默认开启的“直连”还会在同一网络内将数据直接发送到手机。有手机与 Mac 配对时，Mac 会通过 Bonjour 广播 `_agentpulse._tcp` 服务，
并使用配对密钥加密连接。

## 安装

AgentPulse 需要搭载 Apple 芯片的 Mac，并运行 macOS 14 或更高版本。
任选下列一种方式安装已通过 Apple 公证的版本，然后从“应用程序”打开 AgentPulse。

### 从 0.0.19 或更早版本升级之前

首次启动此版本时，AgentPulse 会将本地数据库升级到架构版本 7，保留历史记录和已记录的费用。
**升级不可逆。AgentPulse 0.0.19 及更早版本无法打开升级后的数据库。**

首次打开时（包括运行 `--dump` 或 `--bench`），AgentPulse 会在升级旧数据库前，在 `agentpulse.db` 旁保存一份仅自己可访问、可单独恢复的备份。
例如，`agentpulse-schema-6-<id>.db` 中的 6 是升级前的架构版本。请额外预留约一个数据库大小的空间，并留出临时文件所需的空间。
所有完成的备份都会保留，直到你手动删除。升级中断后可能会多出一份备份。若备份失败，请按提示解决问题并重新打开 AgentPulse。全新安装不会生成备份。
任何能向该文件夹写入数据的人都能更改历史记录和备份，因此使用私人文件夹更安全。

如果共享或同步文件夹，升级或恢复前，请在**每台 Mac** 上退出所有 AgentPulse 实例，等同步完成。SQLite 锁不能协调不同的同步副本。若文件夹或数据库是符号链接，以下操作均应使用目标数据库的实际位置、文件名及配套文件。例如，如果最终目标文件名为 `history`，请把下文中的 `agentpulse.db` 换成 `history`，包括恢复时的文件名和 `history-wal` 等配套文件名。请先检查每个链接旁是否有文件冲突，不要使用硬链接。

如果数据库缺失或为空，但恢复文件仍在，请保留所有文件。退出所有 AgentPulse 实例，将原数据库和与其匹配的配套文件一起恢复，然后再打开应用。无法确认文件是否匹配时，请勿混用。

在 exFAT 和 FAT32 上，AgentPulse 无法保证安全保存私人备份且不覆盖已有文件。退出所有实例后，将整个数据文件夹（包括实际数据库及其配套文件）复制到本机私人的 APFS 文件夹。核对副本，指定 AgentPulse 使用新位置后再打开。请保留原件。

1. 更新前，从菜单栏选择 **退出 AgentPulse**。仅关闭窗口时，应用仍会在后台运行。也请停止所有从命令行启动的 AgentPulse 进程。
2. 在“访达”中选择 **前往 → 前往文件夹**，输入 `~/Library/Application Support/AgentPulse`。如果设置了 `AGENTPULSE_DATA_DIR`，请打开该目录。
3. **手动备份（可选）。** 在数据目录之外新建一个仅自己可访问的文件夹。将 `agentpulse.db` 和所有现存的配套文件（`agentpulse.db-wal`、`agentpulse.db-shm`、`agentpulse.db-journal`）一起复制进去。更新前，逐一核对备份文件的名称和大小是否与原件一致。

回退时，请退出所有 AgentPulse 进程，保持应用关闭。将升级后的 `agentpulse.db` 和上述全部配套文件一起移到**另一个文件夹**中。
使用自动备份时，只需将选定的备份复制到数据目录，并把副本改名为 `agentpulse.db`，保留原备份。使用手动备份时，请按原文件名复制回整套文件。
请勿混用不同备份中的文件。重新安装并打开升级前使用的版本。备份之后的活动记录可能会丢失。

如果备份来自 0.0.19，请从 [AgentPulse 0.0.19 发布页](https://github.com/chengboonrong/agentpulse/releases/tag/v0.0.19) 下载 DMG 或 ZIP。安装脚本和 Homebrew Cask 均不支持选择旧版本。

**若操作中断**，退出所有实例并等同步完成。在访达中按 **Command-Shift-.** 显示隐藏项目。确认历史记录仍在后，只清理旁边遗留的临时文件夹 `.agentpulse-<id>.tmp`（含其中的 `copy.db` 及其配套文件）。早期预览版可能留下同名临时文件及后缀为 `-journal`、`-wal` 或 `-shm` 的配套文件。ID 为 24 位十六进制数。请勿删除正在使用的数据库、配套文件或已完成的 `agentpulse-schema-…` 备份。不确定时请保留文件。

### 补算缺失的费用

启动时，AgentPulse 会尝试补算缺失的费用，保留已记录的金额，包括零。较早的 Claude Code 和 Codex 响应需要在之前跟踪的会话日志中找到匹配记录。
数据库锁可能导致补算停止，已保存的数据不会丢失。本次运行期间不会自动重试。锁解除后，请退出并重新打开 AgentPulse。
AgentPulse 可能会跳过无法访问的子文件夹而不显示提示。请先恢复文件夹的访问权限，再重新打开应用。详见[已知限制](docs/telemetry-spec.md#known-pricing-and-recovery-limits)。

数据目录中的自定义 `pricing.toml` 会替换整张内置价格表。首次启动前，请检查文件内容。文件有效时，缺少的费率不会自动补齐。
文件无效时，AgentPulse 会报错并使用内置费率。之后修正文件也不会改变补算时已保存的估算金额。

0.0.19 的价格表缺少 Claude Opus 5.6、Claude Sonnet 5.6、GPT-6.2 Sol、GPT-6.2 Astra 和 GPT-6.3 Astra。
请从[内置价格表](crates/agentpulse-cost/pricing.toml)复制每个缺失模型的完整 `[[model]]` 条目，包括其 `[model.long_context]` 部分（如有）。
对于已有的 GPT 模型，请在模型条目及其长上下文部分（如有）分别添加对应的 `cache_write_30m` 费率。缺少适用费率时，含缓存写入的 Codex 响应仍无法计价。保存后，请退出并重新打开 AgentPulse。

### Homebrew

```sh
brew install --cask chengboonrong/tap/agentpulse
```

通过 Homebrew 安装后，运行 `brew upgrade --cask chengboonrong/tap/agentpulse` 即可升级。
如果最初是从旧的 tap 安装的，请继续使用 `brew upgrade --cask chengboonrong/agentpulse/agentpulse` 升级。

### Shell

```sh
curl -fsSLo install-agentpulse.sh https://raw.githubusercontent.com/chengboonrong/agentpulse/main/scripts/install.sh &&
  sh install-agentpulse.sh
```

脚本会验证发布版本并将应用安装到 `/Applications`。如果只想为当前账户安装，请将上面的第二条命令改为
`sh install-agentpulse.sh "$HOME/Applications"`。
如果目标目录中已有 AgentPulse，安装程序会停止。通过 Shell 安装后，请使用应用内的更新命令升级。

## 从源码构建

安装 [Rust 稳定版](https://rustup.rs/)、[Xcode 26 或更高版本](https://developer.apple.com/xcode/) 和 XcodeGen。
选择完整安装的 Xcode 作为开发工具，并完成首次启动设置。如果缺少 [Metal 工具链](https://developer.apple.com/documentation/Xcode/downloading-and-installing-additional-xcode-components)，
请在 Xcode 设置的 Components 页面安装。

```sh
brew install xcodegen
git clone https://github.com/chengboonrong/agentpulse.git
cd agentpulse
scripts/bundle.sh --local
open target/bundle/AgentPulse.app
```

以上命令会构建包含小组件和 Swift 桥接组件的应用包，并使用临时签名（ad hoc）供你在本机运行。
如需用证书签名的开发版本或经过公证的发布版本，请参阅 [macOS 构建说明](macos/README.md)。

首次构建会从 Zed 仓库的指定提交拉取 GPUI，整个过程需要几分钟。

开发时也可以直接运行 Rust 应用，此时不加载应用包中的 Swift 组件。

```sh
cargo run --release -p agentpulse-app             # 打开应用窗口
cargo run --release -p agentpulse-app -- --dump    # 将一次快照输出为 JSON
cargo run --release -p agentpulse-app -- --bench   # 测量采集器在 20 秒内的开销
cargo test --workspace
```

## 配置

| 设置项 | 配置方式 |
|---|---|
| 数据目录 | `AGENTPULSE_DATA_DIR`，默认为 `~/Library/Application Support/AgentPulse` |
| Claude Code 目录 | `CLAUDE_CONFIG_DIR`，默认为 `~/.claude` |
| Codex 目录 | `CODEX_HOME`，默认为 `~/.codex` |
| OpenCode 数据库 | `XDG_DATA_HOME`（默认为 `~/.local/share`）下的 `opencode/opencode.db` |
| Grok CLI 目录 | `GROK_HOME`，默认为 `~/.grok` |
| Qwen Code 目录 | `QWEN_RUNTIME_DIR`，默认为 `~/.qwen` |
| Gemini CLI 目录 | `GEMINI_CLI_HOME` 下的 `.gemini`，默认路径为 `~/.gemini` |
| 价格表 | 数据目录中有效的 `pricing.toml` 会替换整张[内置价格表](crates/agentpulse-cost/pricing.toml)。文件无效时会使用内置费率，之后修正文件也不会改变补算时已保存的估算金额。编辑后，请退出并重新打开 AgentPulse。 |
| 动画开关 | `AGENTPULSE_ANIMATION=on` 或 `off` 可覆盖“播放动画”设置。要在菜单栏和触控栏播放动画，还需开启“让菜单栏猫咪动起来”。macOS 开启“减少动态效果”后，所有猫咪动画都会停止。 |
| 动画速度 | 在“设置”中调整。可用 `AGENTPULSE_ANIMATION_SPEED=1.5` 覆盖应用设置，取值范围为 0.25 至 3 |
| 日志级别 | `AGENTPULSE_LOG=debug` |
| 猫咪外观 | 在**外观 → 代理猫咪**中选择助手、毛色和眼睛颜色。选择会保存到 `settings.json` |

### Claude Code 套餐额度

Claude Code 不会将每 5 小时和每周的套餐用量写入磁盘。只有 Pro、Max 和 Ultra 套餐会提供这些数据，
且仅通过[状态栏命令](https://code.claude.com/docs/en/statusline)传递。

AgentPulse 不会修改你的 Claude Code 设置。要显示这些额度，请手动在 Claude Code 的 `settings.json` 中配置 `statusLine`。
该文件默认位于 `~/.claude` 目录。如果设置了 `CLAUDE_CONFIG_DIR`，则使用该变量指定的目录。

```json
"statusLine": {
  "type": "command",
  "command": "p=$(cat); case $p in *'\"rate_limits\"'*) f=\"${CLAUDE_CONFIG_DIR:-$HOME/.claude}/agentpulse-rate-limits.json\"; printf %s \"$p\" > \"$f.$$\" && mv \"$f.$$\" \"$f\";; esac; printf %s \"$p\" | { YOUR_STATUS_LINE; }"
}
```

将 `YOUR_STATUS_LINE` 替换为你当前的 `statusLine.command` 值，请按 `settings.json` 中的写法原样粘贴。
如果原先没有配置状态栏命令，请删除 `; printf %s \"$p\" | { YOUR_STATUS_LINE; }`。

这条命令会把 Claude Code 的状态栏数据保存到 `agentpulse-rate-limits.json`，然后将数据原样传给已有的状态栏命令。
AgentPulse 绝不会将该文件发送到你的 Mac 之外。文件内容是模型、工作目录、费用等会话元数据。
其中可能包含会话标题，即你设置的名称，或由 Claude Code 生成的标题，例如对你第一条提示词的简短概括。AgentPulse 只使用其中的 `rate_limits` 字段。
显示的用量以 Claude Code 最近一次更新状态栏时的数据为准。

如需停用，请恢复原来的 `statusLine` 配置，删除 `agentpulse-rate-limits.json`，然后重新打开 AgentPulse。

## 文档

- [仓库调研](docs/repository-audit.md)记录了从相关项目和 GPUI 中得到的经验。
- [架构](docs/architecture.md)介绍各个 Rust crate、数据流和设计决策。
- [数据采集规范](docs/telemetry-spec.md)说明应用读取哪些数据、各项指标的计算方式及可信程度。
- [开发路线图](docs/roadmap.md)列出当前进展和下一步计划。

## 许可证

你可以选择按照 [Apache 许可证 2.0 版](LICENSE-APACHE) 或 [MIT 许可证](LICENSE-MIT) 的条款使用本项目。
