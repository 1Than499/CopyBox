#!/usr/bin/env sh
set -eu

BIN_DIR="${HOME}/.local/bin"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}"
CONFIG_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}"
APP_DIR="${DATA_DIR}/applications"
ICON_DIR="${DATA_DIR}/icons/hicolor/256x256/apps"
AUTOSTART_FILE="${CONFIG_DIR}/autostart/copybox.desktop"

rm -f \
    "$BIN_DIR/CopyBox" \
    "$BIN_DIR/copybox" \
    "$APP_DIR/copybox.desktop" \
    "$ICON_DIR/copybox.png" \
    "$AUTOSTART_FILE"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${DATA_DIR}/icons/hicolor" >/dev/null 2>&1 || true
fi

cat <<EOF
CopyBox 用户态程序与桌面入口已移除。
用户剪贴板数据与配置已保留，如需彻底删除请手动清理：
  - ${DATA_DIR}/copybox
  - ${CONFIG_DIR}/copybox
EOF
