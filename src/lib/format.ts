import type { Threshold } from './types';

export type Level = 'calm' | 'amber' | 'red';

export function levelOf(value: number | null | undefined, threshold: Threshold): Level {
	if (value == null) return 'calm';
	if (value >= threshold.red) return 'red';
	if (value >= threshold.amber) return 'amber';
	return 'calm';
}

export function cn(...classes: (string | false | null | undefined)[]): string {
	return classes.filter(Boolean).join(' ');
}

export function percent(value: number | null | undefined): string {
	return value == null ? '–' : `${Math.round(value)}%`;
}

export function degrees(value: number | null | undefined): string {
	return value == null ? '–' : `${Math.round(value)}°`;
}

const GIB = 1024 ** 3;
const MIB = 1024 ** 2;

/** "18.2" for a byte count, in GiB with one decimal. */
export function gib(bytes: number): string {
	return (bytes / GIB).toFixed(bytes >= 100 * GIB ? 0 : 1);
}

/** "4.1 G", "610 M": process and memory sizes. */
export function size(bytes: number): string {
	if (bytes >= GIB) return `${(bytes / GIB).toFixed(1)} G`;
	return `${Math.max(0, Math.round(bytes / MIB))} M`;
}

/** "278 GB": disk space, decimal like file managers. */
export function diskSize(bytes: number): string {
	return `${Math.round(bytes / 1e9)} GB`;
}

/** "5 800": thin grouping for rpm. */
export function grouped(value: number): string {
	return Math.round(value).toLocaleString('en').replace(/,/g, ' ');
}

export function ago(ms: number): string {
	const seconds = Math.max(0, Math.round((Date.now() - ms) / 1000));
	return seconds < 2 ? 'just now' : `${seconds}s ago`;
}
