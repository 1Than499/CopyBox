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

[ **🎄 v5.2.1 圣诞特别版** ](#-v521-v52-圣诞特别版更新亮点-whats-new-in-v521) | [ **🚀 v5.1.1 更新亮点** ](#-v511-更新亮点-whats-new-in-v511) | [ **✨ v5.0.0 里程碑** ](#-v500-重大更新-whats-new-in-v500) | [ **🇨🇳 简体中文** ](#-简体中文) | [ **🇺🇸 English** ](#-english)

</div>

---

## 🎄 v5.2.1 (`v5.2.🎄` 圣诞特别版) 更新亮点 (What's New in v5.2.1)

**CopyBox v5.2.1（UI 圣诞彩蛋版本 `v5.2.🎄`）** 集中落地社区反馈的十大高频刚需进化，覆盖图像无损透明通道、富文本双态持久化、主界面直达自定义分类与 14 项快捷按钮、极简左轨焕新减负、KeePass 置顶窗口守卫、跨板块联搜与全量数据 ZIP 一键备份，并通过全仓 **152 项**自动化单测与深度渲染热路径优化：

1. **🖼️ 透明圆角截图无损保真（粘贴 WPS / Office / 浏览器不再发白）**：
   - 重构图像捕获与写回引擎：同步保留完整 Alpha 通道 `PNG` 与 `CF_DIBV5` 格式，内置 CRC-32 损坏防呆与超大位图安全回退；圆角截图或透明 PNG 粘贴至深色文档/画布边缘丝滑抗锯齿，彻底告别四季刺眼白底直角。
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

## 🚀 v5.1.1 更新亮点 (What's New in v5.1.1)

**CopyBox v5.1.1** 聚焦高频交互痛点根治、极简高效定制与超大剪贴板稳定性防线，带来九大核心进化：

1. **🪶 全新「极简流式模式（Minimal Stream Mode）」+ 来源应用真实图标**：
   - 侧边栏 / 居中 / 跟随鼠标全形态均支持一键切换（与完整视图无缝互切不隐窗）：隐藏厚重顶栏与底栏，改为 **40px 左侧极窄垂直图标轨**（设置、按需搜索、全部/文本/图片/文件、自绘标签筛选菜单、常用短语、钉住与一键还原完整视图）；
   - 右侧 0px 起步呈现 **无边框 1px 分割线平铺流**——短文本极紧凑单行、图片保持真实纵横比左对齐留白、**文件与文件路径卡片继续保留紧凑「文件 | 路径 | 共存 | 连贴」四态切换条**；
   - 全新零句柄占用 Win32 来源应用图标引擎，在每条记录右上角展示 **16×16 真实彩色应用图标**（如资源管理器、PowerShell、画图、浏览器、记事本等）与 `⋮` 极简菜单入口；搜索框平时隐藏零占位，`Ctrl+F` 或点击放大镜丝滑滑出、`Esc` 自动收起。
2. **🔍 三模式定框缩放（`UI + 文字` / `仅布局 UI` / `仅文字`）+ 拖边可选联动**：
   - 「设置 → 外观」支持 **`界面 + 文字`**、**`仅布局 UI`** 与 **`仅调节文字`** 三模式自由切换（配 85%–140% 无级滑块、4 档预设及 `Ctrl + +/-/0`、`Ctrl + 滚轮` 快捷缩放）；
   - **保持当前窗口外框大小不变**，仅内部排版、按钮图标、卡片间距与字号随所选模式精准自适应缩放，彻底告别窗口越调越撑爆屏幕的困扰；
   - 新增 **「拖动边框联动缩放 UI」** 独立开关，拖拽调节窗口大小时可按需选择常规重排或联动缩放 UI，并完整纳入配置备份。
3. **⚡ 双击快唤模式（`双击 V (VV)` / `双击 Ctrl` / `双击 Alt` · 呼出/隐藏双向支持）**：
   - 「设置 → 通用」新增可选双击快唤触发器（默认关闭），支持 **`双击 V (VV)`**、**`双击 Ctrl`**、**`双击 Alt`** 与 **灵敏 / 标准 / 宽松** 3 档判定速度；窗口隐藏时连按瞬间呼出、窗口已显示时再连按一键隐藏（在搜索框/编辑框内正常打字绝不误触）；
   - `VV` 模式配套 **「选贴后自动清理前导 `v` 字符」** 开关，在任意外部输入框连按两次 `V` 选贴后自动退格清理残留字符，流畅替代传统快捷短语/快贴工具手感。
4. **🛡️ 无焦点防断焦检索（重命名 / Excel 筛选框零失焦）**：
   - 在资源管理器 `F2` 文件重命名框、Excel / WPS 筛选框等极易失焦的前台输入场景下，点击或使用 CopyBox 搜索框（剪贴板 & 常用页签）保持无焦点 `WS_EX_NOACTIVATE` 状态，并通过低级键盘直通引擎实现拼音首字母、英文与符号实时检索及 `Enter` 直贴，外部重命名框/筛选框全程不关闭、不断焦；
   - 防断焦态下搜索框呈现翠绿保护提示色，双击搜索框可随时切回常规前景窗口启用系统中文输入法。
5. **🪟 居中模式双料修复（唤醒置顶 + 点击外部/切窗秒隐藏）**：
   - 修复打开文件管理器等其它窗口后，再按快捷键偶尔无法将居中窗口唤醒至最上层的问题，同时修复任务栏持有焦点时的误判；
   - 为居中模式「点击外部自动隐藏」引入全局鼠标钩子 + 前台窗口切换监听双引擎，彻底解决点击任务栏、`Win+E`、`Alt+Tab` 或切换到管理员权限窗口时自动隐藏不灵的问题。
6. **🔓 彻底根治删除文件 / 文件夹提示「文件已被 CopyBox 占用」**：
   - 全仓清除全部基于文件路径直锁句柄的 WIC 图片解码调用，全面重构为显式带 `FILE_SHARE_DELETE` 的短命句柄一次性读入内存并即刻释放系统句柄，再经纯内存流解码（同步消灭临时 `.bmp` 文件落地）；
   - 系统文件/文件夹选择框全面补充 `FOS_NOCHANGEDIR | FOS_DONTADDTORECENT` 与进程工作目录守卫，启动锚定程序根目录，并在 OLE 拖放结束后主动释放 COM 对象，随时删除/移动文件与文件夹零占用。
7. **📍 跟随鼠标模式新增「自定义」固定呼出位置**：
   - 设置页「唤出对齐位置」由 3 档升级为 4 档（`光标旁` / `居中靠右` / `居中对准` / `自定义`）；
   - 选中「自定义」后可打开所见即所得拖动定位浮层，定位期间自动暂停失焦隐藏，支持整窗自由拖拽至主屏或副屏任意位置（实时显示 `(X, Y)` 坐标，`Enter` 保存 / `Esc` 取消），跨屏/混合 DPI 自动防出界钳制，并完整支持配置备份与恢复。
8. **🧱 Excel / 超大数据量防卡死崩溃五道防线**：
   - 针对复制巨型 Excel 表格（数万行 / 数十 MB）后打开主界面卡顿甚至崩溃的问题，建立全链路五道护栏：**4 MiB 捕获零放大上限**（超长纯文本安全截断且严禁 Excel 大表格回退抓取巨型 `CF_DIB` 位图）、**SQLite 列表 4,096 字符轻量投影**（点击粘贴/预览/导出时按需无损拉取完整内容）、**右键菜单 O(1) 表格结构快检**，以及 **256 KB 自动化规则/搜索/编辑防卡死阈值**，通过 10 MiB / 24 MiB 超大负载压测零崩溃秒开。
9. **🪶 6 项零功能损失深度内存瘦身**：
   - 引入 **5 秒轻休眠 / 30 秒深休眠** 两段式后台回收机制（自动释放 GPU 渲染面与内存列表，唤醒毫秒恢复）、缩略图缓存 **16 MiB / 4 MiB 像素字节预算 LRU**、SQLite `2 MB` 页缓存与闲时 `shrink_memory()`、静默开机延迟拉库 + 常用页签按需加载，以及关闭多行编辑器即刻释放 64 级撤销栈；实机静默后台工作集仅 **`~0.12 MB`**，私有内存压至 **`~2.3 MB`**。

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

## 🚀 What's New in v5.1.1

1. **🪶 Minimal Stream Mode + Real Source-App Icons**: One-click switch (works seamlessly across Sidebar, Centered, and Follow-Cursor modes without hiding the window) replacing top/bottom chrome bars with a **40px left icon rail** and a **borderless 1px-divider flat feed** — ultra-compact single-line short text, aspect-preserving left-aligned image thumbs, **inline 4-way File output pills (`File | Path | Both | Seq`)** on file cards, zero-lock **16×16 real Win32 source-app icons** + `⋮` menu in the top-right corner, and an on-demand `Ctrl+F` search bar (`Esc` to collapse).
2. **🔍 3-Mode Fixed-Frame Scaling (`UI + Text` / `UI Layout Only` / `Text Only`) + Optional Resize-Linked UI**: Keeps the outer window frame dimensions fixed while scaling internal layout, icons, spacing, and/or typography across `85%–140%` (`Ctrl + +/-/0` & `Ctrl + Wheel` supported), plus a dedicated **Resize-Border Scales UI** toggle in Settings — all persisted in profile backups.
3. **⚡ Double-Tap Quick Wake (`Double V (VV)` / `Double Ctrl` / `Double Alt`)**: Optional toggleable double-tap trigger (off by default) with 3 sensitivity speeds (`Fast` / `Normal` / `Relaxed`) that both **summons and dismisses** CopyBox cleanly while ignoring typing inside search/editor fields; `VV` mode includes automatic cleanup of the leading `v` characters after pasting.
4. **🛡️ Focus-Preserving No-Activate Search**: Search Clipboard & Snippets with Pinyin initials, ASCII, and instant `Enter` paste while keeping `WS_EX_NOACTIVATE` — zero focus loss in Windows Explorer `F2` rename boxes and Excel/WPS filter popups (emerald guard styling; double-click the search box anytime to switch into full foreground IME input).
5. **🪟 Centered Mode Raise & Auto-Dismiss Overhaul**: Fixed Centered Mode occasionally failing to rise above newly opened windows (such as File Explorer) when summoned by hotkey, and upgraded Click-Outside Auto-Hide with a dual global mouse hook + foreground window-change observer so taskbar clicks, `Win+E`, `Alt+Tab`, and elevated windows dismiss reliably.
6. **🔓 Zero File/Folder Handle Locks**: Eliminated all path-locking `IWICImagingFactory::CreateDecoderFromFilename` calls and temp `.bmp` writes across the entire codebase in favor of short-lived `FILE_SHARE_DELETE` reads + in-memory WIC decoding, added `FOS_NOCHANGEDIR` / CWD restoration guards on all file dialogs, pinned process CWD on startup, and explicitly released OLE drag-and-drop COM handles.
7. **📍 Custom Fixed Popup Position in Follow-Cursor Mode**: Upgraded cursor popup alignment to 4 options (`Near Cursor` / `Center-Right` / `Center on Cursor` / `Custom`), with a WYSIWYG drag-to-place overlay (live `(X, Y)` readout, multi-monitor & negative-coordinate clamping, `Enter` to save / `Esc` to cancel) persisted across restarts and config backups.
8. **🧱 Mega-Excel / Huge Payload 5-Layer Crash Guard**: Prevents freezes and crashes after copying massive Excel spreadsheets via a **4 MiB zero-amplification capture cap** (blocking huge `CF_DIB` fallbacks on large tables), **4,096-char lightweight SQLite list projections** with lossless on-demand full loading on paste/preview/export, **O(1) context-menu table detection**, and **256 KB** rule/search/editor safety limits — stress-tested with 10 MiB / 24 MiB payloads.
9. **🪶 6-Point Zero-Compromise RAM Optimization**: Two-stage idle hibernation (**5s light / 30s deep** reclaiming GPU render targets and in-memory lists), byte-budgeted LRU thumbnail cache (`16 MiB` active / `4 MiB` idle), `2 MB` SQLite page cache + `shrink_memory()`, deferred `--silent` DB loading, lazy Snippets tab loading, and immediate 64-level undo-stack cleanup on editor close — holding idle working set at **`~0.12 MB`** and private bytes around **`~2.3 MB`**.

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
