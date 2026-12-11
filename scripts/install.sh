#!/usr/bin/env bash
# Per-user install (no sudo): the app in ~/.local/bin, its icons, launcher
# and the companion GNOME extension under ~/.local/share.
#
# Runs from the repo (after scripts/build.sh) or from an unpacked release
# tarball (see scripts/package.sh and get.sh).
#   install.sh              install or update, then (re)start the app
#   install.sh --uninstall  remove everything it installed
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
EXT_UUID=system-tray-monitor@gabrielgua.github.io

if [ -d "$HERE/../src-tauri" ]; then
	ROOT="$(cd "$HERE/.." && pwd)" # repo checkout
	BIN="$ROOT/src-tauri/target/release/system-tray-monitor"
	ICONS="$ROOT/src-tauri/icons"
else
	ROOT="$HERE" # release tarball
	BIN="$ROOT/bin/system-tray-monitor"
	ICONS="$ROOT/icons"
fi
EXT_SRC="$ROOT/gnome-extension/$EXT_UUID"

APP_BIN="$HOME/.local/bin/system-tray-monitor"
DESKTOP="$HOME/.local/share/applications/system-tray-monitor.desktop"
EXT_DIR="$HOME/.local/share/gnome-shell/extensions/$EXT_UUID"
ICON_DIRS=("$HOME/.local/share/icons/hicolor/128x128/apps" "$HOME/.local/share/icons/hicolor/512x512/apps")

have_shell_settings() {
	command -v gsettings >/dev/null && gsettings list-schemas 2>/dev/null | grep -qx org.gnome.shell
}

stop_app() {
	pkill -x system-tray-mon 2>/dev/null || true
	sleep 1
}

if [ "${1:-}" = "--uninstall" ]; then
	stop_app
	if have_shell_settings; then
		enabled=$(gsettings get org.gnome.shell enabled-extensions)
		if [[ "$enabled" == *"'$EXT_UUID'"* ]]; then
			# Drop our uuid from the list, keeping the others.
			next=$(printf '%s' "$enabled" | sed -E "s/'$EXT_UUID'(, )?//; s/, \]/]/")
			gsettings set org.gnome.shell enabled-extensions "$next"
		fi
	fi
	rm -f -- "$APP_BIN" "$DESKTOP" "$HOME/.config/autostart/system-tray-monitor.desktop" \
		"${ICON_DIRS[0]}/system-tray-monitor.png" "${ICON_DIRS[1]}/system-tray-monitor.png"
	rm -rf -- "$EXT_DIR"
	echo "system-tray-monitor removed (settings in ~/.config/system-tray-monitor were kept;"
	echo "delete them too if you want)"
	exit 0
fi

[ -x "$BIN" ] || { echo "no app binary at $BIN (in the repo, run scripts/build.sh first)" >&2; exit 1; }

stop_app
install -Dm755 "$BIN" "$APP_BIN"
install -Dm644 "$ICONS/128x128.png" "${ICON_DIRS[0]}/system-tray-monitor.png"
install -Dm644 "$ICONS/icon.png" "${ICON_DIRS[1]}/system-tray-monitor.png"
mkdir -p "$(dirname "$DESKTOP")"
cat > "$DESKTOP" <<DESKTOP
[Desktop Entry]
Type=Application
Name=System monitor tray
Comment=CPU, temperature and RAM in the top bar
Exec=$APP_BIN
Icon=system-tray-monitor
Terminal=false
Categories=Utility;
DESKTOP

# Companion GNOME Shell extension: single-click top-bar button.
mkdir -p "$EXT_DIR"
cp "$EXT_SRC"/* "$EXT_DIR/"
if have_shell_settings; then
	enabled=$(gsettings get org.gnome.shell enabled-extensions)
	if [[ "$enabled" != *"'$EXT_UUID'"* ]]; then
		if [[ "$enabled" == "@as []" || "$enabled" == "[]" ]]; then
			gsettings set org.gnome.shell enabled-extensions "['$EXT_UUID']"
		else
			gsettings set org.gnome.shell enabled-extensions "${enabled%]*}, '$EXT_UUID']"
		fi
		echo "enabled the GNOME extension; log out and back in once to load it"
	fi
fi

# Start it in its own systemd scope (like apps launched from GNOME), so it
# outlives this shell and whatever terminal or tool ran the installer.
if command -v systemd-run >/dev/null && systemd-run --user --scope --quiet --collect \
	--unit="app-system-tray-monitor-$(date +%s)" -- true 2>/dev/null; then
	systemd-run --user --scope --quiet --collect --unit="app-system-tray-monitor-$(date +%s%N)" \
		-- "$APP_BIN" >/dev/null 2>&1 &
else
	setsid nohup "$APP_BIN" >/dev/null 2>&1 &
fi
echo "installed to ~/.local/bin/system-tray-monitor and started"
