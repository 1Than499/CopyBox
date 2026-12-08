<div align="center">

# CopyBox 📦 v3.1.5

**面向 Windows 10 / 11 的现代化贴边毛玻璃效率抽屉 & 100% 纯本地离线隐私剪贴板管理器。**  
*A blazingly fast, privacy-first, 100% local clipboard manager & productivity drawer for Windows 10/11 built with .NET 8 & modern Fluent Design.*

[![.NET 8](https://img.shields.io/badge/.NET-8.0-512BD4?logo=dotnet&logoColor=white)](https://dotnet.microsoft.com/)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D4?logo=windows&logoColor=white)](https://microsoft.com/windows)
[![Release](https://img.shields.io/badge/Release-v3.1.5-success?logo=github&logoColor=white)](https://github.com/1Than499/CopyBox/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Offline First](https://img.shields.io/badge/Privacy-100%25%20Offline-success.svg)](#)

[ **✨ v3.1.5 效率进化说明** ](#-v315-版本更新说明-whats-new-in-v315) | [ **🇨🇳 简体中文** ](#-简体中文) | [ **🇺🇸 English** ](#-english)

</div>

---

## ✨ v3.1.5 版本更新说明 (What's New in v3.1.5)

### 1. 🔄 重复复制自动合并置顶 + 历史保留上限 & 孤立图片清理
- **自动去重顶置**：默认开启“重复复制相同内容时自动置顶合并”，按 `Sha256` 识别相同内容并将原记录（完整保留置顶与标签归类）刷新顶置到最前，避免列表被重复卡片刷屏；
- **智能历史瘦身**：可在设置中自由设定未置顶历史上限（`200 / 500 / 1000 / 2000 / 不限制`），超出上限自动淘汰最旧的非置顶未归类记录，并联动删除磁盘 `images/` 中的孤立无引用截图文件。

### 2. 🔑 隐私应用黑名单自由扩展
- 界面开放密码管理器自动忽略开关与 **自定义隐私黑名单进程输入框**（逗号分隔，无需 `.exe`），命中黑名单窗口复制内容直接跳过，不留任何痕迹。

### 3. 🎨 卡片智能微增强 & 📌 轻量屏幕贴图 (Pin Screen)
- **色值预览与链接直达**：识别 `#HEX` / `RGB(A)` 色值时自动在卡片顶栏渲染圆角小色块；识别 HTTP(S) 单行链接时提供 `🌐` 默认浏览器一键直达；
- **纯文本粘贴与 JSON 格式化**：支持 `Shift + Enter` 或右键「纯文本去格式贴入」去除多余空行与格式；JSON 卡片支持右键「✨ 格式化 JSON 并复制」；
- **桌面悬浮屏幕贴图**：图片卡片点击 `📍` 或右键「钉在屏幕上」，弹出无边框置顶透明小窗（左键拖拽、滚轮缩放 `25%~350%`、`Ctrl + 滚轮` 调透明度、双击/`Esc` 关闭即彻底释放内存）。

### 4. ⚡ 交互式填空模板变量 `{{input:字段名}}`
- 模板宏扩展支持 `{{input:字段名}}` 与带默认值语法 `{{input:字段名=默认值}}`，粘贴或复制触发时自动弹出极简参数输入框，确认后单遍安全替换并精准贴回原目标窗口。

### 5. ⌨️ 自定义快捷动作全局热键 + 看板一键系统开关
- **快捷动作独立热键**：新建自定义快捷动作可录制独立全局组合键（如 `Ctrl+Alt+S`），随时按键触发唤醒；
- **系统看板实用拓展**：新增 **Windows 深/浅色切换**、**默认麦克风静音/取消静音**、**清空系统剪贴板** 三个轻量原生矢量磁贴。

### 6. 🔍 历史旧图批量离线 OCR 补全索引 + 标签/配置精选包导出导入
- **批量旧图补索引**：设置页新增后台低并发「🔍 旧图离线 OCR 补全索引」（支持实时进度与随时取消），补齐历史旧图识别文本后立即支持以文搜图；
- **精选配置跨机迁移**：支持一键导出 `.copybox.json` 精选包（含自定义标签分组、置顶与标签短语模板、自定义动作及核心偏好），并在新机器合并导入，无需搬运海量截图库。

---

<p align="center">
  <img src="assets/v3_clipboard_ocr.jpg" alt="CopyBox v3.0.0 剪贴板中心与离线OCR提取" width="31%" style="border-radius: 12px; margin-right: 1.5%; box-shadow: 0 8px 30px rgba(0,0,0,0.18);" />
  <img src="assets/v3_lan_sync_qr.png" alt="CopyBox v3.0.0 局域网离线双向快传" width="31%" style="border-radius: 12px; margin-right: 1.5%; box-shadow: 0 8px 30px rgba(0,0,0,0.18);" />
  <img src="assets/v3_settings_mica.jpg" alt="CopyBox v3.0.0 偏好设置与Win11云母/亚克力材质" width="31%" style="border-radius: 12px; box-shadow: 0 8px 30px rgba(0,0,0,0.18);" />
</p>
<p align="center">
  <em>左图：v3.0.0 剪贴板中心（离线 OCR 提取文字、手机快传卡片、自定义标签分组） &nbsp;|&nbsp; 中图：局域网离线双向快传（手机免安装扫码秒传文字与图片） &nbsp;|&nbsp; 右图：偏好设置（Win11 云母/亚克力原生材质、微触感音效、6 大主题与透明度）</em>
</p>

<div align="center">

### 📥 绿色便携免安装版下载 (小白与普通用户推荐)
无需安装 Git，也不需要复杂的开发环境，解压即用，数据默认随程序根目录便携存储，不写系统注册表：

[![Download Portable Zip](https://img.shields.io/badge/下载便携压缩包-CopyBox--v3.1.5--Portable.zip-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v3.1.5/CopyBox-v3.1.5-Windows-x64-Portable.zip)  
[![Direct EXE](https://img.shields.io/badge/直接下载单文件-CopyBox.exe%20(v3.1.5)-10B981?style=for-the-badge&logo=powershell&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v3.1.5/CopyBox.exe)

*(历史版本可通过顶部 **Branches** 切换查看对应分支，或查阅右侧 [📦 GitHub Releases 发行版列表](https://github.com/1Than499/CopyBox/releases))*

</div>

---

# 🇨🇳 简体中文

## 🌟 为什么选择 CopyBox 3.1.5？

在日常使用 Windows 时，自带的剪贴板历史经常呼出迟缓、图片加载卡顿、缺少快速搜索和常用内容置顶功能；而市面上大多数第三方剪贴板工具不仅体积臃肿（基于 Electron 动辄占用几百兆内存），甚至强制捆绑云端同步，让密码、API Token、私信记录等极度敏感的数据面临泄露风险。

**CopyBox 3.1.5 全面进化**，它不仅是一个极速轻量的离线隐私剪贴板，更是 Windows 桌面边缘优雅的 **多屏自适应生产力抽屉**：
1. **绝对隐私，100% 纯本地离线 + 敏感信息自动遮罩**：不发起任何网络请求、不收集任何用户遥测，所有历史数据物理留存在本地磁盘；自动识别 API Key、密码、银行卡、身份证、手机号并在卡片上安全打码，防止录屏、投屏或旁人窥屏泄密；
2. **多显示器智能跨屏 & 左右贴边自由定制**：支持 **跟随鼠标所在显示器唤醒（智能多屏）** 或 **固定主显示器唤醒**，内置 Per-Monitor DPI 独立缩放适配；支持 **屏幕右侧贴边** 与 **屏幕左侧贴边** 一键切换；
3. **全屏防误触与游戏“免打扰模式”**：自动感知 Direct3D 独占全屏游戏、无边框全屏游戏/视频/演示并暂停鼠标边缘唤醒，杜绝打游戏甩鼠标误触弹窗，同时支持托盘与设置面板一键开启强制免打扰；
4. **开箱即用真便携，数据默认存放在程序根目录**：默认将配置与数据库保存在程序所在根目录，拷入移动硬盘随插随用；同时也支持自由绑定到 **OneDrive / Dropbox / 坚果云** 目录实现零成本私有云同步；
5. **双重视图架构 & 双形态 100% 同源互通**：集成 `[ 📋 剪贴板中心 ]` 与 `[ ⚡ 快捷看板 ]` 药丸切换，支持 v2.0 侧边栏抽屉与 v1.0 经典居中浮窗无缝切换，所有设置实时双向同步；
6. **原生 120FPS 极速性能与刀锋级画质**：100% 纯原生 .NET 8 + WPF 矢量渲染引擎，无第三方重型 UI 库累赘，冷启动飞快，常驻内存极低，毫秒级响应。

---

## ✨ 核心特性一览

### 1. 🗂️ 剪贴板中心 (Clipboard Center)
- **智能内容格式化呈现**：
  - **代码片段**：自动识别 JSON、各类编程语言，采用代码高亮卡片排版；
  - **图片与截图**：自动解析图片分辨率与尺寸（如 `475 × 1030 px`），提供圆角自适应缩略图；
  - **多行文本**：优雅段落排版，智能标注复制来源应用（如 Weixin、Word、Chrome 等）；
- **🔒 敏感信息自动遮罩与单条明文切换**：
  - 自动检测 **API 密钥/Token/JWT**、**密码凭据**、**私钥证书**、**18 位身份证**、**银行卡号**、**手机号**，UI 默认智能打码并显示金色隐私盾牌标签（如 `🛡️ 密钥/Token`）；
  - 点击卡片右上角 **`👁` / `🙈` 按钮**可随时单条预览明文，且**粘贴与复制时始终输出 100% 原始未打码内容**；
- **数字键极限秒贴 (`1~9` / `Alt+1~9`)**：无需移动鼠标，按下对应序号即可瞬间将内容粘入目标光标处；
- **智能分类药丸**：提供 `全部`、`文本`、`图片`、`代码`、`置顶` 快速过滤筛选；
- **即时交互体系**：
  - **右键上下文菜单**：卡片上单击右键立即呼出上下文菜单（置顶、加入队列、复制、切换敏感明文/掩码、删除）；
  - **右上角 `···` 快捷按钮**：平滑展开卡片操作菜单；
  - **钉住置顶**：置顶项目始终固定在最前部；

### 2. ⚡ 快捷看板 (Quick Dashboard)
- **正在播放流媒体控制 (Media Controls)**：
  - 深度集成 Windows SMTC 协议，实时同步当前播放器（网易云音乐、QQ音乐、Spotify 等）的歌曲名、歌手与播放状态，支持上一曲、播放/暂停、下一曲即时操控；
- **核心系统快捷磁贴**：
  - WLAN / 网络设置、蓝牙设备面板、Windows 设置、原生屏幕截图一键触达；
- **自定义快捷动作网格 (Custom Actions)**：
  - 用户可自由添加常用软件、网址、批处理脚本或终端命令；
  - **智能原生图标提取 + 自定义 Emoji**：当目标为应用程序（`.exe`）时，默认自动提取并渲染该程序的原生系统图标；同时支持手动填写自定义 Emoji 图标覆盖；
  - 支持右键点击动作卡片瞬间删除，随心整理工作流；
- **真实系统屏幕亮度双向滑动调节**：
  - 范围 0%~100%，与 Windows 真实亮度保持双向同步；采用独立微胶囊底座与高明度暖金黄太阳矢量图标（`#F59E0B`），在暗夜中清晰醒目；
- **真实系统主音量双向滑动调节与静音控制**：
  - 采用 Windows 原生 `Segoe MDL2 Assets` 矢量字体，支持静音（`\uE74F`）、低音量（`\uE993`）、中音量（`\uE994`）、高音量（`\uE767`）图标动态状态切换，高亮天蓝着色。

---

## 🏆 7 项杀手级生产力与隐私防护功能

| 杀手级特性 | 亮点说明 |
| :--- | :--- |
| 🎮 **全屏防误触与游戏免打扰** | 自动检测全屏游戏（D3D 独占全屏 & 无边框全屏）、全屏视频与 PPT 演示，全屏时自动屏蔽鼠标边缘呼出，彻底告别游戏甩鼠标误触；亦可在托盘菜单一键开启手动免打扰。 |
| 🖥️ **多显示器跨屏与左右贴边** | 支持 **跟随鼠标所在显示器唤醒** 或 **固定主显示器唤醒**（Per-Monitor DPI 自适应），并支持自由切换 **屏幕右侧贴边** 或 **屏幕左侧贴边**。 |
| 🔒 **敏感信息自动遮罩防窥** | 自动识别 API Key/Token、密码、私钥、身份证、银行卡、手机号并在卡片上安全打码，支持 `👁` 按钮单条切换明文，粘贴时始终输出完整原始明文。 |
| 🖱️ **全局拖拽直接粘贴** | 直接按住侧边栏中任意卡片，拖动到聊天框、Word、浏览器、代码编辑器甚至 Windows 资源管理器目录，**松手即自动粘贴或复制文件**，跨窗口交互丝滑流畅。 |
| 🪟 **贴边悬停唤醒与失焦秒收** | 采用毫秒级屏幕左/右边缘热区检测与全局鼠标挂钩。贴边收起后**鼠标移至屏幕贴边侧边缘自动唤出**；未锁定状态下移出或点击外部瞬间智能收起；开启顶栏 📌 图钉后则稳定常驻。 |
| 📑 **顺序连续粘贴流** | 点击卡片上的“连续粘贴”图标即可将多张卡片加入流水线队列。切换到目标文档后，**只需连续按下 `Ctrl + V`**，便会按加入顺序依次粘贴出每一条内容，批量填表与整理文档的终极利器！ |
| 📝 **快捷看板随手记便签** | 侧边栏常驻轻量随手记草稿板。随手记录临时密码、备忘电话、零碎灵感，**软件关闭或电脑重启后自动持久化恢复**，无需频繁新建记事本。 |

---

## 🎨 6 大高级预设主题、自定义壁纸与真背景透明度调节

CopyBox 3.0.0 拥有精心打磨的 Fluent 视觉系统，在双形态设置中心均提供完整一致的外观定制：

1. 🌙 **深色模式 (Dark)**：经典极夜蓝黑，深沉护眼，高对比度；
2. ☀️ **明亮模式 (Light)**：象牙冷白，纯净素雅，浅灰底盘彻底告别黑块；
3. 🌌 **极光夜空 (Aurora)**：孔雀墨蓝底色与荧光极光绿（`#10B981`）强调色；
4. 🌆 **暮色霞光 (Sunset)**：落日深紫底色与绯橙（`#F97316`）霞光强调色；
5. 🌊 **深海之渊 (Ocean)**：深邃渊蓝底色与天青碧海（`#06B6D4`）强调色；
6. 🖼️ **壁纸模式 (CustomImage)**：
   - **自主上传本地图片**：支持用户选择本地图片作为背景壁纸，自动安全复制至本地持久化目录；
   - **磨砂遮罩浓度自由调节 (30% ~ 95%)**：可根据壁纸明暗随意调节遮罩浓度，确保前景纯白文字（`#FFFFFF`）刀锋级清晰度；
   - **内置暗夜流光壁纸**：免配置内置生成高质感渐变星辉壁纸，开箱即美；
7. 💧 **真实背景透明度丝滑调节 (0% ~ 85%)**：
   - `0%` 代表背景完全不透明，向右滑动（最高 `85%`）逐步增加背景通透感，而前景文字与图标始终保持 100% 不透明清晰锐利；底层原位更新 Alpha 通道，120FPS 拖动零卡顿。

---

## ⌨️ 快捷键速查

| 快捷键 | 作用说明 |
| :--- | :--- |
| `Alt + V` | 全局任意界面快速唤醒 / 隐藏 CopyBox |
| `屏幕左/右贴边边缘悬停` | 侧边栏贴边收起后，鼠标移至所选贴边侧（右侧或左侧）屏幕边缘自动滑出唤起 |
| `1` ~ `9` 或 `Alt + 1~9` | 直接秒贴前 1~9 条对应历史内容 |
| `↑` / `↓` | 在卡片列表中上下快速导航移动 |
| `Enter` | 选定当前卡片并自动贴入目标窗口光标处 |
| `Del` | 从本地数据库物理删除当前选中的历史条目 |
| `P` | 将当前条目切换置顶状态 (Pin / Unpin) |
| `鼠标右键` 或 `Apps` | 呼出卡片功能上下文菜单 |
| `Esc` | 瞬间收起并隐藏窗口 |

---

## 🛠️ 技术栈与底层架构

- **运行平台**：[.NET 8.0 SDK](https://dotnet.microsoft.com/) (Windows Desktop)
- **UI 框架**：原生 WPF (.NET 8 Windows 10/11，零重型第三方 UI 库依赖)
- **底层互操作**：
  - `AddClipboardFormatListener`：系统剪贴板高频异步监听
  - `RegisterHotKey`：全局 `Alt + V` 低延迟唤醒
  - `WS_EX_NOACTIVATE`：侧边栏无侵入展示（点击卡片不夺取工作窗口光标焦点）
  - `GetCursorPos` + `SetWindowsHookEx` (WH_MOUSE_LL)：屏幕左/右边缘悬停唤醒与外部物理边界失焦识别
  - `MonitorFromPoint` + `GetMonitorInfo` + `GetDpiForMonitor`：多显示器工作区定位与 Per-Monitor DPI 独立缩放计算
  - `SHQueryUserNotificationState` + `GetForegroundWindow`：Direct3D 独占全屏游戏与无边框全屏应用智能防误触识别
  - `ExtractAssociatedIcon`：可执行程序原生高清图标提取与内存缓存
  - `Windows.Media.Control` (SMTC)：原生流媒体全局播放会话控制
- **本地存储**：`Microsoft.Data.Sqlite`（开启 **WAL 并发预写日志模式**）
- **打包模式**：单文件独立免安装运行文件 (Single-File Binary)

---

## 🚀 快速上手与本地编译

### 1. 环境准备
确保您的计算机已安装 [.NET 8 SDK](https://dotnet.microsoft.com/download/dotnet/8.0)。

### 2. 克隆项目并编译
```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/ClipVault
dotnet build -c Release
```

### 3. 发布单文件便携免安装版
```bash
dotnet publish -c Release -r win-x64 --self-contained false -p:PublishSingleFile=true -o ../publish/
```
生成的单文件可执行程序位于 `publish/CopyBox.exe`（直接双击即可运行，绿色免安装）。

---

## 📁 本地数据目录规范

CopyBox v3.1.5 默认采用便携式根目录存储（与 `CopyBox.exe` 同目录），当你使用默认路径或自定义保存路径后，会在本地维护清晰的数据拓扑：

```text
CopyBox/
├── CopyBox.exe           # 主程序
├── settings.json         # 用户偏好设置 (双形态 100% 实时互通)
├── clipboard.db          # SQLite 索引与元数据 (首次运行自动创建，亦完全兼容 clipvault.db)
├── clipboard.db-shm      # SQLite WAL 共享内存索引
├── clipboard.db-wal      # SQLite 高性能并发预写日志
├── images/               # 截图与图片独立缓存目录 (sha256_hash.png)
└── Wallpapers/           # 自定义背景壁纸持久化目录
```

---

<br/>

# 🇺🇸 English

## ✨ What's New in v3.1.5

### 1. 🔄 Duplicate Auto-Promotion + Max History Limit & Orphan Image Cleanup
- **Smart Deduplication**: Re-copying identical content (by `Sha256`) automatically promotes the existing entry to the top while preserving its Pin status and Custom Tag.
- **Automatic History Pruning**: Configurable unpinned/untagged history cap (`200 / 500 / 1000 / 2000 / Unlimited`) that also cleans up unreferenced screenshot files in `images/`.

### 2. 🔑 Customizable Privacy Blacklist
- Exposed password-manager auto-ignore toggle plus a **custom excluded process list** (comma-separated) so sensitive apps are skipped completely.

### 3. 🎨 Smart Card Enhancements & 📌 Floating Pin-to-Screen Window
- **Color Swatches & One-Click URLs**: Renders rounded color previews for `#HEX` / `RGB(A)` values and adds a quick-open `🌐` button for HTTP(S) links.
- **Plain-Text Paste & JSON Formatting**: Press `Shift + Enter` (or right-click) to strip formatting on paste; right-click JSON cards to pretty-format and copy.
- **Pin Image to Screen**: Click `📍` on image cards to float a frameless, always-on-top overlay (drag to move, wheel to zoom `25%–350%`, `Ctrl + Wheel` for opacity, double-click / `Esc` to close and free memory).

### 4. ⚡ Interactive Prompt Template Macros `{{input:Field}}`
- Supports `{{input:FieldName}}` and `{{input:FieldName=Default}}` prompts that pop up a minimal parameter dialog on copy/paste and expand cleanly into the target window.

### 5. ⌨️ Per-Action Global Hotkeys + System Quick Tiles
- Bind independent global hotkeys to custom Quick Actions, plus three new system dashboard tiles: **Toggle Windows Dark/Light Theme**, **Mute/Unmute Microphone**, and **Clear System Clipboard**.

### 6. 🔍 Batch Offline OCR Backfill + Portable Profile Export/Import
- Added cancellable background OCR backfilling for older screenshots and `.copybox.json` selective backup/merge packages for tags, pinned/tagged snippets, custom actions, and core settings.

---

## 🌟 Why CopyBox 3.1.5?

Windows' built-in clipboard history frequently suffers from sluggish popups, slow thumbnail loading, and a lack of quick search or pinning capabilities. Most third-party alternatives are bloated Electron apps that consume hundreds of megabytes of RAM while forcing mandatory cloud synchronization—exposing sensitive credentials, private notes, and source code tokens to potential data leaks.

**CopyBox 3.1.5 is a major milestone release**: combining a lightweight, 100% offline privacy clipboard manager with **Native Offline OCR**, **Phone-to-PC QR LAN Quick Drop**, **Dynamic Tag Pills & Smart Template Macros**, and **Windows 11 Native Mica/Acrylic Backdrops**.

1. **🖼️ Native Offline OCR & Visual Image Search**: Powered by Windows' built-in `Windows.Media.Ocr` engine (0MB extra binary size, 100% offline). Automatically indexes text inside copied screenshots so you can search for images by typing any word inside them, or click **`[ 📝 Extract Text ]`** on any image card to copy its text;
2. **📱 Phone-to-PC QR Code LAN Quick Drop & AES-256-GCM Sync**: Click **`📱`** in the top bar to display an offline QR code generated in-memory. Scan with your phone camera/browser on the same Wi-Fi to send text or photos directly to your PC clipboard or copy PC items to your phone—zero app install required on mobile, zero cloud servers;
3. **🏷️ Dynamic Category Tag Pills & Smart Template Macros**: Scroll horizontally through category pills with your mouse wheel, click **`[ ＋ ]`** to create custom Emoji tags (`💬 Replies`, `🗄️ SQL`, `🤖 Prompts`), and use dynamic macros (`{{date}}`, `{{time}}`, `{{datetime}}`, `{{clipboard}}`, `{{guid}}`) that expand automatically on paste;
4. **✨ Windows 11 Native Mica/Acrylic & Micro-Audio Feedback**: Switch between Classic 120FPS Acrylic, Windows 11 Native Mica, and Windows 11 Native Acrylic hardware backdrops, paired with click-free in-memory synthesized PCM audio cues (automatically muted in Fullscreen Gaming DND mode);
5. **100% Offline & Automatic Sensitive Data Masking**: Zero cloud connections, zero telemetry. Automatically detects API Keys/Tokens, passwords, private keys, bank cards, ID cards, and phone numbers—masking them on UI cards to prevent shoulder-surfing or screen-sharing leaks while pasting 100% original text;
6. **Multi-Monitor Support, Left/Right Dock & Gaming DND Mode**: Wake the drawer on whichever monitor your mouse cursor is on (`FollowCursor`) or lock it to your primary monitor (`Primary`) with full Per-Monitor DPI scaling; freely dock to either the **Right Edge** or **Left Edge**, with automatic fullscreen game anti-mistouch protection.

---

## ✨ Key Capabilities

### 1. 🗂️ Clipboard Center
- **Smart Formatting**: Automatic syntax-highlighted code cards (JSON/C#/Python/JS/etc.), image thumbnails with auto-calculated resolution tags (e.g. `475 × 1030 px`), and multi-line text with source app badges;
- **🔒 Sensitive Privacy Masking & Per-Card Reveal (`👁` / `🙈`)**: Automatically masks sensitive tokens, passwords, bank cards, ID numbers, and phone numbers on UI cards with a golden privacy badge while keeping copy/paste output 100% unmasked;
- **Instant Number-Key Pasting (`1~9` / `Alt+1~9`)**: Paste the top items without ever touching your mouse;
- **Category Filter Pills**: Fast filter tabs for `All`, `Text`, `Images`, `Code`, and `Pinned`;
- **Interactive Rich Context**: Right-click context menus, expandable `···` action bars, warm golden pin badges, and one-click copying/deletion.

### 2. ⚡ Quick Dashboard
- **Now Playing Media Controls**: Deep integration with Windows SMTC (System Media Transport Controls) to view track titles and control Play/Pause/Skip for Spotify, Netease Cloud Music, QQ Music, etc.;
- **Core System Quick Tiles**: Instant access to WLAN, Bluetooth devices, Windows Settings, and Screen Snipping;
- **Custom Quick Action Grid with Native Program Icons**: Add your own applications, websites, scripts, or terminal commands—automatically extracts native `.exe` icons by default while still supporting custom Emoji overrides; right-click to delete anytime;
- **System Display Brightness Slider**: Smooth bidirectional sync with your hardware display, featuring a pill-badge base and a warm-yellow sun icon (`#F59E0B`) for night-time visibility;
- **System Master Volume Slider & Mute Toggle**: Windows native `Segoe MDL2 Assets` vector icons with dynamic volume level states and accent blue styling.

---

## 🏆 7 Killer Productivity & Privacy Features

1. 🎮 **Fullscreen Gaming DND & Anti-Mistouch**: Automatically pauses edge-hover wake when running fullscreen games, videos, or presentations—plus one-click manual DND mode in the system tray.
2. 🖥️ **Multi-Monitor Follow-Cursor & Left/Right Dock Edge**: Seamlessly follows your cursor across multiple monitors with Per-Monitor DPI scaling, and docks to either the left or right screen edge.
3. 🔒 **Automatic Sensitive Data Masking**: Masks API keys, passwords, bank cards, ID numbers, and phone numbers on screen (`👁` to toggle plaintext preview) while pasting the full original text.
4. 🖱️ **Global Drag & Drop Direct Paste**: Drag any clipboard card directly into WeChat, Word, browser textareas, VS Code, or Windows Explorer folders—**release to paste or copy the file instantly**!
5. 🪟 **Edge Hover Wake & Smart Auto-Dismiss**: When collapsed to the edge, simply move your cursor to the docked screen edge to wake the drawer; when unpinned, moving outside or clicking outside smoothly hides it; pin it (📌) to keep it permanently on top.
6. 📑 **Sequential Continuous Paste Queue**: Queue multiple items by clicking the "Continuous Paste" button. Switch to your target document and **simply press `Ctrl + V` repeatedly** to paste each queued item in sequence.
7. 📝 **Persistent Scratchpad**: Built-in notepad right inside the drawer for temporary passwords, phone numbers, or code snippets—automatically preserved across app restarts.

---

## 🎨 6 High-End Themes, Acrylic Wallpaper & True Background Transparency

- 🌙 **Dark Mode**: Midnight blue-black palette, clean and glare-free;
- ☀️ **Light Mode**: Ivory cool white with delicate slate borders;
- 🌌 **Aurora**: Deep peacock dark green with vibrant emerald accents (`#10B981`);
- 🌆 **Sunset**: Twilight purple with warm sunset orange accents (`#F97316`);
- 🌊 **Ocean**: Abyssal ocean blue with cyan accents (`#06B6D4`);
- 🖼️ **Custom Wallpaper Mode**:
  - Upload your own wallpaper image with adjustable acrylic overlay opacity (30% to 95%) and built-in starry night generator;
- 💧 **True Background Transparency (0% ~ 85%)**:
  - `0%` means completely opaque background, sliding right increases background transparency up to `85%` while keeping foreground text 100% crisp at 120FPS.

---

## ⌨️ Keyboard Shortcuts Reference

| Shortcut | Description |
| :--- | :--- |
| `Alt + V` | Globally toggle / dismiss CopyBox from anywhere |
| `Hover Left/Right Screen Edge` | Automatically slide out the sidebar when collapsed (suppressed in fullscreen gaming DND mode) |
| `1` ~ `9` or `Alt + 1~9` | Instantly paste items #1 through #9 |
| `↑` / `↓` | Navigate smoothly through cards |
| `Enter` | Select and paste item directly into active cursor position |
| `Del` | Permanently delete the selected item from database |
| `P` | Toggle item pin status (Pin / Unpin) |
| `Right Click` or `Apps` | Open context menu |
| `Esc` | Instantly dismiss and hide the drawer |

---

## 🚀 Build from Source

```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/ClipVault
dotnet publish -c Release -r win-x64 --self-contained false -p:PublishSingleFile=true -o ../publish/
```

Single-file portable executable will be generated at `publish/CopyBox.exe`.

---

## 🤝 License

This project is open-sourced under the [MIT License](LICENSE).
