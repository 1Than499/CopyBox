#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
RS_ROOT="$(cd -- "${SCRIPT_DIR}/.." && pwd)"
OUT_DIR="${RS_ROOT}/target/linux-dist"
SKIP_TESTS=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --out)
            OUT_DIR="${2:-}"
            shift 2
            ;;
        --skip-tests)
            SKIP_TESTS=1
            shift
            ;;
        -h|--help)
            echo "Usage: $(basename "$0") [--out <dir>] [--skip-tests]"
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 1
            ;;
    esac
done

pushd "$RS_ROOT" >/dev/null
trap 'popd >/dev/null' EXIT

if [[ "$SKIP_TESTS" -eq 0 ]]; then
    echo "[build-linux] Running workspace unit tests..."
    cargo test --workspace
fi

echo "[build-linux] Building release binary..."
cargo build --release -p copybox-app

BIN="${RS_ROOT}/target/release/CopyBox"
if [[ ! -f "$BIN" ]]; then
    echo "Error: Expected binary not found at $BIN" >&2
    exit 1
fi

echo "[build-linux] Checking shared library dependencies..."
LDD_OUT="$(ldd "$BIN")"
echo "$LDD_OUT"
for forbidden in libX11 libwayland libgtk libgdk libfontconfig libdbus libsqlite libxcb libGL; do
    if echo "$LDD_OUT" | grep -q "$forbidden"; then
        echo "Error: Unexpected external desktop library dependency detected: $forbidden" >&2
        exit 1
    fi
done

echo "[build-linux] Running headless self-test..."
"$BIN" --self-test

echo "[build-linux] Packaging distributables..."
ARCH_DEB="amd64"
case "$(uname -m)" in
    aarch64|arm64) ARCH_DEB="arm64" ;;
esac
bash "${SCRIPT_DIR}/package-linux.sh" --binary "$BIN" --out "$OUT_DIR" --arch "$ARCH_DEB"
echo "[build-linux] ALL_DONE: ${OUT_DIR}"
