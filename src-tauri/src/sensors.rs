//! Hardware readings from /proc and /sys: CPU load and temperatures, memory,
//! fan, NVMe, the integrated GPU, an NVIDIA GPU when its driver is loaded,
//! and free disk space. Nothing here needs root.

use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cpu {
	/// Percent of all threads busy since the previous reading.
	pub load: Option<f64>,
	/// Package temperature, °C.
	pub temp: Option<f64>,
	/// Per-core temperatures, °C, in core order.
	pub cores: Vec<f64>,
	pub threads: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
	/// Bytes.
	pub total: u64,
	pub used: u64,
	pub cache: u64,
	pub free: u64,
	pub available: u64,
	pub swap_total: u64,
	pub swap_used: u64,
}

impl Memory {
	/// Percent of RAM in use (total minus available).
	pub fn percent(&self) -> Option<f64> {
		(self.total > 0).then(|| self.used as f64 * 100.0 / self.total as f64)
	}
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gpu {
	pub name: String,
	/// Busiest engine, percent, since the previous reading.
	pub busy: Option<f64>,
	pub freq_mhz: Option<u32>,
	pub max_mhz: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Nvidia {
	pub name: String,
	pub busy: Option<f64>,
	pub temp: Option<f64>,
	/// MiB.
	pub mem_used: Option<u64>,
	pub mem_total: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Disk {
	pub mount: String,
	/// Bytes.
	pub free: u64,
	pub total: u64,
}

/// Where each sensor lives, found once at startup.
#[derive(Default)]
struct Paths {
	cpu_package: Option<PathBuf>,
	cpu_cores: Vec<PathBuf>,
	fan: Option<PathBuf>,
	nvme: Option<PathBuf>,
	gpu_card: Option<PathBuf>,
	gpu_pdev: Option<String>,
	gpu_name: String,
}

/// How often the list of open DRM file descriptors is rebuilt. In between,
/// only their fdinfo files are read (a full scan touches every fd of every
/// process).
const DRM_RESCAN: std::time::Duration = std::time::Duration::from_secs(10);

#[derive(Default)]
pub struct Sensors {
	paths: Paths,
	prev_cpu: Option<(u64, u64)>,
	prev_gpu: Option<(Instant, HashMap<String, u64>)>,
	drm_fds: Vec<PathBuf>,
	drm_scanned_at: Option<Instant>,
	has_nvidia_smi: bool,
}

impl Sensors {
	pub fn new() -> Self {
		let paths = discover();
		log::info!(
			"sensors: package {:?}, {} cores, fan {:?}, nvme {:?}, gpu {:?} ({})",
			paths.cpu_package,
			paths.cpu_cores.len(),
			paths.fan,
			paths.nvme,
			paths.gpu_card,
			paths.gpu_name
		);
		Self { paths, has_nvidia_smi: which("nvidia-smi"), ..Default::default() }
	}

	pub fn cpu(&mut self) -> Cpu {
		let stat = fs::read_to_string("/proc/stat").unwrap_or_default();
		let threads = stat.lines().filter(|line| line.starts_with("cpu") && !line.starts_with("cpu ")).count();
		let load = stat.lines().next().and_then(parse_cpu_line).and_then(|(total, idle)| {
			let previous = self.prev_cpu.replace((total, idle));
			let (prev_total, prev_idle) = previous?;
			let busy = (total - prev_total).saturating_sub(idle - prev_idle);
			let span = total.saturating_sub(prev_total);
			(span > 0).then(|| busy as f64 * 100.0 / span as f64)
		});
		Cpu {
			load,
			temp: self.paths.cpu_package.as_deref().and_then(read_millidegrees),
			cores: self.paths.cpu_cores.iter().filter_map(|path| read_millidegrees(path)).collect(),
			threads,
		}
	}

	/// Forgets the previous GPU reading, so the next load is measured from now.
	pub fn reset_gpu(&mut self) {
		self.prev_gpu = None;
	}

	pub fn fan_rpm(&self) -> Option<u32> {
		read_number(self.paths.fan.as_deref()?).map(|rpm| rpm as u32)
	}

	pub fn nvme_temp(&self) -> Option<f64> {
		read_millidegrees(self.paths.nvme.as_deref()?)
	}

	/// Integrated (or only) GPU: load from the DRM usage stats every client
	/// exposes in /proc/<pid>/fdinfo, clocks from sysfs.
	pub fn gpu(&mut self) -> Option<Gpu> {
		let card = self.paths.gpu_card.clone()?;
		let now = Instant::now();
		if self.drm_scanned_at.is_none_or(|at| now.duration_since(at) >= DRM_RESCAN) {
			self.drm_fds = scan_drm_fds();
			self.drm_scanned_at = Some(now);
		}
		let engines = self.paths.gpu_pdev.as_deref().map(|pdev| drm_engine_totals(&self.drm_fds, pdev)).unwrap_or_default();
		let busy = self.prev_gpu.as_ref().and_then(|(at, previous)| {
			let elapsed = now.duration_since(*at).as_nanos() as f64;
			(elapsed > 0.0).then(|| {
				engines
					.iter()
					.map(|(engine, ns)| ns.saturating_sub(*previous.get(engine).unwrap_or(ns)) as f64 * 100.0 / elapsed)
					.fold(0.0, f64::max)
					.min(100.0)
			})
		});
		self.prev_gpu = Some((now, engines));
		Some(Gpu {
			name: self.paths.gpu_name.clone(),
			busy,
			freq_mhz: read_number(&card.join("gt_act_freq_mhz")).map(|value| value as u32),
			max_mhz: read_number(&card.join("gt_max_freq_mhz")).map(|value| value as u32),
		})
	}

	/// NVIDIA GPU through nvidia-smi, only when the proprietary driver is in use.
	pub fn nvidia(&self) -> Option<Nvidia> {
		if !self.has_nvidia_smi {
			return None;
		}
		let output = std::process::Command::new("nvidia-smi")
			.args(["--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total", "--format=csv,noheader,nounits"])
			.output()
			.ok()
			.filter(|output| output.status.success())?;
		parse_nvidia_smi(&String::from_utf8_lossy(&output.stdout))
	}
}

pub fn memory() -> Memory {
	parse_meminfo(&fs::read_to_string("/proc/meminfo").unwrap_or_default())
}

pub fn disk(mount: &str) -> Option<Disk> {
	let path = std::ffi::CString::new(mount).ok()?;
	let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
	if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
		return None;
	}
	let block = stat.f_frsize as u64;
	Some(Disk { mount: mount.into(), free: stat.f_bavail as u64 * block, total: stat.f_blocks as u64 * block })
}

// ---- discovery ----

fn discover() -> Paths {
	let mut paths = Paths::default();
	let mut hwmons: Vec<PathBuf> = fs::read_dir("/sys/class/hwmon")
		.map(|entries| entries.flatten().map(|entry| entry.path()).collect())
		.unwrap_or_default();
	hwmons.sort();
	for hwmon in &hwmons {
		let name = read_trimmed(&hwmon.join("name")).unwrap_or_default();
		match name.as_str() {
			"coretemp" => {
				let mut cores = Vec::new();
				for (input, label) in temp_inputs(hwmon) {
					if label.starts_with("Package") {
						paths.cpu_package.get_or_insert(input);
					} else if let Some(number) = label.strip_prefix("Core ").and_then(|n| n.trim().parse::<u32>().ok()) {
						cores.push((number, input));
					}
				}
				cores.sort_by_key(|(number, _)| *number);
				paths.cpu_cores = cores.into_iter().map(|(_, input)| input).collect();
			}
			// AMD: Tctl is the control temperature, close to the package one.
			"k10temp" | "zenpower" if paths.cpu_package.is_none() => {
				paths.cpu_package = temp_inputs(hwmon)
					.into_iter()
					.find(|(_, label)| label == "Tctl" || label == "Tdie")
					.map(|(input, _)| input)
					.or_else(|| Some(hwmon.join("temp1_input")).filter(|path| path.exists()));
			}
			"nvme" if paths.nvme.is_none() => {
				paths.nvme = Some(hwmon.join("temp1_input")).filter(|path| path.exists());
			}
			_ => {}
		}
		if paths.fan.is_none() {
			paths.fan = (1..=8).map(|n| hwmon.join(format!("fan{n}_input"))).find(|path| path.exists());
		}
	}
	if paths.cpu_package.is_none() {
		paths.cpu_package = thermal_zone("x86_pkg_temp");
	}
	discover_gpu(&mut paths);
	paths
}

/// (temp*_input, its label) for one hwmon directory.
fn temp_inputs(hwmon: &Path) -> Vec<(PathBuf, String)> {
	(1..=64)
		.map(|n| (hwmon.join(format!("temp{n}_input")), hwmon.join(format!("temp{n}_label"))))
		.filter(|(input, _)| input.exists())
		.map(|(input, label)| (input, read_trimmed(&label).unwrap_or_default()))
		.collect()
}

fn thermal_zone(kind: &str) -> Option<PathBuf> {
	fs::read_dir("/sys/class/thermal").ok()?.flatten().map(|entry| entry.path()).find_map(|zone| {
		(read_trimmed(&zone.join("type")).as_deref() == Some(kind)).then(|| zone.join("temp"))
	})
}

/// The first DRM card driven by i915, xe or amdgpu.
fn discover_gpu(paths: &mut Paths) {
	let Ok(entries) = fs::read_dir("/sys/class/drm") else { return };
	let mut cards: Vec<PathBuf> = entries
		.flatten()
		.map(|entry| entry.path())
		.filter(|path| path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with("card") && !name.contains('-')))
		.collect();
	cards.sort();
	for card in cards {
		let device = card.join("device");
		let driver = fs::read_link(device.join("driver"))
			.ok()
			.and_then(|link| link.file_name().map(|name| name.to_string_lossy().into_owned()))
			.unwrap_or_default();
		if !matches!(driver.as_str(), "i915" | "xe" | "amdgpu") {
			continue;
		}
		paths.gpu_pdev = fs::canonicalize(&device)
			.ok()
			.and_then(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()));
		paths.gpu_name = gpu_name(&device).unwrap_or_else(|| driver.clone());
		paths.gpu_card = Some(card);
		return;
	}
}

