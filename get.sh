#!/bin/sh
# One-line install of the latest system-tray-monitor release, no sudo:
#   curl -fsSL https://raw.githubusercontent.com/gabrielgua/system-tray-monitor/main/get.sh | sh
# Uninstall:
#   curl -fsSL https://raw.githubusercontent.com/gabrielgua/system-tray-monitor/main/get.sh | sh -s -- --uninstall
set -eu

REPO=gabrielgua/system-tray-monitor
NAME=system-tray-monitor-x86_64-linux
URL="https://github.com/$REPO/releases/latest/download/$NAME.tar.gz"

if [ "$(uname -s)" != Linux ] || [ "$(uname -m)" != x86_64 ]; then
	echo "system-tray-monitor only has a build for x86_64 Linux" >&2
	exit 1
fi
if [ "${1:-}" != "--uninstall" ] && ! { ldconfig -p 2>/dev/null || /sbin/ldconfig -p 2>/dev/null; } | grep -q 'libwebkit2gtk-4.1\.so\.0'; then
	echo "system-tray-monitor needs WebKitGTK 4.1 (preinstalled on Ubuntu 24.04+)." >&2
	echo "Install it with: sudo apt install libwebkit2gtk-4.1-0" >&2
	exit 1
fi

TMP="$(mktemp -d)"
trap 'rm -rf -- "$TMP"' EXIT
echo "downloading $URL"
if command -v curl >/dev/null; then
	curl -fsSL "$URL" -o "$TMP/app.tar.gz"
else
	wget -qO "$TMP/app.tar.gz" "$URL"
fi
tar -xzf "$TMP/app.tar.gz" -C "$TMP"
bash "$TMP/$NAME/install.sh" "$@"
