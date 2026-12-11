//! system-tray-monitor: CPU load, CPU temperature and RAM in the GNOME top
//! bar, with a popover for the rest (cores, fan, NVMe, GPU, swap, disk and
//! the heaviest processes).

mod indicator;
mod notify;
mod popover;
mod procs;
mod sensors;
mod settings;
mod tray;

use procs::{ProcGroup, ProcSampler};
use sensors::{Cpu, Disk, Gpu, Memory, Nvidia, Sensors};
use serde::Serialize;
use settings::Settings;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tokio::sync::Notify;

/// Sampling period while only the top bar is visible, and while the popover is open.
const PERIOD_CLOSED: Duration = Duration::from_secs(2);
const PERIOD_OPEN: Duration = Duration::from_secs(1);
/// History kept for the sparklines: one point every 2 s for 10 minutes.
const HISTORY_STEP: Duration = Duration::from_secs(2);
const HISTORY_LEN: usize = 300;
/// CPU load in the top bar is averaged over this long, so short spikes don't flash.
const LOAD_AVERAGE: Duration = Duration::from_secs(10);
const DISK_MOUNT: &str = "/";

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
	/// Oldest first, one point every 2 s; null where there was no reading.
	cpu: Vec<Option<f32>>,
	temp: Vec<Option<f32>>,
	ram: Vec<Option<f32>>,
	gpu: Vec<Option<f32>>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
	cpu: Cpu,
	/// CPU load averaged over ~10 s (what the top bar shows).
	cpu_average: Option<f64>,
	memory: Memory,
	gpu: Option<Gpu>,
	nvidia: Option<Nvidia>,
	fan_rpm: Option<u32>,
	nvme_temp: Option<f64>,
	disk: Option<Disk>,
	history: History,
	/// Only filled while the popover is open.
	processes: Vec<ProcGroup>,
	/// Unix time of this reading, ms.
	updated_at: i64,
}

#[derive(Clone, Copy)]
struct Sample {
	cpu: Option<f32>,
	temp: Option<f32>,
	ram: Option<f32>,
	gpu: Option<f32>,
}

#[derive(Default)]
struct Sampler {
	sensors: Sensors,
	procs: ProcSampler,
	history: VecDeque<Sample>,
	history_at: Option<Instant>,
	loads: VecDeque<(Instant, f64)>,
	nvidia_at: Option<Instant>,
	last_nvidia: Option<Nvidia>,
}

pub struct AppState {
	snapshot: Mutex<Snapshot>,
	settings: Mutex<Settings>,
	sampler: Mutex<Sampler>,
	notify_state: Mutex<notify::NotifyState>,
	tray: Mutex<Option<ksni::Handle<tray::MonitorTray>>>,
	refresh: Notify,
	popover_open: AtomicBool,
	/// Set when the popover opens: the next tick primes the process and GPU
	/// counters first, so the first numbers shown aren't zeros.
	just_opened: AtomicBool,
	last_hidden: Mutex<Option<Instant>>,
	popover_height: Mutex<f64>,
	anchor_x: Mutex<i32>,
	indicator: Mutex<indicator::IndicatorState>,
	external_indicator: AtomicBool,
	dbus: Mutex<Option<zbus::Connection>>,
}

/// Wakes the sampling loop now instead of at the next tick.
pub fn request_refresh(app: &AppHandle) {
	app.state::<Arc<AppState>>().refresh.notify_one();
}

pub fn set_popover_open(app: &AppHandle, open: bool) {
	let state = app.state::<Arc<AppState>>();
	let was_open = state.popover_open.swap(open, Ordering::SeqCst);
	if open && !was_open {
		state.just_opened.store(true, Ordering::SeqCst);
		state.refresh.notify_one();
	}
}

async fn sample_loop(app: AppHandle, state: Arc<AppState>) {
	loop {
		let open = state.popover_open.load(Ordering::SeqCst);
		let prime = state.just_opened.swap(false, Ordering::SeqCst);
		let sampler_state = state.clone();
		let snapshot = tokio::task::spawn_blocking(move || {
			let mut sampler = sampler_state.sampler.lock().unwrap();
			let previous = sampler_state.snapshot.lock().unwrap().clone();
			sampler.take(open, prime, &previous)
		})
		.await;
		match snapshot {
			Ok(snapshot) => publish(&app, &state, snapshot, open).await,
			Err(error) => log::error!("sampling failed: {error}"),
		}
		let period = if open { PERIOD_OPEN } else { PERIOD_CLOSED };
		tokio::select! {
			_ = tokio::time::sleep(period) => {}
			_ = state.refresh.notified() => {}
		}
	}
}