/// "Iris Xe" for "TigerLake-LP GT2 [Iris Xe Graphics]", from the PCI id list.
fn gpu_name(device: &Path) -> Option<String> {
	let vendor = read_trimmed(&device.join("vendor"))?.trim_start_matches("0x").to_lowercase();
	let id = read_trimmed(&device.join("device"))?.trim_start_matches("0x").to_lowercase();
	let ids = ["/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids"].iter().find_map(|path| fs::read_to_string(path).ok())?;
	pci_name(&ids, &vendor, &id)
}

fn pci_name(ids: &str, vendor: &str, id: &str) -> Option<String> {
	let mut in_vendor = false;
	for line in ids.lines() {
		if line.starts_with('#') || line.is_empty() {
			continue;
		}
		if !line.starts_with('\t') {
			in_vendor = line.starts_with(vendor);
			continue;
		}
		if in_vendor && !line.starts_with("\t\t") {
			let line = line.trim_start();
			if let Some(name) = line.strip_prefix(id).map(str::trim) {
				let short = match (name.find('['), name.rfind(']')) {
					(Some(open), Some(close)) if close > open => &name[open + 1..close],
					_ => name,
				};
				return Some(short.trim_end_matches(" Graphics").to_string());
			}
		}
	}
	None
}

/// fdinfo paths of every open DRM device file (/dev/dri/*) the user can see.
fn scan_drm_fds() -> Vec<PathBuf> {
	let mut found = Vec::new();
	let Ok(procs) = fs::read_dir("/proc") else { return found };
	for process in procs.flatten() {
		if !process.file_name().to_string_lossy().bytes().all(|byte| byte.is_ascii_digit()) {
			continue;
		}
		// Other users' fd directories aren't readable; that just skips them.
		let Ok(fds) = fs::read_dir(process.path().join("fd")) else { continue };
		for fd in fds.flatten() {
			if fs::read_link(fd.path()).is_ok_and(|target| target.starts_with("/dev/dri/")) {
				found.push(process.path().join("fdinfo").join(fd.file_name()));
			}
		}
	}
	found
}

