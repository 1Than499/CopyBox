#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
RS_ROOT="$(cd -- "${SCRIPT_DIR}/.." && pwd)"
REPO_ROOT="$(cd -- "${RS_ROOT}/.." && pwd)"
PKG_DIR="${RS_ROOT}/packaging/linux"

BINARY=""
VERSION=""
OUT_DIR="${RS_ROOT}/target/linux-dist"
DEB_ARCH="amd64"

usage() {
    cat <<EOF
Usage: $(basename "$0") [options]
  --binary <path>     Path to Linux ELF CopyBox binary
  --version <ver>     Package version (defaults to workspace.package.version)
  --out <dir>         Output directory (default: copybox-rs/target/linux-dist)
  --arch <amd64|arm64> Target package architecture (default: amd64)
  -h, --help          Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --binary)
            BINARY="${2:-}"
            shift 2
            ;;
        --version)
            VERSION="${2:-}"
            shift 2
            ;;
        --out)
            OUT_DIR="${2:-}"
            shift 2
            ;;
        --arch)
            DEB_ARCH="${2:-}"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

case "$DEB_ARCH" in
    amd64) ARCH_NAME="x86_64" ;;
    arm64) ARCH_NAME="aarch64" ;;
    *)
        echo "Unsupported --arch value: $DEB_ARCH (expected amd64 or arm64)" >&2
        exit 1
        ;;
esac

if [[ -z "$BINARY" ]]; then
    for cand in \
        "${RS_ROOT}/target/${ARCH_NAME}-unknown-linux-gnu/release/CopyBox" \
        "${RS_ROOT}/target/release/CopyBox"; do
        if [[ -f "$cand" ]]; then
            BINARY="$cand"
            break
        fi
    done
fi

if [[ -z "$BINARY" || ! -f "$BINARY" ]]; then
    echo "Error: Linux CopyBox binary not found. Pass --binary <path> or build release first." >&2
    exit 1
fi

# Verify ELF magic (\x7fELF)
magic="$(head -c 4 "$BINARY" | od -An -tx1 | tr -d ' \n')"
if [[ "$magic" != "7f454c46" ]]; then
    echo "Error: $BINARY is not a valid ELF binary (magic=$magic)." >&2
    exit 1
fi