impl Sampler {
	fn take(&mut self, open: bool, prime: bool, previous: &Snapshot) -> Snapshot {
		let now = Instant::now();
		if prime {
			// Counters were last read long ago (or never): read them now and
			// measure over a short interval instead.
			self.sensors.reset_gpu();
			self.sensors.cpu();
			self.sensors.gpu();
			self.procs.sample();
			std::thread::sleep(Duration::from_millis(300));
		}
		let cpu = self.sensors.cpu();
		let memory = sensors::memory();
		let gpu = if open {
			self.sensors.gpu()
		} else {
			self.sensors.reset_gpu();
			previous.gpu.clone().map(|gpu| Gpu { busy: None, ..gpu })
		};
		let nvidia = if open {
			if self.nvidia_at.is_none_or(|at| now.duration_since(at) >= Duration::from_secs(2)) {
				self.nvidia_at = Some(now);
				self.last_nvidia = self.sensors.nvidia();
			}
			self.last_nvidia.clone()
		} else {
			previous.nvidia.clone()
		};
		let processes = if open { self.procs.sample() } else { Vec::new() };

		if let Some(load) = cpu.load {
			self.loads.push_back((now, load));
		}
		while self.loads.front().is_some_and(|(at, _)| now.duration_since(*at) > LOAD_AVERAGE) {
			self.loads.pop_front();
		}
		let cpu_average = (!self.loads.is_empty()).then(|| self.loads.iter().map(|(_, load)| load).sum::<f64>() / self.loads.len() as f64);

		if self.history_at.is_none_or(|at| now.duration_since(at) >= HISTORY_STEP - Duration::from_millis(200)) {
			self.history_at = Some(now);
			self.history.push_back(Sample {
				cpu: cpu.load.map(|value| value as f32),
				temp: cpu.temp.map(|value| value as f32),
				ram: memory.percent().map(|value| value as f32),
				gpu: gpu.as_ref().and_then(|gpu| gpu.busy).map(|value| value as f32),
			});
			while self.history.len() > HISTORY_LEN {
				self.history.pop_front();
			}
		}
		let history = History {
			cpu: self.history.iter().map(|sample| sample.cpu).collect(),
			temp: self.history.iter().map(|sample| sample.temp).collect(),
			ram: self.history.iter().map(|sample| sample.ram).collect(),
			gpu: self.history.iter().map(|sample| sample.gpu).collect(),
		};

		Snapshot {
			fan_rpm: self.sensors.fan_rpm(),
			nvme_temp: self.sensors.nvme_temp(),
			disk: sensors::disk(DISK_MOUNT),
			cpu,
			cpu_average,
			memory,
			gpu,
			nvidia,
			history,
			processes,
			updated_at: chrono_millis(),
		}
	}
}

fn chrono_millis() -> i64 {
	std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|since| since.as_millis() as i64)
		.unwrap_or(0)
}

async fn publish(app: &AppHandle, state: &Arc<AppState>, snapshot: Snapshot, open: bool) {
	let settings = state.settings.lock().unwrap().clone();
	let top = |key: fn(&ProcGroup) -> f64, text: fn(&ProcGroup) -> String| {
		snapshot.processes.iter().max_by(|a, b| key(a).total_cmp(&key(b))).map(text)
	};
	let messages = state.notify_state.lock().unwrap().check(
		&settings,
		&notify::Reading {
			temp: snapshot.cpu.temp,
			memory: &snapshot.memory,
			disk: snapshot.disk.as_ref(),
			top_cpu: top(|group| group.cpu, |group| format!("{} {:.0}%", group.name, group.cpu)),
			top_mem: top(|group| group.mem as f64, |group| format!("{} {:.1} GB", group.name, group.mem as f64 / 1e9)),
		},
		Instant::now(),
	);
	notify::show(messages);

	let ram = snapshot.memory.percent();
	let indicator = indicator::IndicatorState {
		cpu: snapshot.cpu_average,
		temp: snapshot.cpu.temp,
		ram,
		cpu_level: settings.load.level(snapshot.cpu_average),
		temp_level: settings.temp.level(snapshot.cpu.temp),
		ram_level: settings.ram.level(ram),
	};
	let changed = *state.indicator.lock().unwrap() != indicator;
	*state.snapshot.lock().unwrap() = snapshot.clone();
	if open {
		let _ = app.emit("snapshot", &snapshot);
	}
	if changed {
		*state.indicator.lock().unwrap() = indicator.clone();
		let connection = state.dbus.lock().unwrap().clone();
		if let Some(connection) = connection {
			indicator::emit_state(&connection, &indicator).await;
		}
		update_tray(state, &indicator, &snapshot).await;
	}
}

