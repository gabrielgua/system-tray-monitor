//! The popover window: shown under the top bar at the top right of the
//! primary monitor, hidden when it loses focus.

use crate::AppState;
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow};

pub const LABEL: &str = "popover";
/// Window width in logical px: the 336px card plus 14px of transparent margin
/// on each side, room for the card's shadow (see App.tsx).
pub const WIDTH: f64 = 364.0;
/// Where the opening animation starts when there is no button to grow from.
const DEFAULT_ORIGIN_X: f64 = WIDTH - 48.0;
/// Gap between the screen edge (or top bar) and the window, in logical px.
const MARGIN: f64 = 2.0;
/// Length of the page's fade-out before the window is actually hidden.
const CLOSE_ANIMATION: Duration = Duration::from_millis(120);

/// Bumped on every show, so a pending delayed hide knows it was cancelled.
static GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
	Main,
	Settings,
}

/// Sent with `popover-shown`: which view to open and where the button that
/// opened it sits, as an x offset inside the window (logical px).
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct Shown {
	view: View,
	origin_x: f64,
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
	app.get_webview_window(LABEL)
}

pub fn toggle(app: &AppHandle, view: View) {
	let Some(window) = window(app) else { return };
	if window.is_visible().unwrap_or(false) {
		hide(app);
		return;
	}
	// Clicking the tray icon first blurs the open popover (which hides it);
	// don't let that same click open it again.
	let state = app.state::<Arc<AppState>>();
	let just_hidden = state.last_hidden.lock().unwrap().is_some_and(|at| at.elapsed() < Duration::from_millis(350));
	if !just_hidden {
		show(app, view);
	}
}

pub fn show(app: &AppHandle, view: View) {
	let Some(window) = window(app) else { return };
	GENERATION.fetch_add(1, Ordering::SeqCst);
	let origin_x = place(app, &window).unwrap_or(DEFAULT_ORIGIN_X);
	// Tell the page first; it starts the opening animation on its first frame
	// drawn after the window is mapped (WebKit doesn't draw hidden windows).
	let _ = app.emit("popover-shown", Shown { view, origin_x });
	let _ = window.show();
	let _ = window.set_focus();
	crate::indicator::emit_popover(app, true);
	// Sample at once, with processes, instead of waiting for the next tick.
	crate::set_popover_open(app, true);
}

/// Fades the page out, then hides the window (unless it was shown again meanwhile).
pub fn hide(app: &AppHandle) {
	let Some(window) = window(app) else { return };
	if !window.is_visible().unwrap_or(false) {
		return;
	}
	*app.state::<Arc<AppState>>().last_hidden.lock().unwrap() = Some(Instant::now());
	let _ = app.emit("popover-hiding", ());
	crate::indicator::emit_popover(app, false);
	crate::set_popover_open(app, false);
	let generation = GENERATION.load(Ordering::SeqCst);
	std::thread::spawn(move || {
		std::thread::sleep(CLOSE_ANIMATION);
		if GENERATION.load(Ordering::SeqCst) == generation {
			let _ = window.hide();
		}
	});
}

/// Remembers the horizontal centre of the button that opened the popover
/// (screen pixels; 0 means "use the top-right corner").
pub fn set_anchor(app: &AppHandle, x: i32) {
	*app.state::<Arc<AppState>>().anchor_x.lock().unwrap() = x;
}

pub fn set_height(app: &AppHandle, height: f64) {
	let Some(window) = window(app) else { return };
	let height = height.clamp(120.0, 900.0);
	log::debug!("popover height {height}");
	*app.state::<Arc<AppState>>().popover_height.lock().unwrap() = height;
	resize(&window, height);
	if window.is_visible().unwrap_or(false) {
		place(app, &window);
	}
}

/// Puts the window under the button that opened it (or the top right of the
/// primary monitor's work area) and returns the button's x inside the window.
fn place(app: &AppHandle, window: &WebviewWindow) -> Option<f64> {
	let monitor = window.primary_monitor().ok().flatten().or_else(|| window.current_monitor().ok().flatten())?;
	let scale = monitor.scale_factor();
	let area = monitor.work_area();
	let height = *app.state::<Arc<AppState>>().popover_height.lock().unwrap();
	resize(window, height);
	let width = (WIDTH * scale) as i32;
	let right_edge = area.position.x + area.size.width as i32 - (MARGIN * scale) as i32;
	let anchor = *app.state::<Arc<AppState>>().anchor_x.lock().unwrap();
	let x = if anchor > 0 {
		// Centre under the button, kept inside the screen.
		(((anchor as f64) * scale) as i32 - width / 2).clamp(area.position.x, right_edge - width)
	} else {
		right_edge - width
	};
	let y = area.position.y + (MARGIN * scale) as i32;
	let _ = window.set_position(PhysicalPosition::new(x, y));
	(anchor > 0).then(|| ((anchor as f64) * scale - x as f64) / scale)
}

/// The window stays "resizable" so GTK accepts new sizes; min = max pins it.
fn resize(window: &WebviewWindow, height: f64) {
	let size = LogicalSize::new(WIDTH, height);
	let _ = window.set_min_size(Some(size));
	let _ = window.set_max_size(Some(size));
	let _ = window.set_size(size);
}
