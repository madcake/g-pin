#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "Usage: $0 <binary-path> <version> <output-deb-path>" >&2
  exit 1
fi

BIN_PATH="$1"
RAW_VERSION="$2"
OUTPUT_DEB="$3"

if [ ! -f "$BIN_PATH" ]; then
  echo "Binary not found: $BIN_PATH" >&2
  exit 1
fi

DEB_VERSION="${RAW_VERSION#v}"
if ! [[ "$DEB_VERSION" =~ ^[0-9][0-9A-Za-z.+~-]*$ ]]; then
  DEB_VERSION="0.1.0"
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

STAGE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/grab-pinterest-deb.XXXXXX")"
cleanup() {
  rm -rf "$STAGE_DIR"
}
trap cleanup EXIT

mkdir -p \
  "$STAGE_DIR/DEBIAN" \
  "$STAGE_DIR/usr/bin" \
  "$STAGE_DIR/usr/share/applications" \
  "$STAGE_DIR/usr/share/icons/hicolor/1024x1024/apps" \
  "$STAGE_DIR/usr/share/pixmaps"

install -m 0755 "$BIN_PATH" "$STAGE_DIR/usr/bin/grab-pinterest"
install -m 0644 "$SCRIPT_DIR/grab-pinterest.desktop" "$STAGE_DIR/usr/share/applications/grab-pinterest.desktop"
install -m 0644 "$REPO_ROOT/assets/app_icon.png" "$STAGE_DIR/usr/share/icons/hicolor/1024x1024/apps/grab-pinterest.png"
install -m 0644 "$REPO_ROOT/assets/app_icon.png" "$STAGE_DIR/usr/share/pixmaps/grab-pinterest.png"

INSTALLED_SIZE="$(du -sk "$STAGE_DIR/usr" | awk '{print $1}')"

cat > "$STAGE_DIR/DEBIAN/control" <<EOF
Package: grab-pinterest
Version: $DEB_VERSION
Section: graphics
Priority: optional
Architecture: amd64
Installed-Size: $INSTALLED_SIZE
Maintainer: madcake <https://github.com/madcake/g-pin>
Homepage: https://github.com/madcake/g-pin
Depends: libc6, libgtk-3-0t64 | libgtk-3-0, libwebkit2gtk-4.1-0, libsoup-3.0-0, libfontconfig1, libfreetype6, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libgl1, libegl1
Description: Fast desktop Pinterest browser, board viewer, and downloader
 Desktop Pinterest client built with Rust and GPUI featuring board browsing,
 embedded WebView authentication, visual recommendations, and image downloads.
EOF

mkdir -p "$(dirname "$OUTPUT_DEB")"
dpkg-deb --root-owner-group --build "$STAGE_DIR" "$OUTPUT_DEB"
