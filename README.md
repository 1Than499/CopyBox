<div align="center">

# CopyBox 📦 v5.2.4

**纯 Rust 原生打造的 Windows 10 / 11 (x64 & 32 位 x86) 极简剪贴板管理器、常用短语工作台与桌面效率抽屉 — 剪贴板数据默认 100% 本地离线，零依赖单文件。**  
*A blazingly fast, zero-dependency, offline-first clipboard manager, reusable snippets workbench & productivity drawer for Windows 10/11 (x64 & 32-bit x86) — built in pure Rust + Win32 / Direct2D 1.1 / DirectWrite.*

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32%20%2F%20Direct2D-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Single File](https://img.shields.io/badge/Single--File-4.8%20MB%20%7C%20~0.05%20MB%20Idle-10B981)](#)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011%20(x64%20%2F%20x86)-0078D4?logo=windows&logoColor=white)](https://microsoft.com/windows)
[![Linux](https://img.shields.io/badge/Linux-X11%20%7C%20Wayland%20(feat%2Flinux--support)-FCC624?logo=linux&logoColor=black)](#-linux-支持x11--wayland)
[![Release](https://img.shields.io/badge/Release-v5.2.4-success?logo=github&logoColor=white)](https://github.com/1Than499/CopyBox/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Offline First](https://img.shields.io/badge/Privacy-100%25%20Local%20Data-success.svg)](#)

[ **✨ v5.2.4 更新亮点** ](#-v524-更新亮点-whats-new-in-v524) | [ **🐧 Linux 适配** ](#-linux-支持x11--wayland) | [ **🇨🇳 简体中文** ](#-简体中文) | [ **🇺🇸 English** ](#-english)

</div>

---

## ✨ v5.2.4 更新亮点 (What's New in v5.2.4)

**CopyBox v5.2.4** 带来轻量加密跨设备同步、应用内一键原地自动更新、图片与文件一键扫码直传手机，以及全链路安全加固与性能优化；全仓 **194 项**自动化单测在 Windows **x64** 与 **32 位 x86** 双架构 0 warnings 100% 通过：

1. **☁️ 新增 WebDAV 轻量加密跨设备同步（#29，默认关闭）**：
   - 基于原生 **WinHTTP** 零第三方依赖实现 `PROPFIND` / `MKCOL` / `GET` / `PUT` + Basic Auth，兼容坚果云 / Nextcloud / 群晖 NAS / Alist（回环地址自动绕过代理，`PUT` 遇 404/409 自动逐级建目录重试）；
   - 默认零开销：未开启或未配置时 0 网络请求、0 定时器、0 后台线程、0 额外内存；
   - 双重安全加密：登录密码与可选端到端 `AES-256-GCM` 密码均经 Windows **DPAPI** 绑定当前账户加密存储，绝不明文落盘；导出备份自动清凭据，同步/导入保留本机路径与凭据，密码框掩码显示并禁复制/剪切；
   - 克制的同步作用域：支持按项勾选「常用片段」「自定义标签」「软件设置」「置顶/标签文本（默认关闭，≤256 KB，最多 500 条，支持标签分组过滤）」，严格排除本地文件、图片与阅后即焚条目，远端总上限 16 MB；支持「测试连接 / 仅上传 / 仅拉取 / 保存并同步 / 启动后自动同步一次」。
2. **🚀 新增应用内一键原地自动更新（保留 GitHub 手动下载）**：
   - 原生 WinHTTP 流式下载（强制 TLS 1.2/1.3 与手动白名单重定向校验，仅信任 GitHub 官方域名），内置纯 Rust **RFC 1951 Deflate** 解压器（**9-bit 哈夫曼 LUT 加速**）与 IEEE CRC-32 校验，防 ZIP 炸弹超限；
   - 多重安全验证：校验 SHA-256 摘要与 Windows PE 头及 x64/x86 架构匹配（32 位绝不误选裸 64 位单文件），下载前预检目录写入权限；
   - 两阶段原子换轨替换为 `.new` / `.old`（失败自动回滚保护原程序），拉起新版并后台清理 `.old` 残留；弹窗提供实时进度条与取消按钮，同时保留「GitHub 下载」手动入口。
3. **📱 图片与文件卡片一键扫码直传手机（单次隔离局域网分享）**：
   - 开放全类型卡片右键二维码入口：文本/链接/代码继续走 100% 离线二维码（无需 Wi-Fi），图片（含常用片段图片）与单/多文件卡片按需启动单次隔离 `QuickShareServer`（128-bit 随机 Token，关闭弹窗即销毁端口）；
   - 移动端高清预览与大文件流式传输：图片支持长按保存相册与复制 OCR 文字；文件采用 **64 KiB 恒定缓冲流式输出**，支持 HTTP `HEAD` / `Range`（`206 Partial Content`）断点续传、RFC 5987 中文文件名及点击「停止分享」实时截断在途传输。
4. **🛡️ 全方位安全加固、矮窗响应式布局与性能优化**：
   - 新增 `reconcile_qr_share_lifecycle()` 集中生命周期守卫，杜绝任何快捷键/弹窗切换路径泄漏临时端口；
   - 文件列表扫码分享增加 `MAX_QUICK_SHARE_FILES = 200` 与 `MAX_SCAN_LINES = 2000` 上限，避免超大文件卡片阻塞主线程；
   - `QuickShareServer` 与 `LanSyncServer` 统一补齐 `X-Content-Type-Options: nosniff` 与 `Referrer-Policy: no-referrer` 安全响应头，启用 HTML 预渲染缓存、`TCP_NODELAY` 与友好图片下载名；
   - 提取 `draw_qr_matrix()` 水平游程合并（RLE）二维码渲染减少 Direct2D `FillRectangle` 调用，并修复 `CardQrCode` 弹窗在 `960×220` 矮顶栏与 `240×380@140%` 极窄窗下的自适应零重叠排版。

---

## 🐧 Linux 支持（X11 & Wayland）

CopyBox Linux 适配已在 [`feat/linux-support`](https://github.com/1Than499/CopyBox/tree/feat/linux-support) 分支完成 Stage 0 ~ Stage 7（纯 Rust 六包架构：新增 `copybox-platform` 与 `copybox-linux`，基于 `tiny-skia` + `cosmic-text` + `x11rb` + `wayland-client` + `wlr-layer-shell` + `wlr-data-control` + `ksni`，零外部桌面 `.so` 依赖，`glibc >= 2.31`）。

### 📸 Linux 原生实机渲染效果

以下截图均由真实编译的 Linux x86_64 原生程序（`tiny-skia + cosmic-text` 自绘引擎）在 Wayland（Ubuntu）环境下直接渲染输出：

<p align="center">
  <img src="assets/linux_centered_dark.png" alt="CopyBox Linux 居中宽屏深色双列界面（代码高亮、#3B82F6 色块、链接、文件四态与 # 标签筛选）" width="66%" />
  <img src="assets/linux_minimal_dark.png" alt="CopyBox Linux 极简流式模式深色视图（左轨图标、清晰卡片分隔与文件四态 pill）" width="27%" />
</p>
<p align="center">
  <em>上左：Linux 居中宽屏深色双列界面（代码高亮 + 色值色块 + 链接 + 文件四态 + <code>#</code> 标签） &nbsp;|&nbsp; 上右：Linux 极简流式模式深色视图（清爽左轨 + 无框流式卡片）</em><br/>
  <em>Top Left: Linux Centered Wide Dark UI (syntax highlight, color swatch, link, file modes &amp; <code>#</code> tags) &nbsp;|&nbsp; Top Right: Linux Minimal Stream Mode (Dark)</em>
</p>

<p align="center">
  <img src="assets/linux_sidebar_light.png" alt="CopyBox Linux 侧边栏浅色视图（自定义标签、代码高亮与色值卡片）" width="31%" />
  <img src="assets/linux_settings_tools_dark.png" alt="CopyBox Linux 设置页：Linux 环境检测（Wayland / Ubuntu）与可选增强组件一键复制安装命令" width="31%" />
  <img src="assets/linux_menu_context_dark.png" alt="CopyBox Linux 纯 Rust 自绘主题右键菜单叠加在深色侧边栏上" width="31%" />
</p>
<p align="center">
  <em>下左：侧边栏浅色主题视图 &nbsp;|&nbsp; 下中：Linux 环境与可选增强组件管理页（自动识别 Wayland / Ubuntu，附一键复制安装命令） &nbsp;|&nbsp; 下右：纯 Rust 自绘主题右键菜单</em><br/>
  <em>Bottom Left: Sidebar Light theme &nbsp;|&nbsp; Bottom Center: Linux Environment &amp; Optional Components panel &nbsp;|&nbsp; Bottom Right: Pure-Rust themed context menu</em>
</p>

### 📊 Linux 版与 Windows 版功能对比

| 功能域 | Windows 版（`v5.2.4` · x64 / x86） | Linux · X11（`feat/linux-support`） | Linux · Wayland（`feat/linux-support`） |
| :--- | :--- | :--- | :--- |
| **渲染与零依赖基线** | 原生 Win32 + Direct2D / DirectWrite，单文件零依赖 | 纯 Rust `tiny-skia` + `cosmic-text` + `x11rb`，零外部桌面 `.so`（`glibc >= 2.31`） | 纯 Rust `tiny-skia` + `cosmic-text` + `wayland-client`，零外部桌面 `.so`（`glibc >= 2.31`） |
| **核心能力引擎（`copybox-core`）** | 拼音/结构化秒搜、常用短语与宏、顺序粘贴队列、自动规则、阅后即焚、AES-256-GCM 备份、Ditto 导入、局域网快传、7 大主题 | ✅ **100% 共享同一核心引擎**，功能一致 | ✅ **100% 共享同一核心引擎**，功能一致 |
| **后台剪贴板监听** | ✅ 原生 `WM_CLIPBOARDUPDATE`（文本/富文本/透明PNG/文件/色值） | ✅ 原生 `XFixes` 后台监听完整支持 | 🟡 KDE / Hyprland / Sway / Niri 等 `wlroots` 合成器通过 `wlr-data-control` 完整支持；GNOME 无该协议时受限 |
| **窗口形态与贴边停靠** | ✅ 侧边栏（左/右/顶三向 + 贴边悬停唤出）、居中宽屏、跟随鼠标/光标、极简模式 | ✅ 侧边栏（左/右/顶 + 贴边悬停）、居中宽屏、跟随鼠标、极简模式、滑入动画与 HiDPI | 🟡 `wlroots` 合成器通过 `wlr-layer-shell` 支持贴边停靠与悬浮 HUD；GNOME 自动降级居中模式（Wayland 协议限制任意定位鼠标浮窗） |
| **独立子窗口** | ✅ 钉在屏幕、悬停预览、队列悬浮 HUD、主题右键菜单 | ✅ 独立 X11 子窗口与自绘主题菜单完整支持 | ✅ 独立 Wayland 子窗口（`wlr-layer-shell` 支持悬浮 HUD）与自绘主题菜单 |
| **全局快捷键与快唤 / 短语快输** | ✅ `Alt+V` / 免注册表 `Win+V` / 双击 `VV` / 鼠标快唤 / 全局 `;;` 展开 | ✅ `Alt+V` / `Super+V` 接管；经 **XInput2** 完整支持双击 `VV`、鼠标快唤与全局短语展开 | 🟡 推荐桌面绑定 `copybox --toggle`；用户加入 `input` 组启用 `evdev` 后可支持双击 `VV`、鼠标快唤与全局短语展开 |
| **点击后自动粘贴至目标窗口** | ✅ 原生无焦点直贴（含 Excel / Win10 文件管理器保护） | ✅ 原生 XTest 自动粘贴回目标窗口 | 🟡 安装可选工具 `wtype` 或 `ydotool` 后支持自动粘贴；未安装时自动降级为写入剪贴板 |
| **拖放与内部排序** | ✅ COM OLE 跨应用拖放 + 卡片拖拽排序 | ✅ 原生 XDND 跨应用拖入/拖出 + 卡片拖拽排序 | ✅ Wayland 拖放协议 + 卡片拖拽排序 |
| **离线图片 OCR 识图** | ✅ 内置 `Windows.Media.Ocr`（开箱即用） | 🟡 调用系统可选 `tesseract`（零链接 C 库，设置内附发行版安装指引） | 🟡 同左（安装 `tesseract` + `chi_sim`/`eng` 即自动启用） |
| **输入法（IME）与背景模糊** | ✅ 原生 IMM32 跟随 + Win11 Mica / Acrylic | ✅ X11 输入 + KDE/KWin 等背景模糊属性 | ✅ `zwp_text_input_v3` 输入法 + 合成器背景模糊 |
| **托盘、快捷控制与自启** | ✅ Win32 托盘三态 + WASAPI 音量/亮度/媒体 + 任务计划自启 | ✅ `ksni` 托盘 + 快捷控制面板 + XDG Autostart | ✅ `ksni` 托盘 + 快捷控制面板 + XDG Autostart |
| **v5.2.4 新特性（WebDAV / 自动更新 / 扫码直传）** | ✅ 已完整落地并通过 x64 & x86 194 项测试 | ⏳ 当前处于 `main` v5.2.4，后续合入 `feat/linux-support` | ⏳ 同左 |

---

<p align="center">
  <img src="assets/v524_wide_dark.png" alt="CopyBox v5.2.4 居中宽屏深色主界面（自定义分类、右侧实机来源图标、富文本双态、透明圆角 PNG 预览与代码高亮）" width="66%" />
  <img src="assets/v524_minimal_dark.png" alt="CopyBox v5.2.4 极简流式模式深色视图（9 键清爽留白左轨、清晰卡片分隔与文件四态）" width="27%" />
</p>
<p align="center">
  <em>上左：v5.2.4 居中宽屏深色主界面（自定义分类 + 右侧实机来源图标 + 富文本双态 + 透明圆角 PNG 预览 + 代码高亮 + 文件四态） &nbsp;|&nbsp; 上右：极简模式深色视图（9 键清爽留白左轨 + 清晰卡片分隔）</em><br/>
  <em>Top Left: v5.2.4 Centered Wide Dark UI (custom categories, right app source icons, Rich/Plain pills, alpha PNG &amp; file modes) &nbsp;|&nbsp; Top Right: Refined 9-key Minimal Mode (Dark) with crisp card dividers</em>
</p>

<p align="center">
  <img src="assets/v524_webdav_sync_dark.png" alt="CopyBox v5.2.4 WebDAV 轻量加密同步弹窗（DPAPI + 可选 AES-256-GCM 端到端加密、作用域过滤与双向同步状态）" width="66%" />
  <img src="assets/v524_qr_lan_share_dark.png" alt="CopyBox v5.2.4 图片与文件局域网扫码直传弹窗（128-bit 随机 Token、64 KiB 流式传输、RLE 高清二维码与停止分享按钮）" width="27%" />
</p>
<p align="center">
  <em>中左：WebDAV 轻量加密跨设备同步弹窗（DPAPI + 可选 AES-256-GCM + 精准作用域过滤 + 双向同步成功反馈） &nbsp;|&nbsp; 中右：文件 / 图片一键扫码直传手机弹窗（128-bit 随机 Token + RLE 高清二维码 + 即时停止分享）</em><br/>
  <em>Middle Left: WebDAV lightweight encrypted sync modal (DPAPI + optional AES-256-GCM &amp; scoped sync) &nbsp;|&nbsp; Middle Right: One-tap LAN QR file/image direct transfer modal (128-bit token &amp; RLE QR rendering)</em>
</p>

<p align="center">
  <img src="assets/v524_auto_update_dark.png" alt="CopyBox v5.2.4 应用内一键原地自动更新弹窗（实时下载进度条、取消下载与 GitHub 手动下载双入口并存）" width="48%" />
  <img src="assets/v524_settings_webdav_light.png" alt="CopyBox v5.2.4 居中浅色设置抽屉（v5.2.4 版本徽章、WebDAV 状态卡片与即时同步按钮）" width="48%" />
</p>
<p align="center">
  <em>下左：应用内一键原地自动更新弹窗（实时下载进度 + 取消下载 + 保留「GitHub 下载」手动入口） &nbsp;|&nbsp; 下右：居中浅色设置抽屉（<code>v5.2.4</code> 徽章 + WebDAV 配置与立即同步卡片）</em><br/>
  <em>Bottom Left: In-app atomic self-update modal with live progress &amp; GitHub manual fallback &nbsp;|&nbsp; Bottom Right: Centered Light Settings drawer (<code>v5.2.4</code> badge &amp; WebDAV quick sync card)</em>
</p>

<div align="center">

### 📥 绿色便携免安装版下载 (零依赖，双击即用)
无需安装 `.NET Runtime`、WebView2 或任何第三方运行库，单文件双击即用，数据默认随程序目录便携存储：

[![Download Portable x64 Zip](https://img.shields.io/badge/下载%2064位便携包-CopyBox--v5.2.4--x64--Portable.zip-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.4/CopyBox-v5.2.4-Windows-x64-Portable.zip)  
[![Download Portable x86 Zip](https://img.shields.io/badge/下载%2032位便携包-CopyBox--v5.2.4--x86--Portable.zip-6366F1?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.4/CopyBox-v5.2.4-Windows-x86-Portable.zip)  
[![Direct EXE](https://img.shields.io/badge/直接下载%2064位单文件-CopyBox.exe%20(v5.2.4%20%C2%B7%204.8MB)-10B981?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.4/CopyBox.exe)

### 🐧 Linux 原生版下载（X11 & Wayland · 零外部桌面 `.so` 依赖）
纯 Rust 编译（`glibc >= 2.31`），经 GitHub Actions `Linux CI` 全绿验证（源自 `feat/linux-support` 分支，包内版本 `v5.2.2`）：

[![Download Linux Portable](https://img.shields.io/badge/下载%20Linux%20便携包-CopyBox--v5.2.2--Linux--x86__64--Portable.tar.gz-E95420?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.3/CopyBox-v5.2.2-Linux-x86_64-Portable.tar.gz)  
[![Download Linux Deb](https://img.shields.io/badge/下载%20Debian%20%2F%20Ubuntu-copybox__5.2.2__amd64.deb-A81D33?style=for-the-badge&logo=debian&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.3/copybox_5.2.2_amd64.deb)  
[![Download Linux AppImage](https://img.shields.io/badge/下载%20通用%20AppImage-CopyBox--v5.2.2--Linux--x86__64.AppImage-0EA5E9?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.3/CopyBox-v5.2.2-Linux-x86_64.AppImage)

*(附：[Linux SHA-256 校验文件](https://github.com/1Than499/CopyBox/releases/download/v5.2.3/SHA256SUMS-Linux.txt) · Arch 用户可使用 [`feat/linux-support`](https://github.com/1Than499/CopyBox/tree/feat/linux-support) 分支的 `PKGBUILD`；全部历史版本见 [📦 GitHub Releases](https://github.com/1Than499/CopyBox/releases))*

</div>

---

# 🇨🇳 简体中文

## 🌟 为什么选择 CopyBox v5.2.4？

市面上许多剪贴板工具要么基于 Electron 动辄占用数百 MB 内存，要么强制绑定云账号同步导致 API Key、密码与工作文档面临外泄风险。**CopyBox v5.2.4** 坚持纯 Rust 原生开发，将极致性能、本地隐私守护、可选加密同步与高频效率融于一体：

- **极致轻量与零依赖**：单文件仅 **`4.8 MB`**，静默后台工作集仅 **`~0.05 MB`**（两段休眠自动回收渲染面与缓存），不依赖 WebView2 / .NET / VC++ 运行库，冷启动约 15–28 毫秒级响应。
- **默认 100% 纯本地离线**：零埋点遥测，WebDAV 同步与更新检测均按需启用；内置敏感信息自动识别遮罩（API Key / 密码 / 私钥 / 身份证 / 银行卡 / 手机号）、阅后即焚倒计时、DPAPI 本机凭据加密与 AES-256-GCM 加密备份。
- **三形态自由切换**：**侧边栏贴边抽屉**（支持左右贴边、贴边悬停延迟防误触、长度与对齐自定义）、**经典居中宽屏**（1/2/3 列自适应网格）、**跟随鼠标 / 光标浮窗**（精简/宽屏双样式，不抢占 Excel 筛选框与资源管理器重命名焦点）。
- **无缝跨工具迁移**：内置 `Ditto.db` 离线只读导入器，几秒即可将 Ditto 历史剪贴板、图片、置顶与分组完整迁入 CopyBox。

---

## ✨ 核心能力全景

| 能力域 | 核心亮点 |
| :--- | :--- |
| **📋 剪贴板中心** | 文本 / 代码（语法高亮）/ 图片（分辨率标签 + 离线 Windows OCR 识图搜索）/ 本地文件（文件·路径·共存·连贴四态）/ 色值（色块 + RGB + HSL）/ 链接；支持三档密度切换、全类型自定义命名、5 秒撤回删除（`Ctrl+Z`）、OLE 跨应用拖放直贴 |
| **⭐ 常用短语与快输** | 独立「常用」页签统一承载短语片段、动态宏模板（`{{date}}`/`{{clipboard}}`/`{{cursor}}`/`{{input:}}`/`{{uuid}}`）、多步连贴队列组与置顶收藏；全局 `;;alias + 空格` 无需开窗原地展开，编辑时自动检测触发词冲突 |
| **🔍 零依赖秒搜** | 内嵌 `20.5 KB` O(1) 简繁多音字拼音首字母索引，原生支持 `@应用`、`#标签`、`/正则/`、`@today`/`@7d`/`date:30d` 组合过滤，并同步检索图片 OCR 文本与卡片自定义备注 |
| **🤖 自动化与隐私** | 自动洗链接追踪参数、PDF 复制自动去断行、按来源应用自动打标、自定义进程/关键词/正则规则（支持编辑与独立开关）、密码管理器自动黑名单、全屏游戏/演示免打扰、敏感信息遮罩 + 阅后即焚 |
| **📑 顺序复制粘贴队列** | `Ctrl+Alt+C` 连续采集、`Ctrl+Alt+V`（可按住 `Ctrl+Alt` 连点 `V`）依次粘贴，配无焦点悬浮 HUD、自动 `Tab`/`Enter` 填表推进、纯文本去格式、循环模式与回退上一条 |
| **📌 全能钉在屏幕** | 文本/代码/链接/色值/图片/常用短语一键悬浮置顶（`S`），逐像素抗锯齿真圆角 + 8 方向自由缩放 + 滚轮调透明/字号 + 自绘主题右键菜单 + 多屏防出界 |
| **📱 互传、同步与更新** | 文本离线二维码、**图片/文件单次隔离局域网扫码直传**（Range 断点续传 + 中文文件名）、可选 **WebDAV 轻量加密同步**（DPAPI + AES-256-GCM）、**应用内一键原地自动更新**（保留 GitHub 下载）；AES-256-GCM 加密/明文备份、Ditto 数据库只读导入、SQLite `VACUUM` 压缩与旧图一键清理 |
| **🎨 7 大主题与材质** | 跟随系统 / 深色 / 明亮 / 极光 / 暮色 / 深海 / 自定义壁纸；支持 Windows 11 原生 Mica / Acrylic 与 `0%~85%` 真实背景透明度，前景文字始终 100% 清晰锐利 |

---

## ⌨️ 常用快捷键速查（全部支持在设置内自定义）

| 快捷键 | 作用说明 |
| :--- | :--- |
| `Alt + V` / `Win + V` | 全局呼出 / 隐藏 CopyBox（支持免改注册表双轨接管 `Win+V`） |
| `双击 V (VV) / Ctrl / Alt` | 可选双击快唤 / 隐藏（设置 → 通用开启，支持 3 档连击速度与 `VV` 选贴自动清前导 `v`） |
| `长按中键 / 双击中键 / 长按侧键` | 可选单手鼠标快唤 / 隐藏（设置 → 通用开启，自动放行短按与中键拖拽平移） |
| `屏幕贴边悬停` | 侧边栏收起后，鼠标在贴边边缘停留达设定时长（默认 100ms）自动滑出 |
| `1` ~ `9` / `Alt + 1~9` | 瞬间贴入第 1~9 条剪贴板记录 |
| `↑` / `↓` / `Enter` / `Shift+Enter` | 上下选择、`Enter` 贴入、`Shift+Enter` 纯文本贴入 |
| `S` | 将当前选中卡片钉在屏幕最前（支持除文件外的全部卡片） |
| `P` / `F2` / `E` | 置顶切换 / 打开多行编辑器或自定义命名备注 |
| `Del` / `Ctrl + Z` | 删除选中卡片；5 秒内按 `Ctrl+Z` 无损撤回 |
| `Ctrl + Alt + C` / `Ctrl + Alt + V` | 开启/结束顺序复制采集 / 依次粘贴队列下一条 |
| `;;别名 + 空格` | 全局任意输入框原地展开常用短语（前缀可在设置修改） |
| `Esc` | 依次清空搜索/多选 → 关闭弹窗 → 收起主窗口 |

---

## 🛠️ 技术栈与本地编译

- **语言与架构**：纯 [Rust](https://www.rust-lang.org/) 四包 Workspace（`copybox-core` / `copybox-win` / `copybox-ui` / `copybox-app`）
- **渲染与系统层**：原生 **Win32 + Direct2D 1.1 + DirectWrite + WIC + `UpdateLayeredWindow`**、COM OLE 拖放、IMM32 输入法跟随、`Windows.Media.Ocr` 离线识图、DWM Mica/Acrylic、Per-Monitor V2 HiDPI
- **本地存储**：`rusqlite (bundled)` 静态内嵌 SQLite 3（WAL 模式）与 `aes-gcm` 加密备份

```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
cargo test --workspace
cargo build -p copybox-app --release
```

编译产物位于 `copybox-rs/target/release/CopyBox.exe`（发布副本同步位于 `publish/CopyBox.exe`）。

### 🐧 Linux 本地编译

实机渲染效果与功能对比见上方 [Linux 支持（X11 & Wayland）](#-linux-支持x11--wayland)。

```bash
git clone -b feat/linux-support https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
./scripts/build-linux.sh
# 产出 .tar.gz / .deb / .AppImage 至 copybox-rs/target/linux-dist/（Arch 可用 packaging/linux/PKGBUILD）
```

### 📁 便携数据目录结构
```text
CopyBox/
├── CopyBox.exe           # 主程序（单文件 4.8 MB，零外部依赖）
├── settings.json         # 用户偏好、自动化规则与快捷键配置
├── clipboard.db          # SQLite 数据库（剪贴板历史、标签、常用短语，WAL 模式）
├── images/               # 图片缓存目录（<64位sha256>.png）
└── Wallpapers/           # 自定义背景壁纸缓存目录
```

---

<br/>

# 🇺🇸 English

## ✨ What's New in v5.2.4

1. **☁️ WebDAV Lightweight Encrypted Sync (#29, Off by Default)**: Zero-dependency native WinHTTP implementation (`PROPFIND` / `MKCOL` / `GET` / `PUT` + Basic Auth) compatible with Jianguoyun, Nextcloud, Synology NAS, and Alist. Zero network requests, timers, threads, or extra RAM when disabled. Credentials & optional `AES-256-GCM` E2E passphrase are encrypted at rest with Windows **DPAPI** and stripped from backup exports. Scoped to snippets, custom tags, settings, and optional pinned/tagged text (≤256 KB, 500 items max, 16 MB remote cap) — strictly excluding local files, images, and burn-after-reading items.
2. **🚀 In-App One-Click Atomic Self-Update (Keeps GitHub Manual Download)**: Streams official GitHub Releases assets via WinHTTP (TLS 1.2/1.3 + strict redirect host whitelist), extracts ZIPs with a pure-Rust **RFC 1951 Deflate** decoder (9-bit Huffman LUT) + IEEE CRC-32 + SHA-256 + PE architecture checks (never picks x64 builds on 32-bit x86), verifies writable install dir, swaps atomically via `.new`/`.old` with rollback safety, and keeps a side-by-side **GitHub Download** button.
3. **📱 One-Tap LAN QR Image & File Transfer**: Opens QR sharing for every card type. Text/links/code stay 100% offline; images (incl. image snippets) and single/multi-file cards launch an on-demand single-scope `QuickShareServer` (128-bit random token, destroyed immediately on close) with 64 KiB streaming, HTTP `HEAD`/`Range` (`206 Partial Content`), RFC 5987 CJK filenames, and instant abort on stop.
4. **🛡️ Security Hardening, Responsive QR Layout & Perf Optimizations**: Added a centralized `reconcile_qr_share_lifecycle()` port-leak guard, `MAX_QUICK_SHARE_FILES = 200` / `MAX_SCAN_LINES = 2000` main-thread protection, `X-Content-Type-Options: nosniff` + `Referrer-Policy: no-referrer` headers on both `QuickShareServer` and `LanSyncServer`, cached pre-rendered HTML + `TCP_NODELAY`, friendly image download names, RLE-merged Direct2D QR rendering (`draw_qr_matrix`), and zero-overlap `CardQrCode` layout down to `960×220` and `240×380@140%`. All **194** unit tests pass with 0 warnings on both **Windows x64** and **32-bit x86**.

---

## 🌟 Core Highlights

- **Ultra-Lightweight Native Rust**: `4.8 MB` standalone `.exe`, `~0.05 MB` idle working set (with 2-stage hibernation), zero runtime installs (no Electron, no WebView2, no `.NET`).
- **Offline-First & Privacy-Focused**: Zero telemetry; optional DPAPI + AES-256-GCM WebDAV sync & on-demand update checks; automatic sensitive data masking (`👁` to peek, pastes raw plaintext), password-manager blacklist, fullscreen gaming DND, and burn-after-reading timers.
- **3 Adaptive Window Modes**: Edge-docked **Sidebar Drawer** (left/right dock, edge hover dwell), **Centered Wide Grid**, and **Follow-Cursor / Text-Caret Popup** with Per-Monitor V2 HiDPI support.
- **Zero-Dependency Pinyin & Structured Search**: Instant CJK Pinyin initials + `@app`, `#tag`, `/regex/`, `@today`/`@7d`/`date:30d`, plus built-in offline `Windows.Media.Ocr` image text search.
- **Sequential Copy & Paste Queue**: Collect with `Ctrl+Alt+C`, paste step-by-step with `Ctrl+Alt+V` (or hold `Ctrl+Alt` and tap `V`) using a zero-focus floating HUD with auto `Tab`/`Enter` form fill and step-back undo.
- **7 Themes & True Transparency**: System Auto / Dark / Light / Aurora / Sunset / Ocean / Custom Wallpaper, Windows 11 native Mica/Acrylic backdrops, and smooth `0%–85%` real background opacity.

---

## 🚀 Build from Source (v5.2.4 Rust Native)

```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
cargo test --workspace
cargo build -p copybox-app --release
```

The zero-dependency executable is built to `copybox-rs/target/release/CopyBox.exe` (and staged at `publish/CopyBox.exe`).

### 🐧 Linux Support (X11 & Wayland) & Feature Parity vs Windows

Available on [`feat/linux-support`](https://github.com/1Than499/CopyBox/tree/feat/linux-support) (`tiny-skia` + `cosmic-text` + `x11rb` + `wayland-client` + `ksni`, zero external desktop `.so` deps, `glibc >= 2.31`). Builds `.tar.gz`, `.deb`, `AppImage`, and Arch `PKGBUILD` via `copybox-rs/scripts/build-linux.sh`. See the bilingual native Linux UI screenshot gallery in [Linux 原生实机渲染效果](#-linux-原生实机渲染效果).

| Capability | Windows (`v5.2.4` · x64 / x86) | Linux · X11 (`feat/linux-support`) | Linux · Wayland (`feat/linux-support`) |
| :--- | :--- | :--- | :--- |
| **Rendering & Baseline** | Native Win32 + Direct2D / DirectWrite | Pure Rust `tiny-skia` + `cosmic-text` (`glibc >= 2.31`) | Pure Rust `tiny-skia` + `cosmic-text` (`glibc >= 2.31`) |
| **Shared `copybox-core` Engine** | Full Pinyin/regex search, snippets & macros, queue, rules, burn, AES backup, Ditto import, LAN sync, 7 themes | ✅ 100% shared | ✅ 100% shared |
| **Background Clipboard** | ✅ `WM_CLIPBOARDUPDATE` | ✅ `XFixes` | 🟡 `wlr-data-control` on KDE / Hyprland / Sway / Niri; limited on GNOME |
| **Window Modes & Docking** | ✅ Sidebar (L/R/T + edge hover), Centered, Cursor, Minimal | ✅ Full parity incl. animations & HiDPI | 🟡 `wlr-layer-shell` dock/HUD on wlroots; GNOME falls back to Centered |
| **Subwindows** | ✅ Pin, Preview, Queue HUD, themed menus | ✅ Full X11 subwindows | ✅ Wayland subwindows (`wlr-layer-shell` HUD) |
| **Global Hotkeys / Wake / Expander** | ✅ `Alt+V`, `Win+V`, `VV`, Mouse Wake, `;;` | ✅ `Alt+V`, `Super+V` + XInput2 (`VV`, Mouse Wake, `;;`) | 🟡 `copybox --toggle` recommended; optional `evdev` (`input` group) unlocks hooks |
| **Auto-Paste** | ✅ Native focus-safe paste | ✅ Native XTest | 🟡 Optional `wtype` / `ydotool`; falls back to clipboard |
| **Drag & Drop / Reorder** | ✅ COM OLE + reorder | ✅ XDND in/out + reorder | ✅ Wayland DnD + reorder |
| **Offline OCR** | ✅ Built-in `Windows.Media.Ocr` | 🟡 Optional `tesseract` CLI | 🟡 Optional `tesseract` CLI |
| **IME & Backdrop Blur** | ✅ IMM32 + Mica / Acrylic | ✅ X11 input + KWin blur | ✅ `zwp_text_input_v3` + blur |
| **Tray, Quick Controls & Autostart** | ✅ Win32 tray + WASAPI + Task Scheduler | ✅ `ksni` + Quick Actions + XDG Autostart | ✅ `ksni` + Quick Actions + XDG Autostart |
| **v5.2.4 Updates (WebDAV / Auto-Update / QR Share)** | ✅ Shipped & verified (194/194 tests) | ⏳ Pending merge into `feat/linux-support` | ⏳ Pending merge |

---

## 🤝 License

Open-sourced under the [MIT License](LICENSE).
