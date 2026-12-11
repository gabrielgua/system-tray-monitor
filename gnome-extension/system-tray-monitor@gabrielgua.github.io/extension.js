// Companion extension for system-tray-monitor.
//
// Ubuntu's tray extension only forwards double clicks to tray apps (a single
// click opens their menu). This draws the button natively in the top bar
// instead: a chip icon with CPU load and temperature, a memory icon with RAM.
// Left click toggles the app's popover, right click opens a small menu,
// middle click refreshes. The button only exists while the app is running;
// the app hides its own tray icon while we're registered.

import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const BUS_NAME = 'io.github.gabrielgua.SystemTrayMonitor';
const OBJECT_PATH = '/io/github/gabrielgua/SystemTrayMonitor';

const AppProxy = Gio.DBusProxy.makeProxyWrapper(`
<node>
	<interface name="io.github.gabrielgua.SystemTrayMonitor">
		<method name="Toggle"><arg type="i" direction="in" name="x"/></method>
		<method name="Hide"/>
		<method name="ShowSettings"><arg type="i" direction="in" name="x"/></method>
		<method name="Refresh"/>
		<method name="Quit"/>
		<method name="GetState"><arg type="s" direction="out" name="state"/></method>
		<method name="RegisterIndicator"/>
		<method name="UnregisterIndicator"/>
		<signal name="StateChanged"><arg type="s" name="state"/></signal>
		<signal name="PopoverChanged"><arg type="b" name="open"/></signal>
	</interface>
</node>`);

/** Warning colours, as in the app. Calm values use the panel's own colour. */
const LEVEL_COLORS = {amber: '#fbbf24', red: '#f87171'};
/** The popover's X11 WM_CLASS (or Wayland app id), to find its window. */
const POPOVER_CLASS = 'system-tray-monitor';

/** [r, g, b, a] in 0..1 from a Cogl.Color (GNOME 47+ has getters returning floats). */
function channels(color) {
	if (typeof color.get_red === 'function')
		return [color.get_red(), color.get_green(), color.get_blue(), color.get_alpha()];
	return [color.red / 255, color.green / 255, color.blue / 255, color.alpha / 255];
}

/** CPU chip (square, pins, core) or memory module, drawn on a 16px grid. */
function paintIcon(area, kind, rgba) {
	const cr = area.get_context();
	const [width, height] = area.get_surface_size();
	const unit = Math.min(width, height) / 16;
	cr.scale(unit, unit);
	cr.setSourceRGBA(...rgba);
	cr.setLineWidth(1.5);
	cr.setLineCap(1); // round
	cr.setLineJoin(1);
	const line = (x1, y1, x2, y2) => {
		cr.moveTo(x1, y1);
		cr.lineTo(x2, y2);
	};
	if (kind === 'cpu') {
		cr.rectangle(4.5, 4.5, 7, 7);
		cr.stroke();
		for (const offset of [6.5, 9.5]) {
			line(offset, 2.5, offset, 4.5);
			line(offset, 11.5, offset, 13.5);
			line(2.5, offset, 4.5, offset);
			line(11.5, offset, 13.5, offset);
		}
		cr.stroke();
		cr.rectangle(6.6, 6.6, 2.8, 2.8);
		cr.fill();
	} else {
		cr.rectangle(1.8, 5, 12.4, 6);
		cr.stroke();
		for (const x of [4.5, 7, 9.5, 12])
			line(x, 7, x, 9);
		line(4, 11, 4, 13);
		line(12, 11, 12, 13);
		cr.stroke();
	}
	cr.$dispose();
}

