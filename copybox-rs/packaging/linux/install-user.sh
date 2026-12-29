#!/usr/bin/env sh
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
BIN_SRC="$SCRIPT_DIR/CopyBox"
ICON_SRC="$SCRIPT_DIR/copybox.png"
DESKTOP_SRC="$SCRIPT_DIR/copybox.desktop"

if [ ! -f "$BIN_SRC" ]; then
    echo "Error: CopyBox binary not found at $BIN_SRC" >&2
    exit 1
fi

BIN_DIR="${HOME}/.local/bin"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}"
APP_DIR="${DATA_DIR}/applications"
ICON_DIR="${DATA_DIR}/icons/hicolor/256x256/apps"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"

install -m 0755 "$BIN_SRC" "$BIN_DIR/CopyBox"
ln -sf "CopyBox" "$BIN_DIR/copybox"

if [ -f "$ICON_SRC" ]; then
    install -m 0644 "$ICON_SRC" "$ICON_DIR/copybox.png"
fi

if [ -f "$DESKTOP_SRC" ]; then
    sed "s|^Exec=.*|Exec=${BIN_DIR}/CopyBox|" "$DESKTOP_SRC" > "$APP_DIR/copybox.desktop"
    chmod 0644 "$APP_DIR/copybox.desktop"
fi

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${DATA_DIR}/icons/hicolor" >/dev/null 2>&1 || true
fi

cat <<EOF
CopyBox 已安装到用户目录（无需 root 权限）：
  可执行文件: ${BIN_DIR}/CopyBox （及软链 ${BIN_DIR}/copybox）
  桌面入口:   ${APP_DIR}/copybox.desktop
  应用图标:   ${ICON_DIR}/copybox.png

请确保 ${BIN_DIR} 在你的 PATH 中。

全局快捷键绑定示例（在 Wayland / GNOME 等不支持直接抓取全局热键的环境中推荐使用）：
  - GNOME:    设置 → 键盘 → 查看及自定义快捷键 → 自定义快捷键，命令填: ${BIN_DIR}/copybox --toggle
  - KDE:      系统设置 → 快捷键 → 添加命令: ${BIN_DIR}/copybox --toggle
  - Hyprland: bind = ALT, V, exec, ${BIN_DIR}/copybox --toggle
  - Sway:     bindsym Mod1+v exec ${BIN_DIR}/copybox --toggle
EOF
