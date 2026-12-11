#!/usr/bin/env bash
# Packs the built app, its icons, the GNOME extension and install.sh into
# release/system-tray-monitor-x86_64-linux.tar.gz (what get.sh downloads).
#   scripts/build.sh && scripts/package.sh
set -euo pipefail
cd "$(dirname "$0")/.."

BIN=src-tauri/target/release/system-tray-monitor
[ -x "$BIN" ] || { echo "build first: scripts/build.sh" >&2; exit 1; }
EXT_UUID=system-tray-monitor@gabrielgua.github.io
NAME=system-tray-monitor-x86_64-linux

STAGE="$(mktemp -d)"
trap 'rm -rf -- "$STAGE"' EXIT
mkdir -p "$STAGE/$NAME/bin" "$STAGE/$NAME/icons" "$STAGE/$NAME/gnome-extension"
install -m755 "$BIN" "$STAGE/$NAME/bin/"
install -m644 src-tauri/icons/128x128.png src-tauri/icons/icon.png "$STAGE/$NAME/icons/"
cp -r "gnome-extension/$EXT_UUID" "$STAGE/$NAME/gnome-extension/"
install -m755 scripts/install.sh "$STAGE/$NAME/"

mkdir -p release
tar -C "$STAGE" -czf "release/$NAME.tar.gz" "$NAME"
echo "release/$NAME.tar.gz"