const MonitorButton = GObject.registerClass(
class MonitorButton extends PanelMenu.Button {
	_init(proxy) {
		super._init(0.5, 'System monitor', false);
		// GNOME 49+ toggles the menu through a click gesture; we route clicks ourselves.
		this._clickGesture?.set_enabled(false);

		this._proxy = proxy;
		this._state = {cpuLevel: 'unknown', tempLevel: 'unknown', ramLevel: 'unknown'};

		const box = new St.BoxLayout({style_class: 'panel-status-menu-box system-tray-monitor-box'});
		this._cpuIcon = this._icon('cpu', () => this._state.cpuLevel);
		this._cpuLabel = this._label();
		this._tempLabel = this._label();
		this._ramIcon = this._icon('ram', () => this._state.ramLevel);
		this._ramIcon.add_style_class_name('system-tray-monitor-gap');
		this._ramLabel = this._label();
		for (const child of [this._cpuIcon, this._cpuLabel, this._tempLabel, this._ramIcon, this._ramLabel])
			box.add_child(child);
		this.add_child(box);

		this.menu.addAction('Refresh', () => this._call('RefreshAsync'));
		this.menu.addAction('Settings…', () => this._call('ShowSettingsAsync', this._centerX()));
		this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
		this.menu.addAction('Quit', () => this._call('QuitAsync'));

		this.connect('destroy', () => this._stopWatchingPopover());
	}

	_icon(kind, level) {
		const area = new St.DrawingArea({style_class: 'system-tray-monitor-icon', y_align: Clutter.ActorAlign.CENTER});
		area.connect('repaint', () => {
			const hex = LEVEL_COLORS[level()];
			// Calm: the label colour from the panel theme, so it follows light/dark panels.
			const color = hex ? Cogl.Color.from_string(hex)[1] : this._cpuLabel.get_theme_node().get_foreground_color();
			paintIcon(area, kind, channels(color));
		});
		return area;
	}

	_label() {
		return new St.Label({text: '–', style_class: 'system-tray-monitor-label', y_align: Clutter.ActorAlign.CENTER});
	}

	vfunc_button_press_event(event) {
		switch (event.get_button()) {
		case Clutter.BUTTON_PRIMARY:
			this.menu.close();
			this._call('ToggleAsync', this._centerX());
			return Clutter.EVENT_STOP;
		case Clutter.BUTTON_SECONDARY:
			if (this._popoverOpen)
				this._call('HideAsync');
			this.menu.toggle();
			return Clutter.EVENT_STOP;
		case Clutter.BUTTON_MIDDLE:
			this._call('RefreshAsync');
			return Clutter.EVENT_STOP;
		default:
			return Clutter.EVENT_PROPAGATE;
		}
	}

	vfunc_touch_event(event) {
		if (event.type() === Clutter.EventType.TOUCH_BEGIN) {
			this._call('ToggleAsync', this._centerX());
			return Clutter.EVENT_STOP;
		}
		return Clutter.EVENT_PROPAGATE;
	}

	/**
	 * While the popover is open, the shell gives it focus and closes it on
	 * any click outside. The app can't do either reliably itself: GNOME's
	 * focus-stealing prevention often refuses focus to a window opened right
	 * after a click in the top bar, and without focus the app never sees a
	 * click outside.
	 */
	setPopoverOpen(open) {
		this._popoverOpen = open;
		this._stopWatchingPopover();
		if (!open)
			return;
		this._captureId = global.stage.connect('captured-event', (_stage, event) => this._onStageEvent(event));
		// The window maps a moment after the signal: activate it once it's there.
		let tries = 0;
		this._focusTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 30, () => {
			const window = this._popoverWindow();
			if (window) {
				Main.activateWindow(window);
			} else if (++tries < 30) {
				return GLib.SOURCE_CONTINUE;
			}
			this._focusTimer = 0;
			return GLib.SOURCE_REMOVE;
		});
	}

	_stopWatchingPopover() {
		if (this._captureId) {
			global.stage.disconnect(this._captureId);
			this._captureId = 0;
		}
		if (this._focusTimer) {
			GLib.source_remove(this._focusTimer);
			this._focusTimer = 0;
		}
	}

	_popoverWindow() {
		return global.get_window_actors()
			.map(actor => actor.meta_window)
			.find(window => {
				const id = (window.get_wm_class() ?? window.get_gtk_application_id() ?? '').toLowerCase();
				return id.endsWith(POPOVER_CLASS) && window.showing_on_its_workspace();
			}) ?? null;
	}

	_onStageEvent(event) {
		const type = event.type();
		if (type !== Clutter.EventType.BUTTON_PRESS && type !== Clutter.EventType.TOUCH_BEGIN)
			return Clutter.EVENT_PROPAGATE;
		const [x, y] = event.get_coords();
		const inside = (rx, ry, rw, rh) => x >= rx && x < rx + rw && y >= ry && y < ry + rh;
		// Our own button toggles the popover itself.
		const [bx, by] = this.get_transformed_position();
		const [bw, bh] = this.get_transformed_size();
		if (inside(bx, by, bw, bh))
			return Clutter.EVENT_PROPAGATE;
		const rect = this._popoverWindow()?.get_frame_rect();
		if (rect && inside(rect.x, rect.y, rect.width, rect.height))
			return Clutter.EVENT_PROPAGATE;
		this._call('HideAsync');
		return Clutter.EVENT_PROPAGATE;
	}

	setState(state) {
		this._state = state;
		const percent = value => (value === null || value === undefined ? '–' : `${Math.round(value)}%`);
		const degrees = value => (value === null || value === undefined ? '–' : `${Math.round(value)}°`);
		this._setLabel(this._cpuLabel, percent(state.cpu), state.cpuLevel);
		this._setLabel(this._tempLabel, degrees(state.temp), state.tempLevel);
		this._setLabel(this._ramLabel, percent(state.ram), state.ramLevel);
		this._cpuIcon.queue_repaint();
		this._ramIcon.queue_repaint();
	}

	_setLabel(label, text, level) {
		label.text = text;
		const color = LEVEL_COLORS[level];
		label.style = color ? `color: ${color};` : null;
	}

	_centerX() {
		const [x] = this.get_transformed_position();
		const [width] = this.get_transformed_size();
		return Math.round(x + width / 2);
	}

	_call(method, ...args) {
		this._proxy[method](...args).catch(error =>
			console.warn(`system-tray-monitor: ${method} failed: ${error.message}`));
	}
});