fn worst(levels: &[&'static str]) -> &'static str {
	for level in ["red", "amber", "calm"] {
		if levels.contains(&level) {
			return level;
		}
	}
	"unknown"
}

fn percent(value: Option<f64>) -> String {
	value.map(|value| format!("{}%", value.round())).unwrap_or_else(|| "–".into())
}

fn degrees(value: Option<f64>) -> String {
	value.map(|value| format!("{}°", value.round())).unwrap_or_else(|| "–".into())
}

async fn update_tray(state: &Arc<AppState>, indicator: &indicator::IndicatorState, snapshot: &Snapshot) {
	let handle = state.tray.lock().unwrap().clone();
	let Some(handle) = handle else { return };
	let label = format!("{} {} · {}", percent(indicator.cpu), degrees(indicator.temp), percent(indicator.ram));
	let tooltip = format!(
		"CPU {} · {}\nRAM {:.1} / {:.0} GiB",
		percent(indicator.cpu),
		degrees(indicator.temp),
		snapshot.memory.used as f64 / (1u64 << 30) as f64,
		snapshot.memory.total as f64 / (1u64 << 30) as f64
	);
	let level = worst(&[indicator.cpu_level, indicator.temp_level, indicator.ram_level]);
	let hidden = state.external_indicator.load(Ordering::SeqCst);
	handle
		.update(move |tray| {
			tray.label = label;
			tray.tooltip = tooltip;
			tray.level = level;
			tray.hidden = hidden;
		})
		.await;
}

// ---- commands called from the popover ----

#[tauri::command]
fn get_snapshot(state: tauri::State<'_, Arc<AppState>>) -> Snapshot {
	state.snapshot.lock().unwrap().clone()
}

#[tauri::command]
fn refresh_now(app: AppHandle) {
	request_refresh(&app);
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, Arc<AppState>>) -> Settings {
	state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn save_settings(app: AppHandle, state: tauri::State<'_, Arc<AppState>>, settings: Settings) -> Result<Settings, String> {
	let settings = settings.sanitized();
	settings::save(&settings).map_err(|error| format!("{error:#}"))?;
	*state.settings.lock().unwrap() = settings.clone();
	// New thresholds show in the top bar at once.
	request_refresh(&app);
	Ok(settings)
}

#[tauri::command]
fn end_processes(pids: Vec<i32>, force: bool) -> Vec<i32> {
	procs::end(&pids, force)
}

#[tauri::command]
fn processes_alive(pids: Vec<i32>) -> Vec<i32> {
	procs::alive(&pids)
}

#[tauri::command]
fn open_system_monitor(app: AppHandle) -> Result<(), String> {
	popover::hide(&app);
	std::process::Command::new("gnome-system-monitor")
		.arg("--show-processes-tab")
		.spawn()
		.map(|_| ())
		.map_err(|error| format!("could not start gnome-system-monitor: {error}"))
}

#[tauri::command]
fn hide_popover(app: AppHandle) {
	popover::hide(&app);
}

#[tauri::command]
fn set_popover_height(app: AppHandle, height: f64) {
	popover::set_height(&app, height);
}

#[tauri::command]
fn quit_app(app: AppHandle) {
	app.exit(0);
}

fn main() {
	env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

	// GNOME on Wayland doesn't let apps place their own windows; under
	// XWayland the popover can sit right under the top bar.
	if std::env::var_os("GDK_BACKEND").is_none() {
		std::env::set_var("GDK_BACKEND", "x11");
	}

	let settings = settings::load();
	if let Err(error) = settings::set_autostart(settings.launch_at_login) {
		log::warn!("autostart: {error:#}");
	}
	let state = Arc::new(AppState {
		snapshot: Mutex::new(Snapshot::default()),
		settings: Mutex::new(settings),
		sampler: Mutex::new(Sampler { sensors: Sensors::new(), ..Default::default() }),
		notify_state: Mutex::new(notify::NotifyState::default()),
		tray: Mutex::new(None),
		refresh: Notify::new(),
		popover_open: AtomicBool::new(false),
		just_opened: AtomicBool::new(false),
		last_hidden: Mutex::new(None),
		popover_height: Mutex::new(520.0),
		anchor_x: Mutex::new(0),
		indicator: Mutex::new(indicator::IndicatorState {
			cpu_level: "unknown",
			temp_level: "unknown",
			ram_level: "unknown",
			..Default::default()
		}),
		external_indicator: AtomicBool::new(false),
		dbus: Mutex::new(None),
	});

	tauri::Builder::default()
		.plugin_single_instance_guard()
		.manage(state.clone())
		.invoke_handler(tauri::generate_handler![
			get_snapshot,
			refresh_now,
			get_settings,
			save_settings,
			end_processes,
			processes_alive,
			open_system_monitor,
			hide_popover,
			set_popover_height,
			quit_app
		])
		.on_window_event(|window, event| {
			if let WindowEvent::Focused(false) = event {
				if window.label() == popover::LABEL {
					popover::hide(window.app_handle());
				}
			}
		})
		.setup(move |app| {
			let handle = app.handle().clone();
			let loop_state = state.clone();
			tauri::async_runtime::spawn(async move {
				use ksni::TrayMethods;
				let monitor_tray = tray::MonitorTray {
					app: handle.clone(),
					label: "–".into(),
					tooltip: "Loading…".into(),
					level: "unknown",
					hidden: false,
				};
				match indicator::start(handle.clone()).await {
					Ok(connection) => *loop_state.dbus.lock().unwrap() = Some(connection),
					Err(error) => log::warn!("D-Bus service for the GNOME extension: {error}"),
				}
				match monitor_tray.spawn().await {
					Ok(tray_handle) => *loop_state.tray.lock().unwrap() = Some(tray_handle),
					Err(error) => log::error!("could not create the tray icon: {error}"),
				}
				sample_loop(handle, loop_state).await;
			});
			Ok(())
		})
		.run(tauri::generate_context!())
		.expect("error while running system-tray-monitor");
}

/// Exits when another instance is already running, so autostart plus a
/// manual launch doesn't put two buttons in the bar.
trait SingleInstance {
	fn plugin_single_instance_guard(self) -> Self;
}

impl<R: tauri::Runtime> SingleInstance for tauri::Builder<R> {
	fn plugin_single_instance_guard(self) -> Self {
		use std::os::unix::net::UnixListener;
		// Per login session: $XDG_RUNTIME_DIR, falling back to /tmp with the uid.
		let path = match std::env::var_os("XDG_RUNTIME_DIR") {
			Some(dir) => std::path::PathBuf::from(dir).join("system-tray-monitor.sock"),
			None => std::env::temp_dir().join(format!("system-tray-monitor-{}.sock", unsafe { libc::getuid() })),
		};
		if std::os::unix::net::UnixStream::connect(&path).is_ok() {
			log::info!("already running; exiting");
			std::process::exit(0);
		}
		let _ = std::fs::remove_file(&path);
		match UnixListener::bind(&path) {
			// Keep the listener alive for the life of the process.
			Ok(listener) => {
				std::thread::spawn(move || for _ in listener.incoming() {});
			}
			Err(error) => log::warn!("single-instance socket: {error}"),
		}
		self
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn worst_level() {
		assert_eq!(worst(&["calm", "red", "amber"]), "red");
		assert_eq!(worst(&["calm", "amber"]), "amber");
		assert_eq!(worst(&["unknown", "unknown"]), "unknown");
	}

	#[test]
	fn sampler_fills_history_and_average() {
		let mut sampler = Sampler { sensors: Sensors::new(), ..Default::default() };
		let first = sampler.take(true, true, &Snapshot::default());
		assert!(first.memory.total > 0);
		assert!(first.cpu.load.is_some(), "primed CPU reading has a load");
		assert_eq!(first.history.ram.len(), 1);
		assert!(!first.processes.is_empty());
		let closed = sampler.take(false, false, &first);
		assert!(closed.processes.is_empty());
		assert!(closed.cpu_average.is_some());
	}
}
