import type { Settings, Snapshot } from './types';

// Browser preview data: the "fan is loud" moment from the design rounds.

const GIB = 1024 ** 3;
const MIB = 1024 ** 2;

export const mockSettings: Settings = {
	temp: { amber: 70, red: 85 },
	load: { amber: 75, red: 90 },
	ram: { amber: 80, red: 90 },
	notifications: true,
	notifyTemp: true,
	notifyMemory: true,
	notifyDisk: true,
	launchAtLogin: true,
	theme: (new URLSearchParams(location.search).get('theme') as Settings['theme']) ?? 'tonal',
	tab: (new URLSearchParams(location.search).get('tab') as Settings['tab']) ?? 'overview',
	sort: 'cpu',
};

function wave(length: number, base: number, swing: number, seed: number): number[] {
	return Array.from({ length }, (_, index) => base + swing * Math.sin(index / 9 + seed) + (swing / 3) * Math.sin(index / 2.3 + seed * 2));
}

export function mockSnapshot(): Snapshot {
	const jitter = (Date.now() / 1000) % 7;
	const temp = wave(300, 80, 6, 1).map((value, index) => value + index / 60);
	return {
		cpu: { load: 64 + jitter, temp: 88, cores: [87, 90, 84, 88], threads: 8 },
		cpuAverage: 64,
		memory: {
			total: 31 * GIB,
			used: 18.2 * GIB,
			cache: 6.9 * GIB,
			free: 5.9 * GIB,
			available: 12.8 * GIB,
			swapTotal: 8 * GIB,
			swapUsed: 4.1 * GIB,
		},
		gpu: { name: 'Iris Xe', busy: 12, freqMhz: 750, maxMhz: 1350 },
		nvidia: null,
		fanRpm: 5800,
		nvmeTemp: 48,
		disk: { mount: '/', free: 278e9, total: 463e9 },
		history: {
			cpu: wave(300, 45, 20, 0),
			temp,
			ram: wave(300, 57, 1, 2),
			gpu: [...Array<null>(240).fill(null), ...wave(60, 11, 4, 3)],
		},
		processes: [
			{ name: 'node', detail: 'vite build', pids: [4123], cpu: 312, mem: 2.3 * GIB, own: true },
			{ name: 'chrome', detail: '14 procs', pids: [2001, 2002], cpu: 41, mem: 4.1 * GIB, own: true },
			{ name: 'gnome-shell', detail: '', pids: [1500], cpu: 18, mem: 610 * MIB, own: true },
			{ name: 'dockerd', detail: '', pids: [900], cpu: 9, mem: 180 * MIB, own: false },
			{ name: 'code', detail: '6 procs', pids: [3001], cpu: 6, mem: 1.2 * GIB, own: true },
			{ name: 'java', detail: 'app.jar', pids: [3500], cpu: 4, mem: 1.9 * GIB, own: true },
			{ name: 'slack', detail: '5 procs', pids: [3600], cpu: 3, mem: 540 * MIB, own: true },
			{ name: 'pipewire', detail: '', pids: [1200], cpu: 1, mem: 40 * MIB, own: true },
			{ name: 'Xwayland', detail: '', pids: [1300], cpu: 0.5, mem: 120 * MIB, own: true },
		],
		updatedAt: Date.now(),
	};
}
