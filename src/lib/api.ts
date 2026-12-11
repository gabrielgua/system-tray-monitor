import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { mockSettings, mockSnapshot } from './mock';
import type { Settings, Snapshot, View } from './types';

// Thin wrapper over the Rust commands. Outside Tauri (plain `npm run dev` in a
// browser) it serves mock data so the UI can be worked on without the backend.

export const inTauri = '__TAURI_INTERNALS__' in window;

let browserSettings: Settings = structuredClone(mockSettings);

export async function getSnapshot(): Promise<Snapshot> {
	return inTauri ? invoke<Snapshot>('get_snapshot') : mockSnapshot();
}

export async function refreshNow(): Promise<void> {
	if (inTauri) await invoke('refresh_now');
}

export async function getSettings(): Promise<Settings> {
	return inTauri ? invoke<Settings>('get_settings') : structuredClone(browserSettings);
}

/** Saves and returns the settings as the app stored them (clamped). */
export async function saveSettings(settings: Settings): Promise<Settings> {
	if (inTauri) return invoke<Settings>('save_settings', { settings });
	browserSettings = structuredClone(settings);
	return settings;
}

/** SIGTERM (or SIGKILL with force); resolves to the pids still alive. */
export async function endProcesses(pids: number[], force: boolean): Promise<number[]> {
	return inTauri ? invoke<number[]>('end_processes', { pids, force }) : force ? [] : pids;
}

export async function processesAlive(pids: number[]): Promise<number[]> {
	return inTauri ? invoke<number[]>('processes_alive', { pids }) : pids;
}

export async function openSystemMonitor(): Promise<void> {
	if (inTauri) await invoke('open_system_monitor');
}

export async function hidePopover(): Promise<void> {
	if (inTauri) await invoke('hide_popover');
}

export async function setPopoverHeight(height: number): Promise<void> {
	if (inTauri) await invoke('set_popover_height', { height });
}

export async function quitApp(): Promise<void> {
	if (inTauri) await invoke('quit_app');
}

export async function onSnapshot(handler: (snapshot: Snapshot) => void): Promise<UnlistenFn> {
	if (!inTauri) {
		const id = setInterval(() => handler(mockSnapshot()), 1000);
		return () => clearInterval(id);
	}
	return listen<Snapshot>('snapshot', (event) => handler(event.payload));
}

export interface Shown {
	view: View;
	/** x of the button that opened the popover, inside the window (px). */
	originX: number;
}

/** Fired by Rust just before the window hides; the page fades out. */
export async function onHiding(handler: () => void): Promise<UnlistenFn> {
	if (!inTauri) return () => {};
	return listen('popover-hiding', () => handler());
}

/** Fired by Rust each time the popover is shown. */
export async function onShown(handler: (shown: Shown) => void): Promise<UnlistenFn> {
	if (!inTauri) return () => {};
	return listen<Shown>('popover-shown', (event) => handler(event.payload));
}
