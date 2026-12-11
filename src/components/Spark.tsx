import { useId } from 'react';

/** Points that have a value, keeping their position in the series. */
function points(values: (number | null)[]): [number, number][] {
	return values.flatMap((value, index) => (value == null ? [] : [[index, value] as [number, number]]));
}

/** Area sparkline of the last 10 minutes; scaled to its own range so small changes show. */
export function Spark({ values, color, height = 24, glow = false }: { values: (number | null)[]; color: string; height?: number; glow?: boolean }) {
	const id = useId();
	const known = points(values);
	const width = 140;
	if (known.length < 2) return <svg className="spark" viewBox={`0 0 ${width} ${height}`} height={height} />;
	const ys = known.map(([, value]) => value);
	let min = Math.min(...ys);
	let max = Math.max(...ys);
	if (max - min < 10) {
		const middle = (max + min) / 2;
		min = middle - 5;
		max = middle + 5;
	}
	const last = values.length - 1 || 1;
	const coords = known.map(([index, value]) => [
		(index / last) * width,
		height - 2 - ((value - min) / (max - min)) * (height - 4),
	]);
	const line = coords.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(' ');
	const area = `${coords[0][0].toFixed(1)},${height} ${line} ${coords.at(-1)![0].toFixed(1)},${height}`;
	return (
		<svg className="spark" viewBox={`0 0 ${width} ${height}`} height={height} preserveAspectRatio="none">
			<defs>
				<linearGradient id={id} x1="0" y1="0" x2="0" y2="1">
					<stop offset="0" stopColor={color} stopOpacity=".35" />
					<stop offset="1" stopColor={color} stopOpacity="0" />
				</linearGradient>
			</defs>
			<polygon points={area} fill={`url(#${id})`} />
			<polyline
				points={line}
				fill="none"
				stroke={color}
				strokeWidth="1.8"
				vectorEffect="non-scaling-stroke"
				strokeLinejoin="round"
				style={glow ? { filter: `drop-shadow(0 0 3px ${color})` } : undefined}
			/>
		</svg>
	);
}

const BLOCKS = '▁▂▃▄▅▆▇█';

/** Terminal sparkline: the history in `count` block characters (each the max of its slice). */
export function Blocks({ values, count = 16 }: { values: (number | null)[]; count?: number }) {
	const slice = Math.max(1, Math.floor(values.length / count));
	const buckets: (number | null)[] = [];
	for (let start = Math.max(0, values.length - slice * count); start < values.length; start += slice) {
		const known = values.slice(start, start + slice).filter((value): value is number => value != null);
		buckets.push(known.length ? Math.max(...known) : null);
	}
	const known = buckets.filter((value): value is number => value != null);
	const min = Math.min(...known);
	const max = Math.max(...known);
	const span = Math.max(10, max - min);
	const base = max - min < 10 ? (max + min) / 2 - 5 : min;
	return (
		<div className="blocks">
			{buckets.map((value) => (value == null ? ' ' : BLOCKS[Math.min(7, Math.max(0, Math.round(((value - base) / span) * 7)))])).join('')}
		</div>
	);
}

/** Terminal meter: [█████░░░░] */
export function Meter({ value, cells = 9 }: { value: number; cells?: number }) {
	const filled = Math.round((Math.min(100, Math.max(0, value)) / 100) * cells);
	return (
		<span className="meter">
			[{'█'.repeat(filled)}
			<i>{'░'.repeat(cells - filled)}</i>]
		</span>
	);
}
