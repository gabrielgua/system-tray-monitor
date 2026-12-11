#!/usr/bin/env bash
# Tests the GNOME extension against a real (headless) GNOME Shell without
# logging out: a private session bus and private XDG dirs, so the user's
# settings and running session are never touched. Starts the shell with the
# extension, runs the release app (real sensors), clicks the button, checks
# the popover opens and closes, and saves screenshots to .tmp/ext-test/.
#   scripts/build.sh && scripts/test-extension.sh
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
[ -x "$REPO/src-tauri/target/release/system-tray-monitor" ] || { echo "build first: scripts/build.sh" >&2; exit 1; }
OUT="$REPO/.tmp/ext-test"
T="$(mktemp -d)"
trap 'rm -rf -- "$T"' EXIT
mkdir -p "$OUT" "$T/run" "$T/cache" "$T/config/glib-2.0/settings" "$T/config/system-tray-monitor" "$T/data/gnome-shell/extensions/unsafe@test.local"
chmod 700 "$T/run"

UUID=system-tray-monitor@gabrielgua.github.io
cp -r "$REPO/gnome-extension/$UUID" "$T/data/gnome-shell/extensions/"
# Test-only helper: unsafe mode lets us use Shell.Eval and Screenshot.
cat > "$T/data/gnome-shell/extensions/unsafe@test.local/metadata.json" <<'EOF'
{"uuid": "unsafe@test.local", "name": "unsafe (test only)", "description": "test", "shell-version": ["48", "49", "50"]}
EOF
cat > "$T/data/gnome-shell/extensions/unsafe@test.local/extension.js" <<'EOF'
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
export default class Unsafe extends Extension {
	enable() { global.context.unsafe_mode = true; }
	disable() { global.context.unsafe_mode = false; }
}
EOF
cat > "$T/config/glib-2.0/settings/keyfile" <<EOF
[org/gnome/shell]
enabled-extensions=['$UUID', 'unsafe@test.local']
disable-user-extensions=false
welcome-dialog-last-shown-version='999'
EOF
# No autostart entry and no notifications from the test app.
echo '{"launchAtLogin": false, "notifications": false}' > "$T/config/system-tray-monitor/settings.json"

# Isolation is set BEFORE the private bus starts, so services it activates inherit it.
export XDG_CONFIG_HOME="$T/config" XDG_DATA_HOME="$T/data" XDG_CACHE_HOME="$T/cache" XDG_RUNTIME_DIR="$T/run"
export GSETTINGS_BACKEND=keyfile
unset DISPLAY WAYLAND_DISPLAY

dbus-run-session -- bash -s "$REPO" "$T" "$OUT" "$UUID" <<'INNER'
REPO="$1"; T="$2"; OUT="$3"; UUID="$4"
gnome-shell --headless --virtual-monitor 1280x720 --wayland --wayland-display ext-test > "$T/shell.log" 2>&1 &
shell=$!
for _ in $(seq 1 40); do
	gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell --method org.freedesktop.DBus.Properties.Get org.gnome.Shell ShellVersion >/dev/null 2>&1 && break
	sleep 0.5
done
sleep 3
# Like a real session: the app runs under XWayland (it can place its own
# window there). Mutter starts XWayland on demand and exports DISPLAY.
xdisplay=$(gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell --method org.gnome.Shell.Eval "imports.gi.GLib.getenv('DISPLAY') ?? ''" | sed -E "s/^\(true, '\"?//; s/\"?'\)\$//")
xauth=$(gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell --method org.gnome.Shell.Eval "imports.gi.GLib.getenv('XAUTHORITY') ?? ''" | sed -E "s/^\(true, '\"?//; s/\"?'\)\$//")
if [ -n "$xdisplay" ]; then
	echo "backend        x11 on XWayland $xdisplay"
	XAUTHORITY="$xauth" DISPLAY="$xdisplay" WAYLAND_DISPLAY=ext-test GDK_BACKEND=x11 RUST_LOG=system_tray_monitor=debug "$REPO/src-tauri/target/release/system-tray-monitor" > "$T/app.log" 2>&1 &
