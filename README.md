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

[ **🔥 v4.9.0 旗舰进化** ](#-v490-旗舰大版本更新说明-whats-new-in-v490) | [ **🚀 v4.2.0 全面进化** ](#-v420-版本更新说明-whats-new-in-v420) | [ **✨ v4.1.0 体验进化** ](#-v410-版本更新说明-whats-new-in-v410) | [ **🦀 v4.0.0 Rust 原生重写** ](#-v400-纯-rust-原生重写大版本更新说明-whats-new-in-v400) | [ **🇨🇳 简体中文** ](#-简体中文) | [ **🇺🇸 English** ](#-english)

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

## 🚀 v4.2.0 版本更新说明 (What's New in v4.2.0)

基于真实用户的密集反馈，**CopyBox v4.2.0** 带来八项深度底层体验升级与痛点修复，全面打通快捷键定制、视觉清晰度、零抢焦点交互、文件管理与全场景拖放体验：

1. **⌨️ 全功能自定义快捷键（33 项动作随心绑定）**：
   - 在 **设置 → 快捷键设置** 新增独立快捷键管理页（侧边栏与居中模式同源互通），覆盖 **16 项全局热键**（呼出/隐藏、外部连选、队列下一条、纯文本贴入、切换形态、免打扰、暂停监听、随手记、局域网快传、偏好设置、屏幕贴图、OCR 识图、系统截图、系统深浅色、麦克风静音、清空剪贴板）与 **17 项窗口内快捷键**；
   - 支持点击按键块实时录入组合键、系统级注册与内部冲突自动校验、单项 `×` 清除与一键恢复默认。
2. **🔠 全局字体大小缩放（`85%`–`140%`）**：
   - 在 **设置 → 外观** 新增字体大小调节滑块与四档预设（`偏小` / `标准` / `偏大` / `特大`），并支持软件内 **`Ctrl + 滚轮`**、`Ctrl + =` / `Ctrl + -` / `Ctrl + 0` 实时无级缩放；
   - 采用 DirectWrite 双曲线缩放引擎（正文强缩放、界面微缩放）并联动卡片高度、顶栏芯片与悬浮预览窗自适应排版，不裁切、不溢出。
3. **💧 背景透明而文字始终 100% 清晰（彻底解决透明发虚）**：
   - 彻底移除整窗变透的 `SetLayeredWindowAttributes(LWA_ALPHA)`，将侧边栏与居中模式统一至 **32-bit 逐像素预乘 Alpha 渲染管线（`UpdateLayeredWindow(ULW_ALPHA)`）**，配合 Porter-Duff `SRC_OVER` 双层透明度补偿算法与自定义壁纸独立 Alpha 渲染；
   - 高透明度下自动提升次要文本对比度并为顶部/工具栏图标添加磨砂玻璃底座，背景可通透至 `85%` 而所有前景文字、图标与边框始终保持 `Alpha = 255` 锐利可读。
4. **📌 居中模式失焦保活至 Windows 任务栏**：
   - 修复居中模式下点击外部空白处自动缩回系统托盘的问题：开启「失焦隐藏」后，点击外部、`Esc`、贴入或快捷键收起时自动通过 `SW_SHOWMINNOACTIVE` **最小化驻留至任务栏**，随时一键还原；仅点击关闭按钮 `×` 遵循关闭行为设置。
5. **🎯 零抢焦点呼出（修复资源管理器 `F2` 重命名断焦点）**：
   - 引入 `WS_EX_NOACTIVATE` + `WM_MOUSEACTIVATE => MA_NOACTIVATE` 无激活呼出机制与按需激活策略（仅点击搜索框、随手记、弹窗输入框或录制快捷键时才主动获取焦点），配合仅在热键呼出时挂载的超轻量低级键盘钩子，在资源管理器中 `F2` 重命名或编辑器打字期间打开剪贴板、悬停或贴入条目均**绝不打断原窗口输入焦点**。
6. **📁 文件深度识别与专属富信息文件卡片**：
   - 优化剪贴板格式捕获优先级，优先识别本地与局域网 UNC 文件/文件夹（`CF_HDROP`），新增专属 **`文件`** 分类筛选药丸、矢量文件/文件夹图标、格式化文件体积、所在目录与 **`已失效`** 红色徽标；
   - 文件卡片支持右键「打开文件 / 在资源管理器中显示 / 复制路径」，`Shift + Enter` 纯路径贴入，并同步升级悬浮预览窗的多文件清单展示。
7. **🖱️ 原生 COM 双向拖放全面补齐（Explorer 同源协议）**：
   - **向外拖出全面升级**：文件/图片卡片采用 Windows 原生 **`SHCreateDataObject`**（与资源管理器 100% 同源，自带 `CF_HDROP`、`Shell IDList Array`、`FileNameW`、`Preferred DropEffect` 与图片 `CF_DIB`），完整实现 `IEnumFORMATETC`、`IDataObject::SetData`、`CF_TEXT` 兜底与多选批量拖出，全面兼容资源管理器、桌面、微信/QQ、Chrome/Edge、VS Code、Antigravity、Word、画图、Photoshop 等软件；
   - **向内拖入采集**：主窗口注册原生 `IDropTarget`（`RegisterDragDrop`），支持直接从桌面/资源管理器拖入文件或从浏览器/编辑器拖入选中文本收入 CopyBox（自带拖拽高亮蒙层与内部拖放防回环保护）。
8. **🛡️ 跨权限 UIPI 感知 + 一键管理员重启 + `Alt + 拖拽` 落点直贴**：
   - 自动检测 Windows UIPI 双向跨权限拦截并弹出清晰提示，在 **托盘右键菜单与偏好设置** 中提供标准 UAC **「以管理员身份重启」** 入口（`--wait-mutex` 平滑接管单实例）；
   - 新增 **按住 `Alt` + 左键拖拽卡片直贴**：拖动离开窗口变为十字准星 (`✚`)，松手自动聚焦并点击鼠标落点输入框执行 `Ctrl+V`（内置 `Alt` 菜单遮罩防误触，`Esc`/右键随时取消），完美支持 Antigravity / VS Code 聊天面板、Windows Terminal、CMD/PowerShell、微信等不接收纯文本 OLE 拖放的输入框！

---

## ✨ v4.1.0 版本更新说明 (What's New in v4.1.0)

围绕真实用户反馈的四大高频使用痛点，**CopyBox v4.1.0** 在纯 Rust + Direct2D 1.1 原生架构上带来了多项核心生产力升级：

1. **☑️ 双向多选复制（软件内多选 + 外部跨应用连选）**：
   - **软件内多选**：支持 `Ctrl + 单击` 逐条勾选、`Shift + 单击` 连续区间选中，或点击搜索栏右侧 **`☑`** 进入多选模式（支持 `Ctrl + A` 全选、`Ctrl + C` 合并复制、`Enter` 合并直贴、`Esc` 退出）；卡片按选择顺序标注 **`1 / 2 / 3`** 序号，多选栏支持 **合并复制 / 合并直贴 / 批量入队 / 批量删除** 以及一键切换文本分隔符（`换行` / `空格` / `逗号`）；当选中项全为文件或本地图片时自动合成多文件 `CF_HDROP`，支持跨目录一次性粘贴多个文件。
   - **外部多选连选（全局热键 `Ctrl + Alt + C`）**：可通过搜索栏 **`⊕`** 按钮、系统托盘菜单或全局快捷键 **`Ctrl + Alt + C`** 随时开关；开启后在外部任意应用/文件夹中多次按 `Ctrl + C`（内置防连续误触去重），CopyBox 会按顺序自动累加合并并实时写入系统剪贴板，切到目标位置按一次 `Ctrl + V` 即可全部贴出。
2. **📏 侧边栏长度（高度）与三模式垂直位置自由定制**：
   - 在 **设置 → 通用** 新增 **`侧边栏长度`** 实时滑块（`45%`–`100%` 丝滑拖动）与 `60% / 75% / 90% / 100%` 四档快捷预设，并支持 **`从上到下` | `中间` | `从下到上`** 三种垂直位置模式（顶部贴齐、垂直居中、底部贴齐），大屏与小屏均可找到最趁手的抽屉形态。
3. **🧲 侧边栏触发方向跟随鼠标（左 / 右 / 双向跟随）**：
   - **设置 → 通用 → 贴边方向** 升级为三选一：**`左侧` | `右侧` | `跟随鼠标`**；设为「跟随鼠标」后，鼠标碰屏幕左边缘即从左侧滑出、碰右边缘即从右侧滑出，热键/托盘呼出亦按光标所在半屏就近展开，移开自动收回方向完全自适应。
4. **🔍 鼠标悬停卡片原生浮窗预览**：
   - 新增独立原生 Direct2D 悬浮预览窗（`WS_EX_NOACTIVATE | WS_EX_TRANSPARENT` 不抢焦点、穿透点击、12px 真透明抗锯齿圆角、自动避让屏幕边界）；鼠标悬停卡片约 `320ms` 即展示完整长文本、代码/JSON 语法高亮、高分辨率大图与 OCR 文字、多文件清单或色值色块，并严格遵守敏感信息遮罩（可在 **设置 → 通用 → `悬停预览卡片`** 自由开关）。

---

## 🦀 v4.0.0 纯 Rust 原生重写大版本更新说明 (What's New in v4.0.0)

**CopyBox v4.0.0 完成了底层架构的彻底代际跃迁**：使用 **纯 Rust + 原生 Win32 / Direct2D 1.1 / DirectWrite / WIC / WinRT / COM** 从零重写，在 **100% 保留 v3.9.0 全部 28 项功能、交互与本地数据兼容** 的前提下，彻底消除 `.NET 8 Runtime` 与 `WebView2` 依赖，并全新重设计软件图标与双形态渲染管线，实现“单文件 2.99 MB + 毫秒级瞬启 + 极低静默内存”的极致轻量化体验。

### 📊 v4.0.0 (Rust Native) vs v3.9.0 (.NET 8 WPF) 实机基准对比

| 维度 | v3.9.0 (C# / .NET 8 WPF) | **v4.0.0 (纯 Rust + Direct2D 1.1)** | 提升幅度 |
| :--- | :--- | :--- | :--- |
| **外部运行时依赖** | 需安装 `.NET 8 Desktop Runtime` | **0 外部运行时依赖**（仅链接 Windows 系统内置 DLL） | 真正任意电脑双击即跑 |
| **单文件体积** | `28.2 MB`（自包含 `~70–90 MB`） | **`2.99 MB`**（压缩包仅 `1.58 MB`，静态内嵌 SQLite 与 7 档高清图标） | **瘦身 89%+** |
| **冷启动 → 监听就绪** | `~450–700 ms` | **`3–7 ms`** | **提速 80×+** |
| **后台静默内存（Private WS）** | `~14–20 MB` | **`0.05–0.53 MB`**（隐藏延迟清理缩略图并归还冷物理页） | **直降 95%+** |
| **前台展开内存（Private WS）** | `~45–55 MB` | **`15.5–17.1 MB`**（侧边栏 / 居中双形态实测） | **降低 65%+** |
| **旧版数据向后兼容** | — | **100% 无损覆盖升级**（直读 `settings.json` / `clipboard.db` / `images/` / `.copybox.json`） | 零迁移成本 |

### 🏗️ v4.0.0 核心架构与实机体验打磨
- **4-Crate 分层 Rust 工作区（[copybox-rs/](copybox-rs/Cargo.toml)）**：`copybox-core`（纯业务逻辑与自动化兼容单测）→ `copybox-win`（隔离全部 `unsafe` Win32/WinRT/COM 系统服务）→ `copybox-ui`（Direct2D 1.1 / DirectWrite 极简控件与 4 大原生窗体）→ `copybox-app`（单实例、Per-Monitor V2 DPI 与资源嵌入）；
- **🎨 全新重设计「玻璃叠卡」现代软件图标**：采用宝石蓝渐变圆角底壳 + 磨砂叠卡 + 纯白剪贴板极简设计，导出 `16 / 24 / 32 / 48 / 64 / 128 / 256 px` 全 7 档真透明无毛边 `.ico`，按系统实时 DPI 精确匹配大/小尺寸帧，并同步统一居中窗口左上角矢量徽标；
- **🪟 居中模式真四周抗锯齿 R 角 & 任务栏支持（兼容 Win10 / Win11）**：为居中形态引入 32-bit 逐像素预乘 Alpha 渲染管线（`ID2D1DCRenderTarget` + `UpdateLayeredWindow(ULW_ALPHA)` + `12px` Direct2D 圆角几何遮罩图层），6 大主题与自定义壁纸在 Win10 与 Win11 上均呈现无黑角、抗锯齿真圆角与独立背景透明度；切入居中模式稳定显示于 Windows 任务栏并支持最小化/还原；
- **⚡ DWM VSync 丝滑侧边栏 & 120FPS 异步硬件滑块**：侧边栏滑入/滑出接入 `DwmFlush()` 垂直同步节拍，配合 `WH_MOUSE_LL` + 全局鼠标离屏自动收起（兼容管理员提权窗口）与按钮化顶栏导航；快捷看板亮度与音量滑块解耦至独立合并异步工作线程，拖动丝滑零卡顿；
- **🖥️ 完善 Per-Monitor V2 DPI 与开机静默自启适配**：修复 `--silent` 后台开机自启在 125%/150% 高分屏下的 DPI 同步问题并完整响应 `WM_DPICHANGED`，跨多屏与动态改缩放均 100% 铺满渲染；
- **原位平滑升级**：将新版 `CopyBox.exe` 直接放进原有 v3.x 便携目录双击启动即可无缝继承全部剪贴板历史、自定义标签、置顶条目、图片缓存与偏好设置（历史 C# WPF 源码可通过 `v3.9.0` 标签归档查阅）。

---

## ✨ v3.9.0 版本更新说明 (What's New in v3.9.0)

### 1. 🎨 全新极简界面与统一设计系统重构
- **Linear × Apple Notes 极简视觉**：重塑侧边栏与居中双形态界面，移除标语、冗余提示语和次要视觉噪声，用清晰的留白、1px 细线分组与克制的单色矢量图标承托信息层级；
- **单一设计系统与主题引擎**：抽取统一 `Styles/DesignSystem.xaml` 矢量图标与原生控件库，统一 `Helpers/ThemePalette.cs` 驱动 6 大主题与深/浅色模式，并重做代码卡片语法高亮以保证浅色模式下同样清晰易读。

### 2. 📊 底栏实时内存占用监控与一键整理
- **原生低开销实时读数**：侧边栏与居中双形态底栏新增实时内存占用显示（采用 Win32 原生专用工作集口径，与 Windows 任务管理器「内存」列一致，仅窗口可见时每 2 秒刷新，隐藏即彻底停表零唤醒）；
- **点击即时瘦身**：轻点底栏内存读数即可异步触发一次深度整理（释放闲置 OCR 引擎、紧缩堆并归还冷物理页）并即时刷新数值。

### 3. 🛠️ 交互细节打磨与问题修复
- **居中形态透明度精准持久化**：修复居中形态将透明度调为 `0%` 后重开设置自动跳回 `85%` 的问题，统一亚克力 / 云母 / 经典模式的透明通道计算与滑块点选精度；
- **顶部导航整半区热区**：侧边栏「剪贴板 / 快捷」切换按钮支持点击整个半区直接跳转，不再局限于点击文字区域，随手记便签标题行同样扩展为整行可点击折叠。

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

## ⚡ v3.0.4 版本更新说明 (What's New in v3.0.4)

### 1. 🚀 后台内存占用深度优化，静默私有工作集重回 ~18 MB (Background Memory Optimization)
- **智能分级延迟回收**：新增防抖空闲回收与快速唤醒取消机制（快速反复呼出保持 120FPS 零掉帧；启动完成 `1.5s`、隐藏静默 `2.5s` 或后台截图 OCR 完成后，自动释放闲置 WinRT OCR 引擎、执行 Gen2 + LOH 压缩并调用 `EmptyWorkingSet` 归还冷物理页）；实测后台常驻工作集由 ~196 MB 降至 **~53–55 MB**，Windows 任务管理器私有工作集降至 **~18–19 MB**；
- **消除大图 LOH 内存碎片**：`NativeOcrService` 改为 `FileStream` 直接流式解码（取消整图 `byte[]` 分配）；`FixDIBAlphaChannel` 使用 `ArrayPool<byte>.Shared` 复用像素缓冲区；`ClipboardItem` 缩略图、程序图标缓存与自定义壁纸增加解码尺寸约束并在隐藏/切主题时清理释放；
- **系统媒体引擎懒加载与句柄防泄漏**：`SystemMediaService` 延迟至面板呼出后再按需初始化 GSMTC / WASAPI COM 接口，隐藏即停并释放会话与枚举器，修复 `MMDevice`、`AudioSessionControl` 与 `Process` 句柄未释放问题，同时将媒体专辑封面限制为 `96px` 解码。

### 2. 🎯 修复 PPTX / Office 等富文本复制被误判为图片
- 调整剪贴板格式识别优先级：当剪贴板同时写入 `UnicodeText`/`Text` 与 `Bitmap` 预览图（且非文件拖放）时优先提取真实文本/代码，彻底解决从 PowerPoint 等软件中复制文字却被捕获为图片、无法粘贴纯文本的问题。

### 3. ✨ 简化卡片底部栏展示，移除重复正文文本
- 优化文本/代码卡片底栏左侧显示逻辑，由重复回显正文内容改为简洁字数统计，视觉更清爽直观。

### 4. 📁 新增“与程序同目录”便携路径跟随选项（v1.0 & v2.0 同步）
- 数据存储设置新增 **与程序同目录**（默认开启）：开启时自动锁定手动路径修改并始终绑定当前 `CopyBox.exe` 所在运行目录，移动便携软件文件夹后不会再到旧位置重建空目录或数据库；如需固定至其他盘符/路径，取消勾选后可自由指定。

### 5. 💻 自定义快捷动作支持“优先激活已有运行窗口”
- 新建自定义快捷动作新增 **若程序已在运行则直接激活已有窗口** 选项：点击外部程序快捷磁贴时自动探测同类运行进程与窗口句柄（支持最小化窗口还原与置前），避免每次点击重复打开多个实例。

---

## 🔥 v3.0.0 版本更新说明 (What's New in v3.0.0)

### 1. 🖼️ Windows 原生离线 OCR 文字提取与“以文搜图” (Native Offline OCR & Visual Search)
- **0MB 外部依赖，100% 离线提取**：深度集成 Windows 10/11 系统底层 `Windows.Media.Ocr` 引擎，无需打包数百兆的模型文件、不联网上传任何图片，后台闲时约 20~50ms 自动提取截图中的中英文文字并建立 SQLite 索引（智能消除了中文字符间的多余空格）；
- **搜词直接出图**：在顶部搜索框输入任何记得的关键词（如报错码、订单号、发票抬头），即使那是一张截图，也能直接检索命中并高亮显示 **`🔍 命中图中文字`** 角标；
- **一键提取图片文字**：识别成功的图片卡片右上角自动呈现 **`[ 📝 提取文字 ]`** 按钮（对旧版历史截图亦支持按需即时识别），单击即可直接将图片中的纯文本复制出来。

### 2. 📱 局域网离线双向快传 & 跨设备加密同步 (Offline LAN Quick Drop & Encrypted Sync)
- **手机免安装扫码双向秒传**：点击侧边栏顶栏新增的 **`📱`** 按钮，按需唤醒轻量级局域网微服务并借助内置纯算法 ISO/IEC 18004 二维码引擎（0 第三方库依赖）实时生成配对二维码；手机相机或浏览器扫码即可打开现代化 HTML5 快传网页，**手机发文字/发照片秒进电脑剪贴板，电脑复制的内容手机端一键复制**；
- **多端 AES-256-GCM 端到端加密**：支持局域网 PC 间基于 PBKDF2-SHA256 与 AES-256-GCM 认证加密的点对点同步，且移动端列表自动对敏感 API Key/密码脱敏保护；
- **标准用户免管理员权限 & 零闲置开销**：采用纯用户态 `TcpListener`（端口冲突自动顺延 `28560~28575`）与一次性会话安全令牌（`?t=...`），无需管理员权限即可运行，关闭浮层或停止服务时立即释放端口与内存。

### 3. 🏷️ 动态分类标签药丸栏 & 智能模板变量 (Dynamic Tag Pills & Smart Template Macros)
- **横向滚轮滑动胶囊栏**：分类栏升级为无滚动条横向药丸流，鼠标悬停滚动滚轮即可丝滑横向滑动；点击末尾 **`[ ＋ ]`** 即可创建带 Emoji 图标的自定义标签分组（如 `💬 常用回复`、`🗄️ SQL`、`🤖 Prompt`）；
- **卡片一键归类与防清空保护**：点击卡片右上角 **`🏷`** 按钮（或右键菜单）可将任意历史记录归入自定义标签；所有归入自定义标签的卡片与置顶项一样，**在执行“清空历史”时受到永久保护**；
- **单遍安全动态模板宏**：支持在常用短语中嵌入 `{{date}}`、`{{time}}`、`{{datetime}}`、`{{year}}`、`{{weekday}}`、`{{guid}}`、`{{clipboard}}` 动态变量，复制、双击秒贴或拖拽释放时自动单遍替换为实时值（内置防递归自引用保护）。

### 4. ✨ Windows 11 原生云母/亚克力材质与微触感音效 (Win11 Native Mica/Acrylic & Micro-Audio)
- **Win11 原生 DWM 硬件材质**：设置面板新增 **🎨 经典高帧率毛玻璃**、**☁️ Win11 原生云母材质 (Mica)**、**💎 Win11 原生亚克力材质 (Acrylic)** 切换，由系统 DWM 硬件合成器渲染，120FPS 零鼠标延迟，并在 Win10 下自动优雅降级；
- **0KB 内存合成微触感音效**：内置纯算法 16-bit PCM WAV 柔和泛音合成器（带指数衰减防爆音包络），提供复制捕获、抽屉滑出、秒贴确认三款清脆微音效，并在全屏游戏免打扰模式下自动静默。

---

## 📜 v2.2.2 版本更新说明 (What's New in v2.2.2)

### 🛠️ 1. 单文件独立建库与核心驱动内嵌 (Embedded SQLite Driver & Auto-Creation)
- **解决复制内容不显示 Bug**：彻底解决便携单文件运行由于缺少外部 `e_sqlite3.dll` 导致 SQLite 初始化静默失败、数据库未能自动建立、复制内容在卡片中心不展示的严重问题。
- **SQLite 原生驱动深度固化**：启用 .NET 8 原生自解压嵌入（`IncludeNativeLibrariesForSelfExtract`），`CopyBox.exe` 作为单文件在任意空白文件夹中双击运行，无需任何外挂 DLL 即可 100% 自动秒建数据库并初始化；
- **双数据库文件名智能兼容**：默认创建并使用 `clipboard.db`，同时全自动识别并沿用历史 `clipvault.db`，无缝迁移不产生多余库文件。

### 🚀 2. 极限轻量化重构，内存占用大降 ~67% (Massive Memory Reduction & True Dormancy)
- **后台彻底静默休眠**：增加 `if (this.IsVisible)` 守卫，抽屉与浮窗在后台隐藏收起状态下，复制新内容时仅写入数据库并更新角标，**彻底切断后台无谓的卡片全量重绘与 UI 分配**，终结“后台前台一样大”的假休眠现象；
- **图片缩略图约束解码**：卡片图片预览增加 `DecodePixelWidth = 400` 约束，4K 截图解码内存开销从 30MB+ 骤降至 ~200KB（节省 95%+），收起隐藏时自动释放临时图片缓存；
- **满血 UI 虚拟化与容器回收**：`VirtualizingStackPanel` 开启像素级滚动与容器重用（`VirtualizationMode="Recycling"`），视口外卡片即刻释放，长历史记录零内存暴增；
- **音频轮询与边缘检测动态休眠**：后台收起时暂停 GSMTC/WASAPI 轮询，边缘检测仅在光标真正触及 6px 热区时才触发前台全屏检测；
- **物理内存工作集自动收缩**：隐藏至贴边/托盘时主动触发轻量 GC 并调用 Windows `EmptyWorkingSet`，多余物理内存页立即归还操作系统；
- **.NET 8 DATAS 敏捷堆**：启用 `<GarbageCollectionAdaptationMode>1</GarbageCollectionAdaptationMode>` 与工作站 GC，日常内存平稳在 50MB~65MB 左右，回归“极致小巧”初心！

---

## 📜 v2.2.1 版本更新说明 (What's New in v2.2.1)

### 🛡️ 三大核心新特性进化
1. **🎮 全屏防误触与游戏“免打扰模式” (Fullscreen Anti-Mistouch & Gaming DND Mode)**：
   - **全屏应用/游戏自动感知**：底层结合 `SHQueryUserNotificationState`（Direct3D 独占全屏游戏识别）与物理显示器全屏窗口边界比对，当检测到全屏游戏、全屏视频播放或 PPT 演示时，自动屏蔽鼠标移至屏幕边缘的贴边唤出，彻底杜绝打游戏甩鼠标或看电影时边缘误触弹窗（`Alt + V` 热键仍可随时主动唤出）。
   - **手动免打扰开关**：支持在「偏好设置」或「系统托盘右键菜单」一键开启/关闭 **🔕 强制免打扰模式**，自由掌控贴边唤醒。
2. **🖥️ 多显示器支持与贴边位置自定义 (Multi-Monitor Support & Custom Dock Edge)**：
   - **左右贴边自由切换**：侧边栏不仅支持默认的 **➡️ 屏幕右侧贴边**，还可在设置中一键切换为 **⬅️ 屏幕左侧贴边**，滑入/滑出动画、边缘热区感应与毛玻璃圆角自动镜像适配。
   - **智能多屏唤醒策略**：支持 **🖱️ 跟随鼠标所在显示器唤醒（智能多屏）** 与 **🖥️ 始终固定在主显示器唤醒** 两种策略，并内置 Per-Monitor DPI（`GetDpiForMonitor`）精准缩放换算，跨不同分辨率与缩放比例的多屏环境依然严丝合缝（v2.0 侧边栏与 v1.0 居中浮窗双形态同步生效）。
3. **🔒 敏感信息自动遮罩 (Automatic Sensitive Data Masking)**：
   - **智能识别 6 类高敏隐私内容**：自动检测剪贴板中的 **API 密钥 / Token / JWT**（如 `sk-...`、`ghp_...`、`Bearer ...`）、**密码与连接串凭据**、**私钥证书块**、**18 位身份证号**、**16~19 位银行卡号** 以及 **11 位手机号码**。
   - **UI 安全打码 + 粘贴原样输出**：卡片界面默认对敏感字段智能打码（如 `sk-proj****9aB2`、`138****5678`）并标注醒目的金色隐私盾牌角标（`🛡️ 密钥/Token`、`🛡️ 银行卡号` 等），防止投屏、录屏或旁人窥屏泄露隐私；点击卡片右上角 **`👁` / `🙈` 小眼睛按钮**（或右键菜单）可随时单条切换明文预览，且**双击/回车/快捷键粘贴或复制时始终输出 100% 完整原始明文**。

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

### 📥 绿色便携免安装版下载 (零依赖，双击即用)
无需安装 `.NET Runtime`、Git 或任何第三方运行库，解压即用，数据默认随程序根目录便携存储，不写系统注册表：

[![Download Portable Zip](https://img.shields.io/badge/下载便携压缩包-CopyBox--v4.9.0--Portable.zip-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v4.9.0/CopyBox-v4.9.0-Windows-x64-Portable.zip)  
[![Direct EXE](https://img.shields.io/badge/直接下载单文件-CopyBox.exe%20(v4.9.0%20·%203.22MB)-10B981?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/1Than499/CopyBox/releases/download/v4.9.0/CopyBox.exe)

*(历史版本可通过顶部 **Branches** 切换查看对应分支，或查阅右侧 [📦 GitHub Releases 发行版列表](https://github.com/1Than499/CopyBox/releases))*

</div>

---

## 📜 v2.1 版本更新说明 (What's New in v2.1)

### 🛠️ 核心修复与体验进化
1. **🖱️ 贴边收起后屏幕右边缘悬停自动唤出**：
   - 新增毫秒级屏幕右边缘热区感应引擎。当侧边栏贴边隐藏后，只需将鼠标移至屏幕最右侧边缘即可丝滑滑出界面；未锁定（`🔓`）状态下鼠标移出面板区域后自动平滑收起。
2. **⚡ 彻底修复首次点击「设置」崩溃问题**：
   - 移除单文件打包环境下存在字体流寻址隐患的第三方 UI 依赖，重构为 100% 原生 WPF 矢量 Fluent 控件样式，并加固初始化生命周期保护锁，首次及任意时刻打开设置均零崩溃、秒级响应。
3. **📁 便携版本地数据存储路径默认与程序根目录一致**：
   - 绿色便携版默认将配置文件（`settings.json`）、本地 SQLite 数据库（`clipboard.db`，同时自动兼容 `clipvault.db`）及图片/壁纸缓存直接保存在程序所在根目录，真正实现「整个文件夹拷入 U 盘或移动硬盘即插即用，数据随身走」。
4. **🔄 v1.0 居中浮窗与 v2.0 侧边栏双形态设置 100% 同源互通**：
   - 彻底统一两套界面形态下的全部设置项（6 大主题、自定义壁纸、背景透明度、本地存储路径与 SQLite 状态统计、关闭动作、双击卡片行为等），修改任意一项设置或迁移数据目录均在双形态间实时双向同步。
5. **🎨 「背景透明度」逻辑修正与 120FPS 满帧丝滑拖动**：
   - 修正透明度滑块语义：`0%` 代表完全不透明，向右滑动（`0% ~ 85%`）逐步增加背景通透度，且前景文字与图标始终保持 100% 锐利清晰；采用底层 DirectX 画刷 Alpha 通道原位更新与磁盘写入防抖技术，滑动调节全程零卡顿。
6. **🧩 快捷看板添加程序时默认自动提取程序原生图标**：
   - 在快捷看板添加应用程序（`.exe`）动作时，默认自动提取并高清渲染该程序的原生系统图标；同时保留自定义 Emoji 图标能力（填写 Emoji 则优先展示自定义 Emoji，留空则展示程序原生图标）。

---

# 🇨🇳 简体中文

## 🌟 为什么选择 CopyBox 3.0.0？

在日常使用 Windows 时，自带的剪贴板历史经常呼出迟缓、图片加载卡顿、缺少快速搜索和常用内容置顶功能；而市面上大多数第三方剪贴板工具不仅体积臃肿（基于 Electron 动辄占用几百兆内存），甚至强制捆绑云端同步，让密码、API Token、私信记录等极度敏感的数据面临泄露风险。

**CopyBox 3.0.0 全面进化**，它不仅是一个极速轻量的离线隐私剪贴板，更是 Windows 桌面边缘优雅的 **多屏自适应生产力抽屉**：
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
| `Enter` | 选定当前卡片并自动贴入目标窗口光标处（多选状态下直接合并贴入所选全部项） |
| `Ctrl + 单击` / `Shift + 单击` | 软件内逐条勾选或区间连选多张卡片（`Ctrl+A` 全选，`Ctrl+C` 合并复制） |
| `Ctrl + Alt + C` | 全局开启/结束「外部多选连选」，跨软件连续 `Ctrl+C` 自动累加合并到剪贴板 |
| `Del` | 从本地数据库物理删除当前选中的历史条目 |
| `P` | 将当前条目切换置顶状态 (Pin / Unpin) |
| `鼠标右键` 或 `Apps` | 呼出卡片功能上下文菜单 |
| `Esc` | 优先清空多选/搜索，再次按下瞬间收起并隐藏窗口 |

---

## 🛠️ 技术栈与底层架构 (v4.2.0 Rust Native)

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
- **打包形态**：零外部 DLL 依赖的单文件原生可执行程序（`3.12 MB`）

---

## 🚀 快速上手与本地编译

### 1. 编译 v4.2.0 Rust 原生版（推荐）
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

CopyBox v3.0.0 默认采用便携式根目录存储（与 `CopyBox.exe` 同目录），当你使用默认路径或自定义保存路径后，会在本地维护清晰的数据拓扑：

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

## 🌟 Why CopyBox 3.0.0?

Windows' built-in clipboard history frequently suffers from sluggish popups, slow thumbnail loading, and a lack of quick search or pinning capabilities. Most third-party alternatives are bloated Electron apps that consume hundreds of megabytes of RAM while forcing mandatory cloud synchronization—exposing sensitive credentials, private notes, and source code tokens to potential data leaks.

**CopyBox 3.0.0 is a major milestone release**: combining a lightweight, 100% offline privacy clipboard manager with **Native Offline OCR**, **Phone-to-PC QR LAN Quick Drop**, **Dynamic Tag Pills & Smart Template Macros**, and **Windows 11 Native Mica/Acrylic Backdrops**.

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
