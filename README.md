<div align="center">

# CopyBox 📦 v5.2.3

**纯 Rust 原生打造的 Windows 10 / 11 (x64 & 32 位 x86) 极简剪贴板管理器、常用短语工作台与桌面效率抽屉 — 剪贴板数据 100% 本地离线，零依赖单文件。**  
*A blazingly fast, zero-dependency, offline-first clipboard manager, reusable snippets workbench & productivity drawer for Windows 10/11 (x64 & 32-bit x86) — built in pure Rust + Win32 / Direct2D 1.1 / DirectWrite.*

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32%20%2F%20Direct2D-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Single File](https://img.shields.io/badge/Single--File-4.7%20MB%20%7C%20~0.04%20MB%20Idle-10B981)](#)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011%20(x64%20%2F%20x86)-0078D4?logo=windows&logoColor=white)](https://microsoft.com/windows)
[![Linux](https://img.shields.io/badge/Linux-X11%20%7C%20Wayland%20(feat%2Flinux--support)-FCC624?logo=linux&logoColor=black)](#-linux-支持x11--wayland)
[![Release](https://img.shields.io/badge/Release-v5.2.3-success?logo=github&logoColor=white)](https://github.com/1Than499/CopyBox/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Offline First](https://img.shields.io/badge/Privacy-100%25%20Local%20Data-success.svg)](#)

[ **✨ v5.2.3 更新亮点** ](#-v523-更新亮点-whats-new-in-v523) | [ **🐧 Linux 适配** ](#-linux-支持x11--wayland) | [ **🇨🇳 简体中文** ](#-简体中文) | [ **🇺🇸 English** ](#-english)

</div>

---

## ✨ v5.2.3 更新亮点 (What's New in v5.2.3)

**CopyBox v5.2.3** 聚焦隐私保护、长列表单手浏览效率、任务栏极简化、呼出首击稳定性与高频渲染性能优化，全仓 **180 项**自动化测试在 Windows **x64** 与 **32 位 x86** 双架构 100% 通过；同时正式公开纯 Rust **Linux 原生适配（X11 & Wayland）** 分支与 CI 构建流水线：

1. **🔒 常用片段支持敏感信息遮罩（#42）**：
   - 常用片段列表、剪贴板 ↔ 常用跨板块联动搜索条与贴屏窗口全面支持 **自动敏感识别** 与 **手动「敏感遮罩」开关**（新建/编辑弹窗可一键勾选，右键菜单与快捷键同步支持）；
   - 开启遮罩后默认隐藏明文（无标题片段同步脱敏），悬停点眼睛图标或按快捷键可临时切换明暗文，粘贴与 `;;alias` 短语展开仍输出原始明文；窗口隐藏或居中模式最小化时自动清空临时明文展开状态，严防隐私残留；
   - 旧版 SQLite 数据库与旧版全量 ZIP 备份均自动平滑迁移兼容。
2. **🖱️ 新增浏览器式鼠标中键自动滚动 & 与中键唤出零冲突隔离（#41）**：
   - **按住拖动**：在窗口内按住中键拖出 10 DIP 死区即可按距离平滑变速滚动（松手即停，拖出窗口边界不中断、不误触发侧边栏自动收起）；
   - **原地短按锁定**：原地轻点中键进入持续浏览模式，轻移鼠标即可快速翻找长列表；再次点击任意键、滚轮或按 `Esc` 立即退出（窗口内退出点击自动吞掉，不误粘卡片、不误弹右键菜单）；
   - 绘制主题自适应 Direct2D 双向箭头锚点圆标，覆盖剪贴板、常用片段、设置、快捷键、编辑/管理/更新弹窗以及横向滚动的分类栏/标签栏；
   - 与单手「鼠标快唤」（长按/双击中键）按 **窗口内 / 窗口外** 分层隔离：窗口外照常唤出/收起，窗口内零延迟放行滚动，绝不误关窗或出现死区跳动。
3. **🪟 居中模式支持设置是否在任务栏显示图标**：
   - 设置 → 通用新增「居中模式在任务栏显示图标」独立开关，实时切换 `WS_EX_TOOLWINDOW` 样式与顶栏最小化按钮，关闭后完全不占任务栏空间。
4. **🎯 呼出后首次左键点击稳定性与高分屏防误触修复**：
   - 修复极简模式展开空搜索栏（尤其是开启「打开时自动聚焦搜索框」）时，左键按下瞬间提前折叠搜索区导致列表跳移约 1 项并取消粘贴的问题；
   - 呼出动画播放途中点击时自动按定格后的最新窗口矩形重算坐标，消除按下与抬起坐标系撕裂；
   - 卡片与常用片段拖拽阈值升级为随显示器 DPI 缩放的 **8 DIP**，消除高分屏点击微抖动误入拖拽模式；
   - 弹窗防穿透标记升级为 350ms 有效期并严格配对 `WM_LBUTTONDOWN`，杜绝跨呼出残留吞掉首击。
5. **⚡ 大文本保护与高频渲染性能优化**：
   - `mask_entire_text` 升级为 O(1) 惰性扫描、`mask_snippet_preview` 限制为 8 KiB UTF-8 安全前缀扫描，杜绝超大文本常用片段触发全量正则卡顿；
   - 新增常用片段敏感检测与字数 O(1) 帧缓存；中键自动滚动保持 125Hz 高精度按键与位移追踪并将全窗口 ULW 绘制节流至 ~60Hz，大幅降低 2K/4K 大窗滚动 CPU 占用；跨 UAC 丢失中键抬起自动防卡死。
6. **🐧 Linux 原生适配分支上线（X11 & Wayland · `feat/linux-support`）**：
   - 在 [`feat/linux-support`](https://github.com/1Than499/CopyBox/tree/feat/linux-support) 分支公开纯 Rust 六包架构 Linux 适配实现（`tiny-skia` + `cosmic-text` + `x11rb` + `wayland-client` + `ksni`，零外部桌面 `.so` 依赖，`glibc >= 2.31`），含 `.tar.gz` / `.deb` / `AppImage` / Arch `PKGBUILD` 打包脚本与 GitHub Actions `Linux CI` 自动构建流水线。详见下方 [Linux 版与 Windows 版功能对比](#-linux-支持x11--wayland)。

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

| 功能域 | Windows 版（`v5.2.3` · x64 / x86） | Linux · X11（`feat/linux-support`） | Linux · Wayland（`feat/linux-support`） |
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
| **v5.2.3 新特性（#42 / #41 / 首击加固）** | ✅ 已完整落地并通过 x64 & x86 180 项测试 | ⏳ 当前处于 `main` v5.2.3，后续合入 `feat/linux-support` | ⏳ 同左 |

---

<p align="center">
  <img src="assets/v521_wide_dark.png" alt="CopyBox v5.2.🎄 居中宽屏深色界面（自定义微信/发票/链接分类、主界面直达编辑、右侧实机应用图标、富文本双态与透明圆角 PNG 预览）" width="66%" />
  <img src="assets/v521_minimal_dark.png" alt="CopyBox v5.2.🎄 极简流式模式深色视图（9 键清爽留白左轨、清晰卡片分隔、右侧应用图标与右下角悬浮回到顶部按钮）" width="27%" />
</p>
<p align="center">
  <em>上左：v5.2.🎄 居中宽屏深色界面（自定义分类 + 独立链接 + 右侧实机来源图标 + 富文本双态 + 透明圆角 PNG 预览 + 顶栏固定） &nbsp;|&nbsp; 上右：极简模式深色视图（焕新 9 键留白左轨 + 清晰卡片分隔 + 悬浮回顶 <code>↑</code>）</em><br/>
  <em>Top Left: v5.2.🎄 Centered Wide Dark UI (custom categories, right app source icons, Rich/Plain pills, alpha PNG &amp; top pin) &nbsp;|&nbsp; Top Right: Refined 9-key Minimal Mode (Dark) with card dividers &amp; floating Back-to-Top <code>↑</code></em>
</p>

<p align="center">
  <img src="assets/v521_minimal_light.png" alt="CopyBox v5.2.🎄 极简流式模式浅色视图（9 键清爽左轨、防断焦翠绿搜索框、自定义快捷工具条与富文本/文件四态）" width="27%" />
  <img src="assets/v521_settings_fulldata_dark.png" alt="CopyBox v5.2.🎄 设置抽屉（圣诞版本徽章 v5.2.🎄 与全量数据 ZIP 一键导出/导入）" width="66%" />
</p>
<p align="center">
  <em>中左：极简模式浅色视图 + 翠绿防断焦无焦点搜索栏 &amp; 展开快捷工具条 &nbsp;|&nbsp; 中右：设置抽屉（<code>v5.2.🎄</code> 圣诞徽章 + 一键导出/导入全量数据 <code>.zip</code> 与空间整理）</em><br/>
  <em>Middle Left: Minimal Mode (Light) with emerald focus-preserving search &amp; quick tools &nbsp;|&nbsp; Middle Right: Settings drawer (<code>v5.2.🎄</code> badge &amp; 1-click Full-Data <code>.zip</code> backup/restore)</em>
</p>

<p align="center">
  <img src="assets/v521_manage_categories_dark.png" alt="CopyBox v5.2.🎄 主界面直达「编辑与添加分类按钮」弹窗（行内独立极简开关、自定义智能分类与排序）" width="38%" />
  <img src="assets/v521_linked_search_dark.png" alt="CopyBox v5.2.🎄 剪贴板与常用跨板块联动搜索实机视图" width="32%" />
</p>
<p align="center">
  <em>下左：主界面点 <code>✎</code> 直达「编辑与添加分类按钮」弹窗（支持行内独立「极简」左轨开关） &nbsp;|&nbsp; 下右：剪贴板 ↔ 常用跨板块联动搜索实机效果（同步命中共存展示）</em><br/>
  <em>Bottom Left: Main-view Manage Categories modal with per-row independent Minimal rail toggle &nbsp;|&nbsp; Bottom Right: Cross-tab Clipboard &harr; Snippets linked search</em>
</p>

<div align="center">

### 📥 绿色便携免安装版下载 (零依赖，双击即用)
无需安装 `.NET Runtime`、WebView2 或任何第三方运行库，单文件双击即用，数据默认随程序目录便携存储：

[![Download Portable x64 Zip](https://img.shields.io/badge/下载%2064位便携包-CopyBox--v5.2.3--x64--Portable.zip-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.3/CopyBox-v5.2.3-Windows-x64-Portable.zip)  
[![Download Portable x86 Zip](https://img.shields.io/badge/下载%2032位便携包-CopyBox--v5.2.3--x86--Portable.zip-6366F1?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.3/CopyBox-v5.2.3-Windows-x86-Portable.zip)  
[![Direct EXE](https://img.shields.io/badge/直接下载%2064位单文件-CopyBox.exe%20(v5.2.3%20%C2%B7%204.7MB)-10B981?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.3/CopyBox.exe)

### 🐧 Linux 原生版下载（X11 & Wayland · 零外部桌面 `.so` 依赖）
纯 Rust 编译（`glibc >= 2.31`），经 GitHub Actions `Linux CI` 全绿验证（源自 `feat/linux-support` 分支，包内版本 `v5.2.2`）：

[![Download Linux Portable](https://img.shields.io/badge/下载%20Linux%20便携包-CopyBox--v5.2.2--Linux--x86__64--Portable.tar.gz-E95420?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.3/CopyBox-v5.2.2-Linux-x86_64-Portable.tar.gz)  
[![Download Linux Deb](https://img.shields.io/badge/下载%20Debian%20%2F%20Ubuntu-copybox__5.2.2__amd64.deb-A81D33?style=for-the-badge&logo=debian&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.3/copybox_5.2.2_amd64.deb)  
[![Download Linux AppImage](https://img.shields.io/badge/下载%20通用%20AppImage-CopyBox--v5.2.2--Linux--x86__64.AppImage-0EA5E9?style=for-the-badge&logo=linux&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.3/CopyBox-v5.2.2-Linux-x86_64.AppImage)

*(附：[Linux SHA-256 校验文件](https://github.com/1Than499/CopyBox/releases/download/v5.2.3/SHA256SUMS-Linux.txt) · Arch 用户可使用 [`feat/linux-support`](https://github.com/1Than499/CopyBox/tree/feat/linux-support) 分支的 `PKGBUILD`；全部历史版本见 [📦 GitHub Releases](https://github.com/1Than499/CopyBox/releases))*

</div>

---

# 🇨🇳 简体中文

## 🌟 为什么选择 CopyBox v5.2.3？

市面上许多剪贴板工具要么基于 Electron 动辄占用数百 MB 内存，要么强制绑定云账号同步导致 API Key、密码与工作文档面临外泄风险。**CopyBox v5.2.3** 坚持纯 Rust 原生开发，将极致性能、本地隐私守护与高频效率融于一体：

- **极致轻量与零依赖**：单文件仅 **`4.7 MB`**，静默后台工作集仅 **`~0.04 MB`**（两段休眠自动回收渲染面与缓存），不依赖 WebView2 / .NET / VC++ 运行库，冷启动约 10–15 毫秒级响应。
- **100% 纯本地离线**：零外网请求、零埋点遥测；内置敏感信息自动识别遮罩（API Key / 密码 / 私钥 / 身份证 / 银行卡 / 手机号）、阅后即焚倒计时与 AES-256-GCM 加密本地备份。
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
| **📱 离线互传与备份** | 内存离线生成二维码、同局域网手机扫码免装 App 双向快传；AES-256-GCM 加密/明文配置备份；Ditto 数据库只读一键导入；SQLite `VACUUM` 压缩与旧图一键清理 |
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
├── CopyBox.exe           # 主程序（单文件 4.7 MB，零外部依赖）
├── settings.json         # 用户偏好、自动化规则与快捷键配置
├── clipboard.db          # SQLite 数据库（剪贴板历史、标签、常用短语，WAL 模式）
├── images/               # 图片缓存目录（<64位sha256>.png）
└── Wallpapers/           # 自定义背景壁纸缓存目录
```

---

<br/>

# 🇺🇸 English

## ✨ What's New in v5.2.3

1. **🔒 Sensitive Data Masking for Snippets (#42)**: Full automatic detection and manual masking toggle across snippet cards, cross-tab linked search strips, and pinned windows. Masks plaintext by default (including untitled snippets), lets you peek with the eye toggle/hotkey while pasting and `;;alias` expansion still output raw text, auto-clears revealed states on hide/minimize, and seamlessly migrates legacy SQLite DBs & full-data ZIP backups.
2. **🖱️ Browser-Style Middle-Click Auto-Scroll & Zero-Conflict Wake Isolation (#41)**: Hold middle-click to drag-scroll beyond a 10 DIP deadzone (release to stop, continues cleanly outside window bounds without auto-hiding Sidebar) or tap middle-click to lock continuous browsing (exit via any click, wheel, or `Esc` without accidental paste or context menus). Renders a crisp theme-aware D2D anchor badge across all scrollable views and horizontal bars, and routes in-window events cleanly around `MiddleHold` / `MiddleDouble` quick-wake.
3. **🪟 Centered Mode Taskbar Icon Toggle**: Added a live `CenteredShowInTaskbar` switch in Settings → General that dynamically updates `WS_EX_TOOLWINDOW` and the header minimize button.
4. **🎯 First-Click Stability & HiDPI Touch-Jitter Fixes**: Kept the empty Minimal search strip height stable across card mouse-down → mouse-up (eliminating the 1-row jump that canceled pastes), recalibrated click coordinates whenever an opening slide/fade animation snaps, scaled card/snippet drag thresholds to **8 DIP** by monitor DPI, and added a 350ms TTL + strict `WM_LBUTTONDOWN` pairing to popup click-suppression.
5. **⚡ Large-Text Safety & 60Hz Scroll Throttling**: Upgraded `mask_entire_text` and `mask_snippet_preview` to O(1) lazy scanning (8 KiB UTF-8-safe prefix cap), added an O(1) snippet sensitive/char-count frame cache, throttled middle auto-scroll ULW repaints to ~60Hz while preserving 125Hz polling, and hardened UAC middle-up recovery. All **180** unit tests pass on both **Windows x64** and **32-bit x86**.
6. **🐧 Native Linux Support Branch (`feat/linux-support`)**: Published the pure-Rust Linux X11 & Wayland port (Stages 0–7, zero external desktop `.so` deps, `glibc >= 2.31`) with `.tar.gz` / `.deb` / `AppImage` / Arch `PKGBUILD` packaging and GitHub Actions `Linux CI`.

---

## 🌟 Core Highlights

- **Ultra-Lightweight Native Rust**: `4.7 MB` standalone `.exe`, `~0.04 MB` idle working set (with 2-stage hibernation), zero runtime installs (no Electron, no WebView2, no `.NET`).
- **100% Offline & Privacy-First**: Zero network calls or telemetry; automatic sensitive data masking (`👁` to peek, pastes raw plaintext), password-manager blacklist, fullscreen gaming DND, and burn-after-reading timers.
- **3 Adaptive Window Modes**: Edge-docked **Sidebar Drawer** (left/right dock, edge hover dwell), **Centered Wide Grid**, and **Follow-Cursor / Text-Caret Popup** with Per-Monitor V2 HiDPI support.
- **Zero-Dependency Pinyin & Structured Search**: Instant CJK Pinyin initials + `@app`, `#tag`, `/regex/`, `@today`/`@7d`/`date:30d`, plus built-in offline `Windows.Media.Ocr` image text search.
- **Sequential Copy & Paste Queue**: Collect with `Ctrl+Alt+C`, paste step-by-step with `Ctrl+Alt+V` (or hold `Ctrl+Alt` and tap `V`) using a zero-focus floating HUD with auto `Tab`/`Enter` form fill and step-back undo.
- **7 Themes & True Transparency**: System Auto / Dark / Light / Aurora / Sunset / Ocean / Custom Wallpaper, Windows 11 native Mica/Acrylic backdrops, and smooth `0%–85%` real background opacity.

---

## 🚀 Build from Source (v5.2.3 Rust Native)

```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
cargo test --workspace
cargo build -p copybox-app --release
```

The zero-dependency executable is built to `copybox-rs/target/release/CopyBox.exe` (and staged at `publish/CopyBox.exe`).

### 🐧 Linux Support (X11 & Wayland) & Feature Parity vs Windows

Available on [`feat/linux-support`](https://github.com/1Than499/CopyBox/tree/feat/linux-support) (`tiny-skia` + `cosmic-text` + `x11rb` + `wayland-client` + `ksni`, zero external desktop `.so` deps, `glibc >= 2.31`). Builds `.tar.gz`, `.deb`, `AppImage`, and Arch `PKGBUILD` via `copybox-rs/scripts/build-linux.sh`. See the bilingual native Linux UI screenshot gallery in [Linux 原生实机渲染效果](#-linux-原生实机渲染效果).

| Capability | Windows (`v5.2.3` · x64 / x86) | Linux · X11 (`feat/linux-support`) | Linux · Wayland (`feat/linux-support`) |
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
| **v5.2.3 Updates (#42 / #41 / First-Click)** | ✅ Shipped & verified (180/180 tests) | ⏳ Pending merge into `feat/linux-support` | ⏳ Pending merge |

---

## 🤝 License

Open-sourced under the [MIT License](LICENSE).
