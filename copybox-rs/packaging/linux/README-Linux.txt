CopyBox Linux Portable (x86_64)
================================

[中文说明]
1. 快速运行
   - 直接运行: ./CopyBox
   - 后台静默启动: ./CopyBox --silent
   - 免 root 安装到当前用户菜单 (~/.local): ./install-user.sh
   - 卸载用户菜单安装: ./uninstall-user.sh

2. 绿色便携模式
   - 默认数据存放在 ~/.local/share/copybox 与 ~/.config/copybox。
   - 若在 CopyBox 同目录创建 portable.flag (例如: touch portable.flag)，数据将直接保存在程序同目录。

3. 常用命令行参数
   --toggle           切换主窗口显示 / 隐藏（适合绑定桌面全局快捷键）
   --show             显示主窗口
   --hide             隐藏主窗口
   --silent           静默启动到托盘
   --data-dir <DIR>   指定自定义数据目录
   --self-test        运行离线渲染与控制器自检（无需显示服务器）
   --quit             通知已运行实例优雅退出
   --version          查看版本号

4. 环境变量
   COPYBOX_BACKEND=x11|wayland   强制指定显示后端
   COPYBOX_SCALE=1.5             覆盖 HiDPI 缩放倍率

5. 显示协议与快捷键
   - X11: 完整支持透明圆角、全局快捷键、XFixes 后台剪贴板监听、跨窗口自动粘贴与贴边抽屉。
   - Wayland (KDE / Hyprland / Sway / Niri 等 wlroots 合成器): 支持 wlr-layer-shell 贴边停靠与 wlr-data-control 后台剪贴板监听；推荐在合成器中绑定 `copybox --toggle`。
   - Wayland (GNOME): 自动降级为居中窗口模式；可在“设置 → 键盘 → 自定义快捷键”中绑定 `copybox --toggle`。

6. 运行依赖
   - 仅依赖基础 glibc >= 2.31（Ubuntu 20.04+ / Debian 11+ / Arch / Fedora 等），零外部桌面 C 动态库依赖。
   - 建议系统中已安装中文字体（如 fonts-noto-cjk 或 noto-fonts-cjk）及 xdg-utils。

[English]
1. Run directly with `./CopyBox`, or install to `~/.local` without root via `./install-user.sh` (`./uninstall-user.sh` to remove).
2. Create an empty `portable.flag` next to `CopyBox` to keep data in the executable directory.
3. Useful flags: `--toggle`, `--show`, `--hide`, `--silent`, `--data-dir <DIR>`, `--self-test`, `--quit`, `--version`.
4. Env vars: `COPYBOX_BACKEND=x11|wayland`, `COPYBOX_SCALE=1.5`.
5. Requires only `glibc >= 2.31` (zero external desktop `.so` dependencies). Install a CJK font (`fonts-noto-cjk` / `noto-fonts-cjk`) and `xdg-utils` for best experience.