else
	echo "backend        wayland (no XWayland: the popover can't be placed, so centering isn't tested)"
	WAYLAND_DISPLAY=ext-test GDK_BACKEND=wayland RUST_LOG=system_tray_monitor=debug "$REPO/src-tauri/target/release/system-tray-monitor" > "$T/app.log" 2>&1 &
fi
app=$!
sleep 6
ev() { gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell --method org.gnome.Shell.Eval "const b = Main.panel.statusArea['$UUID']; $1"; }
# Just the value: gdbus prints (true, '"value"').
val() { ev "$1" | sed -E "s/^\(true, '\"?//; s/\"?'\)\$//"; }
shot() { gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell/Screenshot --method org.gnome.Shell.Screenshot.ScreenshotArea "$1" "$2" "$3" "$4" false "$OUT/$5" >/dev/null; }
state=$(gdbus call --session --dest org.gnome.Shell.Extensions --object-path /org/gnome/Shell/Extensions --method org.gnome.Shell.Extensions.GetExtensionInfo "$UUID" | grep -o "'state': <[^>]*>")
echo "extension      $state (1 = active)"
echo "button         $(val 'b ? [b.visible, b._cpuLabel.text, b._tempLabel.text, b._ramLabel.text].join(" | ") : "missing"')"
shot 780 0 500 40 bar.png
# A virtual pointer gives real click events.
ev 'const {Clutter} = imports.gi; globalThis.testPointer = Clutter.get_default_backend().get_default_seat().create_virtual_device(Clutter.InputDeviceType.POINTER_DEVICE); "ok"' >/dev/null
point() { ev "testPointer.notify_absolute_motion(imports.gi.GLib.get_monotonic_time(), $1); 'ok'" >/dev/null; }
click() {
	point "$1"
	ev "const {Clutter} = imports.gi; const t = imports.gi.GLib.get_monotonic_time(); testPointer.notify_button(t, Clutter.BUTTON_PRIMARY, Clutter.ButtonState.PRESSED); testPointer.notify_button(t + 50000, Clutter.BUTTON_PRIMARY, Clutter.ButtonState.RELEASED); 'ok'" >/dev/null
}
over='...b.get_transformed_position().map((v, i) => v + b.get_transformed_size()[i] / 2)'
is_open() { val 'String(!!b._popoverOpen)'; }
focused='(global.display.focus_window?.get_wm_class() ?? global.display.focus_window?.get_gtk_application_id() ?? "none")'
click "$over"
sleep 2
echo "click button   open: $(is_open), focus: $(val "$focused") (expect true, system-tray-monitor)"
shot 0 0 1280 720 popover.png
echo "centered       button x $(val 'String(Math.round(b._centerX()))'), popover x $(val 'const r = b._popoverWindow().get_frame_rect(); String(Math.round(r.x + r.width / 2))') (expect equal, unless clamped at the screen edge)"
click "$(val 'const r = b._popoverWindow().get_frame_rect(); [r.x + r.width / 2, r.y + 300].join(", ")')"
sleep 0.8
echo "click inside   open: $(is_open) (expect true)"
click "40, 690"
sleep 0.8
echo "click desktop  open: $(is_open) (expect false)"
grep -q "companion extension registered" "$T/app.log" && echo "app            extension registered" || echo "app            extension NOT registered"
grep -q "popover height" "$T/app.log" && echo "click          popover opened" || echo "click          popover did NOT open"
grep -m1 "sensors:" "$T/app.log" | sed 's/^.*sensors:/sensors       /'
grep -q "companion extension registered" "$T/app.log" || { echo "--- app log ---"; tail -15 "$T/app.log"; }
kill $app $shell 2>/dev/null
sleep 1
errors=$(grep -E "JS ERROR|Gjs-CRITICAL|$UUID.*(Error|error)|system-tray-monitor:" "$T/shell.log" || true)
[ -n "$errors" ] && { echo "--- shell errors ---"; echo "$errors"; } || echo "shell log      no extension errors"
INNER
echo "screenshots in $OUT"
