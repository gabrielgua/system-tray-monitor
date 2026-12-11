//! Heaviest processes, grouped by name (all chrome processes are one row),
//! and ending them. Only computed while the popover is open.

use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::time::Instant;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProcGroup {
	pub name: String,
	/// "vite build" for a single process, "14 procs" for a group.
	pub detail: String,
	pub pids: Vec<i32>,
	/// Percent of one thread (8 threads busy = 800%).
	pub cpu: f64,
	/// Bytes of private memory (resident minus shared), like System Monitor.
	pub mem: u64,
	/// Every process in the group is the user's own, so it can be ended.
	pub own: bool,
}

/// How many groups are sent to the popover: the top N by CPU plus the top N by RAM.
const TOP: usize = 12;

#[derive(Default)]
pub struct ProcSampler {
	prev: HashMap<i32, u64>,
	prev_at: Option<Instant>,
}

struct Proc {
	pid: i32,
	name: String,
	detail: String,
	ticks: u64,
	mem: u64,
	uid: u32,
}

impl ProcSampler {
	pub fn sample(&mut self) -> Vec<ProcGroup> {
		let now = Instant::now();
		let elapsed = self.prev_at.map(|at| now.duration_since(at).as_secs_f64()).unwrap_or(0.0);
		let ticks_per_second = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
		let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(1) as u64;
		let me = unsafe { libc::getuid() };

		let procs = read_all(page);
		let mut groups: HashMap<String, ProcGroup> = HashMap::new();
		let mut next = HashMap::with_capacity(procs.len());
		for proc in procs {
			let cpu = match self.prev.get(&proc.pid) {
				Some(previous) if elapsed > 0.0 => proc.ticks.saturating_sub(*previous) as f64 / ticks_per_second / elapsed * 100.0,
				_ => 0.0,
			};
			next.insert(proc.pid, proc.ticks);
			let group = groups.entry(proc.name.clone()).or_insert_with(|| ProcGroup {
				name: proc.name.clone(),
				detail: proc.detail.clone(),
				pids: Vec::new(),
				cpu: 0.0,
				mem: 0,
				own: true,
			});
			group.pids.push(proc.pid);
			group.cpu += cpu;
			group.mem += proc.mem;
			group.own &= proc.uid == me;
		}
		self.prev = next;
		self.prev_at = Some(now);

		let mut groups: Vec<ProcGroup> = groups
			.into_values()
			.map(|mut group| {
				if group.pids.len() > 1 {
					group.detail = format!("{} procs", group.pids.len());
				}
				group
			})
			.collect();
		top_groups(&mut groups)
	}
}

/// The top `TOP` groups by CPU and by RAM, without duplicates.
fn top_groups(groups: &mut [ProcGroup]) -> Vec<ProcGroup> {
	let mut chosen: Vec<ProcGroup> = Vec::new();
	groups.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
	chosen.extend(groups.iter().take(TOP).cloned());
	groups.sort_by_key(|group| std::cmp::Reverse(group.mem));
	for group in groups.iter().take(TOP) {
		if !chosen.iter().any(|other| other.name == group.name) {
			chosen.push(group.clone());
		}
	}
	chosen
}

fn read_all(page: u64) -> Vec<Proc> {
	let Ok(entries) = fs::read_dir("/proc") else { return Vec::new() };
	entries
		.flatten()
		.filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok())
		.filter_map(|pid| read_proc(pid, page))
		.collect()
}

fn read_proc(pid: i32, page: u64) -> Option<Proc> {
	let base = format!("/proc/{pid}");
	let stat = fs::read_to_string(format!("{base}/stat")).ok()?;
	let (name, fields) = parse_stat(&stat)?;
	// Kernel threads have no command line and no memory of their own.
	let cmdline = fs::read(format!("{base}/cmdline")).ok()?;
	if cmdline.is_empty() {
		return None;
	}
	let statm = fs::read_to_string(format!("{base}/statm")).ok()?;
	let mut pages = statm.split_whitespace().skip(1).filter_map(|value| value.parse::<u64>().ok());
	let (resident, shared) = (pages.next()?, pages.next().unwrap_or(0));
	let uid = fs::metadata(&base).map(|meta| std::os::unix::fs::MetadataExt::uid(&meta)).unwrap_or(u32::MAX);
	// Fields after the name: state is index 0, utime 11, stime 12.
	let ticks = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
	Some(Proc { pid, detail: detail_of(&cmdline), name, ticks, mem: resident.saturating_sub(shared) * page, uid })
}