export default class SystemTrayMonitorExtension extends Extension {
	enable() {
		this._watchId = Gio.bus_watch_name(
			Gio.BusType.SESSION, BUS_NAME, Gio.BusNameWatcherFlags.NONE,
			() => this._onAppAppeared(),
			() => this._removeButton(false));
	}

	disable() {
		if (this._watchId) {
			Gio.bus_unwatch_name(this._watchId);
			this._watchId = null;
		}
		this._removeButton(true);
	}

	_onAppAppeared() {
		if (this._proxy)
			return;
		new AppProxy(Gio.DBus.session, BUS_NAME, OBJECT_PATH, (proxy, error) => {
			if (error) {
				console.warn(`system-tray-monitor: could not reach the app: ${error.message}`);
				return;
			}
			if (!this._watchId || this._proxy)
				return; // disabled meanwhile, or already set up
			try {
				const button = new MonitorButton(proxy);
				// Forget it if the shell destroys it first (e.g. while shutting down).
				button.connect('destroy', () => {
					if (this._button === button)
						this._button = null;
				});
				this._button = button;
				Main.panel.addToStatusArea(this.uuid, button, 0, 'right');
			} catch (buildError) {
				console.error(`system-tray-monitor: could not create the top-bar button: ${buildError}`);
				this._button?.destroy();
				this._button = null;
				return;
			}
			this._proxy = proxy;
			this._signalId = proxy.connectSignal('StateChanged', (_proxy, _sender, [json]) => this._applyState(json));
			this._popoverSignalId = proxy.connectSignal('PopoverChanged', (_proxy, _sender, [open]) =>
				this._button?.setPopoverOpen(open));
			proxy.GetStateAsync().then(([json]) => this._applyState(json)).catch(() => {});
			proxy.RegisterIndicatorAsync().catch(() => {});
		}, null, Gio.DBusProxyFlags.DO_NOT_AUTO_START);
	}

	_applyState(json) {
		try {
			this._button?.setState(JSON.parse(json));
		} catch (error) {
			console.warn(`system-tray-monitor: bad state: ${error.message}`);
		}
	}

	_removeButton(tellApp) {
		if (this._proxy) {
			if (tellApp)
				this._proxy.UnregisterIndicatorAsync().catch(() => {});
			if (this._signalId)
				this._proxy.disconnectSignal(this._signalId);
			if (this._popoverSignalId)
				this._proxy.disconnectSignal(this._popoverSignalId);
		}
		this._proxy = null;
		this._signalId = null;
		this._popoverSignalId = null;
		this._button?.destroy();
		this._button = null;
	}
}
