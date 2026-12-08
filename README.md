<div align="center">

# CopyBox 📦 v4.9.0

**纯 Rust 原生打造的 Windows 10 / 11 极简效率抽屉、跟随鼠标浮窗 & 100% 本地离线隐私剪贴板管理器。**  
*A blazingly fast, zero-dependency, 100% offline clipboard manager & productivity drawer for Windows 10/11 rewritten in pure Rust + Win32 / Direct2D 1.1 / DirectWrite.*

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32%20%2F%20Direct2D-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Zero Dependencies](https://img.shields.io/badge/Single--File-3.22%20MB%20%7C%20Zero%20Runtime-10B981)](#)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D4?logo=windows&logoColor=white)](https://microsoft.com/windows)
[![Release](https://img.shields.io/badge/Release-v4.9.0-success?logo=github&logoColor=white)](https://github.com/1Than499/CopyBox/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Offline First](https://img.shields.io/badge/Privacy-100%25%20Offline-success.svg)](#)

[ **🔥 v4.9.0 旗舰进化** ](#-v490-旗舰大版本更新说明-whats-new-in-v490) | [ **🇨🇳 简体中文** ](#-简体中文) | [ **🇺🇸 English** ](#-english)

</div>

---

## 🔥 v4.9.0 旗舰大版本更新说明 (What's New in v4.9.0)

**CopyBox v4.9.0** 是纯 Rust 原生引擎发布以来的重磅旗舰大版本，全面拓展“随叫随到、零误触、自由缩放、在线编辑、自由调序”的桌面剪贴板交互范式：

1. **🖱️ 全新第三大窗口模式「跟随鼠标」(Cursor Follow · Beta)**：
   - **设置 → 通用 → 窗口模式**升级为三态：**`侧边栏` | `居中` | `跟随鼠标 (Beta)`**（全局模式切换热键自动三态循环）；
   - **彻底零边缘误触**：在「跟随鼠标」模式下完全禁用屏幕贴边滑触，仅在按下全局热键（默认 `Alt + V`）或点击托盘时，直接于鼠标当前位置（或**优先跟随文字输入光标 Caret**）瞬时浮现；
   - **双样式随心切换**：同时提供 **「精简列表 (Compact)」** 与 **「宽屏网格 (Wide)」** 两种面板样式，设置页与顶栏一键布局按钮均可无缝实时切换，支持 **`光标旁`** / **`居中对准`** 两种对齐方式、多显示器 Per-Monitor DPI 适配与屏幕边缘智能翻转防遮挡。
2. **📐 全形态自由边缘拖拽缩放 + 空白处零抢焦点拖移 + 极低内存纯软光栅管线**：
   - **四边四角原生缩放**：**居中**与**跟随鼠标**模式支持全部四边与四角拖拽自由调节宽高，**侧边栏**模式支持拖动内侧边缘自由调节宽度（`320~560px`）并自动锁定贴边；各模式及精简/宽屏尺寸独立持久化，宽屏网格自动按宽度响应式切换 **`1 列 (<540px)` / `2 列 (540~960px)` / `3 列 (≥960px)`** 并联动方向键导航，缩放时右下角浮现实时尺寸胶囊，设置内提供一键 **「重置窗口尺寸」**；
   - **空白处拖动移窗**：居中与跟随鼠标模式下，按住顶栏或界面任意空白处（卡片间隙、列表底空、边距、底栏空白及设置/弹窗内部空白背景）拖动即可平滑移动窗口，全程 `SWP_NOACTIVATE` **不抢占外部焦点**、零重绘开销（`Esc` / 右键还原原位）；
   - **彻底根除缩放内存暴涨**：将 `LayeredSurface` 切换至纯软件零驱动滞留 `D2D1_RENDER_TARGET_TYPE_SOFTWARE` 管线 + 256px 分桶池化 + 主窗口零 `ID2D1Layer` 真圆角渲染 + 60FPS 拖拽节流，实测连续 80 帧剧烈缩放峰值内存增量从 `+40 MB` 直降至 `+3~8 MB`，松手即回落至轻盈常态。
3. **✨ 120FPS 硬件级弹出/收起微动效**：
   - 基于 `UpdateLayeredWindow` 硬件 `SourceConstantAlpha` 主透明通道与 `DwmFlush()` 垂直同步节拍，弹出 `110ms` 轻盈上浮渐显、收起 `80ms` 极速渐隐，文字零缩放发虚、任意点击/按键 `0ms` 瞬时打断响应（可在 **设置 → 外观 → `弹出与收起微动效`** 随时开关）。
4. **📝 原生 Direct2D 多行文本在线编辑器 + 自定义卡片备注 + 搜索命中高亮**：
   - 悬停文本/代码卡片点击编辑图标、右键选择 **「编辑内容」** 或选中后按 **`E` / `F2`** 即可打开原生 Direct2D 多行编辑器：支持自动换行与滚动、鼠标点击/划词/双击选词、`Ctrl+A/C/X/V`、64 级 `Ctrl+Z / Ctrl+Y` 撤销重做、中文输入法 IME 候选窗精准跟随与实时行/字统计；
   - 内置四项一键文本整理工具（**`格式化 JSON`** / **`去空行`** / **`去首尾空格`** / **`还原原文`**），支持填写自定义短标题备注并醒目展示在卡片顶部，支持 **「保存 (`Ctrl+S`)」/「另存新卡片」/「保存并直贴 (`Ctrl+Enter`)」**；
   - 搜索历史时在文本、代码、自定义标题、文件名及 OCR 文字中自动绘制柔和主题色命中高亮。
5. **🔀 卡片拖拽自由换位排序（兼顾软件外 OLE 拖放）**：
   - 选中或按住任意卡片在软件窗口内拖动即可实时与其他卡片交换位置（支持列表与 1/2/3 列网格双向换位、2D 方向防抖、列表边缘 60FPS 自动滚屏、拖动中滚轮翻页、`Esc`/右键取消），落位槽高亮 + 跟随浮卡实时显示 `#原位 → #新位`，松手原子持久化至 SQLite `SortOrder`（筛选视图调序不打乱隐藏卡片，新复制记录仍自动置顶，置顶区与普通区分区保护）；
   - 若将卡片继续拖出软件窗口边界外，自动还原窗口内临时预览顺序并**无缝切换为 Windows 原生 OLE 拖放**，照常拖放文本、图片或文件至外部软件。
6. **🎯 打开自动聚焦搜索框（可选开关）+ 设置页实时搜索**：
   - **设置 → 通用** 新增 **`打开窗口时自动聚焦搜索框`** 开关（默认关闭以保持零抢焦点默认体验）：开启后呼出即自动激活并聚焦搜索框，且搜索框内直接支持 `↑ / ↓` 方向键选卡 + `Enter` 立即贴入，实现全键盘流盲打速贴；
   - **设置页顶部常驻置顶搜索栏**（设置页内支持 `Ctrl + F` 快捷聚焦、`Esc` 优先清空），支持中英文与同义词实时模糊过滤全部设置分组。

---

<p align="center">
  <img src="assets/v49_wide_dark.png" alt="CopyBox v4.9.0 跟随鼠标宽屏三列界面 (Cursor Follow Wide 3-Column UI)" width="49%" />
  <img src="assets/v49_editor_dark.png" alt="CopyBox v4.9.0 原生 Direct2D 多行文本在线编辑器 (Native Multiline Inline Editor)" width="49%" />
</p>
<p align="center">
  <em>上左：跟随鼠标 · 宽屏 3 列深色实机界面（Beta 徽标、自定义标题、JSON 高亮、文件与密钥遮罩、实时缩放胶囊） &nbsp;|&nbsp; 上右：原生 Direct2D 多行文本在线编辑器（格式化 JSON、选区高亮、保存并直贴）</em><br/>
  <em>Top Left: Cursor Follow Wide 3-column dark UI (Beta badge, custom titles, JSON syntax highlighting, file &amp; masked secret cards, live resize pill) &nbsp;|&nbsp; Top Right: Native Direct2D multiline inline editor</em>
</p>

<p align="center">
  <img src="assets/v49_compact_search.png" alt="CopyBox v4.9.0 跟随鼠标精简列表与搜索命中高亮 (Compact List & Search Highlight)" width="31.5%" />
  <img src="assets/v49_settings_cursor.png" alt="CopyBox v4.9.0 偏好设置与顶部实时搜索 (Preferences & Real-Time Settings Search)" width="31.5%" />
  <img src="assets/v49_actions_dark.png" alt="CopyBox v4.9.0 快捷看板与硬件控制 (Quick Dashboard & Hardware Sliders)" width="31.5%" />
</p>
<p align="center">
  <em>下左：精简列表搜索命中高亮 &nbsp;|&nbsp; 下中：偏好设置（置顶实时搜索、三态窗口模式与自动聚焦开关） &nbsp;|&nbsp; 下右：快捷看板（媒体控制、系统磁贴、亮度/音量滑块与自定义动作）</em><br/>
  <em>Bottom Left: Compact list with search keyword highlighting &nbsp;|&nbsp; Bottom Center: Settings with pinned live search &amp; 3-way window modes &nbsp;|&nbsp; Bottom Right: Quick Dashboard</em>
</p>

<div align="center">

### 📥 绿色便携免安装版下载 (零依赖，双击即用)
无需安装 `.NET Runtime`、Git 或任何第三方运行库，解压即用，数据默认随程序根目录便携存储，不写系统注册表：

[![Download Portable Zip](https://img.shields.io/badge/下载便携压缩包-CopyBox--v4.9.0--Portable.zip-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v4.9.0/CopyBox-v4.9.0-Windows-x64-Portable.zip)  
[![Direct EXE](https://img.shields.io/badge/直接下载单文件-CopyBox.exe%20(v4.9.0%20·%203.22MB)-10B981?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v4.9.0/CopyBox.exe)

*(历史版本可通过顶部 **Branches** 切换查看对应分支，或查阅右侧 [📦 GitHub Releases 发行版列表](https://github.com/1Than499/CopyBox/releases))*

</div>

---

# 🇨🇳 简体中文

## 🌟 为什么选择 CopyBox 4.9.0？

在日常使用 Windows 时，自带的剪贴板历史经常呼出迟缓、图片加载卡顿、缺少快速搜索和常用内容置顶功能；而市面上大多数第三方剪贴板工具不仅体积臃肿（基于 Electron 动辄占用几百兆内存），甚至强制捆绑云端同步，让密码、API Token、私信记录等极度敏感的数据面临泄露风险。

**CopyBox 4.9.0 全面进化**，它不仅是一个极速轻量的离线隐私剪贴板，更是 Windows 桌面边缘优雅的 **多屏自适应生产力抽屉**：
1. **绝对隐私，100% 纯本地离线 + 敏感信息自动遮罩**：不发起任何网络请求、不收集任何用户遥测，所有历史数据物理留存在本地磁盘；自动识别 API Key、密码、银行卡、身份证、手机号并在卡片上安全打码，防止录屏、投屏或旁人窥屏泄密；
2. **多显示器智能跨屏 & 左右贴边自由定制**：支持 **跟随鼠标所在显示器唤醒（智能多屏）** 或 **固定主显示器唤醒**，内置 Per-Monitor DPI 独立缩放适配；支持 **屏幕右侧贴边** 与 **屏幕左侧贴边** 一键切换；
3. **全屏防误触与游戏“免打扰模式”**：自动感知 Direct3D 独占全屏游戏、无边框全屏游戏/视频/演示并暂停鼠标边缘唤醒，杜绝打游戏甩鼠标误触弹窗，同时支持托盘与设置面板一键开启强制免打扰；
4. **开箱即用真便携，数据默认存放在程序根目录**：默认将配置与数据库保存在程序所在根目录，拷入移动硬盘随插随用；同时也支持自由绑定到 **OneDrive / Dropbox / 坚果云** 目录实现零成本私有云同步；
5. **双重视图架构 & 双形态 100% 同源互通**：集成 `[ 📋 剪贴板中心 ]` 与 `[ ⚡ 快捷看板 ]` 药丸切换，支持 v2.0 侧边栏抽屉与 v1.0 经典居中浮窗无缝切换，所有设置实时双向同步；
6. **原生 120FPS 极速性能与刀锋级画质**：100% 纯原生 Rust + Win32 / Direct2D 1.1 / DirectWrite 矢量渲染引擎，零运行时依赖，冷启动仅数毫秒，后台静默内存极低。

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
| `Enter` | 选定当前卡片并自动贴入目标窗口光标处（多选状态下直接合并贴入所选全部项） |
| `Ctrl + 单击` / `Shift + 单击` | 软件内逐条勾选或区间连选多张卡片（`Ctrl+A` 全选，`Ctrl+C` 合并复制） |
| `Ctrl + Alt + C` | 全局开启/结束「外部多选连选」，跨软件连续 `Ctrl+C` 自动累加合并到剪贴板 |
| `Del` | 从本地数据库物理删除当前选中的历史条目 |
| `P` | 将当前条目切换置顶状态 (Pin / Unpin) |
| `鼠标右键` 或 `Apps` | 呼出卡片功能上下文菜单 |
| `Esc` | 优先清空多选/搜索，再次按下瞬间收起并隐藏窗口 |

---

## 🛠️ 技术栈与底层架构 (v4.9.0 Rust Native)

- **核心语言与工具链**：[Rust](https://www.rust-lang.org/)（Cargo Workspace：`copybox-core` / `copybox-win` / `copybox-ui` / `copybox-app`）
- **图形与排版引擎**：原生 **Win32 + Direct2D 1.1 + DirectWrite + WIC**（零 WebView2、零 `.NET` 运行时、零重型 UI 框架依赖）
- **底层系统互操作（`windows` crate）**：
  - `AddClipboardFormatListener`：系统剪贴板低开销异步监听与防自循环守卫
  - `RegisterHotKey`：全局主热键（默认 `Alt + V`，可自定义）与自定义动作独立全局热键
  - `ImmSetCompositionWindow`：IMM32 中文输入法候选窗光标精准跟随
  - `IDataObject` / `IDropSource` / `DoDragDrop`：原生 COM OLE 跨应用文本、图片与文件拖放
  - `DwmSetWindowAttribute` / `DwmExtendFrameIntoClientArea`：Windows 11 原生云母 (Mica) / 亚克力 (Acrylic) / 圆角与 0%–85% 实时透明度
  - `MonitorFromPoint` + `GetMonitorInfoW` + `GetDpiForMonitor`：多显示器工作区定位与 Per-Monitor V2 DPI 自适应
  - `SHQueryUserNotificationState` + `GetForegroundWindow`：Direct3D 独占全屏游戏与无边框全屏应用防误触免打扰
  - `Windows.Media.Ocr` & `Windows.Media.Control` (GSMTC)：独立 MTA 线程运行离线识图与全局媒体会话控制
  - `IAudioEndpointVolume` (WASAPI) & `PowrProf`：系统主音量/麦克风静音与硬件屏幕亮度双向控制
  - `GetProcessMemoryInfo(PROCESS_MEMORY_COUNTERS_EX2)` & `EmptyWorkingSet`：原生专用工作集实时读数与一键物理页回收
- **本地存储**：`rusqlite (bundled)` 静态内嵌 SQLite 3（开启 **WAL 并发预写日志模式**，100% 兼容旧版 `clipboard.db` / `clipvault.db`）
- **打包形态**：零外部 DLL 依赖的单文件原生可执行程序（`3.22 MB`）

---

## 🚀 快速上手与本地编译

### 1. 编译 v4.9.0 Rust 原生版（推荐）
确保本机已安装 [Rust 工具链](https://rustup.rs/)（支持 `x86_64-pc-windows-gnu` 或 `x86_64-pc-windows-msvc`）：
```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
cargo test --workspace
cargo build -p copybox-app --release
```
生成的零依赖单文件可执行程序位于 `copybox-rs/target/release/CopyBox.exe`（发布目录副本同步位于 `publish/CopyBox.exe`，双击即可运行）。

### 2. 编译历史 v3.9.0 C# WPF 归档版（可选）
```bash
git checkout v3.9.0
cd ClipVault
dotnet publish -c Release -r win-x64 --self-contained false -p:PublishSingleFile=true -o ../publish/
```

---

## 📁 本地数据目录规范

CopyBox v4.9.0 默认采用便携式根目录存储（与 `CopyBox.exe` 同目录），当你使用默认路径或自定义保存路径后，会在本地维护清晰的数据拓扑：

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

## 🔥 What's New in v4.9.0

**CopyBox v4.9.0** is a flagship milestone release for the pure Rust native engine—bringing on-demand cursor wakeup, borderless resizing & blank-area moving, zero-spike memory rendering, native multiline inline editing, drag-to-reorder cards, and instant settings search:

1. **🖱️ New 3rd Window Mode: "Follow Cursor" (Beta)**:
   - **Settings → General → Window Mode** expands to 3 modes: **`Sidebar` | `Centered` | `Follow Cursor (Beta)`** (with 3-way global mode-cycle hotkey).
   - **Zero Edge-Hover Mistouch**: Disables screen-edge hover triggers completely; appears right at your mouse cursor—or **follows your active text caret** (`GetGUIThreadInfo`)—only when summoned via hotkey (`Alt + V`) or tray icon.
   - **Dual Panel Styles (`Compact` / `Wide`)**: Switch effortlessly between 1-column Compact list and multi-column Wide grid via Settings or the one-click header layout button, with **`Near Cursor`** / **`Center on Cursor`** alignment, Per-Monitor DPI scaling, and smart screen-edge flipping.
2. **📐 All-Modes Borderless Edge Resize + Zero-Focus-Steal Blank-Area Move + Zero-Spike Software D2D**:
   - **Native Edge/Corner Resizing**: Drag any of the 4 edges or 4 corners in **Centered** & **Follow Cursor** modes, or drag the inner edge in **Sidebar** mode (`320–560px`). Per-mode/style dimensions persist independently; Wide layouts adapt responsively between **`1 col (<540px)` / `2 cols (540–960px)` / `3 cols (≥960px)`** with synced arrow navigation, a live bottom-right dimension pill, and one-click **Reset Window Sizes**.
   - **Drag Any Blank Area to Move**: In Centered & Follow Cursor modes, drag the header or any empty canvas area (card gaps, margins, footer blanks, or empty modal/settings background) to reposition the window via `SWP_NOACTIVATE` with **zero focus theft** and zero repaint overhead (`Esc` / right-click cancels back).
   - **Eliminated Resize Memory Spikes**: Migrated `LayeredSurface` to pure `D2D1_RENDER_TARGET_TYPE_SOFTWARE` (eliminating GPU/DXGI driver staging pool leaks), added 256px-bucketed DIB pooling, zero-`ID2D1Layer` rounded corners, and 60FPS drag throttling—slashing 80-frame continuous resize peak delta from `+40 MB` down to `+3–8 MB` with instant trim on release.
3. **✨ 120FPS Hardware Open/Close Micro-Animations**:
   - Powered by `UpdateLayeredWindow` hardware `SourceConstantAlpha` and `DwmFlush()` VSync (`110ms` lift-in fade, `80ms` dismiss fade), zero text scaling blur, instant `0ms` interrupt on any click/key, toggleable in **Settings → Appearance**.
4. **📝 Native Direct2D Multiline Inline Text Editor + Custom Card Titles + Search Highlighting**:
   - Click the hover Edit icon, choose **Edit Content** in the context menu, or press **`E` / `F2`** on any text/code card to edit in-place: word wrap, smooth scrolling, mouse drag & double-click word select, `Ctrl+A/C/X/V`, 64-level `Ctrl+Z / Ctrl+Y` undo/redo, accurate IMM32 Chinese IME caret tracking, and live line/char counts.
   - Includes 4 one-click transforms (**`Format JSON`**, **`Strip Blank Lines`**, **`Trim Lines`**, **`Restore Original`**), optional custom card titles displayed prominently on cards, and **Save (`Ctrl+S`) / Save as New / Save & Paste (`Ctrl+Enter`)**—plus accent keyword highlighting across text, code, titles, filenames, and OCR text when searching.
5. **🔀 Drag-to-Reorder Cards In-App (with Seamless External OLE Handoff)**:
   - Drag any card inside CopyBox to reorder/swap positions live across 1/2/3-column layouts (2D directional anti-oscillation, 60FPS edge auto-scroll, mouse-wheel scrolling mid-drag, `Esc`/right-click cancel, live `#from → #to` floating ghost + landing slot), persisted atomically to SQLite `SortOrder` while keeping Pinned/Regular partitions safe and filtered subsets intact.
   - Dragging a card past the CopyBox window border automatically reverts the temporary preview and **hands off seamlessly to native Windows OLE Drag & Drop** for external apps.
6. **🎯 Optional Auto-Focus Search on Open + Pinned Real-Time Settings Search**:
   - Added **Settings → General → `Auto-focus search box on open`** (off by default to preserve zero-focus-steal; when enabled, opening CopyBox focuses Search immediately with `↑ / ↓` card selection and `Enter` paste right from the search box).
   - Added a pinned **`Search settings...`** bar at the top of Settings (`Ctrl + F` to focus, `Esc` to clear) with bilingual & synonym fuzzy filtering across all sections.

---

## 🌟 Why CopyBox 4.9.0?

Windows' built-in clipboard history frequently suffers from sluggish popups, slow thumbnail loading, and a lack of quick search or pinning capabilities. Most third-party alternatives are bloated Electron apps that consume hundreds of megabytes of RAM while forcing mandatory cloud synchronization—exposing sensitive credentials, private notes, and source code tokens to potential data leaks.

**CopyBox 4.9.0 is a major milestone release**: combining a lightweight, 100% offline privacy clipboard manager with **Native Offline OCR**, **Phone-to-PC QR LAN Quick Drop**, **Dynamic Tag Pills & Smart Template Macros**, and **Windows 11 Native Mica/Acrylic Backdrops**.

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

## 🚀 Build from Source (v4.9.0 Rust Native)

```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
cargo test --workspace
cargo build -p copybox-app --release
```

The standalone zero-dependency executable (`3.22 MB`) is generated at `copybox-rs/target/release/CopyBox.exe` (and staged at `publish/CopyBox.exe`).

---

## 🤝 License

This project is open-sourced under the [MIT License](LICENSE).
