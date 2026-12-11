// Mirrors the structs the Rust side serialises (serde, camelCase).

export interface Cpu {
	/** Percent of all threads busy since the previous reading. */
	load: number | null;
	/** Package temperature, °C. */
	temp: number | null;
	/** Per-core temperatures, °C. */
	cores: number[];
	threads: number;
}

export interface Memory {
	/** Bytes. */
	total: number;
	used: number;
	cache: number;
	free: number;
	available: number;
	swapTotal: number;
	swapUsed: number;
}

export interface Gpu {
	name: string;
	busy: number | null;
	freqMhz: number | null;
	maxMhz: number | null;
}

export interface Nvidia {
	name: string;
	busy: number | null;
	temp: number | null;
	/** MiB. */
	memUsed: number | null;
	memTotal: number | null;
}

export interface Disk {
	mount: string;
	free: number;
	total: number;
}

export interface History {
	/** Oldest first, one point every 2 s, null where there was no reading. */
	cpu: (number | null)[];
	temp: (number | null)[];
	ram: (number | null)[];
	gpu: (number | null)[];
}

export interface ProcGroup {
	name: string;
	detail: string;
	pids: number[];
	/** Percent of one thread. */
	cpu: number;
	/** Bytes. */
	mem: number;
	/** All the user's own processes, so it can be ended. */
	own: boolean;
}

export interface Snapshot {
	cpu: Cpu;
	/** CPU load averaged over ~10 s, as in the top bar. */
	cpuAverage: number | null;
	memory: Memory;
	gpu: Gpu | null;
	nvidia: Nvidia | null;
	fanRpm: number | null;
	nvmeTemp: number | null;
	disk: Disk | null;
	history: History;
	processes: ProcGroup[];
	/** Unix ms. */
	updatedAt: number;
}

export interface Threshold {
	amber: number;
	red: number;
}

export type Theme = 'tonal' | 'terminal';
export type Tab = 'overview' | 'processes';
export type Sort = 'cpu' | 'mem';

export interface Settings {
	temp: Threshold;
	load: Threshold;
	ram: Threshold;
	notifications: boolean;
	notifyTemp: boolean;
	notifyMemory: boolean;
	notifyDisk: boolean;
	launchAtLogin: boolean;
	theme: Theme;
	tab: Tab;
	sort: Sort;
}

export type View = 'main' | 'settings';
