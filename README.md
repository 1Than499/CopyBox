<div align="center">

# CopyBox 📦 v5.2.5

**纯 Rust 原生打造的 Windows 10 / 11 (x64 & 32 位 x86) & Linux (X11 / Wayland) 极简剪贴板管理器、常用短语工作台与桌面效率抽屉 — 默认 100% 本地离线，零依赖单文件。**  
*A blazingly fast, zero-dependency, offline-first clipboard manager, reusable snippets workbench & productivity drawer for Windows 10/11 (x64 & 32-bit x86) and Linux (X11 & Wayland) — built in pure Rust.*

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32%20%2F%20Direct2D%20%7C%20tiny--skia-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Single File](https://img.shields.io/badge/Single--File-4.9%20MB%20%7C%20~0.04%20MB%20Idle-10B981)](#)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20(x64%20%2F%20x86)%20%7C%20Linux-0078D4?logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/tag/v5.2.5)
[![Linux CI](https://img.shields.io/badge/Linux%20CI-v5.2.5%20Passed-success?logo=githubactions&logoColor=white)](https://github.com/1Than499/CopyBox/actions/workflows/linux-ci.yml)
[![Release](https://img.shields.io/badge/Release-v5.2.5-success?logo=github&logoColor=white)](https://github.com/1Than499/CopyBox/releases/tag/v5.2.5)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Offline First](https://img.shields.io/badge/Privacy-100%25%20Local%20Data-success.svg)](#)

[ **✨ v5.2.5 更新亮点** ](#-v525-更新亮点-whats-new-in-v525) | [ **🐧 Linux 支持** ](#-linux-支持x11--wayland) | [ **📥 下载安装** ](#-绿色便携免安装版下载-零依赖双击即用) | [ **🇨🇳 简体中文** ](#-简体中文) | [ **🇺🇸 English** ](#-english)

</div>

---

## ✨ v5.2.5 更新亮点 (What's New in v5.2.5)

**CopyBox v5.2.5** 实现 **Windows（x64 / x86）** 与 **Linux 原生端（X11 / Wayland）** 双端同步升级！带来自定义主/备用字体、全新统一 6 标签页设置与 `?` 智能悬浮提示、WebDAV 全面开放历史/图片/压缩富文本同步、完整 `0%~100%` 背景透明、侧边栏移出自动收回时长自定义，以及全链路安全加固与性能优化；全仓 **202 项**自动化单测在 Windows **x64** 与 **32 位 x86** 双架构 0 warnings 100% 通过，`Linux CI` 全部检查全绿通过：

1. **🔤 自定义主字体与备用回退字体（输入防抖 + 高度缓存）**：
   - 设置 → 外观支持快捷预设与自由输入本机任意已安装字体名（主界面字体与符号 / Emoji / CJK 回退字体独立可配），支持一键恢复系统默认；
   - 输入防抖避免逐字重绘卡顿，新增 Direct2D `text_height_cache` 进一步提升滚动与排版流畅度（Release 实测千条侧边栏滚动 `7.99 ms/帧`）。
2. **🗂️ 全新统一 6 标签页设置面板与智能 `?` 悬浮提示**：
   - 重构为「通用 / 外观 / 隐私 / 规则 / 存储 / 关于」6 个清晰分页，支持顶部搜索框跨分页直达；
   - 关键配置项旁内置 `?` 悬浮说明气泡，根据上下空间自动智能翻转防遮挡，完整呈现中英双语说明。
3. **☁️ WebDAV 全面开放同步与性能升级（#46，默认关闭）**：
   - 开放**全部剪贴板历史、图片与 LZ4 压缩富文本**同步（新增「全选 / 取消全选」与独立图片同步开关），继续保持 DPAPI 凭据加密（Linux 通过 `stdin` 传递）、可选端到端 `AES-256-GCM` 与隐私安全边界；
   - 性能优化：单次同步全程复用单一 WinHTTP Keep-Alive 连接（`SyncNow` TLS 握手 3 次 → 1 次），双向复用单次极简 `<d:resourcetype/>` `PROPFIND Depth: 1` 远端索引消除逐图 `HEAD` 与缺失图片 `GET 404`；富文本打包与合库升级为批量零重压读写 + 单 SQLite 事务落盘。
4. **🪟 窗口透明度范围扩大至 `0%`（不透明）～ `100%`（全透明）**：
   - 重构透明曲线并取消高透明硬下限，支持完整 `0% (不透明)` 到 `100% (全透明)` 平滑调节，同时保持前景文字/图标 `100%` 清晰、画布 `alpha >= 1` 严防 Win32 鼠标点穿；
   - 同步强化全透明下模态弹窗、悬停预览窗与分段按钮选中态的可读性，滑块右侧读数动态测宽防截断。
5. **⚡ 侧边栏移出自动收回时长自定义**：
   - 与「贴边悬停唤出时长」完全对称，新增 `0..=2000 ms` 滑块（50 ms 步进，支持 `0 ms (即时)`）与「即时 / 150ms / 350ms / 800ms」快捷档位（默认由原固定 `350 ms` 调整为更轻快的 `150 ms`）；
   - 升级为高精度 `Instant` 计时并补齐拖拽缩放/移动窗口期间的防误收守卫，且全字段纳入配置备份/同步。
6. **📌 粘贴后自动移至列表顶部（#45）、新增全局快捷键（#44）与索引优化**：
   - 新增「粘贴后自动移至列表顶部」开关（已在同组首位时零冗余写库，并保持选中索引同步）；
   - 新增全局快捷键「切换粘贴格式（原格式/纯文本）」与「快速收藏最新一条到常用」（收藏后立即刷新内存缓存），补齐「暂停/恢复监听」Toast 提示；
   - 新增 `idx_items_created_id` 覆盖索引，将获取最新剪贴板记录优化为 O(1) 索引直取。

---

## 🐧 Linux 支持（X11 & Wayland）

CopyBox Linux 原生版位于 [`feat/linux-support`](https://github.com/1Than499/CopyBox/tree/feat/linux-support) 分支，现已与 Windows 主线**全面同步至 `v5.2.5`**（纯 Rust 六包架构：`copybox-platform` + `copybox-linux`，基于 `tiny-skia` + `cosmic-text` + `x11rb` + `wayland-client` + `wlr-layer-shell` + `wlr-data-control` + `ksni`，零外部桌面 `.so` 依赖，`glibc >= 2.31`）。

### 📸 Linux 原生实机渲染效果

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

### 📊 Linux 版与 Windows 版功能对比

| 功能域 | Windows 版（`v5.2.5` · x64 / x86） | Linux · X11（`feat/linux-support` · `v5.2.5`） | Linux · Wayland（`feat/linux-support` · `v5.2.5`） |
| :--- | :--- | :--- | :--- |
| **渲染与零依赖基线** | 原生 Win32 + Direct2D / DirectWrite，单文件零依赖 | 纯 Rust `tiny-skia` + `cosmic-text` + `x11rb`，零外部桌面 `.so`（`glibc >= 2.31`） | 纯 Rust `tiny-skia` + `cosmic-text` + `wayland-client`，零外部桌面 `.so`（`glibc >= 2.31`） |
| **v5.2.5 核心特性** | 6 标签页设置 + `?` 提示、自定义/备用字体、WebDAV 全量/图片/富文本同步、应用内自动更新、图片/文件扫码直传、0%~100% 透明、侧边栏收回时长、粘贴后置顶、全局快捷键 | ✅ **已全面同步 `v5.2.5`**（WebDAV 与在线更新通过可选 `curl` 驱动） | ✅ **已全面同步 `v5.2.5`**（WebDAV 与在线更新通过可选 `curl` 驱动） |
| **后台剪贴板监听** | ✅ 原生 `WM_CLIPBOARDUPDATE`（文本/富文本/透明PNG/文件/色值） | ✅ 原生 `XFixes` 后台监听完整支持 | 🟡 KDE / Hyprland / Sway / Niri 等 `wlroots` 合成器通过 `wlr-data-control` 完整支持；GNOME 无该协议时受限 |
| **窗口形态与贴边停靠** | ✅ 侧边栏（左/右/顶三向 + 贴边悬停/收回自定义）、居中宽屏、跟随鼠标/光标、极简模式 | ✅ 侧边栏（左/右/顶 + 贴边悬停/收回自定义）、居中宽屏、跟随鼠标、极简模式、滑入动画与 HiDPI | 🟡 `wlroots` 合成器通过 `wlr-layer-shell` 支持贴边停靠与悬浮 HUD；GNOME 自动降级居中模式 |
| **独立子窗口** | ✅ 钉在屏幕、悬停预览、队列悬浮 HUD、主题右键菜单 | ✅ 独立 X11 子窗口与自绘主题菜单完整支持 | ✅ 独立 Wayland 子窗口（`wlr-layer-shell` 支持悬浮 HUD）与自绘主题菜单 |
| **全局快捷键与快唤 / 短语快输** | ✅ `Alt+V` / 免注册表 `Win+V` / 双击 `VV` / 鼠标快唤 / 全局 `;;` 展开 | ✅ `Alt+V` / `Super+V` 接管；经 **XInput2** 完整支持双击 `VV`、鼠标快唤与全局短语展开 | 🟡 推荐桌面绑定 `copybox --toggle`；用户加入 `input` 组启用 `evdev` 后可支持双击 `VV`、鼠标快唤与全局短语展开 |
| **点击后自动粘贴至目标窗口** | ✅ 原生无焦点直贴（含 Excel / Win10 文件管理器保护） | ✅ 原生 XTest 自动粘贴回目标窗口 | 🟡 安装可选工具 `wtype` 或 `ydotool` 后支持自动粘贴；未安装时自动降级为写入剪贴板 |
| **拖放与内部排序** | ✅ COM OLE 跨应用拖放 + 卡片拖拽排序 | ✅ 原生 XDND 跨应用拖入/拖出 + 卡片拖拽排序 | ✅ Wayland 拖放协议 + 卡片拖拽排序 |
| **离线图片 OCR 识图** | ✅ 内置 `Windows.Media.Ocr`（开箱即用） | 🟡 调用系统可选 `tesseract`（零链接 C 库） | 🟡 同左（安装 `tesseract` + `chi_sim`/`eng` 即自动启用） |
| **输入法（IME）与背景模糊** | ✅ 原生 IMM32 跟随 + Win11 Mica / Acrylic | ✅ X11 输入 + KDE/KWin 等背景模糊属性 | ✅ `zwp_text_input_v3` 输入法 + 合成器背景模糊 |
| **托盘、快捷控制与自启** | ✅ Win32 托盘三态 + WASAPI 音量/亮度/媒体 + 任务计划自启 | ✅ `ksni` 托盘 + 快捷控制面板 + XDG Autostart | ✅ `ksni` 托盘 + 快捷控制面板 + XDG Autostart |

---

## 📸 Windows 原生实机渲染效果

<p align="center">
  <img src="assets/v525_wide_dark.png" alt="CopyBox v5.2.5 居中宽屏深色主界面（自定义分类、右侧实机来源图标、富文本双态、透明圆角 PNG 预览与代码高亮）" width="66%" />
  <img src="assets/v525_minimal_dark.png" alt="CopyBox v5.2.5 极简流式模式深色视图（9 键清爽留白左轨、清晰卡片分隔与文件四态）" width="27%" />
</p>
<p align="center">
  <em>上左：v5.2.5 居中宽屏深色主界面（自定义分类 + 右侧实机来源图标 + 富文本双态 + 透明圆角 PNG 预览 + 代码高亮） &nbsp;|&nbsp; 上右：极简模式深色视图（9 键清爽留白左轨 + 清晰卡片分隔）</em><br/>
  <em>Top Left: v5.2.5 Centered Wide Dark UI &nbsp;|&nbsp; Top Right: Refined 9-key Minimal Mode (Dark)</em>
</p>

<p align="center">
  <img src="assets/v525_webdav_sync_dark.png" alt="CopyBox v5.2.5 WebDAV 全面开放同步弹窗（全部历史、图片、压缩富文本、全选/取消全选与 AES-256-GCM 双向同步）" width="66%" />
  <img src="assets/v525_settings_tabs_font_dark.png" alt="CopyBox v5.2.5 全新统一 6 标签页设置（自定义主/备用字体、0%~100% 透明滑块与智能翻转 ? 悬浮提示）" width="27%" />
</p>
<p align="center">
  <em>中左：WebDAV 全面开放同步弹窗（全部历史 / 图片 / 压缩富文本 + 取消全选 + AES-256-GCM） &nbsp;|&nbsp; 中右：统一 6 标签页设置（自定义主/备用字体 + 0%～100% 透明 + 智能翻转 <code>?</code> 提示）</em><br/>
  <em>Middle Left: Full WebDAV encrypted sync modal (history, images &amp; rich formats) &nbsp;|&nbsp; Middle Right: Unified 6-tab Settings (custom/fallback fonts &amp; smart-flipping tooltip)</em>
</p>

<p align="center">
  <img src="assets/v525_settings_general_light.png" alt="CopyBox v5.2.5 居中浅色设置抽屉（6 标签顶栏、v5.2.5 徽章、贴边悬停唤出时长与移出自动收回时长）" width="66%" />
  <img src="assets/v525_qr_lan_share_dark.png" alt="CopyBox v5.2.5 文件局域网扫码直传弹窗（128-bit 随机 Token、RLE 高清二维码与停止分享按钮）" width="27%" />
</p>
<p align="center">
  <em>下左：居中浅色设置抽屉（<code>v5.2.5</code> 徽章 + 6 标签顶栏 + 贴边悬停唤出 &amp; 移出自动收回时长） &nbsp;|&nbsp; 下右：文件 / 图片一键扫码直传手机弹窗（128-bit Token + RLE 高清二维码）</em><br/>
  <em>Bottom Left: Centered Light Settings drawer (6-tab bar &amp; edge wake/retract delay sliders) &nbsp;|&nbsp; Bottom Right: One-tap LAN QR file/image direct transfer modal</em>
</p>

<div align="center">

### 📥 绿色便携免安装版下载 (零依赖，双击即用)

#### 🪟 Windows 10 / 11（x64 & 32 位 x86 · `v5.2.5`）
无需安装 `.NET Runtime`、WebView2 或任何第三方运行库，单文件双击即用，数据默认随程序目录便携存储：

[![Download Portable x64 Zip](https://img.shields.io/badge/下载%2064位便携包-CopyBox--v5.2.5--x64--Portable.zip-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/CopyBox-v5.2.5-Windows-x64-Portable.zip)  
[![Download Portable x86 Zip](https://img.shields.io/badge/下载%2032位便携包-CopyBox--v5.2.5--x86--Portable.zip-6366F1?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/CopyBox-v5.2.5-Windows-x86-Portable.zip)  
[![Direct EXE](https://img.shields.io/badge/直接下载%2064位单文件-CopyBox.exe%20(v5.2.5%20%C2%B7%204.9MB)-10B981?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/CopyBox.exe)

*(附：[Windows SHA-256 校验文件](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/SHA256SUMS-Windows.txt))*

#### 🐧 Linux 原生版（X11 & Wayland · `x86_64` · `v5.2.5`）
纯 Rust 编译（`glibc >= 2.31`），零外部桌面 `.so` 依赖，经 GitHub Actions `Linux CI` 全绿验证：

[![Download Linux Portable](https://img.shields.io/badge/下载%20Linux%20便携包-CopyBox--v5.2.5--Linux--x86__64--Portable.tar.gz-E95420?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/CopyBox-v5.2.5-Linux-x86_64-Portable.tar.gz)  
[![Download Linux Deb](https://img.shields.io/badge/下载%20Debian%20%2F%20Ubuntu-copybox__5.2.5__amd64.deb-A81D33?style=for-the-badge&logo=debian&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/copybox_5.2.5_amd64.deb)  
[![Download Linux AppImage](https://img.shields.io/badge/下载%20通用%20AppImage-CopyBox--v5.2.5--Linux--x86__64.AppImage-0EA5E9?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/CopyBox-v5.2.5-Linux-x86_64.AppImage)

*(附：[Linux SHA-256 校验文件](https://github.com/1Than499/CopyBox/releases/download/v5.2.5/SHA256SUMS-Linux.txt) · 全部发行版：[GitHub Releases `v5.2.5`](https://github.com/1Than499/CopyBox/releases/tag/v5.2.5))*

</div>

---

## 🇨🇳 简体中文

市面上许多剪贴板工具要么基于 Electron 动辄占用数百 MB 内存，要么强制绑定云账号同步导致 API Key、密码与工作文档面临外泄风险。**CopyBox v5.2.5** 坚持纯 Rust 原生开发，将极致性能、本地隐私守护、可选加密同步与跨平台高频效率融于一体：

- **极致轻量与零依赖**：Windows 单文件仅 **`4.9 MB`**，静默后台工作集仅 **`~0.04 MB`**（两段休眠自动回收渲染面与缓存），不依赖 WebView2 / .NET / VC++ 运行库，冷启动约 15–20 毫秒级响应；Linux 原生版零外部桌面 `.so` 依赖（`glibc >= 2.31`）。
- **默认 100% 纯本地离线**：零埋点遥测，WebDAV 同步与更新检测均按需启用；内置敏感信息自动识别遮罩（API Key / 密码 / 私钥 / 身份证 / 银行卡 / 手机号）、阅后即焚倒计时、DPAPI 本机凭据加密与 AES-256-GCM 加密备份。
- **三形态自由切换**：**侧边栏贴边抽屉**（支持左/右/顶三向贴边、唤出延迟与收回延迟独立自定义）、**经典居中宽屏**（1/2/3 列自适应网格）、**跟随鼠标 / 光标浮窗**（精简/宽屏双样式，不抢占 Excel 筛选框与资源管理器重命名焦点）。
- **无缝跨工具迁移**：内置 `Ditto.db` 离线只读导入器，几秒即可将 Ditto 历史剪贴板、图片、置顶与分组完整迁入 CopyBox。

---

## ✨ 核心能力全景

| 能力域 | 核心亮点 |
| :--- | :--- |
| **📋 剪贴板中心** | 文本 / 代码（语法高亮）/ 图片（分辨率标签 + 离线 OCR 识图搜索）/ 本地文件（文件·路径·共存·连贴四态）/ 色值（色块 + RGB + HSL）/ 链接；支持三档密度切换、全类型自定义命名、粘贴后自动移至顶部、5 秒撤回删除（`Ctrl+Z`）、跨应用拖放直贴 |
| **⭐ 常用短语与快输** | 独立「常用」页签统一承载短语片段、动态宏模板（`{{date}}`/`{{clipboard}}`/`{{cursor}}`/`{{input:}}`/`{{uuid}}`）、多步连贴队列组与置顶收藏；全局 `;;alias + 空格` 无需开窗原地展开，编辑时自动检测触发词冲突 |
| **🔍 零依赖秒搜** | 内嵌 `20.5 KB` O(1) 简繁多音字拼音首字母索引，原生支持 `@应用`、`#标签`、`/正则/`、`@today`/`@7d`/`date:30d` 组合过滤，并同步检索图片 OCR 文本与卡片自定义备注 |
| **🤖 自动化与隐私** | 自动洗链接追踪参数、PDF 复制自动去断行、按来源应用自动打标、自定义进程/关键词/正则规则（支持编辑与独立开关）、密码管理器自动黑名单、全屏游戏/演示免打扰、敏感信息遮罩 + 阅后即焚 |
| **📑 顺序复制粘贴队列** | `Ctrl+Alt+C` 连续采集、`Ctrl+Alt+V`（可按住 `Ctrl+Alt` 连点 `V`）依次粘贴，配无焦点悬浮 HUD、自动 `Tab`/`Enter` 填表推进、纯文本去格式、循环模式与回退上一条 |
| **📌 全能钉在屏幕** | 文本/代码/链接/色值/图片/常用短语一键悬浮置顶（`S`），逐像素抗锯齿真圆角 + 8 方向自由缩放 + 滚轮调透明/字号 + 自绘主题右键菜单 + 多屏防出界 |
| **📱 互传、同步与更新** | 文本离线二维码、**图片/文件单次隔离局域网扫码直传**（Range 断点续传 + 中文文件名）、可选 **WebDAV 全面开放加密同步**（历史/图片/压缩富文本，DPAPI + AES-256-GCM）、**应用内一键原地自动更新**（保留 GitHub 下载）；AES-256-GCM 加密/明文备份、Ditto 数据库只读导入、SQLite `VACUUM` 压缩与旧图一键清理 |
| **🎨 7 大主题、字体与透明** | 跟随系统 / 深色 / 明亮 / 极光 / 暮色 / 深海 / 自定义壁纸；**自定义主字体与备用回退字体**；支持 Windows 11 原生 Mica / Acrylic 与 **`0%~100%`** 真实背景透明度，前景文字始终 100% 清晰锐利 |

---

## ⌨️ 常用快捷键速查（全部支持在设置内自定义）

| 快捷键 | 作用说明 |
| :--- | :--- |
| `Alt + V` / `Win + V` | 全局呼出 / 隐藏 CopyBox（支持免改注册表双轨接管 `Win+V`） |
| `双击 V (VV) / Ctrl / Alt` | 可选双击快唤 / 隐藏（设置 → 通用开启，支持 3 档连击速度与 `VV` 选贴自动清前导 `v`） |
| `长按中键 / 双击中键 / 长按侧键` | 可选单手鼠标快唤 / 隐藏（设置 → 通用开启，自动放行短按与中键拖拽平移） |
| `屏幕贴边悬停` | 侧边栏收起后，鼠标在贴边边缘停留达设定时长（默认 100ms）自动滑出；移出后按自定义时长（默认 150ms）自动收回 |
| `1` ~ `9` / `Alt + 1~9` | 瞬间贴入第 1~9 条剪贴板记录 |
| `↑` / `↓` / `Enter` / `Shift+Enter` | 上下选择、`Enter` 贴入、`Shift+Enter` 纯文本贴入 |
| `S` | 将当前选中卡片钉在屏幕最前（支持除文件外的全部卡片） |
| `P` / `F2` / `E` | 置顶切换 / 打开多行编辑器或自定义命名备注 |
| `Del` / `Ctrl + Z` | 删除选中卡片；5 秒内按 `Ctrl+Z` 无损撤回 |
| `Ctrl + Alt + C` / `Ctrl + Alt + V` | 开启/结束顺序复制采集 / 依次粘贴队列下一条 |
| `切换粘贴格式 / 快速收藏最新条` | 新增可选全局快捷键（设置 → 通用 → 全局快捷键自定义绑定） |
| `;;别名 + 空格` | 全局任意输入框原地展开常用短语（前缀可在设置修改） |
| `Esc` | 依次清空搜索/多选 → 关闭弹窗 → 收起主窗口 |

---

## 🛠️ 技术栈与本地编译

- **语言与架构**：纯 [Rust](https://www.rust-lang.org/)（Windows 四包 Workspace：`copybox-core` / `copybox-win` / `copybox-ui` / `copybox-app`；Linux 分支六包 Workspace 新增 `copybox-platform` / `copybox-linux`）
- **渲染与系统层**：Windows 原生 **Win32 + Direct2D 1.1 + DirectWrite + WIC + `UpdateLayeredWindow`**、COM OLE 拖放、IMM32 输入法跟随、`Windows.Media.Ocr` 离线识图、DWM Mica/Acrylic；Linux 纯 Rust **`tiny-skia` + `cosmic-text` + `x11rb` + `wayland-client` + `ksni`**
- **本地存储**：`rusqlite (bundled)` 静态内嵌 SQLite 3（WAL 模式）与 `aes-gcm` 加密备份

```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
cargo test --workspace
cargo build -p copybox-app --release
```

编译产物位于 `copybox-rs/target/release/CopyBox.exe`（发布副本同步位于 `publish/CopyBox.exe`）。

### 🐧 Linux 本地编译

```bash
git clone -b feat/linux-support https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
./scripts/build-linux.sh
# 产出 .tar.gz / .deb / .AppImage 至 copybox-rs/target/linux-dist/（Arch 可用 packaging/linux/PKGBUILD）
```

### 📁 便携数据目录结构
```text
CopyBox/
├── CopyBox.exe           # 主程序（单文件 4.9 MB，零外部依赖）
├── settings.json         # 用户偏好、自动化规则与快捷键配置
├── clipboard.db          # SQLite 数据库（剪贴板历史、标签、常用短语，WAL 模式）
├── images/               # 图片缓存目录（<64位sha256>.png）
└── 使用说明.txt
```

---

<br/>

# 🇺🇸 English

## ✨ What's New in v5.2.5

**CopyBox v5.2.5** brings both **Windows (x64 & 32-bit x86)** and **Linux (X11 & Wayland)** into full feature parity! All **202** unit tests pass with 0 warnings on both Windows x64 and x86, and `Linux CI` passes cleanly on Ubuntu 22.04:

1. **🔤 Custom Primary & Fallback Fonts**: Pick presets or enter any installed font family independently for UI text and symbol/Emoji/CJK fallback (debounced input + Direct2D `text_height_cache`, one-click reset to system default).
2. **🗂️ Unified 6-Tab Settings & Smart `?` Tooltips**: Reorganized into 6 focused tabs (General / Appearance / Privacy / Rules / Storage / About) with cross-tab search and smart-flipping `?` help tooltips.
3. **☁️ Full WebDAV Sync & Performance Upgrade (#46, Opt-in)**: Sync full clipboard history, images, and LZ4-compressed rich formats (with Select All / Clear All, DPAPI/stdin credentials & optional AES-256-GCM). Uses a single reused WinHTTP connection (3 → 1 TLS handshakes), one shared minimal `PROPFIND Depth: 1` index (0 `HEAD` / 0 `GET 404`), and batch zero-recompress SQLite transaction attachment.
4. **🪟 Full `0%–100%` Background Transparency**: Smoothly transitions from opaque (`0%`) to crystal-clear transparent (`100%`) while keeping foreground text/icons 100% opaque and `canvas_alpha >= 1` to prevent click-through; hardens modal, preview, and segmented-button contrast at 100% transparency plus dynamic slider readout sizing.
5. **⚡ Customizable Sidebar Auto-Retract Delay**: Symmetrical `0..=2000 ms` slider (50 ms step, `0 ms` instant, default `150 ms`) and presets (`Instant / 150ms / 350ms / 800ms`) powered by precise `Instant` timing with drag/resize guards.
6. **📌 Move-to-Top After Paste (#45), New Hotkeys (#44) & Query Indexing**: Optional move-to-top-after-paste toggle (zero DB write when already first), new global hotkeys for paste-format toggle & quick-favoriting the latest item, Toast feedback on pause/resume, and `idx_items_created_id` index.

---

## 🌟 Core Highlights

- **Ultra-Lightweight Native Rust**: `4.9 MB` standalone `.exe` on Windows (`~0.04 MB` idle working set with 2-stage hibernation); zero external desktop `.so` deps on Linux (`glibc >= 2.31`).
- **Offline-First & Privacy-Focused**: Zero telemetry; optional DPAPI + AES-256-GCM WebDAV sync & on-demand update checks; automatic sensitive data masking, password-manager blacklist, fullscreen gaming DND, and burn-after-reading timers.
- **3 Adaptive Window Modes**: Edge-docked **Sidebar Drawer** (left/right/top, custom wake & retract delay), **Centered Wide Grid**, and **Follow-Cursor / Text-Caret Popup** with Per-Monitor V2 HiDPI support.
- **Zero-Dependency Pinyin & Structured Search**: Instant CJK Pinyin initials + `@app`, `#tag`, `/regex/`, `@today`/`@7d`/`date:30d`, plus offline OCR image text search.
- **7 Themes, Custom Fonts & True Transparency**: System Auto / Dark / Light / Aurora / Sunset / Ocean / Custom Wallpaper, custom primary/fallback fonts, Windows 11 native Mica/Acrylic, and smooth `0%–100%` real background opacity.

---

## 🚀 Build from Source (v5.2.5)

```bash
# Windows (x64)
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
cargo test --workspace
cargo build -p copybox-app --release

# Linux (X11 & Wayland)
git clone -b feat/linux-support https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
./scripts/build-linux.sh
```

---

## 🤝 License

Open-sourced under the [MIT License](LICENSE).
