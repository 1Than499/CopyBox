<div align="center">

# CopyBox 📦 v4.9.5

**纯 Rust 原生打造的 Windows 10 / 11 极简效率抽屉、跟随鼠标浮窗 & 100% 本地离线隐私剪贴板管理器。**  
*A blazingly fast, zero-dependency, 100% offline clipboard manager & productivity drawer for Windows 10/11 rewritten in pure Rust + Win32 / Direct2D 1.1 / DirectWrite.*

[![Rust](https://img.shields.io/badge/Rust-Native%20Win32%20%2F%20Direct2D-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Zero Dependencies](https://img.shields.io/badge/Single--File-3.49%20MB%20%7C%20Zero%20Runtime-10B981)](#)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D4?logo=windows&logoColor=white)](https://microsoft.com/windows)
[![Release](https://img.shields.io/badge/Release-v4.9.5-success?logo=github&logoColor=white)](https://github.com/1Than499/CopyBox/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Offline First](https://img.shields.io/badge/Privacy-100%25%20Offline-success.svg)](#)

[ **✨ v4.9.5 更新说明** ](#-v495-更新说明-whats-new-in-v495) | [ **🇨🇳 简体中文** ](#-简体中文) | [ **🇺🇸 English** ](#-english)

</div>

---

## ✨ v4.9.5 更新说明 (What's New in v4.9.5)

**CopyBox v4.9.5** 全面聚焦高频日常效率与社区高赞反馈（含 Issue #21 & #22）：带来 **紧凑单行列表视图、全类型卡片自定义命名与搜索、零依赖拼音首字母与 `@/#///日期` 快捷筛选、一键文本清洗/开发者变换、删除 5 秒撤回与存储空间面板、跟随系统深浅色、本地文件路径自动升级文件卡片**，并正式将 **「跟随鼠标模式」摘掉 Beta 转正**（单文件仍仅 `3.49 MB`，零外部依赖）：

### 🆕 新增功能
1. **📋 紧凑单行列表视图（高密度横条模式 · Issue #22）**：
   - 搜索栏右侧新增一键切换图标按钮，偏好设置同步提供开关（支持设置搜索「紧凑 / 单行 / 横条」）；单行高度约 34–36 DIP，同屏可见条目数提升 2.5–3 倍；
   - 保留左侧缩略图（图片/本地图片文件）、色值色块、文件/文件夹/代码/链接/敏感盾牌标识、置顶强调条、多选与队列角标，优先显示自定义名称 + 行内预览，悬停完整联动大窗预览、拖拽换位、OLE 拖出与单击直贴，居中宽屏自动 1/2/3 列自适应。
2. **✏️ 全类型卡片自定义命名 / 备注与直接搜索（Issue #22）**：
   - 文本、代码、图片、文件全类型卡片均支持通过右键 / `···` 菜单「**重命名 / 自定义备注**」、图片/文件卡片悬停编辑按钮或 `F2` / `E` 快捷键快速自定义名称与一键恢复默认；
   - 自定义名称优先展示于标准卡片、紧凑横条、悬浮预览大窗、拖拽浮卡与粘贴队列预览中，搜索框可直接按自定义名称秒搜图片与文件。
3. **🔍 拼音首字母搜索 + 快捷筛选语法**：
   - 零外部依赖内嵌 `20.5 KB` O(1) 全量汉字拼音首字母索引表（覆盖 `U+4E00..=U+9FFF` 全部 20,942 个简繁体汉字及常用多音字，输入 `jdys` 秒搜「季度预算审批表」，`cq`/`zq` 均可命中「重庆」）；
   - 搜索框原生支持 `@应用`（如 `@wechat` / `@wx`）、`#标签`（如 `#工作` / `#gz`）、`/正则/`（如 `/138\d{8}/`）与日期快捷过滤（`@today` / `@今天` / `@7天` / `date:30d`），支持多条件自由组合。
4. **✨ 卡片一键「文本清洗 / 开发者变换」**：
   - 文本/代码卡片右键与 `···` 菜单新增智能情境子菜单，自动置顶最相关操作：一键去除 B 站 / UTM / 电商 / 社媒链接追踪参数（保留 `p`/`v`/`id` 等有效参数）、智能合并 PDF 复制断行、按行去重/排序、Unix 时间戳 ↔ 日期互转、URL / Base64 编解码切换、Markdown 表格 ↔ Excel TSV 互转、色值 `HEX / RGB / HSL` 转换，点击即清洗复制并弹窗预览。
5. **↩️ 删除 5 秒撤回 Toast（`Ctrl+Z`）+ 本地空间占用面板**：
   - 单删或批量删除后底部弹出 5 秒交互式撤回 Toast，支持点击 **`[撤销 Ctrl+Z]`** 或按 `Ctrl+Z` 无损恢复卡片顺序、置顶、标签与图片缓存（超时自动释放快照内存，零后台开销）；
   - 「设置 → 存储」新增本地空间占用卡片（直观显示数据库大小、图片缓存张数与体积）及一键 **「清理 14 天前未置顶图片」**（严格保护置顶/标签卡片，绝不触碰非 CopyBox 缓存文件）。
6. **🌗 跟随 Windows 系统自动切换深浅色主题**：
   - 「设置 → 外观」新增 **「跟随系统」** 主题选项，零开销监听系统 `WM_SETTINGCHANGE` 消息，Windows 昼夜切换时自动实时同步深浅色配色与 DWM 边框材质。
7. **📂 复制本地文件路径文本自动识别为文件卡片**：
   - 复制本地真实存在的文件/文件夹地址（兼容资源管理器 `Ctrl+Shift+C` 双引号、多行路径、正斜杠与 `file:///` URI，自动跳过 UNC 网络盘防卡顿）时自动升级为完整 `File` 文件卡片，无缝享有「文件 / 路径 / 共存 / 连贴」四态切换与真实文件粘贴/拖拽能力；「设置 → 存储」提供独立开关（默认开启）。

### 🛠️ 问题修复与体验优化
1. **⌨️ 修复自定义主快捷键后系统托盘与提示仍显示 `Alt+V`（Issue #21）**：
   - 启动创建托盘图标、修改/录制/重置快捷键、接管 `Win+V`、暂停/恢复监听、单实例重复启动弹窗以及侧边栏/居中模式底栏均统一动态读取真实生效的唤出快捷键，彻底告别写死的 `Alt+V`。
2. **🎯 「跟随鼠标模式」摘掉 Beta 正式转正**：
   - 新增 Win32 光标矩形合法性校验，精准过滤 Electron / Chromium / 微信等应用在左上角上报的伪造 `(0,0)` 或超大尺寸虚拟光标并稳定回退真实鼠标位置；贴近屏幕底边向上翻转弹出时保留文本行高避免遮挡当前正在输入的行；正式移除顶栏与设置页全部 `Beta` 标签。

---

<p align="center">
  <img src="assets/v492_file_mode_wide_dark.png" alt="CopyBox v4.9.5 文件卡片独立四态输出模式宽屏深色界面 (4-Way File Output Mode Wide Dark UI)" width="62%" />
  <img src="assets/v492_file_mode_compact_light.png" alt="CopyBox v4.9.5 文件卡片四态胶囊窄屏浅色界面 (4-Way File Output Mode Compact Light UI)" width="35%" />
</p>
<p align="center">
  <em>上左：宽屏深色实机界面（文件卡片四态胶囊「文件 / 路径 / 共存 / 连贴」、本地图片缩略图与方案 B 连贴悬停说明） &nbsp;|&nbsp; 上右：精简浅色实机界面（各文件卡片独立切换状态与模式提示）</em><br/>
  <em>Top Left: Wide Dark real UI (per-card 4-way File / Path / Dual / Seq output mode pill, local image thumbnail &amp; tooltip) &nbsp;|&nbsp; Top Right: Compact Light real UI</em>
</p>

<p align="center">
  <img src="assets/v49_editor_dark.png" alt="CopyBox v4.9.5 原生 Direct2D 多行文本在线编辑器 (Native Multiline Inline Editor)" width="32%" />
  <img src="assets/v49_settings_cursor.png" alt="CopyBox v4.9.5 偏好设置与顶部实时搜索 (Preferences & Real-Time Settings Search)" width="32%" />
  <img src="assets/v49_actions_dark.png" alt="CopyBox v4.9.5 快捷看板与硬件控制 (Quick Dashboard & Hardware Sliders)" width="32%" />
</p>
<p align="center">
  <em>下左：原生 Direct2D 多行文本在线编辑器 &nbsp;|&nbsp; 下中：偏好设置（顶部实时搜索与窗口/存储行为定制） &nbsp;|&nbsp; 下右：快捷看板（媒体控制、系统磁贴与亮度/音量滑块）</em><br/>
  <em>Bottom Left: Native Direct2D multiline inline editor &nbsp;|&nbsp; Bottom Center: Settings with pinned live search &nbsp;|&nbsp; Bottom Right: Quick Dashboard</em>
</p>

<div align="center">

### 📥 绿色便携免安装版下载 (零依赖，双击即用)
无需安装 `.NET Runtime`、Git 或任何第三方运行库，解压即用，数据默认随程序根目录便携存储，不写系统注册表：

[![Download Portable Zip](https://img.shields.io/badge/下载便携压缩包-CopyBox--v4.9.5--Portable.zip-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v4.9.5/CopyBox-v4.9.5-Windows-x64-Portable.zip)  
[![Direct EXE](https://img.shields.io/badge/直接下载单文件-CopyBox.exe%20(v4.9.5%20·%203.49MB)-10B981?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v4.9.5/CopyBox.exe)

*(历史版本可通过顶部 **Branches** 切换查看对应分支，或查阅右侧 [📦 GitHub Releases 发行版列表](https://github.com/1Than499/CopyBox/releases))*

</div>

---

# 🇨🇳 简体中文

## 🌟 为什么选择 CopyBox 4.9.5？

在日常使用 Windows 时，自带的剪贴板历史经常呼出迟缓、图片加载卡顿、缺少快速搜索和常用内容置顶功能；而市面上大多数第三方剪贴板工具不仅体积臃肿（基于 Electron 动辄占用几百兆内存），甚至强制捆绑云端同步，让密码、API Token、私信记录等极度敏感的数据面临泄露风险。

**CopyBox 4.9.5 全面进化**，它不仅是一个极速轻量的离线隐私剪贴板，更是 Windows 桌面边缘优雅的 **多屏自适应生产力抽屉**：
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
| 📑 **顺序连续粘贴队列** | 按 `Ctrl + Alt + C` 开启顺序复制采集（或手动将卡片入队），切到目标表格/文档后按 `Ctrl + Alt + V`（支持按住 `Ctrl + Alt` 连续点按 `V`）即可依次贴出，支持悬浮 HUD 进度胶囊、自动 `Tab`/`Enter` 推进、纯文本去格式、循环模式与回退上一条！ |
| 📝 **快捷看板随手记便签** | 侧边栏常驻轻量随手记草稿板。随手记录临时密码、备忘电话、零碎灵感，**软件关闭或电脑重启后自动持久化恢复**，无需频繁新建记事本。 |

---

## 🎨 7 大主题（含跟随系统）、自定义壁纸与真背景透明度调节

CopyBox 拥有精心打磨的 Fluent 视觉系统，在双形态设置中心均提供完整一致的外观定制：

1. 🌗 **跟随系统 (System)**：监听 Windows 系统 `WM_SETTINGCHANGE`，自动随系统昼夜切换深浅色主题；
2. 🌙 **深色模式 (Dark)**：经典极夜蓝黑，深沉护眼，高对比度；
3. ☀️ **明亮模式 (Light)**：象牙冷白，纯净素雅，浅灰底盘彻底告别黑块；
4. 🌌 **极光夜空 (Aurora)**：孔雀墨蓝底色与荧光极光绿（`#10B981`）强调色；
5. 🌆 **暮色霞光 (Sunset)**：落日深紫底色与绯橙（`#F97316`）霞光强调色；
6. 🌊 **深海之渊 (Ocean)**：深邃渊蓝底色与天青碧海（`#06B6D4`）强调色；
7. 🖼️ **壁纸模式 (CustomImage)**：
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
| `Ctrl + Alt + C` | 全局开启/结束「顺序复制采集」（可在设置切换「逐条入队」或「合并为单条」） |
| `Ctrl + Alt + V` | 全局顺序粘贴队列下一条（支持按住 `Ctrl + Alt` 连续点按 `V` 连续填表） |
| `Del` / `Ctrl + Z` | 删除选中条目；5 秒内按 `Ctrl + Z` 或点击提示条按钮可无损撤回删除 |
| `F2` / `E` | 文本卡片进入多行在线编辑，图片/文件卡片快速打开自定义命名/备注弹窗 |
| `P` | 将当前条目切换置顶状态 (Pin / Unpin) |
| `鼠标右键` 或 `Apps` | 呼出卡片功能上下文菜单 |
| `Esc` | 优先清空多选/搜索，再次按下瞬间收起并隐藏窗口 |

---

## 🛠️ 技术栈与底层架构 (v4.9.5 Rust Native)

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
- **打包形态**：零外部 DLL 依赖的单文件原生可执行程序（`3.49 MB`）

---

## 🚀 快速上手与本地编译

### 1. 编译 v4.9.5 Rust 原生版（推荐）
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

CopyBox v4.9.5 默认采用便携式根目录存储（与 `CopyBox.exe` 同目录），当你使用默认路径或自定义保存路径后，会在本地维护清晰的数据拓扑：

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

## ✨ What's New in v4.9.5

**CopyBox v4.9.5** delivers high-impact daily workflow upgrades alongside top community requests (Issues #21 & #22): **Compact Single-Row List View, Universal Card Renaming & Search, Zero-Dependency Pinyin Initials & Quick Filter Search Syntax, One-Click Text Cleaning & Developer Transforms, 5-Second Undo Delete Toast & Local Disk Usage Panel, Follow Windows System Light/Dark Theme, Automatic File-Card Recognition for Copied Local File Paths**, and **Cursor Mode Graduation out of Beta** — still packed into a single **`3.49 MB`** zero-dependency executable:

### 🆕 New Features
1. **📋 Compact Single-Row List View (High-Density Strip Mode · Issue #22)**:
   - Toggle effortlessly via the new toolbar icon next to the search bar or in Settings (searchable via `compact / list / row / ditto`); compact 34–36 DIP rows show 2.5–3× more items onscreen simultaneously.
   - Retains mini thumbnails (images & local image files), color swatches, file/folder/code/URL/sensitive indicators, pinned accent bars, queue badges, prioritized custom titles + inline previews, full hover preview popup support, drag-to-reorder, OLE drag-out, single-click paste, and responsive 1/2/3-column strips in Centered mode.
2. **✏️ Universal Card Renaming / Custom Notes & Direct Search (Issue #22)**:
   - Text, Code, Image, and File cards ALL support custom naming via the right-click / `···` menu (**Rename / Custom Note**), hover edit button on Image/File cards, or `F2` / `E` shortcut, with one-click reset to default.
   - Custom names render prominently across Standard Cards, Compact Rows, Hover Preview Popups, drag ghosts, and Paste Queue previews, and are directly searchable in the search bar.
3. **🔍 Pinyin Initials Search + Quick Filter Syntax**:
   - Embeds a zero-dependency `20.5 KB` O(1) CJK Pinyin initials lookup table covering all 20,942 BMP Chinese characters (Simplified, Traditional, and common polyphones) so typing ASCII initials like `jdys` instantly finds `季度预算审批表`.
   - Native structured filters right inside the search box: `@app` (e.g. `@wechat`, `@code`), `#tag` (e.g. `#work`), `/regex/` (e.g. `/138\d{8}/`), and date shortcuts (`@today`, `@7d`, `date:30d`), freely combinable with keywords.
4. **✨ One-Click Text Cleaning & Developer Transforms**:
   - Added a smart contextual **Clean & Transform** submenu on Text/Code cards that surfaces the most relevant transforms at the top: strip Bilibili/UTM/social/e-commerce URL tracking parameters (preserving functional keys like `p`/`v`/`id`), smart PDF broken-line merging, line deduplication & sorting, Unix Timestamp ↔ Date conversion, URL & Base64 encode/decode toggle, Markdown Table ↔ Excel TSV conversion, and Color `HEX / RGB / HSL` copy.
5. **↩️ 5-Second Undo Delete Toast (`Ctrl+Z`) + Local Disk Usage Panel**:
   - Deleting one or multiple cards shows an interactive 5-second toast with a clickable **`Undo Ctrl+Z`** button (and `Ctrl+Z` keyboard shortcut) that losslessly restores rows, sort order, pin/tag state, and cached image bytes before automatically releasing memory on expiry.
   - Added a **Local Disk Usage** card under Settings → Storage showing SQLite DB size and cached image count/size, plus one-click **Clean 14d+ Unpinned Images** (strictly protecting pinned/tagged cards and never touching non-CopyBox files).
6. **🌗 Follow Windows System Light/Dark Theme**:
   - Added a **System** theme mode under Settings → Appearance that listens to `WM_SETTINGCHANGE` with zero background polling, automatically switching CopyBox's theme and DWM chrome whenever Windows toggles Light/Dark mode.
7. **📂 Recognize Copied Local File Paths as Full File Cards**:
   - Copying existing local file/folder paths as plain text (supporting Explorer `Ctrl+Shift+C` double quotes, multi-line paths, forward slashes, and `file:///` URIs while skipping UNC network paths) automatically upgrades them into full `File` cards with the 4-way `File / Path / Dual / Seq` selector and native `CF_HDROP` paste/drag support; toggleable under Settings → Storage (enabled by default).

### 🛠️ Fixes & Refinements
1. **⌨️ Dynamic System Tray Tooltip & Footer Shortcut Display (Issue #21)**:
   - Startup tray initialization, hotkey edits/resets, `Win+V` takeover, pause toggle, single-instance already-running dialog, and Sidebar/Centered footers now all dynamically reflect the real configured toggle shortcut instead of hardcoded `Alt+V`.
2. **🎯 Cursor Mode Graduated Out of Beta (GA)**:
   - Added `is_plausible_caret_rect` validation to reject synthetic `(0,0)` or oversized Electron/Chromium/WeChat caret rectangles so Cursor mode reliably falls back to the mouse pointer; upward edge-flipping near the bottom of the screen now preserves active text line height (`caret_height_px`) so it never covers the line you are typing on; removed all `Beta` badges across headers and Settings.

---

## 🌟 Why CopyBox 4.9.5?

Windows' built-in clipboard history frequently suffers from sluggish popups, slow thumbnail loading, and a lack of quick search or pinning capabilities. Most third-party alternatives are bloated Electron apps that consume hundreds of megabytes of RAM while forcing mandatory cloud synchronization—exposing sensitive credentials, private notes, and source code tokens to potential data leaks.

**CopyBox 4.9.5 is a major milestone release**: combining a lightweight, 100% offline privacy clipboard manager with **Compact Single-Row List View**, **Universal Card Renaming**, **Pinyin & Quick-Filter Search**, **One-Click Text Transforms**, **5-Second Undo Delete**, **Sequential Copy & Paste Queue**, **Native Offline OCR**, **Phone-to-PC QR LAN Quick Drop**, and **Windows 11 Native Mica/Acrylic Backdrops**.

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
6. 📑 **Sequential Copy & Paste Queue**: Press `Ctrl + Alt + C` to collect items into an ordered queue, then switch to your form/document and press `Ctrl + Alt + V` (or hold `Ctrl + Alt` and tap `V` repeatedly) to paste each item in sequence with a zero-focus floating HUD, optional auto `Tab`/`Enter` advance, loop mode, and step-back undo.
7. 📝 **Persistent Scratchpad**: Built-in notepad right inside the drawer for temporary passwords, phone numbers, or code snippets—automatically preserved across app restarts.

---

## 🎨 7 Themes (Including Follow System), Acrylic Wallpaper & True Background Transparency

- 🌗 **System (Auto)**: Automatically tracks Windows' Light/Dark mode via `WM_SETTINGCHANGE` with zero polling;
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
| `Ctrl + Alt + C` | Toggle Sequential Copy Collector (Enqueue individually or Merge into one card) |
| `Ctrl + Alt + V` | Paste next item in queue (supports holding `Ctrl + Alt` and tapping `V` rapidly) |
| `Del` / `Ctrl + Z` | Delete selected item; press `Ctrl + Z` or click the toast button within 5s to undo |
| `F2` / `E` | Open inline multiline editor for text cards, or quick Rename / Custom Note for Image/File cards |
| `P` | Toggle item pin status (Pin / Unpin) |
| `Right Click` or `Apps` | Open context menu |
| `Esc` | Instantly dismiss and hide the drawer |

---

## 🚀 Build from Source (v4.9.5 Rust Native)

```bash
git clone https://github.com/1Than499/CopyBox.git
cd CopyBox/copybox-rs
cargo test --workspace
cargo build -p copybox-app --release
```

The standalone zero-dependency executable (`3.49 MB`) is generated at `copybox-rs/target/release/CopyBox.exe` (and staged at `publish/CopyBox.exe`).

---

## 🤝 License

This project is open-sourced under the [MIT License](LICENSE).
