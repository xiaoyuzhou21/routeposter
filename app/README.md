# routeposter 桌面 App（Tauri v2）

给不用命令行的人准备的 routeposter：把 GPX 文件拖进来，生成 1080×1920 竖屏动画 SVG 海报并预览。默认裁掉首尾各 500 米保护隐私，完全离线。

界面默认中文（右上角可切 English）。它没有自己实现业务逻辑：桌面版是壳，
输入交给打包在 App 里的 routeposter CLI（sidecar）执行，界面展示 CLI 的输出，
所以行为、退出码与 CLI 一致。本地运行、不联网、不上传、不收集数据。

## 下载哪个文件？

到 [App Release](https://github.com/xiaoyuzhou21/routeposter/releases/tag/app-v0.1.4) 下载：

| 你的电脑 | 下载文件 | 说明 |
| --- | --- | --- |
| macOS（Apple 芯片 M 系列） | `routeposter_0.1.4_aarch64.dmg` | 双击打开，把 App 拖进「应用程序」 |
| macOS（Intel 芯片） | `routeposter_0.1.4_x64.dmg` | 同上 |
| Windows | `routeposter_0.1.4_x64-setup.exe` | 双击安装（推荐）；`.msi` 是给企业批量部署的 |
| Linux（Debian/Ubuntu） | `routeposter_0.1.4_amd64.deb` | 双击或 `sudo apt install ./文件.deb` |
| Linux（其他发行版） | `routeposter_0.1.4_amd64.AppImage` | `chmod +x` 后双击运行，免安装 |

命令行版（tar.gz/zip）在仓库的普通 Release 里，那是给终端用户和 AI agent 的；
不想用命令行就下上面的 App。

## 未签名，首次打开会被拦（正常）

这个 App **没有买代码签名证书**（macOS 只做了 ad-hoc 签名、未公证；
Windows 没有 Authenticode 签名），所以第一次打开系统会拦一下：

- **macOS**：右键（或按住 Control 点）App 图标 →「打开」→ 弹窗里再点「打开」；
  还不行就去「系统设置 → 隐私与安全性」，底部点「仍要打开」。只需一次。
- **Windows**：SmartScreen 弹「Windows 已保护你的电脑」时，点「更多信息」→「仍要运行」。
- **Linux**：`.deb` 直接装；AppImage 先 `chmod +x 文件.AppImage`。

被拦不等于有毒，但请只从本仓库 Release 下载，并可用 `SHA256SUMS.txt` 核对。

## 自己构建

前置：Rust stable、Node（只为 Tauri CLI）、Linux 需 webkit2gtk 4.1 等系统包
（清单见 `.github/workflows/app.yml` 的 apt 步骤）。

```bash
cargo build --release   # 仓库根目录，先构建 CLI（成为 sidecar）
mkdir -p app/src-tauri/binaries
cp target/release/routeposter "app/src-tauri/binaries/routeposter-$(rustc -vV | sed -n 's/^host: //p')"
cd app && npm ci && npx tauri build
```

产物在 `app/src-tauri/target/release/bundle/`。CI（`.github/workflows/app.yml`，
手动触发）三平台构建并上传 artifacts，不建 Release。