/// (comm, fields after it). The name is in parentheses and may contain spaces.
fn parse_stat(stat: &str) -> Option<(String, Vec<&str>)> {
	let open = stat.find('(')?;
	let close = stat.rfind(')')?;
	let name = stat.get(open + 1..close)?.to_string();
	Some((name, stat.get(close + 2..)?.split_whitespace().collect()))
}

/// A short hint of what a process runs: "vite build" for
/// `node /home/x/app/node_modules/.bin/vite build`.
fn detail_of(cmdline: &[u8]) -> String {
	let args: Vec<String> = cmdline
		.split(|byte| *byte == 0)
		.filter(|arg| !arg.is_empty())
		.map(|arg| String::from_utf8_lossy(arg).into_owned())
		.collect();
	let words: Vec<String> = args
		.iter()
		.skip(1)
		.filter(|arg| !arg.starts_with('-'))
		.take(2)
		.map(|arg| arg.rsplit('/').next().unwrap_or(arg).to_string())
		.collect();
	let detail = words.join(" ");
	if detail.chars().count() > 22 {
		format!("{}…", detail.chars().take(21).collect::<String>())
	} else {
		detail
	}
}

/// Sends SIGTERM (or SIGKILL with `force`) to the user's own processes among
/// `pids`, and returns the ones still alive afterwards.
pub fn end(pids: &[i32], force: bool) -> Vec<i32> {
	let me = unsafe { libc::getuid() };
	let signal = if force { libc::SIGKILL } else { libc::SIGTERM };
	for &pid in pids {
		let owner = fs::metadata(format!("/proc/{pid}")).map(|meta| std::os::unix::fs::MetadataExt::uid(&meta));
		if pid > 1 && owner.is_ok_and(|uid| uid == me) {
			let result = unsafe { libc::kill(pid, signal) };
			log::info!("sent {} to {pid}: {}", if force { "SIGKILL" } else { "SIGTERM" }, if result == 0 { "ok" } else { "failed" });
		}
	}
	alive(pids)
}

pub fn alive(pids: &[i32]) -> Vec<i32> {
	pids.iter()
		.copied()
		.filter(|pid| {
			// A zombie is gone for the user's purposes.
			fs::read_to_string(format!("/proc/{pid}/stat"))
				.ok()
				.and_then(|stat| parse_stat(&stat).map(|(_, fields)| fields.first().copied() != Some("Z")))
				.unwrap_or(false)
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn stat_with_spaces_in_name() {
		let (name, fields) = parse_stat("123 (Web Content) S 1 2 3 4 5 6 7 8 9 10 150 30 0 0").unwrap();
		assert_eq!(name, "Web Content");
		assert_eq!(fields[0], "S");
		assert_eq!(fields[11], "150");
		assert_eq!(fields[12], "30");
	}

	#[test]
	fn detail_skips_paths_and_flags() {
		assert_eq!(detail_of(b"node\0/home/x/app/node_modules/.bin/vite\0build\0"), "vite build");
		assert_eq!(detail_of(b"/usr/bin/python3\0-I\0/srv/app.py\0"), "app.py");
		assert_eq!(detail_of(b"gnome-shell\0"), "");
	}

	#[test]
	fn top_groups_merge_cpu_and_ram() {
		let group = |name: &str, cpu: f64, mem: u64| ProcGroup { name: name.into(), detail: String::new(), pids: vec![1], cpu, mem, own: true };
		let mut groups: Vec<ProcGroup> = (0..20).map(|n| group(&format!("p{n}"), n as f64, 0)).collect();
		groups.push(group("fat", 0.0, 1 << 30));
		let top = top_groups(&mut groups);
		assert_eq!(top.len(), TOP + 1);
		assert_eq!(top[0].name, "p19");
		assert!(top.iter().any(|g| g.name == "fat"));
	}

	#[test]
	fn reads_own_process() {
		let mut sampler = ProcSampler::default();
		sampler.sample();
		let groups = sampler.sample();
		assert!(!groups.is_empty());
		assert!(alive(&[std::process::id() as i32]).len() == 1);
	}
}