if [[ -z "$VERSION" ]]; then
    VERSION="$(awk '
        /^\[workspace\.package\]/ { in_sec = 1; next }
        /^\[/ { in_sec = 0 }
        in_sec && /^version[[:space:]]*=/ {
            gsub(/.*=[[:space:]]*"/, "", $0)
            gsub(/".*/, "", $0)
            print $0
            exit
        }
    ' "${RS_ROOT}/Cargo.toml")"
fi

if [[ -z "$VERSION" ]]; then
    echo "Error: Failed to determine version from ${RS_ROOT}/Cargo.toml" >&2
    exit 1
fi

for required in \
    "${PKG_DIR}/copybox.desktop" \
    "${PKG_DIR}/copybox.png" \
    "${PKG_DIR}/install-user.sh" \
    "${PKG_DIR}/uninstall-user.sh" \
    "${PKG_DIR}/README-Linux.txt"; do
    if [[ ! -f "$required" ]]; then
        echo "Error: Missing packaging asset: $required" >&2
        exit 1
    fi
done

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd -- "$OUT_DIR" && pwd)"

# Stage inside native Linux temp dir so permissions work cleanly even when repo lives on NTFS/DrvFs
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

echo "[package] CopyBox v${VERSION} (${ARCH_NAME} / ${DEB_ARCH})"
echo "[package] Binary: ${BINARY}"
echo "[package] Output: ${OUT_DIR}"

# 1. Portable .tar.gz
PORTABLE_NAME="CopyBox-v${VERSION}-Linux-${ARCH_NAME}"
PORTABLE_STAGE="${WORK_DIR}/${PORTABLE_NAME}"
PORTABLE_TAR="${OUT_DIR}/${PORTABLE_NAME}-Portable.tar.gz"
mkdir -p "$PORTABLE_STAGE"
install -m 0755 "$BINARY" "${PORTABLE_STAGE}/CopyBox"
install -m 0644 "${PKG_DIR}/copybox.png" "${PORTABLE_STAGE}/copybox.png"
install -m 0644 "${PKG_DIR}/copybox.desktop" "${PORTABLE_STAGE}/copybox.desktop"
install -m 0755 "${PKG_DIR}/install-user.sh" "${PORTABLE_STAGE}/install-user.sh"
install -m 0755 "${PKG_DIR}/uninstall-user.sh" "${PORTABLE_STAGE}/uninstall-user.sh"
install -m 0644 "${PKG_DIR}/README-Linux.txt" "${PORTABLE_STAGE}/README-Linux.txt"
if [[ -f "${REPO_ROOT}/LICENSE" ]]; then
    install -m 0644 "${REPO_ROOT}/LICENSE" "${PORTABLE_STAGE}/LICENSE"
fi
tar -C "$WORK_DIR" -czf "$PORTABLE_TAR" "$PORTABLE_NAME"
echo "[package] TAR_OK: ${PORTABLE_TAR}"

# 2. Debian / Ubuntu .deb
if command -v dpkg-deb >/dev/null 2>&1; then
    DEB_STAGE="${WORK_DIR}/deb-root"
    DEB_OUT="${OUT_DIR}/copybox_${VERSION}_${DEB_ARCH}.deb"
    mkdir -p \
        "${DEB_STAGE}/DEBIAN" \
        "${DEB_STAGE}/usr/bin" \
        "${DEB_STAGE}/usr/share/applications" \
        "${DEB_STAGE}/usr/share/icons/hicolor/256x256/apps" \
        "${DEB_STAGE}/usr/share/doc/copybox"
    chmod 0755 "${DEB_STAGE}/DEBIAN"

    install -m 0755 "$BINARY" "${DEB_STAGE}/usr/bin/copybox"
    ln -sf copybox "${DEB_STAGE}/usr/bin/CopyBox"
    install -m 0644 "${PKG_DIR}/copybox.desktop" "${DEB_STAGE}/usr/share/applications/copybox.desktop"
    install -m 0644 "${PKG_DIR}/copybox.png" "${DEB_STAGE}/usr/share/icons/hicolor/256x256/apps/copybox.png"
    if [[ -f "${REPO_ROOT}/LICENSE" ]]; then
        install -m 0644 "${REPO_ROOT}/LICENSE" "${DEB_STAGE}/usr/share/doc/copybox/copyright"
    fi

    INSTALLED_SIZE="$(du -sk "${DEB_STAGE}/usr" | awk '{print $1}')"
    cat > "${DEB_STAGE}/DEBIAN/control" <<EOF
Package: copybox
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_SIZE}
Depends: libc6 (>= 2.31)
Recommends: fonts-noto-cjk | fonts-wqy-microhei, xdg-utils
Maintainer: 1Than499 <https://github.com/1Than499/CopyBox>
Homepage: https://github.com/1Than499/CopyBox
Description: Fast, offline-first clipboard manager and snippet workbench
 CopyBox is a lightweight, zero-dependency clipboard manager and reusable
 snippet workbench built in pure Rust for Linux (X11 and Wayland) desktops.
EOF
    chmod 0644 "${DEB_STAGE}/DEBIAN/control"

    DPKG_ARGS=()
    if dpkg-deb --help 2>&1 | grep -q -- '--root-owner-group'; then
        DPKG_ARGS+=(--root-owner-group)
    fi
    dpkg-deb "${DPKG_ARGS[@]}" --build "$DEB_STAGE" "$DEB_OUT" >/dev/null
    echo "[package] DEB_OK: ${DEB_OUT}"
else
    echo "[package] WARN: dpkg-deb not found, skipping .deb package."
fi

# 3. AppImage (builds .AppImage if appimagetool is available, otherwise reports skip)
APPDIR="${WORK_DIR}/CopyBox.AppDir"
mkdir -p "${APPDIR}/usr/bin"
install -m 0755 "$BINARY" "${APPDIR}/usr/bin/copybox"
ln -sf copybox "${APPDIR}/usr/bin/CopyBox"
install -m 0644 "${PKG_DIR}/copybox.desktop" "${APPDIR}/copybox.desktop"
install -m 0644 "${PKG_DIR}/copybox.png" "${APPDIR}/copybox.png"
ln -sf copybox.png "${APPDIR}/.DirIcon"
cat > "${APPDIR}/AppRun" <<'EOF'
#!/usr/bin/env sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "${HERE}/usr/bin/copybox" "$@"
EOF
chmod 0755 "${APPDIR}/AppRun"

APPTOOL="${APPIMAGETOOL:-}"
if [[ -z "$APPTOOL" ]] && command -v appimagetool >/dev/null 2>&1; then
    APPTOOL="$(command -v appimagetool)"
fi

if [[ -n "$APPTOOL" && -x "$APPTOOL" ]]; then
    APPIMAGE_OUT="${OUT_DIR}/CopyBox-v${VERSION}-Linux-${ARCH_NAME}.AppImage"
    rm -f "$APPIMAGE_OUT"
    ARCH="$ARCH_NAME" APPIMAGE_EXTRACT_AND_RUN=1 "$APPTOOL" --no-appstream "$APPDIR" "$APPIMAGE_OUT" >/dev/null
    chmod 0755 "$APPIMAGE_OUT"
    echo "[package] APPIMAGE_OK: ${APPIMAGE_OUT}"
else
    echo "[package] INFO: appimagetool not found; prepared standard AppDir structure and skipped .AppImage generation."
fi

# 4. SHA256SUMS.txt
(
    cd "$OUT_DIR"
    rm -f SHA256SUMS.txt
    shopt -s nullglob
    files=(*.tar.gz *.deb *.AppImage)
    if [[ ${#files[@]} -gt 0 ]]; then
        sha256sum "${files[@]}" > SHA256SUMS.txt
        echo "[package] SHA256_OK: ${OUT_DIR}/SHA256SUMS.txt"
    fi
)