/// Sum of busy nanoseconds per engine over every DRM client of the device,
/// each client counted once even when several fds point at it.
fn drm_engine_totals(fdinfos: &[PathBuf], pdev: &str) -> HashMap<String, u64> {
	let mut clients: HashMap<String, HashMap<String, u64>> = HashMap::new();
	for path in fdinfos {
		let Ok(text) = fs::read_to_string(path) else { continue };
		if let Some((client, engines)) = parse_drm_fdinfo(&text, pdev) {
			clients.entry(client).or_insert(engines);
		}
	}
	let mut totals = HashMap::new();
	for engines in clients.into_values() {
		for (engine, ns) in engines {
			*totals.entry(engine).or_insert(0) += ns;
		}
	}
	totals
}

fn parse_drm_fdinfo(text: &str, pdev: &str) -> Option<(String, HashMap<String, u64>)> {
	let mut client = None;
	let mut device_matches = false;
	let mut engines = HashMap::new();
	for line in text.lines() {
		let Some((key, value)) = line.split_once(':') else { continue };
		let value = value.trim();
		match key {
			"drm-client-id" => client = Some(value.to_string()),
			"drm-pdev" => device_matches = value == pdev,
			_ => {
				if let Some(engine) = key.strip_prefix("drm-engine-") {
					if engine.starts_with("capacity-") {
						continue;
					}
					if let Some(ns) = value.strip_suffix(" ns").and_then(|ns| ns.trim().parse().ok()) {
						engines.insert(engine.to_string(), ns);
					}
				}
			}
		}
	}
	(device_matches && !engines.is_empty()).then_some((client?, engines))
}

// ---- parsing helpers ----

