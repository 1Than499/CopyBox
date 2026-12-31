<div align="center">

# CopyBox 🐧 Linux 原生版（X11 & Wayland）· v5.2.5

**纯 Rust 原生打造的 Linux 桌面剪贴板管理器、常用短语工作台与效率抽屉 — 零外部桌面 `.so` 依赖（`glibc >= 2.31`），默认 100% 本地离线。**  
*A blazingly fast, offline-first clipboard manager, reusable snippets workbench & productivity drawer for Linux (X11 & Wayland) — built in pure Rust + `tiny-skia` + `cosmic-text` + `x11rb` + `wayland-client`, zero external desktop `.so` dependencies.*

[![Rust](https://img.shields.io/badge/Rust-tiny--skia%20%2B%20cosmic--text-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Zero Desktop Deps](https://img.shields.io/badge/Deps-Zero%20Desktop%20.so%20%7C%20glibc%20%3E%3D%202.31-10B981)](#)
[![Display](https://img.shields.io/badge/Display-X11%20%7C%20Wayland-FCC624?logo=linux&logoColor=black)](#-linux-原生适配亮点x11--wayland)
[![Linux CI](https://img.shields.io/badge/Linux%20CI-v5.2.5%20Verified-success?logo=githubactions&logoColor=white)](https://github.com/1Than499/CopyBox/actions/workflows/linux-ci.yml)
[![Windows Main](https://img.shields.io/badge/Windows%20Main-main%20(v5.2.5)-0078D4?logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/tree/main)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Offline First](https://img.shields.io/badge/Privacy-100%25%20Local%20Data-success.svg)](#)

[ **✨ v5.2.5 亮点** ](#-v525-linux-原生适配与更新亮点) | [ **📸 实机渲染** ](#-linux-原生实机渲染效果) | [ **📊 功能对比** ](#-linux-版与-windows-版功能对比) | [ **📥 下载与安装** ](#-下载与安装) | [ **⌨️ CLI 与快捷键** ](#️-命令行参数环境变量与桌面快捷键) | [ **🛠️ 本地编译** ](#️-六包架构与本地编译) | [ **🇺🇸 English** ](#-english)

</div>

---

> **分支说明**：本分支（`feat/linux-support`）专注于 CopyBox 的纯 Rust **Linux 原生适配**，现已与 Windows 主线同步升级至 **`v5.2.5`**。Windows 正式版源码与发布请前往 [`main` 分支](https://github.com/1Than499/CopyBox/tree/main)。

## ✨ v5.2.5 Linux 原生适配与更新亮点

1. **⚡ 全面同步 `v5.2.5` 核心体验**：
   - **自定义主 / 备用字体**：支持预设与自由输入本机任意已安装字体（如 `DejaVu Sans`、`Noto Sans CJK SC`），带输入防抖与一键恢复系统默认；
   - **全新统一 6 标签页设置与 `?` 智能悬浮提示**：重构为「通用 / 外观 / 隐私 / 规则 / 存储 / 关于」6 个清晰分页，所有复杂配置旁内置 `?` 悬停说明且自动向上/下翻转防遮挡；
   - **WebDAV 全面开放同步（`curl` 驱动，默认关闭）**：开放全部剪贴板历史、图片与压缩富文本同步，支持端到端 `AES-256-GCM` 与极简 `PROPFIND` 批量索引，凭据经 `stdin` 传递绝不出现在命令行；
   - **应用内在线更新 & 局域网扫码直传**：支持检测 GitHub Releases 新版本与便携包更新，开放图片/文件单次隔离 `QuickShareServer` 扫码直传手机；
   - **0%～100% 全范围透明度与侧边栏收回时长自定义**：支持完整 `0% (不透明)` 到 `100% (全透明)` 平滑调节与 `0..=2000 ms` 移出自动收回时长滑块，并加入「粘贴后自动移至列表顶部」开关与新增全局快捷键。
2. **🎨 零外部桌面 `.so` 依赖，纯 Rust 自绘渲染引擎**：
   - 基于 **`tiny-skia` + `cosmic-text` + `x11rb` + `wayland-client` + `ksni`** 纯 Rust 实现，不依赖 GTK / Qt / Electron / WebKit；
   - `ldd` 检查仅链接基础 `libc`、`libm`、`libpthread`、`libdl`（`glibc >= 2.31`），兼容 Ubuntu 20.04+ / Debian 11+ / Arch / Fedora 等主流发行版。
3. **🖥️ X11 与 Wayland 双协议深度适配**：
   - **X11**：原生 `XFixes` 后台剪贴板监听、`XTest` 自动粘贴、`XDND` 跨应用拖入拖出、`XInput2` 全局快捷键与双击 `VV` / 鼠标快唤 / 短语快输、逐像素透明圆角、侧边栏贴边悬停唤出与合成器背景模糊。
   - **Wayland**：在 KDE / Hyprland / Sway / Niri 等 `wlroots` 合成器上支持 `wlr-layer-shell` 贴边停靠与悬浮 HUD、`wlr-data-control` 后台监听与 `zwp_text_input_v3` 输入法；加入 `input` 组启用 `evdev` 可解锁双击 `VV` / 鼠标快唤 / 短语快输；GNOME 下自动降级居中窗口模式并推荐绑定 `copybox --toggle`。
4. **🧩 可选增强组件可视化检测**：
   - 设置页内置「Linux 环境与可选增强组件」卡片，自动识别当前会话（X11 / Wayland）与发行版包管理器，提供 `zenity`、`pipewire`、`tesseract-ocr`、`wtype`/`ydotool`、`curl`（WebDAV 与在线更新）、`xdg-utils` 的状态检测与一键复制安装命令。

---

## 📸 Linux 原生实机渲染效果

以下截图均由真实编译的 Linux x86_64 **`v5.2.5`** 原生程序（`tiny-skia + cosmic-text` 自绘引擎）在 Wayland（Ubuntu）环境下直接离屏渲染输出：

<p align="center">
  <img src="assets/linux_centered_dark.png" alt="CopyBox Linux v5.2.5 居中宽屏深色主界面" width="66%" />
  <img src="assets/linux_minimal_dark.png" alt="CopyBox Linux v5.2.5 极简流式模式深色视图" width="27%" />
</p>
<p align="center">
  <em>上左：Linux v5.2.5 居中宽屏深色界面（代码高亮 + <code>v5.2.5</code> 欢迎卡片） &nbsp;|&nbsp; 上右：极简流式模式深色视图</em><br/>
  <em>Top Left: Linux v5.2.5 Centered Wide Dark UI &nbsp;|&nbsp; Top Right: Minimal Stream Mode (Dark)</em>
</p>

<p align="center">
  <img src="assets/linux_settings_tab1_font_dark.png" alt="CopyBox Linux v5.2.5 6 标签页设置：自定义主/备用字体、0%~100% 透明度与智能翻转 ? 悬浮提示" width="46%" />
  <img src="assets/linux_settings_tools_dark.png" alt="CopyBox Linux v5.2.5 设置页：Linux 环境检测与可选增强组件（含 WebDAV/更新 curl）" width="46%" />
</p>
<p align="center">
  <em>中左：全新 6 标签页设置（自定义主/备用字体 + 0%～100% 透明滑块 + 智能翻转 <code>?</code> 悬浮提示） &nbsp;|&nbsp; 中右：Linux 环境检测与可选增强组件（含 <code>curl</code> WebDAV/在线更新）</em><br/>
  <em>Middle Left: Unified 6-tab Settings (custom/fallback fonts, 0%–100% opacity &amp; help tooltip) &nbsp;|&nbsp; Middle Right: Linux Environment &amp; Optional Components (incl. <code>curl</code>)</em>
</p>

<p align="center">
  <img src="assets/linux_sidebar_light.png" alt="CopyBox Linux v5.2.5 侧边栏浅色视图" width="46%" />
  <img src="assets/linux_menu_context_dark.png" alt="CopyBox Linux v5.2.5 纯 Rust 自绘主题右键菜单" width="46%" />
</p>
<p align="center">
  <em>下左：侧边栏浅色主题视图 &nbsp;|&nbsp; 下右：纯 Rust 自绘主题右键菜单</em><br/>
  <em>Bottom Left: Sidebar Light theme &nbsp;|&nbsp; Bottom Right: Pure-Rust themed context menu</em>
</p>

---

## 📊 Linux 版与 Windows 版功能对比

| 功能域 | Windows 版（[`main`](https://github.com/1Than499/CopyBox/tree/main) · `v5.2.5`） | Linux · X11（`feat/linux-support` · `v5.2.5`） | Linux · Wayland（`feat/linux-support` · `v5.2.5`） |
| :--- | :--- | :--- | :--- |
| **渲染与零依赖基线** | 原生 Win32 + Direct2D / DirectWrite，单文件零依赖 | 纯 Rust `tiny-skia` + `cosmic-text` + `x11rb`，零外部桌面 `.so`（`glibc >= 2.31`） | 纯 Rust `tiny-skia` + `cosmic-text` + `wayland-client`，零外部桌面 `.so`（`glibc >= 2.31`） |
| **核心引擎与 v5.2.5 新特性** | 6 标签页设置 + `?` 提示、自定义/备用字体、WebDAV 全量/图片/富文本同步、应用内自动更新、图片/文件扫码直传、0%~100% 透明、侧边栏收回时长、粘贴后置顶、全局快捷键 | ✅ **已全面同步 `v5.2.5`**（WebDAV 与在线更新通过可选 `curl` 驱动） | ✅ **已全面同步 `v5.2.5`**（WebDAV 与在线更新通过可选 `curl` 驱动） |
| **后台剪贴板监听** | ✅ 原生 `WM_CLIPBOARDUPDATE`（文本/富文本/透明PNG/文件/色值） | ✅ 原生 `XFixes` 后台监听完整支持 | 🟡 KDE / Hyprland / Sway / Niri 等 `wlroots` 合成器通过 `wlr-data-control` 完整支持；GNOME 无该协议时受限 |
| **窗口形态与贴边停靠** | ✅ 侧边栏（左/右/顶三向 + 贴边悬停/收回自定义）、居中宽屏、跟随鼠标/光标、极简模式 | ✅ 侧边栏（左/右/顶 + 贴边悬停/收回自定义）、居中宽屏、跟随鼠标、极简模式、滑入动画与 HiDPI | 🟡 `wlroots` 合成器通过 `wlr-layer-shell` 支持贴边停靠与悬浮 HUD；GNOME 自动降级居中模式 |
| **独立子窗口** | ✅ 钉在屏幕、悬停预览、队列悬浮 HUD、主题右键菜单 | ✅ 独立 X11 子窗口与自绘主题菜单完整支持 | ✅ 独立 Wayland 子窗口（`wlr-layer-shell` 支持悬浮 HUD）与自绘主题菜单 |
| **全局快捷键与快唤 / 短语快输** | ✅ `Alt+V` / 免注册表 `Win+V` / 双击 `VV` / 鼠标快唤 / 全局 `;;` 展开 | ✅ `Alt+V` / `Super+V` 接管；经 **XInput2** 支持双击 `VV`、鼠标快唤与全局短语展开 | 🟡 推荐桌面绑定 `copybox --toggle`；用户加入 `input` 组启用 `evdev` 后支持双击 `VV`、鼠标快唤与全局短语展开 |
| **点击后自动粘贴至目标窗口** | ✅ 原生无焦点直贴（含 Excel / Win10 文件管理器保护） | ✅ 原生 XTest 自动粘贴回目标窗口 | 🟡 安装可选工具 `wtype` 或 `ydotool` 后支持自动粘贴；未安装时自动降级为写入剪贴板 |
| **拖放与内部排序** | ✅ COM OLE 跨应用拖放 + 卡片拖拽排序 | ✅ 原生 XDND 跨应用拖入/拖出 + 卡片拖拽排序 | ✅ Wayland 拖放协议 + 卡片拖拽排序 |
| **离线图片 OCR 识图** | ✅ 内置 `Windows.Media.Ocr`（开箱即用） | 🟡 调用系统可选 `tesseract`（零链接 C 库） | 🟡 同左（安装 `tesseract` + `chi_sim`/`eng` 即自动启用） |
| **输入法（IME）与背景模糊** | ✅ 原生 IMM32 跟随 + Win11 Mica / Acrylic | ✅ X11 输入 + KDE/KWin 等背景模糊属性 | ✅ `zwp_text_input_v3` 输入法 + 合成器背景模糊 |
| **托盘、快捷控制与自启** | ✅ Win32 托盘三态 + WASAPI 音量/亮度/媒体 + 任务计划自启 | ✅ `ksni` 托盘 + 快捷控制面板 + XDG Autostart | ✅ `ksni` 托盘 + 快捷控制面板 + XDG Autostart |

---

## 📥 下载与安装

<div align="center">

### 🐧 Linux 原生版下载（X11 & Wayland · `x86_64` · `v5.2.5`）
纯 Rust 编译（`glibc >= 2.31`），经 GitHub Actions `Linux CI` 全绿验证，托管于统一正式 [`v5.2.5` Release](https://github.com/1Than499/CopyBox/releases/tag/v5.2.5)：

[![Download Linux Portable](https://img.shields.io/badge/下载%20Linux%20便携包-CopyBox--v5.2.5--Linux--x86__64--Portable.tar.gz-E95420?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/CopyBox-v5.2.5-Linux-x86_64-Portable.tar.gz)  
[![Download Linux Deb](https://img.shields.io/badge/下载%20Debian%20%2F%20Ubuntu-copybox__5.2.5__amd64.deb-A81D33?style=for-the-badge&logo=debian&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/copybox_5.2.5_amd64.deb)  
[![Download Linux AppImage](https://img.shields.io/badge/下载%20通用%20AppImage-CopyBox--v5.2.5--Linux--x86__64.AppImage-0EA5E9?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/CopyBox-v5.2.5-Linux-x86_64.AppImage)

*(附：[Linux SHA-256 校验文件](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/SHA256SUMS-Linux.txt) · Windows 版下载请前往 [Release `v5.2.5`](https://github.com/1Than499/CopyBox/releases/tag/v5.2.5))*

</div>

### 各发行版快速安装

```bash
# 1. 绿色便携包（免 root）
tar -xzf CopyBox-v5.2.5-Linux-x86_64-Portable.tar.gz
cd CopyBox-v5.2.5-Linux-x86_64
./CopyBox                # 直接运行（如需数据随目录便携存储，先执行: touch portable.flag）
./install-user.sh        # 可选：安装到 ~/.local 应用菜单（卸载执行 ./uninstall-user.sh）

# 2. Debian / Ubuntu (.deb)
sudo apt install ./copybox_5.2.5_amd64.deb

# 3. 通用 AppImage
chmod +x CopyBox-v5.2.5-Linux-x86_64.AppImage
./CopyBox-v5.2.5-Linux-x86_64.AppImage

# 4. Arch Linux（使用仓库内 PKGBUILD 本地构建安装）
cd copybox-rs/packaging/linux
makepkg -si
```

---

## ⌨️ 命令行参数、环境变量与桌面快捷键

| 参数 / 环境变量 | 说明 |
| :--- | :--- |
| `--toggle` | 切换主窗口显示 / 隐藏（推荐绑定桌面全局快捷键） |
| `--show` / `--hide` | 显式显示或隐藏主窗口 |
| `--silent` | 静默启动到系统托盘 |
| `--data-dir <DIR>` | 指定自定义数据与配置目录 |
| `--self-test` | 运行离线渲染与控制器自检（无需显示服务器） |
| `--quit` | 通知已运行实例优雅退出 |
| `--version` | 查看当前版本号 |
| `COPYBOX_BACKEND=x11\|wayland` | 强制指定显示后端（默认自动检测） |
| `COPYBOX_SCALE=1.5` | 手动覆盖 HiDPI 缩放倍率 |

- **默认数据目录（遵循 XDG 规范）**：配置文件 `~/.config/copybox`，剪贴板数据库与图片缓存 `~/.local/share/copybox`；在可执行文件同目录创建空文件 `portable.flag` 可切换为绿色便携模式。
- **Wayland 桌面全局快捷键建议**：
  - **GNOME**：设置 → 键盘 → 查看及自定义快捷键 → 自定义快捷键，命令填入 `copybox --toggle`（例如绑定 `Alt+V`）。
  - **KDE Plasma**：系统设置 → 快捷键 → 添加命令 `copybox --toggle`。
  - **Hyprland**：`bind = ALT, V, exec, copybox --toggle`
  - **Sway**：`bindsym Mod1+v exec copybox --toggle`

---

## 🧩 可选增强组件（按需安装，零硬依赖）

CopyBox 主程序不强制依赖以下任何组件；可在软件内「设置 → 关于 / 搜索 `linux`」实时检测并一键复制对应发行版的安装命令：

| 组件 | 作用 | 示例（Debian / Ubuntu） |
| :--- | :--- | :--- |
| **中文字体** | 清晰的简体中文界面与卡片文字渲染 | `sudo apt install fonts-noto-cjk` |
| **`zenity`** | 导入/导出配置、全量 ZIP 备份与目录选择弹窗 | `sudo apt install zenity` |
| **`pipewire` / `pulseaudio`** | 播放复制成功、粘贴与交互提示音 | `sudo apt install pipewire-audio-client-libraries` |
| **`tesseract-ocr`** | 离线图片 OCR 文字识别与搜索（建议加装 `chi_sim` / `eng`） | `sudo apt install tesseract-ocr tesseract-ocr-chi-sim` |
| **`wtype` / `ydotool`** | Wayland 下选中卡片后自动模拟粘贴 | `sudo apt install wtype` |
| **`curl`** | WebDAV 加密跨设备同步、检测 GitHub 新版本与便携版在线更新 | `sudo apt install curl` |
| **`xdg-utils`** | 调用系统浏览器打开链接、文件管理器定位文件 | `sudo apt install xdg-utils` |
| **`input` 用户组（`evdev`）** | 在 Wayland 下启用双击 `VV`、鼠标快唤与全局 `;;` 展开 | `sudo usermod -aG input $USER`（重登生效，可 `gpasswd -d` 撤销） |

---

## 🛠️ 六包架构与本地编译

本分支采用跨平台六包 Cargo Workspace：
- `copybox-core`：跨平台核心引擎（SQLite、拼音检索、常用短语与宏、顺序队列、自动化规则、AES-256-GCM 备份、WebDAV 核心协议、QuickShare 直传、Ditto 导入、POSIX/Windows 路径兼容）
- `copybox-platform`：跨平台系统抽象 trait 与能力描述
- `copybox-linux`：Linux 后端实现（`x11rb`、`wayland-client`、`wlr-data-control`、`XInput2`/`evdev`、`ksni`、`curl` WebDAV/更新、可选组件与快捷控制）
- `copybox-win`：Windows 后端实现（仅在 `cfg(windows)` 编译）
- `copybox-ui`：Linux `tiny-skia + cosmic-text` 自绘渲染宿主页与 Windows Direct2D 宿主页
- `copybox-app`：统一单二进制入口

```bash
git clone -b feat/linux-support https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
./scripts/build-linux.sh
# 自动完成: 全仓单测 -> Release 构建 -> ldd 零外部桌面库校验 -> 离屏自测 -> 打包至 target/linux-dist/
# （如需跳过单测可使用 --skip-tests）
```

---

<br/>

# 🇺🇸 English

## CopyBox for Linux (X11 & Wayland) · v5.2.5

A blazingly fast, offline-first clipboard manager, reusable snippets workbench, and desktop drawer for Linux built in **pure Rust** (`tiny-skia` + `cosmic-text` + `x11rb` + `wayland-client` + `ksni`), with **zero external desktop `.so` dependencies** (`glibc >= 2.31`).

> **Branch note**: `feat/linux-support` hosts the native Linux port, now fully synced with Windows **`v5.2.5`**. For the Windows main line, see the [`main` branch](https://github.com/1Than499/CopyBox/tree/main).

### ✨ What's New in v5.2.5 (Linux)
- **Full Feature Parity with `v5.2.5`**: Custom primary & fallback fonts (with debounced input), unified 6-tab Settings panel with smart-flipping `?` help tooltips, `curl`-backed WebDAV encrypted sync (full history, images, compressed rich formats; credentials passed via `stdin`), in-app update checking, LAN QR direct sharing for images/files, `0%–100%` real background transparency, customizable Sidebar auto-retract delay (`0..=2000 ms`), move-to-top-after-paste option, and new global hotkeys.
- **Zero External Desktop Dependencies**: Links only `libc`, `libm`, `libpthread`, and `libdl` (`glibc >= 2.31`). No GTK, Qt, Electron, or WebKit required.
- **Dual X11 & Wayland Support**: `XFixes` / `XTest` / `XDND` / `XInput2` on X11; `wlr-layer-shell` / `wlr-data-control` / `zwp_text_input_v3` / optional `evdev` on Wayland (`wlroots`), with automatic Centered fallback on GNOME.

*(See the bilingual native Linux `v5.2.5` screenshot gallery and full Windows vs X11 vs Wayland parity table above.)*

### 📥 Downloads & Quick Start
- Portable `.tar.gz`: [CopyBox-v5.2.5-Linux-x86_64-Portable.tar.gz](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/CopyBox-v5.2.5-Linux-x86_64-Portable.tar.gz)
- Debian / Ubuntu `.deb`: [copybox_5.2.5_amd64.deb](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/copybox_5.2.5_amd64.deb)
- Universal `AppImage`: [CopyBox-v5.2.5-Linux-x86_64.AppImage](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/CopyBox-v5.2.5-Linux-x86_64.AppImage)
- Checksums: [SHA256SUMS-Linux.txt](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/SHA256SUMS-Linux.txt)
- Arch Linux: build with `makepkg -si` inside `copybox-rs/packaging/linux/`.

### ⌨️ CLI & Environment
- Flags: `--toggle`, `--show`, `--hide`, `--silent`, `--data-dir <DIR>`, `--self-test`, `--quit`, `--version`.
- Env vars: `COPYBOX_BACKEND=x11|wayland`, `COPYBOX_SCALE=1.5`.
- Storage: XDG defaults (`~/.config/copybox` & `~/.local/share/copybox`), or create an empty `portable.flag` beside the binary for portable mode.

### 🛠️ Build from Source
```bash
git clone -b feat/linux-support https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
./scripts/build-linux.sh
```

---

## 🤝 License

Open-sourced under the [MIT License](LICENSE).
