//! User settings (~/.config/system-tray-monitor/settings.json) and the
//! "launch at login" autostart entry.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const APP: &str = "system-tray-monitor";

/// Amber and red thresholds for one value.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Threshold {
	pub amber: f64,
	pub red: f64,
}

impl Threshold {
	pub fn level(&self, value: Option<f64>) -> &'static str {
		match value {
			None => "unknown",
			Some(value) if value >= self.red => "red",
			Some(value) if value >= self.amber => "amber",
			Some(_) => "calm",
		}
	}
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
	/// °C.
	pub temp: Threshold,
	/// Percent, averaged over ~10 s.
	pub load: Threshold,
	pub ram: Threshold,
	pub notifications: bool,
	pub notify_temp: bool,
	pub notify_memory: bool,
	pub notify_disk: bool,
	pub launch_at_login: bool,
	/// "tonal" or "terminal".
	pub theme: String,
	/// "overview" or "processes": the tab the popover reopens on.
	pub tab: String,
	/// "cpu" or "mem".
	pub sort: String,
}

impl Default for Settings {
	fn default() -> Self {
		Self {
			temp: Threshold { amber: 70.0, red: 85.0 },
			load: Threshold { amber: 75.0, red: 90.0 },
			ram: Threshold { amber: 80.0, red: 90.0 },
			notifications: true,
			notify_temp: true,
			notify_memory: true,
			notify_disk: true,
			launch_at_login: true,
			theme: "tonal".into(),
			tab: "overview".into(),
			sort: "cpu".into(),
		}
	}
}

impl Settings {
	/// Keeps values in range and amber below red.
	pub fn sanitized(mut self) -> Self {
		for (threshold, max) in [(&mut self.temp, 110.0), (&mut self.load, 100.0), (&mut self.ram, 100.0)] {
			threshold.amber = threshold.amber.clamp(1.0, max);
			threshold.red = threshold.red.clamp(threshold.amber, max);
		}
		if !matches!(self.theme.as_str(), "tonal" | "terminal") {
			self.theme = "tonal".into();
		}
		if !matches!(self.tab.as_str(), "overview" | "processes") {
			self.tab = "overview".into();
		}
		if !matches!(self.sort.as_str(), "cpu" | "mem") {
			self.sort = "cpu".into();
		}
		self
	}
}

pub fn app_config_dir() -> PathBuf {
	dirs::config_dir().unwrap_or_default().join(APP)
}

fn settings_path() -> PathBuf {
	app_config_dir().join("settings.json")
}

/// Loads the settings; on first run, saves the defaults.
pub fn load() -> Settings {
	match std::fs::read_to_string(settings_path()) {
		Ok(text) => serde_json::from_str::<Settings>(&text).unwrap_or_default().sanitized(),
		Err(_) => {
			let settings = Settings::default();
			if let Err(error) = save(&settings) {
				log::warn!("could not save default settings: {error:#}");
			}
			settings
		}
	}
}

pub fn save(settings: &Settings) -> Result<()> {
	std::fs::create_dir_all(app_config_dir())?;
	std::fs::write(settings_path(), serde_json::to_string_pretty(settings)?)?;
	set_autostart(settings.launch_at_login)
}

fn autostart_path() -> PathBuf {
	dirs::config_dir().unwrap_or_default().join("autostart").join(format!("{APP}.desktop"))
}

/// Writes or removes ~/.config/autostart/system-tray-monitor.desktop.
pub fn set_autostart(enabled: bool) -> Result<()> {
	let path = autostart_path();
	if !enabled {
		if path.exists() {
			std::fs::remove_file(&path).context("removing the autostart entry")?;
		}
		return Ok(());
	}
	// An AppImage runs from a temporary mount; point at the AppImage file instead.
	let exec = std::env::var("APPIMAGE")
		.map(PathBuf::from)
		.or_else(|_| std::env::current_exe())
		.context("finding the executable path")?;
	let entry = format!(
		"[Desktop Entry]\nType=Application\nName=System monitor tray\nComment=CPU, temperature and RAM in the top bar\nExec=\"{}\"\nIcon={APP}\nTerminal=false\nX-GNOME-Autostart-enabled=true\nX-GNOME-Autostart-Delay=3\n",
		exec.display()
	);
	std::fs::create_dir_all(path.parent().unwrap())?;
	std::fs::write(&path, entry).context("writing the autostart entry")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn levels() {
		let temp = Settings::default().temp;
		assert_eq!(temp.level(Some(60.0)), "calm");
		assert_eq!(temp.level(Some(80.0)), "amber");
		assert_eq!(temp.level(Some(85.0)), "red");
		assert_eq!(temp.level(None), "unknown");
	}

	#[test]
	fn sanitize_keeps_amber_below_red() {
		let settings = Settings { temp: Threshold { amber: 90.0, red: 50.0 }, theme: "neon".into(), ..Default::default() }.sanitized();
		assert_eq!(settings.temp.red, 90.0);
		assert_eq!(settings.theme, "tonal");
	}

	#[test]
	fn old_files_get_defaults_for_missing_keys() {
		let settings: Settings = serde_json::from_str(r#"{"theme":"terminal"}"#).unwrap();
		assert_eq!(settings.theme, "terminal");
		assert_eq!(settings.temp.red, 85.0);
	}
}
