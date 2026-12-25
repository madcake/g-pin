#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "Usage: $0 <app-bundle-path> <volume-icon-icns> <output-dmg-path>" >&2
  exit 1
fi

APP_BUNDLE="$1"
VOLUME_ICON="$2"
OUTPUT_DMG="$3"

if [ ! -d "$APP_BUNDLE" ]; then
  echo "App bundle not found: $APP_BUNDLE" >&2
  exit 1
fi

APP_NAME="$(basename "$APP_BUNDLE")"
STAGE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/grab-pinterest-dmg.XXXXXX")"
cleanup() {
  rm -rf "$STAGE_DIR"
}
trap cleanup EXIT

ditto "$APP_BUNDLE" "$STAGE_DIR/$APP_NAME"
ln -s /Applications "$STAGE_DIR/Applications"

if [ -f "$VOLUME_ICON" ]; then
  cp "$VOLUME_ICON" "$STAGE_DIR/.VolumeIcon.icns"
  if command -v SetFile >/dev/null 2>&1; then
    SetFile -a C "$STAGE_DIR" || true
  fi
fi

mkdir -p "$(dirname "$OUTPUT_DMG")"
rm -f "$OUTPUT_DMG"
hdiutil create \
  -volname "Grab Pinterest" \
  -srcfolder "$STAGE_DIR" \
  -ov \
  -format UDZO \
  "$OUTPUT_DMG"
