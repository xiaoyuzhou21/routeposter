**🌐 语言 / Language：简体中文 · [English](README.en.md)**

# routeposter

> 🧭 **统一入口**：这个小工具现在收在 [guardvet 守验](https://github.com/xiaoyuzhou21/guardvet) 一个入口里（`guardvet make poster <文件.gpx>`）
> （一个二进制 + 一个 MCP 服务器 + 一个路由 Skill，全部工具清单与安装方法都在里面）。
> 本仓保留、照常可用，维护降频为周巡检，修 bug 和真实反馈照样欢迎。
> 主线在 [pipefit](https://github.com/xiaoyuzhou21/pipefit)，主推 [unpackvet](https://github.com/xiaoyuzhou21/unpackvet)。

**把 GPX 轨迹变成可分享的竖屏海报** —— 一个零依赖的 Rust 命令行工具，将 GPX 路线渲染为 1080×1920 竖屏动画 SVG 海报、静态 SVG 与 JSON 摘要，并提供 MCP 与 SKILL 支持，方便 AI agent 调用。

```bash
routeposter run.gpx --lang zh --json
# 写出 run.poster.svg（动画版）与 run.poster-static.svg（静态版）
```

![夜色主题路线海报示例](docs/poster-night.svg)


**不想用命令行？** 有[桌面 App](https://github.com/xiaoyuzhou21/routeposter/releases/tag/app-v0.1.4)：把 GPX 拖进来生成海报并预览（macOS 双架构 .dmg / Windows setup.exe / Linux .deb 与 AppImage，未签名，首次打开方式见 Release 说明）。下面的 tar.gz/zip 是命令行版，给终端和 AI agent 用。

## 它能做什么

- **竖屏动画海报**：把你的路线渲染到 1080×1920（9:16）画布上，输出动画 SVG——为手机屏幕与竖屏信息流而设。
- **同时给出静态 SVG**：每次运行还会写出一份静态版（输入 `run.gpx` 时为 `run.poster-static.svg`），供不支持 SVG 动画的平台使用，或在你只想要一张静图时使用。
- **默认隐私裁切**：渲染前会裁掉轨迹开头 500 米与结尾 500 米，海报不会正好从你家门口开始或结束。这能降低暴露风险，但不保证匿名——分享前请先检查海报，路线形状本身仍可能被认出来。
- **三种主题**：`night`（深海军蓝）、`paper`（浅色纸面）与 `dawn`（李子色晨光）。
- **公制/英制显示**：`--units imperial` 时海报打印英里、分钟/英里配速与英尺（距离标记与比例尺一并切换）；JSON 摘要里的统计始终是公制。
- **JSON 摘要**：加上 `--json` 后，会输出本次运行的机器可读摘要，方便脚本和 agent 解析。
- **为 agent 而备**：内置 MCP 支持并附带 `SKILL.md`，AI agent 可以把生成海报当作一次工具调用，而不是盲目拼命令行。
- **零依赖单二进制**：单个 Rust 二进制文件，无需运行时、无需下载地图瓦片、无需联网。

## 安装

从 [Releases](https://github.com/xiaoyuzhou21/routeposter/releases) 页面下载预编译二进制（当前版本：**v0.1.4**）。v0.1.4 的发布资产如下：

| 平台 | 资产文件 |
| --- | --- |
| Linux（x86_64） | `routeposter-v0.1.4-linux-x86_64.tar.gz` |
| Linux（arm64） | `routeposter-v0.1.4-linux-arm64.tar.gz` |
| macOS（Apple Silicon，arm64） | `routeposter-v0.1.4-macos-arm64.tar.gz` |
| macOS（Intel，x86_64） | `routeposter-v0.1.4-macos-x86_64.tar.gz` |
| Windows（x86_64） | `routeposter-v0.1.4-windows-x86_64.zip` |
| 离线演示页 | `routeposter-demo.html` |
| 校验和 | `SHA256SUMS.txt` |

每个压缩包内含一个同名文件夹（例如 `routeposter-v0.1.4-linux-x86_64/`），里面是 `routeposter` 二进制（Windows 为 `routeposter.exe`）及 LICENSE 与两份 README。Linux/macOS 上：

```bash
tar -xzf routeposter-v0.1.4-linux-x86_64.tar.gz
cd routeposter-v0.1.4-linux-x86_64
chmod +x ./routeposter
./routeposter --version
```

（压缩包与文件夹名换成你平台的那份。）Windows 上解压 `routeposter-v0.1.4-windows-x86_64.zip`，运行解压文件夹内的 `routeposter.exe`。下载后可在资产所在目录用 `sha256sum -c SHA256SUMS.txt`（macOS：`shasum -a 256 -c SHA256SUMS.txt`）校验。`routeposter-demo.html` 是单文件的离线演示页，用浏览器打开即可，无需安装。

也可以用 Rust 工具链从源码构建：

```bash
git clone https://github.com/xiaoyuzhou21/routeposter.git
cd routeposter
cargo build --release
```

有 Rust 工具链也可以从 [crates.io](https://crates.io/crates/routeposter) 装：`cargo install routeposter`。

二进制体积：**534,944 字节**（Linux x86_64 release，strip 后实测）——零依赖、无网络。

## 用法

```bash
# 从 GPX 文件生成动画 + 静态海报，并输出 JSON 摘要
routeposter run.gpx --json

# 使用浅色的 paper 主题（代替深色的 night 主题）
routeposter run.gpx --theme paper

# 显式指定深色主题
routeposter run.gpx --theme night --json

# 李子色晨光 dawn 主题
routeposter run.gpx --theme dawn

# 英制海报单位（mi、分钟/mi 配速、ft）
routeposter run.gpx --units imperial
```

默认情况下，`routeposter run.gpx` 会按输入文件名写出两个文件：`run.poster.svg`（1080×1920 动画海报）与 `run.poster-static.svg`（静态版）。渲染前会为隐私裁掉轨迹开头与结尾各 500 米。加上 `--json` 可把本次运行的机器可读摘要输出到 stdout（代替文字摘要）。

| 选项 | 含义 | 默认值 |
| --- | --- | --- |
| `<file.gpx>` | 输入的 GPX 轨迹文件（位置参数） | 必填 |
| `-o, --output <path>` | 动画版海报 SVG 的输出路径 | 输入路径后缀替换为 `.poster.svg`（如 `run.gpx` → `run.poster.svg`） |
| `--static <path>` | 静态版海报 SVG 的输出路径 | 输入路径后缀替换为 `.poster-static.svg`（如 `run.gpx` → `run.poster-static.svg`） |
| `--title <text>` | 海报标题 | 轨迹／元数据名称，否则用文件名 |
| `--theme <name>` | 海报主题：`night`、`paper` 或 `dawn` | `night` |
| `--units <name>` | 海报显示单位：`metric`（km、分钟/km、m）或 `imperial`（mi、分钟/mi、ft）；摘要统计始终公制 | `metric` |
| `--trim-m <metres>` | 隐私裁切米数，开头与结尾**各**裁这么多 | `500` |
| `--duration <secs>` | 动画循环时长（秒，范围 1–120） | `12` |
| `--json` | 把 JSON 摘要输出到 stdout（不输出其他内容） | 关闭 |
| `--lang <zh\|en>` | 界面与海报标签语言（任意位置，含 `--help` 旁） | 跟随 locale（`LC_ALL` > `LC_MESSAGES` > `LANG`，含 `zh` 用中文） |
| `themes` | 子命令：列出可用主题（`night`、`paper`、`dawn`）并退出 | — |
| `mcp` | 子命令：通过 stdio 提供 MCP 服务（见下文 [MCP](#mcp)） | — |
| `-h, --help` | 输出帮助并退出 | — |
| `-V, --version` | 输出版本号并退出 | — |

你所用构建的确切选项列表，以 `routeposter --help` 为准。

## 主题

| 主题 | 氛围 |
| --- | --- |
| `night` | 深色背景、发光的路线——为夜跑与深色信息流而设 |
| `paper` | 浅色纸面背景、深色墨迹——为偏印刷感、极简的分享而设 |
| `dawn` | 李子色晨光背景、珊瑚色路线、金色点缀——为清晨出发的跑步而设 |

## 隐私裁切

路线通常从家、公司或固定的集合点出发并回到那里。routeposter 默认在绘制前裁掉轨迹开头 500 米与结尾 500 米，让分享出去的海报不精确定位这些地点。请把这当作一道安全余量，而不是承诺：形状独特的环线、少见的登山口，或剩余路线的整体形状，仍可能暴露你去过哪里。发布前务必先看一遍成品海报。

## MCP

routeposter 可以作为 MCP（Model Context Protocol）服务器使用，把海报生成暴露为一个工具，供支持 MCP 的 agent 与编辑器直接调用。用 `routeposter mcp` 启动（stdio JSON-RPC），工具名为 `route_poster`。它返回所生成内容的 JSON 摘要，agent 生成海报后立刻知道动画版与静态版 SVG 落在哪里。

`route_poster` 的完整输入如下（仅 `input_path` 必填；未知字段会被拒绝）：

| 字段 | 类型 | 含义 | 默认值 |
| --- | --- | --- | --- |
| `input_path` | string | 输入 `.gpx` 文件的路径 | 必填 |
| `output_path` | string | 动画版海报 `.svg` 的输出路径 | 输入路径后缀替换为 `.poster.svg` |
| `static_path` | string | 静态版海报 `.svg` 的输出路径 | 输入路径后缀替换为 `.poster-static.svg` |
| `title` | string | 海报标题 | 轨迹／元数据名称，否则用文件名 |
| `trim_m` | number | 隐私裁切米数，开头与结尾各裁这么多（范围 0–100000） | `500` |
| `duration_s` | number | 动画循环时长（秒，范围 1–120） | `12` |
| `theme` | string | 海报主题：`night`、`paper` 或 `dawn` | `night` |
| `units` | string | 海报显示单位：`metric` 或 `imperial` | `metric` |

## SKILL

仓库附带 [`SKILL.md`](SKILL.md)，说明 AI agent 应如何使用 routeposter：何时该用它、确切的命令形式、主题选择、隐私裁切的默认行为，以及如何读取 JSON 摘要来验收结果。把你的 agent 框架指向该 skill 文件，或将其复制到 agent 的 skills 目录即可。

## 它不做什么

诚实边界，先说在前面：

- **无底图。** 海报把你的路线画在风格化背景上——底下没有街道地图、卫星影像或地图瓦片层，也不会下载任何东西。
- **无 MP4、无 GIF。** 动画输出是动画 SVG，外加一份静态 SVG；没有视频或 GIF 导出。动画能否播放取决于你分享到的查看器或平台，这也是静态版总是同时写出的原因。
- **只支持 GPX。** 输入是 GPX 轨迹文件；其他格式（FIT、TCX、KML 等）不会被读取——请先导出或转换为 GPX。
- **装饰等高线，非真实地形。** 海报上任何类似等高线的线条都只是营造质感与氛围的装饰，不是实测地形，不得用于导航或地形判断。
- **海拔精度不保证。** 海拔数字与剖面来自你的 GPX 文件本身的记录；GPS／气压海拔本身有噪声，routeposter 也不会用真实地形模型去校正它。海拔数字请当作近似值看待。

## 小型 Rust 工具组合的一员

routeposter 是一个小型、单用途、对 agent 友好的 Rust 工具家族成员：

- [pipefit](https://github.com/xiaoyuzhou21/pipefit) —— 为 CLI 的 agent 友好度打分
- [enclofit](https://github.com/xiaoyuzhou21/enclofit) —— 参数化外壳 STL 生成
- [unpackvet](https://github.com/xiaoyuzhou21/unpackvet) —— 解压前检查压缩包
- [sendvet](https://github.com/xiaoyuzhou21/sendvet) —— 发送前检查 Office 文档泄漏风险
- [allowvet](https://github.com/xiaoyuzhou21/allowvet) —— 跨 Claude/Codex/Cursor 审计 agent 放行规则
- [dioramafit](https://github.com/xiaoyuzhou21/dioramafit) —— 种子生成微缩岛屿景观，输出 GLB + PNG

## 许可证

MIT。见 [LICENSE](LICENSE)。版本历史见 [CHANGELOG.md](CHANGELOG.md)。

## MCP Registry

- MCP Registry name: `mcp-name: io.github.xiaoyuzhou21/routeposter`
- 作为 MCP 服务器运行 / Run as an MCP server (stdio): `routeposter mcp`
