//! Desktop notifications, only for things worth interrupting you for: the
//! CPU near throttling for a while, memory and swap nearly full, and the disk
//! nearly full. Each one re-arms only after the value has clearly recovered.

use crate::sensors::{Disk, Memory};
use crate::settings::Settings;
use std::time::{Duration, Instant};

/// CPU package temperature that counts as "near throttling", °C.
pub const HOT_TEMP: f64 = 95.0;
const HOT_FOR: Duration = Duration::from_secs(30);
/// Hot again within this time doesn't notify again.
const HOT_COOLDOWN: Duration = Duration::from_secs(15 * 60);

pub struct Message {
	pub summary: String,
	pub body: String,
}

#[derive(Default)]
pub struct NotifyState {
	hot_since: Option<Instant>,
	hot_fired_at: Option<Instant>,
	memory_fired: bool,
	disk_fired: bool,
}

/// What the checks need from one reading.
pub struct Reading<'a> {
	pub temp: Option<f64>,
	pub memory: &'a Memory,
	pub disk: Option<&'a Disk>,
	/// Heaviest process by CPU, for the hot message ("node 312%").
	pub top_cpu: Option<String>,
	pub top_mem: Option<String>,
}

impl NotifyState {
	pub fn check(&mut self, settings: &Settings, reading: &Reading, now: Instant) -> Vec<Message> {
		let mut out = Vec::new();

		match reading.temp {
			Some(temp) if temp >= HOT_TEMP => {
				let since = *self.hot_since.get_or_insert(now);
				let cooled = self.hot_fired_at.is_none_or(|at| now.duration_since(at) >= HOT_COOLDOWN);
				if now.duration_since(since) >= HOT_FOR && cooled {
					self.hot_fired_at = Some(now);
					if settings.notify_temp {
						let culprit = reading.top_cpu.as_deref().map(|top| format!(" · top: {top}")).unwrap_or_default();
						out.push(Message {
							summary: format!("CPU at {} °C for 30 s", temp.round()),
							body: format!("It may start throttling{culprit}"),
						});
					}
				}
			}
			_ => self.hot_since = None,
		}

		let memory = reading.memory;
		if memory.total > 0 {
			let available = memory.available as f64 / memory.total as f64;
			let swap_full = memory.swap_total == 0 || memory.swap_used as f64 >= memory.swap_total as f64 * 0.9;
			if available < 0.05 && swap_full && !self.memory_fired {
				self.memory_fired = true;
				if settings.notify_memory {
					let culprit = reading.top_mem.as_deref().map(|top| format!(" · top: {top}")).unwrap_or_default();
					out.push(Message {
						summary: "Memory nearly full".into(),
						body: format!("RAM and swap are almost used up{culprit}"),
					});
				}
			} else if available > 0.15 {
				self.memory_fired = false;
			}
		}

		if let Some(disk) = reading.disk.filter(|disk| disk.total > 0) {
			let free = disk.free as f64 / disk.total as f64;
			if free < 0.10 && !self.disk_fired {
				self.disk_fired = true;
				if settings.notify_disk {
					out.push(Message {
						summary: format!("Disk {} under 10% free", disk.mount),
						body: format!("{:.0} GB left", disk.free as f64 / 1e9),
					});
				}
			} else if free > 0.12 {
				self.disk_fired = false;
			}
		}

		if settings.notifications {
			out
		} else {
			Vec::new()
		}
	}
}

pub fn show(messages: Vec<Message>) {
	if messages.is_empty() {
		return;
	}
	std::thread::spawn(move || {
		for message in messages {
			if let Err(error) = notify_rust::Notification::new()
				.appname("System monitor")
				.summary(&message.summary)
				.body(&message.body)
				.icon(crate::settings::APP)
				.show()
			{
				log::warn!("notification failed: {error}");
			}
		}
	});
}

#[cfg(test)]
mod tests {
	use super::*;

	fn memory(available_percent: u64) -> Memory {
		Memory { total: 100, available: available_percent, used: 100 - available_percent, swap_total: 10, swap_used: 10, ..Default::default() }
	}

	#[test]
	fn hot_needs_thirty_seconds_and_cools_down() {
		let settings = Settings::default();
		let mut state = NotifyState::default();
		let memory = memory(50);
		let reading = |temp| Reading { temp: Some(temp), memory: &memory, disk: None, top_cpu: Some("node 312%".into()), top_mem: None };
		let start = Instant::now();
		assert!(state.check(&settings, &reading(96.0), start).is_empty());
		assert!(state.check(&settings, &reading(97.0), start + Duration::from_secs(20)).is_empty());
		let out = state.check(&settings, &reading(97.0), start + Duration::from_secs(31));
		assert_eq!(out.len(), 1);
		assert!(out[0].body.contains("node 312%"));
		// Dips and comes back: within the cooldown, nothing.
		state.check(&settings, &reading(80.0), start + Duration::from_secs(40));
		state.check(&settings, &reading(96.0), start + Duration::from_secs(50));
		assert!(state.check(&settings, &reading(96.0), start + Duration::from_secs(90)).is_empty());
	}

	#[test]
	fn memory_fires_once_until_recovered() {
		let settings = Settings::default();
		let mut state = NotifyState::default();
		let check = |state: &mut NotifyState, available| {
			let memory = memory(available);
			state.check(&settings, &Reading { temp: None, memory: &memory, disk: None, top_cpu: None, top_mem: None }, Instant::now()).len()
		};
		assert_eq!(check(&mut state, 3), 1);
		assert_eq!(check(&mut state, 2), 0);
		assert_eq!(check(&mut state, 10), 0);
		assert_eq!(check(&mut state, 20), 0);
		assert_eq!(check(&mut state, 3), 1);
	}

	#[test]
	fn disk_under_ten_percent() {
		let settings = Settings::default();
		let mut state = NotifyState::default();
		let memory = memory(50);
		let disk = Disk { mount: "/".into(), free: 5, total: 100 };
		let out = state.check(&settings, &Reading { temp: None, memory: &memory, disk: Some(&disk), top_cpu: None, top_mem: None }, Instant::now());
		assert_eq!(out.len(), 1);
		assert_eq!(out[0].summary, "Disk / under 10% free");
	}
}
