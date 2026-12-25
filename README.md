<div align="center">

# CopyBox 📦 v5.2.1 (v5.2.🎄 圣诞特别版)

**纯 Rust 原生打造的 Windows 10 / 11 极简剪贴板管理器、常用短语工作台与桌面效率抽屉 — 100% 本地离线，零依赖单文件。**  
*A blazingly fast, zero-dependency, 100% offline clipboard manager, reusable snippets workbench & productivity drawer for Windows 10/11 — built in pure Rust + Win32 / Direct2D 1.1 / DirectWrite.*

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32%20%2F%20Direct2D-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Single File](https://img.shields.io/badge/Single--File-4.5%20MB%20%7C%20~0.1%20MB%20Idle-10B981)](#)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D4?logo=windows&logoColor=white)](https://microsoft.com/windows)
[![Release](https://img.shields.io/badge/Release-v5.2.1%20%F0%9F%8E%84-success?logo=github&logoColor=white)](https://github.com/1Than499/CopyBox/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Offline First](https://img.shields.io/badge/Privacy-100%25%20Offline-success.svg)](#)

[ **🎄 v5.2.1 圣诞特别版** ](#-v521-v52-圣诞特别版更新亮点-whats-new-in-v521) | [ **🇨🇳 简体中文** ](#-简体中文) | [ **🇺🇸 English** ](#-english)

</div>

---

## 🎄 v5.2.1 (`v5.2.🎄` 圣诞特别版) 更新亮点 (What's New in v5.2.1)

**CopyBox v5.2.1（UI 圣诞彩蛋版本 `v5.2.🎄`）** 集中落地社区反馈的十大高频刚需进化，覆盖图像无损透明通道、富文本双态持久化、主界面直达自定义分类与 14 项快捷按钮、极简左轨焕新减负、KeePass 置顶窗口守卫、跨板块联搜与全量数据 ZIP 一键备份，并通过全仓 **152 项**自动化单测与深度渲染热路径优化：

1. **🖼️ 透明圆角截图无损保真（粘贴 WPS / Office / 浏览器不再发白）**：
   - 重构图像捕获与写回引擎：同步保留完整 Alpha 通道 `PNG` 与 `CF_DIBV5` 格式，内置 CRC-32 损坏防呆与超大位图安全回退；圆角截图或透明 PNG 粘贴至深色文档/画布边缘丝滑抗锯齿，彻底告别刺眼白底直角。
2. **📝 富文本原格式持久化（HTML / RTF · LZ4 压缩）+ 卡片内「原格式 | 纯文本」一键切换**：
   - 支持保存 Office / 网页 / 飞书等富文本排版与着色（LZ4 高效压缩存储，可配单条上限与保留条数及一键清理缓存）；
   - 含富文本的卡片内直接提供紧凑 **`原格式 | 纯文本`** 切换胶囊（与文件四态体验统一），按需一键保留排版或剥离格式；同步新增独立 **「链接」** 分类（网址不再混杂纯文本列表），并补齐 `Ctrl+`` ` 快捷键码与「唤出自动恢复默认列表」开关。
3. **🎨 主界面直达自由定制（自定义/改名分类 + 14 项快捷功能按钮）**：
   - 搜索栏与分类栏右侧新增直达 **`✎` 编辑入口**，无需翻找设置即可直接改名内置分类、点击 **`+ 添加`** 新建智能分类（按关键词/来源应用/标签/基础类型自动匹配，全留空也能按按钮名智能归类）；
   - 搜索框旁快捷功能按钮从固定 4 项扩展为 **14 项自由勾选与排序**（卡片密度、多选批量、外部连选、草稿本、暂停监听、原格式/纯文本、敏感打码、来源显示风格、轮换窗口模式、悬停预览、免打扰、跨板块联搜、提示音效、清空剪贴板），极窄屏自动折行不拥挤。
4. **🪶 极简模式左轨清爽重构（9 键呼吸留白 + 独立「极简」开关）+ 全模式右侧实机来源图标**：
   - 极简模式卡片增加柔和清晰的边框与间距分隔，告别纯白/纯黑卡片糊成一片；
   - 左侧图标轨精简重构为 **三段式 9 键呼吸布局**（顶部 `🔍 搜索` | 中部 `📋 全部` + 极简精选分类 + `🏷 更多分类与标签` + `★ 常用` | 底部 `⋯ 更多` + `📌 固定` + `◰ 退出极简`），并与常规模式分类栏彻底解耦——在分类管理行内点 **「极简」** 胶囊即可独立决定哪些分类直接固定在左轨；
   - 极简模式设置新增来源图标开关；常规「舒适 / 紧凑 / 单行」三模式同步新增 **「卡片来源：右侧应用图标 / 下方文字」** 自由切换。
5. **🔐 KeePass 等置顶密码窗智能守卫 + 居中独立固定 + 置顶/常用防误删确认**：
   - 新增智能 `TOPMOST` Z-Order 守卫引擎：打开 KeePass 等置顶密码对话框输入密码时，CopyBox 自动稳压在最前方绝不被遮挡（并内置防争抢抖动保护）；
   - 居中模式顶栏补齐独立固定按钮；删除置顶卡片或常用短语弹出二次确认弹窗（支持多选全选与「仅删普通项，保留置顶」防手滑）。
6. **🔍 跨板块联搜 + 悬浮「回到顶部 `↑`」+ 全量数据 `.zip` 一键导入/导出**：
   - **剪贴板 ↔ 常用板块联动搜索**（设置可自由开关）：搜一次同步呈现两边命中结果并支持一键跳转查看全部；
   - 滚动浏览长历史列表时右下角自动浮现 **「回到顶部 `↑`」** 悬浮按钮（自动避让底部 Toast）；
   - 设置 → 存储新增 **「导出全部数据 (.zip) / 导入全部数据 (.zip)」**：纯 Rust 零依赖流式打包数据库、全部原图、富文本、常用短语、标签、可读 CSV/JSON 及便携设置 `settings.json`，导入时防 Zip 炸弹/路径穿越、无损去重合并并自动恢复偏好配置（严格保护本机存储路径与自启状态）。
7. **⚡ 深度安全审计与 60FPS 渲染热路径优化**：
   - 新增 DirectWrite 测宽热缓存与短文本 UTF-16 栈缓冲零分配、消除极简 2s 周期空刷与滚轮边界空刷、消灭 1000Hz 悬停热路径 `UiAction` 克隆与每帧重复全屏 `Clear`、单卡敏感掩码切换 O(1) 单行重测；全仓 **`152 / 152`** 自动化测试全绿、Release 0 警告，单文件 `4.54 MB`，实机静默后台工作集仅 **`0.12 MB`**。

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

[![Download Portable Zip](https://img.shields.io/badge/下载便携压缩包-CopyBox--v5.2.1--Portable.zip-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.1/CopyBox-v5.2.1-Windows-x64-Portable.zip)  
[![Direct EXE](https://img.shields.io/badge/直接下载单文件-CopyBox.exe%20(v5.2.1%20%F0%9F%8E%84%20%C2%B7%204.5MB)-10B981?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.1/CopyBox.exe)

*(所有历史版本可在 [📦 GitHub Releases](https://github.com/1Than499/CopyBox/releases) 查阅与下载)*

</div>

---

# 🇨🇳 简体中文

## 🌟 为什么选择 CopyBox v5.2.1？

市面上许多剪贴板工具要么基于 Electron 动辄占用数百 MB 内存，要么强制绑定云账号同步导致 API Key、密码与工作文档面临外泄风险。**CopyBox v5.2.1** 坚持纯 Rust 原生开发，将极致性能、零联网隐私与高频效率融于一体：

- **极致轻量与零依赖**：单文件仅 **`4.5 MB`**，静默后台工作集仅 **`~0.12 MB`**（两段休眠自动回收渲染面与缓存），不依赖 WebView2 / .NET / VC++ 运行库，冷启动约 10–15 毫秒级响应。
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
├── CopyBox.exe           # 主程序（单文件 4.5 MB，零外部依赖）
├── settings.json         # 用户偏好、自动化规则与快捷键配置
├── clipboard.db          # SQLite 数据库（剪贴板历史、标签、常用短语，WAL 模式）
├── images/               # 图片缓存目录（<64位sha256>.png）
└── Wallpapers/           # 自定义背景壁纸缓存目录
```

---

<br/>

# 🇺🇸 English

## 🎄 What's New in v5.2.1 (`v5.2.🎄` Holiday Edition)

1. **🖼️ Lossless Transparent Rounded PNG Paste (Zero White Corners)**: Preserves full alpha channels via dual `PNG` + `CF_DIBV5` writes with CRC-32 corruption fallback so transparent rounded screenshots paste seamlessly onto dark WPS / Office / browser canvases without opaque white corners.
2. **📝 Persistent Rich Text (HTML/RTF · LZ4) + Per-Card `Rich | Plain` Toggle & Dedicated `Link` Category**: Stores rich formatting compressed with LZ4, lets you switch `Rich` vs `Plain` right inside each card, separates URLs into a dedicated `Link` filter, and adds `Ctrl+`` ` hotkey support plus an optional Reset-View-on-Show toggle.
3. **🎨 Direct Main-View Customization (Smart Custom Categories + 14 Quick Toolbar Buttons)**: Click inline `✎` buttons right beside the search bar & category bar to rename built-ins, add custom smart filter buttons (keyword/app/tag/type rules), and freely pick & reorder from **14** quick action buttons.
4. **🪶 Refined 9-Key Minimal Rail (Independent `Mini` Toggle) + Right-Side Source Icons Across All Modes**: Crisp card borders in Minimal Mode, uncluttered 3-zone 9-key left rail (`Search` | `All`, curated filters, `Tags/More Filters`, `Snippets` | `More`, `Pin`, `Exit Minimal`) decoupled from standard categories via per-row `Mini` toggles, and switchable right-side real app icons across both Minimal and Classic layouts.
5. **🔐 Smart Topmost Guard for KeePass + Pinned Centered Mode & Safe Delete Guard**: Automatically rises cleanly above `WS_EX_TOPMOST` password dialogs (such as KeePass) with anti-fight hysteresis, adds a dedicated Pin button to Centered Mode's header, and protects pinned/snippet items with two-step delete confirmation (including select-all and "Delete Unpinned Only").
6. **🔍 Cross-Tab Linked Search, Floating Back-to-Top `↑` & 1-Click Full-Data `.zip` Backup/Restore**: Search Clipboard & Snippets simultaneously with live cross-tab hits, jump back to top with a floating `↑` button, and export/import full archives (`clipboard.db`, original images, rich text, snippets, tags, readable CSV/JSON, and portable `settings.json`) with Zip-bomb/ZipSlip guards and local-path preservation.
7. **⚡ Deep Stability & 60FPS Render Hot-Path Optimization**: Added DirectWrite width caching, stack-allocated UTF-16 buffers, eliminated idle 2s repaints in Minimal Mode, zero-work boundary wheel handling, reference-checked 1000Hz hover dedup, and O(1) single-row sensitive-mask invalidation — backed by **152 / 152** passing workspace tests (`4.54 MB` single EXE, `~0.12 MB` idle working set).

---

## 🌟 Core Highlights

- **Ultra-Lightweight Native Rust**: `4.5 MB` standalone `.exe`, `~0.12 MB` idle working set (`~2.4 MB` private bytes with 2-stage hibernation), zero runtime installs (no Electron, no WebView2, no `.NET`).
- **100% Offline & Privacy-First**: Zero network calls or telemetry; automatic sensitive data masking (`👁` to peek, pastes raw plaintext), password-manager blacklist, fullscreen gaming DND, and burn-after-reading timers.
- **3 Adaptive Window Modes**: Edge-docked **Sidebar Drawer** (left/right dock, edge hover dwell), **Centered Wide Grid**, and **Follow-Cursor / Text-Caret Popup** with Per-Monitor V2 HiDPI support.
- **Zero-Dependency Pinyin & Structured Search**: Instant CJK Pinyin initials + `@app`, `#tag`, `/regex/`, `@today`/`@7d`/`date:30d`, plus built-in offline `Windows.Media.Ocr` image text search.
- **Sequential Copy & Paste Queue**: Collect with `Ctrl+Alt+C`, paste step-by-step with `Ctrl+Alt+V` (or hold `Ctrl+Alt` and tap `V`) using a zero-focus floating HUD with auto `Tab`/`Enter` form fill and step-back undo.
- **7 Themes & True Transparency**: System Auto / Dark / Light / Aurora / Sunset / Ocean / Custom Wallpaper, Windows 11 native Mica/Acrylic backdrops, and smooth `0%–85%` real background opacity.

---

## 🚀 Build from Source (v5.2.1 Rust Native)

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
