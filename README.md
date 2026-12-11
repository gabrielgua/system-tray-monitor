# system-tray-monitor

CPU load, CPU temperature and RAM in the GNOME top bar, with a popover for
the rest: per-core temperatures, fan, NVMe, GPU, swap, disk and the heaviest
processes.

- **Top bar:** a chip icon with CPU load and package temperature, then a
  memory icon with RAM. Each value turns amber, then red, at its own
  thresholds: temperature 70 / 85 °C, CPU load 75 / 90% (averaged over ~10 s),
  RAM 80 / 90%. You can change all of them in Settings.
- **Popover (left click), Overview tab:** four tiles (CPU, temperature, RAM,
  GPU), each with a 10-minute sparkline. Below them: core temperatures, fan
  rpm, NVMe temperature, cache and free memory, swap, GPU clock and free disk
  space.
- **Popover, Processes tab:** the 8 heaviest processes, grouped by name (all
  of chrome is one row), with CPU and RAM columns. Click a column to sort by
  it. Hover a row and click ✕ to end it (SIGTERM). If it's still running
  3 s later, the row offers **Force quit** (SIGKILL). It only works on your
  own processes.
- **Two themes:** *tonal* (solid colored tiles, the default) and *terminal*
  (monospace green). Switch with the `>_` / `[t]` button in the header or in
  Settings. The top bar looks the same in both.
- **Notifications:** CPU at 95 °C or more for 30 s, RAM and swap nearly full,
  and disk under 10% free. You can turn each one off in Settings.
- **Right click:** Refresh, Settings, Quit. **Middle click:** refresh.

It samples every 2 s, or every 1 s while the popover is open. Processes and
GPU load are only read while the popover is open.

### Hardware

It's built and tested on an Intel laptop (Tiger Lake, Dell). Readings come
from `/proc` and `/sys` and need no root:

| Value | Source |
| --- | --- |
| CPU temperature | hwmon `coretemp` (Intel), `k10temp` / `zenpower` (AMD), or the `x86_pkg_temp` thermal zone |
| Fan | the first hwmon `fan*_input` (e.g. `dell_smm`) |
| NVMe | hwmon `nvme` |
| GPU load | DRM usage stats in `/proc/<pid>/fdinfo` (i915, xe, amdgpu) |
| GPU clock | `gt_act_freq_mhz` / `gt_max_freq_mhz` (Intel) |
| NVIDIA | `nvidia-smi`, only when the proprietary driver is installed (untested) |

Anything your machine doesn't have is hidden rather than shown as an error.
Other hardware may show fewer rows.

### Why there's a small GNOME extension

Ubuntu's tray extension (`ubuntu-appindicators`) opens a tray app's menu on a
single click and only passes a double click to the app itself. To open the
popover with one click, `scripts/install.sh` also installs a tiny companion
GNOME Shell extension
(`gnome-extension/system-tray-monitor@gabrielgua.github.io`). It draws the
button natively in the top bar and talks to the app over D-Bus. While the
extension is active, the app hides its regular tray icon. Without the
extension, the app falls back to a tray icon with a label (double-click to
open). GNOME on Wayland loads new extensions only at login, so log out and
back in once after installing.

Settings live in `~/.config/system-tray-monitor/settings.json`. "Launch at
login" manages `~/.config/autostart/system-tray-monitor.desktop`.

## Requirements

- GNOME with the AppIndicator extension (enabled by default on Ubuntu as
  `ubuntu-appindicators`), or another StatusNotifierItem host.
- WebKitGTK 4.1 and GTK 3 at runtime (preinstalled on Ubuntu 24.04+).

## Install

One line, no sudo. It installs the latest release (the app and the GNOME
extension) under `~/.local` and starts it:

```sh
curl -fsSL https://raw.githubusercontent.com/gabrielgua/system-tray-monitor/main/get.sh | sh
```

Then log out and back in once so GNOME loads the extension. Run the same
line again to update. To uninstall:

```sh
curl -fsSL https://raw.githubusercontent.com/gabrielgua/system-tray-monitor/main/get.sh | sh -s -- --uninstall
```

From source instead (needs Docker and Node, still no sudo):

```sh
git clone https://github.com/gabrielgua/system-tray-monitor && cd system-tray-monitor
npm install
scripts/build.sh && scripts/install.sh   # scripts/install.sh --uninstall to remove
```

Each [release](https://github.com/gabrielgua/system-tray-monitor/releases)
also has a `.deb` and an AppImage. Those contain only the app (tray icon,
double-click to open). For single-click opening, also copy
`gnome-extension/system-tray-monitor@gabrielgua.github.io` to
`~/.local/share/gnome-shell/extensions/` and enable it.

## Development

- `npm run dev` serves the popover in a browser with mock data.
  `?theme=terminal`, `?tab=processes` and `?view=settings` pick the state.
- `scripts/build.sh test` runs the Rust tests and `scripts/build.sh check`
  runs clippy, both inside the Docker build image.
- `scripts/test-extension.sh` runs the extension in a headless GNOME Shell
  with the release app and clicks through it, without logging out.
