<div align="center">

# CopyBox 📦 v5.0.0

**纯 Rust 原生打造的 Windows 10 / 11 极简剪贴板管理器、常用短语工作台与桌面效率抽屉 — 100% 本地离线，零依赖单文件。**  
*A blazingly fast, zero-dependency, 100% offline clipboard manager, reusable snippets workbench & productivity drawer for Windows 10/11 — built in pure Rust + Win32 / Direct2D 1.1 / DirectWrite.*

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32%20%2F%20Direct2D-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Single File](https://img.shields.io/badge/Single--File-4.0%20MB%20%7C%20~0.1%20MB%20Idle-10B981)](#)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D4?logo=windows&logoColor=white)](https://microsoft.com/windows)
[![Release](https://img.shields.io/badge/Release-v5.0.0-success?logo=github&logoColor=white)](https://github.com/1Than499/CopyBox/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Offline First](https://img.shields.io/badge/Privacy-100%25%20Offline-success.svg)](#)

[ **✨ v5.0.0 重大更新** ](#-v500-重大更新-whats-new-in-v500) | [ **🇨🇳 简体中文** ](#-简体中文) | [ **🇺🇸 English** ](#-english)

</div>

---

## ✨ v5.0.0 重大更新 (What's New in v5.0.0)

**CopyBox v5.0.0** 是一次面向「高效剪贴管理 + 常用模板复用 + 主动隐私自动化」的里程碑级升级：在继续保持 **零外部运行库、`4.0 MB` 单文件、`~0.1 MB` 静默常驻内存与 100% 纯本地离线** 的同时，带来九大核心进化：

1. **⭐ 全新「常用」短语工作台（Snippets Workbench）**：
   - 顶栏统一升级为 `[ 剪贴板 | 常用 ]` 双页签（侧边栏 / 居中 / 跟随鼠标宽窄模式全同步；旧版快捷看板可通过设置开关随时回归）；
   - 集中管理**常用片段、动态宏模板、连贴队列组（`QueueGroup`）与置顶历史收藏**，支持自定义分组文件夹、使用频次统计、拼音首字母搜索与卡片独立编排；
   - 编辑器内置一键动态宏按钮（`{{date}}`、`{{time}}`、`{{clipboard}}`、`{{cursor}}` 粘贴后自动光标回退、`{{input:参数}}` 弹窗填参、`{{uuid}}`）与**跨目录触发词重复冲突实时校验**。
2. **⚡ 全局缩写快输展开（Text Expander）**：
   - 在任意软件输入框中键入 **`;;别名 + 空格`**（前缀可自定义），无需唤出 CopyBox 窗口即可原地擦除触发词并瞬间展开常用短语与动态宏，自动兼容 `{{cursor}}` 光标精准落位。
3. **🤖 智能自动化规则引擎 + 敏感信息阅后即焚**：
   - 内置三大一键开关：**自动清洗链接追踪参数（UTM/SPM/B站等）**、**PDF 阅读器复制自动合并断行**、**按来源应用自动归类标签（代码/终端/网页）**；
   - 支持**自定义条件规则**（按进程名逗号分隔匹配 + 关键词/正则 → 自动打标签 / 洗链接 / 自动置顶），支持单条规则原位编辑与独立启停；
   - 新增**敏感信息阅后即焚**（2 / 5 / 15 分钟倒计时自动销毁密码/Token/验证码，卡片实时显示红色倒计时徽章，置顶卡片自动受保护）。
4. **🎨 卡片布局重塑 + 三档密度一键循环 + 行自适应宽屏网格**：
   - 全新「内容优先」卡片排版：静态沉静底栏（来源应用、时间、字数/行数、标签、敏感/焚毁/队列徽章、速贴序号）搭配右上角悬浮操作条；
   - 工具栏按钮一键循环切换 **「舒适 / 紧凑 / 单行」** 三档显示密度，居中与随鼠宽屏按每行卡片真实内容自适应行高（1/2/3 列），消除大片留白；空搜索/空分类提供一键重置引导页。
5. **📌 全类型钉在屏幕（Pin to Screen · 真透明圆角 + 自由缩放 + 主题右键菜单）**：
   - 除文件外，**文本、代码、链接、色值、图片及常用短语**均可一键钉在屏幕最前（快捷键 `S`）；
   - 全面升级为 `UpdateLayeredWindow` 逐像素抗锯齿真圆角 + 柔和投影，支持 **8 方向自由拖拽缩放**（图片默认锁比例，`Shift` 自由变形；文本/代码实时重排与滚动条）、`Ctrl+滚轮` 调透明度、`Shift+滚轮` 调字号、`Ctrl+0` 重置、`Ctrl+C` 复制；
   - 右键弹出统一的自绘主题菜单（复制、敏感明文切换、透明度快捷档、重置尺寸、关闭钉屏），杜绝误触关闭，并支持多显示器负坐标工作区防出界钳制。
6. **🪟 全自绘统一风格右键菜单 + 托盘菜单**：
   - 彻底告别割裂的 Win32 白底系统菜单，卡片右键、标签分组菜单、钉屏右键与系统托盘右键全部采用原生 Direct2D 自绘 Fluent 菜单（支持深浅主题、二级子菜单安全三角防误收、键盘方向键导航与自适应向上弹出）。
7. **📥 Ditto 数据库（`Ditto.db`）100% 离线只读无缝迁移**：
   - 「设置 → 存储」新增一键导入 Ditto 数据：严格只读不改动原库（运行中锁库/WAL 自动快照隔离并即时清理），自动识别并迁移文本/代码/PNG & DIB 图片/文件列表，**Ditto 分组自动映射为剪贴板标签分组**、置顶与 `QuickPasteText` 备注完整保留、自动去重，并在条数超限时自动平滑升档历史上限防止误清。
8. **🔐 AES-256-GCM 加密配置备份 + 离线二维码与固定密钥局域网快传（#16）**：
   - 支持明文或 **AES-256-GCM 口令加密**导入/导出全部标签、常用短语、自动化规则与偏好设置（后台异步加解密不卡顿）；
   - 任意卡片支持离线生成二维码；局域网手机快传新增**固定 / 自定义访问密钥**（6–32 位字母数字，重启自动持久化、一键热生效无需重启服务、手机端自动检测失效并提示重扫），同步强化 HTTP 鉴权前置与并发防护。
9. **🧭 设置页 6 分区快捷锚点条 + 任务计划双轨自启（#28）与稳定性深度加固**：
   - 设置搜索栏下方新增 **「通用 / 外观 / 隐私 / 规则 / 存储 / 关于」** 快捷跳转锚点条，一键直达目标分区；
   - 全面升级开机自启引擎：支持 **Windows 任务计划程序（`\CopyBoxAutoStart`）+ 注册表双轨自启**，自动修复任务管理器 `StartupApproved` 禁用位、智能识别管理员模式 / UAC 拆分令牌跳过问题、开机托盘竞态自动重试补挂，并在设置页提供实时健康诊断与一键切换/修复；
   - 同步整合 v4.9.6 全部修复与全仓稳定性优化（全局搜索框与全部输入框完整支持 `Ctrl+A/C/X/V` 与鼠标拖选、托盘图标可隐藏且带防锁死保护、随鼠「右侧居中」锚点、Excel 筛选框/资源管理器重命名防抢焦点、PE 进程版本自动同步、粘贴引擎全局串行防卡键、真 LRU 缓存与 `VACUUM` 一键整理数据库）。

---

<p align="center">
  <img src="assets/v500_wide_dark.png" alt="CopyBox v5.0.0 居中宽屏深色界面（行自适应网格、文件四态、敏感脱敏、代码高亮与统一页签）" width="66%" />
  <img src="assets/v500_sidebar_light_compact.png" alt="CopyBox v5.0.0 侧边栏浅色紧凑密度视图" width="31%" />
</p>
<p align="center">
  <em>上左：v5.0.0 宽屏深色界面（内容优先卡片、行自适应网格、文件四态胶囊、敏感脱敏与阅后即焚） &nbsp;|&nbsp; 上右：侧边栏浅色紧凑密度模式</em><br/>
  <em>Top Left: v5.0.0 Wide Dark UI (content-first cards, row-adaptive grid, 4-way File modes, privacy mask &amp; burn countdown) &nbsp;|&nbsp; Top Right: Sidebar Light Compact density</em>
</p>

<p align="center">
  <img src="assets/v500_snippets_dark.png" alt="CopyBox v5.0.0 常用短语工作台（;;daily 全局快输、连贴组与动态模板）" width="30%" />
  <img src="assets/v500_settings_anchors_dark.png" alt="CopyBox v5.0.0 设置抽屉（6 分区快捷锚点条与实时搜索）" width="46%" />
  <img src="assets/v500_pin_code_card.png" alt="CopyBox v5.0.0 真圆角可缩放钉屏代码浮窗" width="22%" />
</p>
<p align="center">
  <em>下左：全新「常用」短语工作台（<code>;;daily</code> 快输别名、连贴队列组、动态宏） &nbsp;|&nbsp; 下中：设置抽屉与 6 分区锚点条 &nbsp;|&nbsp; 下右：真透明圆角可缩放钉屏浮窗</em><br/>
  <em>Bottom Left: Snippets Workbench (<code>;;daily</code> expander alias, Queue Groups, macros) &nbsp;|&nbsp; Bottom Center: Settings drawer with 6-section anchors &nbsp;|&nbsp; Bottom Right: True R-corner resizable Pin card</em>
</p>

<div align="center">

### 📥 绿色便携免安装版下载 (零依赖，双击即用)
无需安装 `.NET Runtime`、WebView2 或任何第三方运行库，单文件双击即用，数据默认随程序目录便携存储：

[![Download Portable Zip](https://img.shields.io/badge/下载便携压缩包-CopyBox--v5.0.0--Portable.zip-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.0.0/CopyBox-v5.0.0-Windows-x64-Portable.zip)  
[![Direct EXE](https://img.shields.io/badge/直接下载单文件-CopyBox.exe%20(v5.0.0%20·%204.0MB)-10B981?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.0.0/CopyBox.exe)

*(所有历史版本可在 [📦 GitHub Releases](https://github.com/1Than499/CopyBox/releases) 查阅与下载)*

</div>

---

# 🇨🇳 简体中文

## 🌟 为什么选择 CopyBox v5.0.0？

市面上许多剪贴板工具要么基于 Electron 动辄占用数百 MB 内存，要么强制绑定云账号同步导致 API Key、密码与工作文档面临外泄风险。**CopyBox v5.0.0** 坚持纯 Rust 原生开发，将极致性能、零联网隐私与高频效率融于一体：

- **极致轻量与零依赖**：单文件仅 **`4.0 MB`**，静默后台工作集仅 **`~0.1 MB`**，不依赖 WebView2 / .NET / VC++ 运行库，冷启动约 10 毫秒级响应。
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

### 📁 便携数据目录结构
```text
CopyBox/
├── CopyBox.exe           # 主程序（单文件 3.9 MB，零外部依赖）
├── settings.json         # 用户偏好、自动化规则与快捷键配置
├── clipboard.db          # SQLite 数据库（剪贴板历史、标签、常用短语，WAL 模式）
├── images/               # 图片缓存目录（<64位sha256>.png）
└── Wallpapers/           # 自定义背景壁纸缓存目录
```

---

<br/>

# 🇺🇸 English

## ✨ What's New in v5.0.0

**CopyBox v5.0.0** is a major milestone built around **fast clipboard capture, reusable snippets & global text expansion, and offline privacy automation** — still packed into a **`4.0 MB`** zero-dependency single executable with **`~0.1 MB`** idle RAM and **100% offline local storage**:

1. **⭐ Dedicated Snippets Workbench (`Clipboard | Snippets` Unified Tabs)**:
   - Manage reusable text snippets, dynamic macro templates (`{{date}}`, `{{time}}`, `{{clipboard}}`, `{{cursor}}` caret placement, `{{input:Field}}` prompt dialogs, `{{uuid}}`), multi-step **Queue Groups**, and pinned favorites in one place — with folder organization, usage counts, Pinyin search, and live cross-folder alias conflict detection.
2. **⚡ Global Text Expander (`;;alias + Space`)**:
   - Type your configurable prefix + alias + Space in any Windows app to expand snippets and dynamic macros inline without even opening CopyBox.
3. **🤖 Smart Auto-Rules Engine & Sensitive Burn-After-Reading**:
   - One-click built-in automations: auto-strip URL tracking params (`utm_*`, `spm`, etc.), auto-merge PDF broken line wraps, and auto-tag by source app (IDE / Terminal / Browser);
   - Add, edit, and toggle custom process/keyword/regex rules (tag, clean URL, or auto-pin);
   - Auto-expire unpinned sensitive secrets (API keys, passwords, tokens) after 2 / 5 / 15 minutes with live countdown badges.
4. **🎨 Redesigned Cards, 3-Tier Density Cycling & Row-Adaptive Wide Grid**:
   - Content-first card layout with quiet stationary footers and floating hover toolbars;
   - Cycle **Comfortable / Compact / Single-Line** densities from the toolbar, enjoy zero-wasted-space row-adaptive 1/2/3-column wide grids, and clean empty states with one-click filter reset.
5. **📌 Universal Pin-to-Screen (True Alpha R-Corners, 8-Way Resize & Themed Context Menu)**:
   - Pin any non-file card (Text, Code, Link, Color, Image, or Snippet) always-on-top (`S`) with `UpdateLayeredWindow` anti-aliased rounded corners, 8-edge free resizing, live text reflow & scrollbars, opacity/font wheel controls, multi-monitor work-area clamping, and a themed Direct2D right-click menu.
6. **🪟 Unified Direct2D Themed Popup & Tray Menus**:
   - Card, tag, pin-window, and system-tray context menus are all rendered natively in Direct2D matching your active Light/Dark theme, with safe-triangle submenus and keyboard navigation.
7. **📥 100% Offline Read-Only Ditto (`Ditto.db`) Migration**:
   - Import clipboard history, images (`PNG`/`CF_DIB`/`CF_DIBV5`), files (`CF_HDROP`), pinned items, quick-paste notes, and groups (mapped to CopyBox custom tag groups) directly from `Ditto.db` without ever modifying the source file — with WAL snapshot lock handling, automatic deduplication, and history-limit protection.
8. **🔐 AES-256-GCM Encrypted Backups & Offline QR LAN Drop (Custom Fixed Token #16)**:
   - Export/import tags, snippets, auto-rules, and settings in plaintext or password-protected AES-256-GCM archives on a background thread;
   - Offline QR code generation plus zero-install Phone-to-PC LAN transfer now supporting optional persistent fixed/custom access tokens with instant hot-swap, auth-before-body DoS protection, and mobile 403 expiration alerts.
9. **🧭 6-Section Settings Anchor Strip, Dual-Track Task Scheduler Autostart (#28) & Stability Overhaul**:
   - Jump instantly between General / Appearance / Guard / Rules / Storage / About alongside live settings search;
   - Bulletproof Windows autostart supporting **Task Scheduler (`\CopyBoxAutoStart`) + Registry dual-track**, auto-clearing `StartupApproved` disable bits, UAC Split-Token / `RUNASADMIN` detection, boot tray-icon retry, and live Settings diagnostics with one-click switch/repair;
   - Full mouse drag-selection & `Ctrl+A/C/X/V` across all text inputs, optional hidden tray icon with anti-lockout fallback, Excel/Explorer non-focus-stealing fixes, serialized paste engine, true LRU caches, and one-click SQLite `VACUUM`.

---

## 🌟 Core Highlights

- **Ultra-Lightweight Native Rust**: `4.0 MB` standalone `.exe`, `~0.1 MB` idle working set, zero runtime installs (no Electron, no WebView2, no `.NET`).
- **100% Offline & Privacy-First**: Zero network calls or telemetry; automatic sensitive data masking (`👁` to peek, pastes raw plaintext), password-manager blacklist, fullscreen gaming DND, and burn-after-reading timers.
- **3 Adaptive Window Modes**: Edge-docked **Sidebar Drawer** (left/right dock, edge hover dwell), **Centered Wide Grid**, and **Follow-Cursor / Text-Caret Popup** with Per-Monitor V2 HiDPI support.
- **Zero-Dependency Pinyin & Structured Search**: Instant CJK Pinyin initials + `@app`, `#tag`, `/regex/`, `@today`/`@7d`/`date:30d`, plus built-in offline `Windows.Media.Ocr` image text search.
- **Sequential Copy & Paste Queue**: Collect with `Ctrl+Alt+C`, paste step-by-step with `Ctrl+Alt+V` (or hold `Ctrl+Alt` and tap `V`) using a zero-focus floating HUD with auto `Tab`/`Enter` form fill and step-back undo.
- **7 Themes & True Transparency**: System Auto / Dark / Light / Aurora / Sunset / Ocean / Custom Wallpaper, Windows 11 native Mica/Acrylic backdrops, and smooth `0%–85%` real background opacity.

---

## 🚀 Build from Source (v5.0.0 Rust Native)

```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
cargo test --workspace
cargo build -p copybox-app --release
```

The zero-dependency executable is built to `copybox-rs/target/release/CopyBox.exe` (and staged at `publish/CopyBox.exe`).

---

## 🤝 License

Open-sourced under the [MIT License](LICENSE).
