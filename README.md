<div align="center">

# CopyBox 📦 v5.2.2

**纯 Rust 原生打造的 Windows 10 / 11 (x64 & 32 位 x86) 极简剪贴板管理器、常用短语工作台与桌面效率抽屉 — 剪贴板数据 100% 本地离线，零依赖单文件。**  
*A blazingly fast, zero-dependency, offline-first clipboard manager, reusable snippets workbench & productivity drawer for Windows 10/11 (x64 & 32-bit x86) — built in pure Rust + Win32 / Direct2D 1.1 / DirectWrite.*

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32%20%2F%20Direct2D-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Single File](https://img.shields.io/badge/Single--File-4.6%20MB%20%7C%20~0.04%20MB%20Idle-10B981)](#)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011%20(x64%20%2F%20x86)-0078D4?logo=windows&logoColor=white)](https://microsoft.com/windows)
[![Linux](https://img.shields.io/badge/Linux-X11%20%7C%20Wayland%20(Source%20%2F%20CI)-FCC624?logo=linux&logoColor=black)](#-linux-支持x11--wayland)
[![Release](https://img.shields.io/badge/Release-v5.2.2-success?logo=github&logoColor=white)](https://github.com/1Than499/CopyBox/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Offline First](https://img.shields.io/badge/Privacy-100%25%20Local%20Data-success.svg)](#)

[ **✨ v5.2.2 更新亮点** ](#-v522-更新亮点-whats-new-in-v522) | [ **🇨🇳 简体中文** ](#-简体中文) | [ **🇺🇸 English** ](#-english)

</div>

---

## ✨ v5.2.2 更新亮点 (What's New in v5.2.2)

**CopyBox v5.2.2** 聚焦跨架构普及、单手鼠标快唤、屏幕顶部停靠交互、零依赖版本更新摘要、复制听觉反馈、高频系统焦点打磨与全仓深度稳定性性能优化，全仓 **169 项**自动化测试在 x64 与 32 位 x86 双架构全部通过：

1. **🖱️ 新增单手「鼠标快唤」（长按中键 / 双击中键 / 长按侧键 1 & 2）**：
   - 支持 **长按鼠标中键**、**双击鼠标中键**、**长按鼠标侧键 1（后退）** 与 **长按鼠标侧键 2（前进）** 一键呼出 / 隐藏 CopyBox，并提供 **快 250ms / 适中 350ms / 稳 500ms** 三档长按时长（搭配「跟随鼠标模式」原地即弹即贴）；
   - 原地静止长按才触发、超过 8px 位移立刻判定拖拽放行（不打扰 Figma / CAD / 3D 软件中键平移画布），短按自动精准回放（浏览器开/关标签页与侧键前进后退照常可用）；全屏游戏自动 1ms 瞬时透传，未开启时零常驻鼠标钩子，开启后 `WM_MOUSEMOVE` 零锁纳秒级跳过，丝毫不拖慢高回报率鼠标。
2. **🔔 软件更新检测与下个版本更新摘要（零依赖原生 `WinHTTP`）**：
   - 基于 Windows 原生 `WinHTTP` 静默查询 GitHub Releases（启动 4.5 秒后延迟检查、自动遵循系统代理、0 外部网络库依赖，剪贴板数据依然 100% 本地存储，且可在设置页随时关闭）；
   - 发现新版本时在 **侧边栏（左/右/顶）、居中、跟随鼠标与极简全部视图** 温和展示提醒横幅，点击 **「查看更新摘要」** 可在可滚动弹窗中清晰浏览下个版本的更新要点与对应架构便携包，支持 **前往下载 / 跳过此版 / 稍后提醒**；设置页「关于与更新」同步提供自动检测开关与手动 **「检查更新」** 按钮。
3. **🖥️ 全新适配 Windows 10 / 11 32 位系统（x86 原生构建）**：
   - 完整修复 32 位指针宽度、内存计数 ABI 与 Win32 消息参数差异，显式嵌入 `RT_MANIFEST`（防 UAC VirtualStore、启用长路径感知）并启用大地址感知 **`PE32 (LAA=True)`**，新增零外部 DLL 依赖的 32 位绿色便携版（`CopyBox-v5.2.2-Windows-x86-Portable.zip`），32 位老机型同样毫秒级启动。
4. **⬆️ 侧边栏新增「顶部屏幕停靠」+ 横屏多列自适应布局**：
   - 侧边栏停靠方向升级为 **左侧 / 右侧 / 顶部** 三向可选；切换为顶部停靠后自动启用横屏 1~5 列自适应卡片网格、极简 2~4 列网格、顶直底圆透明圆角、屏幕顶边悬停唤出防误触及下边缘自由拖拽调高。
5. **🎵 新增「成功复制提示音」独立开关**：
   - 成功捕获新剪贴板条目时触发柔和清脆的原生双音合成提示音（与粘贴音效独立控制、内置 220ms 防抖与零外部音频文件依赖），操作反馈更直观。
6. **📌 托盘图标三态自定义（#38）+ 常用短语触发前缀配置与编辑免误触（#37）**：
   - 托盘图标升级为 **「始终显示 / 窗口可见时隐藏 / 始终隐藏」** 三态（含防锁死兜底）；
   - 设置与常用板块直达配置快输触发前缀（默认 `;;`），编辑常用短语弹窗期间切换外部窗口不再截断快捷输入。
7. **🛡️ Win10 资源管理器搜索框 / 路径栏焦点保护与全仓深度稳健性/性能优化**：
   - 修复光标停留在 Win10 文件管理器搜索框（`SearchEditBoxWrapperClass`）或路径栏（`Address Band Root`）时按 `Alt+V` 点选卡片丢失焦点的异常，加固 `Alt` 菜单掩码与 `VV` 退格清除；
   - 同步落地多列极简网格与更新摘要 DirectWrite 测高缓存、零堆分配设置搜索与文本高亮、常驻单线程音频播放、SQLite 分类索引短路，以及鼠标快唤快速松手防粘滞、UIPI 提权窗口透传、更新 URL 严格校验与全量备份快照原子导出等深度加固。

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

[![Download Portable x64 Zip](https://img.shields.io/badge/下载%2064位便携包-CopyBox--v5.2.2--x64--Portable.zip-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.2/CopyBox-v5.2.2-Windows-x64-Portable.zip)  
[![Download Portable x86 Zip](https://img.shields.io/badge/下载%2032位便携包-CopyBox--v5.2.2--x86--Portable.zip-6366F1?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.2/CopyBox-v5.2.2-Windows-x86-Portable.zip)  
[![Direct EXE](https://img.shields.io/badge/直接下载%2064位单文件-CopyBox.exe%20(v5.2.2%20%C2%B7%204.6MB)-10B981?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v5.2.2/CopyBox.exe)

*(所有历史版本可在 [📦 GitHub Releases](https://github.com/1Than499/CopyBox/releases) 查阅与下载)*

</div>

---

# 🇨🇳 简体中文

## 🌟 为什么选择 CopyBox v5.2.2？

市面上许多剪贴板工具要么基于 Electron 动辄占用数百 MB 内存，要么强制绑定云账号同步导致 API Key、密码与工作文档面临外泄风险。**CopyBox v5.2.2** 坚持纯 Rust 原生开发，将极致性能、本地隐私守护与高频效率融于一体：

- **极致轻量与零依赖**：单文件仅 **`4.6 MB`**，静默后台工作集仅 **`~0.04 MB`**（两段休眠自动回收渲染面与缓存），不依赖 WebView2 / .NET / VC++ 运行库，冷启动约 10–15 毫秒级响应。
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

- **语言与架构**：纯 [Rust](https://www.rust-lang.org/) 六包 Workspace（`copybox-core` / `copybox-platform` / `copybox-win` / `copybox-linux` / `copybox-ui` / `copybox-app`）
- **Windows 渲染与系统层**：原生 **Win32 + Direct2D 1.1 + DirectWrite + WIC + `UpdateLayeredWindow`**、COM OLE 拖放、IMM32 输入法跟随、`Windows.Media.Ocr` 离线识图、DWM Mica/Acrylic、Per-Monitor V2 HiDPI
- **Linux 渲染与系统层**：纯 Rust **`tiny-skia` + `cosmic-text` + `x11rb` + `wayland-client` + `wlr-layer-shell` + `wlr-data-control` + `ksni`**（零外部桌面 `.so` 依赖，基础基线 `glibc >= 2.31`）
- **本地存储**：`rusqlite (bundled)` 静态内嵌 SQLite 3（WAL 模式）与 `aes-gcm` 加密备份

```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
cargo test --workspace
cargo build -p copybox-app --release
```

编译产物位于 `copybox-rs/target/release/CopyBox.exe`（发布副本同步位于 `publish/CopyBox.exe`）。

### 🐧 Linux 支持（X11 & Wayland）

- **X11 桌面环境**：完整支持透明圆角窗口、全局快捷键、XFixes 后台剪贴板监听、跨窗口自动粘贴与贴边抽屉。
- **Wayland 桌面环境**：KDE / Hyprland / Sway 等支持 `wlroots` 协议的合成器启用 `wlr-layer-shell` 贴边停靠与 `wlr-data-control` 后台剪贴板监听；GNOME 自动降级为居中窗口模式。Wayland 下推荐在桌面设置中绑定 `copybox --toggle` 全局快捷键。
- **一键构建与跨发行版打包**：运行以下脚本可完成单测、零外部桌面库检查、`--self-test` 自检并产出 `.tar.gz` 便携包、`.deb` 安装包与 `AppImage`（如环境提供 `appimagetool`）；Arch 用户可使用 `copybox-rs/packaging/linux/PKGBUILD`。

```bash
cd copybox-rs
./scripts/build-linux.sh
# 产物输出至 copybox-rs/target/linux-dist/
```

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

## ✨ What's New in v5.2.2

1. **🖱️ One-Handed Mouse Quick-Wake (Hold Middle / Double-Click Middle / Hold Side 1 & 2)**: Toggle CopyBox with a stationary hold on the middle button or Side Button 1/2 (Back/Forward), or a rapid double-click on the middle button, with 3 hold duration presets (`250ms` / `350ms` / `500ms`). Short clicks replay cleanly (browser tab open/close & Back/Forward stay intact), drags beyond 8px pass straight through to CAD/Figma/3D apps, fullscreen games bypass in <1ms, and high-polling `WM_MOUSEMOVE` skips with zero lock contention.
2. **🔔 Built-in Update Checker & Release Summary Viewer (Zero-Dependency `WinHTTP`)**: Quietly checks GitHub Releases 4.5s after launch using native Windows `WinHTTP` (respecting system proxies; clipboard data stays 100% local; toggleable in Settings). Surfaces a subtle non-intrusive banner across Sidebar (Left/Right/Top), Centered, Cursor, and Minimal modes, plus a scrollable release-summary modal with architecture-matched portable package hints and Download / Skip / Remind Later actions.
3. **🖥️ Native 32-Bit Windows 10 / 11 (`x86`) Support**: Fixed 32-bit pointer-width, memory-counter ABI, and Win32 message parameter differences, embedded `RT_MANIFEST` (Per-Monitor V2 + `longPathAware` + UAC `asInvoker`), and shipped a zero-DLL `PE32 (LAA=True)` portable build (`CopyBox-v5.2.2-Windows-x86-Portable.zip`) alongside the 64-bit edition.
4. **⬆️ Top-Edge Sidebar Docking & Adaptive Wide Multi-Column Layout**: Sidebar docking now supports **Left / Right / Top** edges — Top dock switches seamlessly to a 1–5 column adaptive grid (2–4 columns in Minimal mode), flat-top rounded-bottom transparent corners, top-edge hover reveal, and bottom-edge height dragging.
5. **🎵 Independent Copy-Captured Sound Feedback**: Plays a crisp, unobtrusive dual-tone chime whenever a new clipboard item is captured (independent from paste sound, 220ms debounced, synthesized in memory with zero external audio assets).
6. **📌 Three-State Tray Visibility (#38) & Custom Snippet Prefix + Safe Editing (#37)**: Choose between Always Show / Hide While Visible / Always Hide for the tray icon (with anti-lockout safety), configure the global snippet expansion prefix (`;;` by default) right in Settings or Snippets, and switch windows freely while editing snippets without shortcut interference.
7. **🛡️ Windows 10 Explorer Focus Guard & Deep Stability / Performance Hardening**: Preserves keyboard focus inside Windows 10 File Explorer's search box (`SearchEditBoxWrapperClass`) and address bar (`Address Band Root`) under `Alt+V`, hardens `Alt` menu suppression and `VV` cleanup, and adds cached multi-column Minimal & update-summary DirectWrite metrics, zero-allocation search/highlight paths, persistent single-thread audio worker, SQLite category indexes, anti-stuck mouse-wake release handling, UIPI passthrough, and atomic full-data ZIP snapshots.

---

## 🌟 Core Highlights

- **Ultra-Lightweight Native Rust**: `4.6 MB` standalone `.exe`, `~0.04 MB` idle working set (with 2-stage hibernation), zero runtime installs (no Electron, no WebView2, no `.NET`).
- **100% Offline & Privacy-First**: Zero network calls or telemetry; automatic sensitive data masking (`👁` to peek, pastes raw plaintext), password-manager blacklist, fullscreen gaming DND, and burn-after-reading timers.
- **3 Adaptive Window Modes**: Edge-docked **Sidebar Drawer** (left/right dock, edge hover dwell), **Centered Wide Grid**, and **Follow-Cursor / Text-Caret Popup** with Per-Monitor V2 HiDPI support.
- **Zero-Dependency Pinyin & Structured Search**: Instant CJK Pinyin initials + `@app`, `#tag`, `/regex/`, `@today`/`@7d`/`date:30d`, plus built-in offline `Windows.Media.Ocr` image text search.
- **Sequential Copy & Paste Queue**: Collect with `Ctrl+Alt+C`, paste step-by-step with `Ctrl+Alt+V` (or hold `Ctrl+Alt` and tap `V`) using a zero-focus floating HUD with auto `Tab`/`Enter` form fill and step-back undo.
- **7 Themes & True Transparency**: System Auto / Dark / Light / Aurora / Sunset / Ocean / Custom Wallpaper, Windows 11 native Mica/Acrylic backdrops, and smooth `0%–85%` real background opacity.

---

## 🚀 Build from Source (v5.2.2 Rust Native)

```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
cargo test --workspace
cargo build -p copybox-app --release
```

The zero-dependency executable is built to `copybox-rs/target/release/CopyBox.exe` (and staged at `publish/CopyBox.exe`).

### 🐧 Linux Support (X11 & Wayland)

- Pure-Rust backend (`tiny-skia` + `cosmic-text` + `x11rb` + `wayland-client` + `wlr-layer-shell` + `wlr-data-control` + `ksni`) with zero external desktop `.so` dependencies (`glibc >= 2.31`).
- **X11**: Full rounded transparent windows, global hotkeys, `XFixes` background clipboard monitoring, cross-window paste, and edge-docked sidebar.
- **Wayland**: `wlr-layer-shell` edge docking and `wlr-data-control` clipboard monitoring on KDE / Hyprland / Sway; GNOME automatically falls back to centered mode. Binding `copybox --toggle` in desktop shortcuts is recommended.
- Build and package `.tar.gz` / `.deb` / `AppImage` (Arch `PKGBUILD` included at `copybox-rs/packaging/linux/PKGBUILD`):

```bash
cd copybox-rs
./scripts/build-linux.sh
# Outputs staged in copybox-rs/target/linux-dist/
```

---

## 🤝 License

Open-sourced under the [MIT License](LICENSE).