/// (total, idle) jiffies from the aggregate "cpu" line of /proc/stat.
fn parse_cpu_line(line: &str) -> Option<(u64, u64)> {
	let values: Vec<u64> = line.split_whitespace().skip(1).filter_map(|value| value.parse().ok()).collect();
	if values.len() < 4 {
		return None;
	}
	// user nice system idle iowait irq softirq steal (guest time is already in user).
	let total: u64 = values.iter().take(8).sum();
	let idle = values[3] + values.get(4).copied().unwrap_or(0);
	Some((total, idle))
}

fn parse_meminfo(text: &str) -> Memory {
	let mut values: HashMap<&str, u64> = HashMap::new();
	for line in text.lines() {
		if let Some((key, rest)) = line.split_once(':') {
			if let Some(kb) = rest.split_whitespace().next().and_then(|value| value.parse::<u64>().ok()) {
				values.insert(key, kb * 1024);
			}
		}
	}
	let get = |key: &str| values.get(key).copied().unwrap_or(0);
	let total = get("MemTotal");
	let available = get("MemAvailable");
	Memory {
		total,
		used: total.saturating_sub(available),
		cache: get("Buffers") + get("Cached") + get("SReclaimable"),
		free: get("MemFree"),
		available,
		swap_total: get("SwapTotal"),
		swap_used: get("SwapTotal").saturating_sub(get("SwapFree")),
	}
}

fn parse_nvidia_smi(text: &str) -> Option<Nvidia> {
	let line = text.lines().next()?;
	let fields: Vec<&str> = line.split(',').map(str::trim).collect();
	let number = |index: usize| fields.get(index).and_then(|value| value.parse::<f64>().ok());
	Some(Nvidia {
		name: fields.first()?.trim_start_matches("NVIDIA ").trim_start_matches("GeForce ").to_string(),
		busy: number(1),
		temp: number(2),
		mem_used: number(3).map(|value| value as u64),
		mem_total: number(4).map(|value| value as u64),
	})
}

fn read_trimmed(path: &Path) -> Option<String> {
	fs::read_to_string(path).ok().map(|text| text.trim().to_string())
}

fn read_number(path: &Path) -> Option<f64> {
	read_trimmed(path)?.parse().ok()
}

fn read_millidegrees(path: &Path) -> Option<f64> {
	read_number(path).map(|value| value / 1000.0)
}

fn which(program: &str) -> bool {
	std::env::var_os("PATH")
		.map(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
		.unwrap_or(false)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn cpu_line() {
		let (total, idle) = parse_cpu_line("cpu  100 5 50 800 20 3 2 0 0 0").unwrap();
		assert_eq!(total, 980);
		assert_eq!(idle, 820);
	}

	#[test]
	fn meminfo() {
		let memory = parse_meminfo(
			"MemTotal:       32000000 kB\nMemFree:         1000000 kB\nMemAvailable:   12000000 kB\nBuffers:          500000 kB\nCached:          9000000 kB\nSReclaimable:     500000 kB\nSwapTotal:       8000000 kB\nSwapFree:        4000000 kB\n",
		);
		assert_eq!(memory.used, 20_000_000 * 1024);
		assert_eq!(memory.cache, 10_000_000 * 1024);
		assert_eq!(memory.swap_used, 4_000_000 * 1024);
		assert!((memory.percent().unwrap() - 62.5).abs() < 0.01);
	}

	#[test]
	fn drm_fdinfo() {
		let text = "pos:\t0\ndrm-driver:\ti915\ndrm-client-id:\t91\ndrm-pdev:\t0000:00:02.0\ndrm-engine-render:\t1500 ns\ndrm-engine-video:\t0 ns\ndrm-engine-capacity-video:\t2\n";
		let (client, engines) = parse_drm_fdinfo(text, "0000:00:02.0").unwrap();
		assert_eq!(client, "91");
		assert_eq!(engines.get("render"), Some(&1500));
		assert_eq!(engines.len(), 2);
		assert!(parse_drm_fdinfo(text, "0000:01:00.0").is_none());
	}

	#[test]
	fn pci_short_name() {
		let ids = "8086  Intel Corporation\n\t9a40  TigerLake-LP GT2\n\t9a49  TigerLake-LP GT2 [Iris Xe Graphics]\n\t\t1028 0a1f  Something\n10de  NVIDIA\n";
		assert_eq!(pci_name(ids, "8086", "9a49").as_deref(), Some("Iris Xe"));
		assert_eq!(pci_name(ids, "8086", "9a40").as_deref(), Some("TigerLake-LP GT2"));
		assert_eq!(pci_name(ids, "10de", "9a49"), None);
	}

	#[test]
	fn nvidia_smi() {
		let gpu = parse_nvidia_smi("NVIDIA GeForce MX450, 31, 62, 1100, 2048\n").unwrap();
		assert_eq!(gpu.name, "MX450");
		assert_eq!(gpu.temp, Some(62.0));
		assert_eq!(gpu.mem_total, Some(2048));
	}
}
