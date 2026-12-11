import { cn, degrees, diskSize, gib, grouped, levelOf, percent, size, type Level } from '../lib/format';
import type { Settings, Snapshot, Theme } from '../lib/types';
import { Blocks, Meter, Spark } from './Spark';

// Sparkline colours per tile in the tonal theme (calm, amber, red).
const TONAL = { cpu: '#a8c7fa', ram: '#d0bcff', gpu: '#9fe0c8', amber: '#fcd34d', red: '#ffb4ab' } as const;

interface TileProps {
	theme: Theme;
	kind: 'cpu' | 'temp' | 'ram' | 'gpu';
	label: string;
	sub: string;
	value: string;
	level: Level;
	history: (number | null)[];
}

function Tile({ theme, kind, label, sub, value, level, history }: TileProps) {
	const color = level === 'red' ? TONAL.red : level === 'amber' ? TONAL.amber : kind === 'temp' ? TONAL.cpu : TONAL[kind];
	return (
		<div className={cn('tile', `t-${kind}`, level === 'red' && 'hot', level === 'amber' && 'warm')}>
			<div className="lbl">
				<span>{theme === 'terminal' ? label.toLowerCase() : label}</span>
				<span>{sub}</span>
			</div>
			<div className="val">{value}</div>
			{theme === 'terminal' ? <Blocks values={history} /> : <Spark values={history} color={color} height={26} />}
		</div>
	);
}

function Row({ k, children, theme }: { k: string; children: React.ReactNode; theme: Theme }) {
	return (
		<>
			<span className="k">{theme === 'terminal' ? k.toLowerCase() : k}</span>
			{theme === 'terminal' && <span className="dots" />}
			<span className="v">{children}</span>
		</>
	);
}

function Colored({ value, level }: { value: string; level: Level }) {
	return <span className={cn(level !== 'calm' && `c-${level}`)}>{value}</span>;
}

export function Overview({ snapshot, settings, theme }: { snapshot: Snapshot; settings: Settings; theme: Theme }) {
	const { cpu, memory, gpu, nvidia, disk, history } = snapshot;
	const ramPercent = memory.total ? (memory.used / memory.total) * 100 : null;
	const terminal = theme === 'terminal';
	return (
		<>
			<div className="tiles">
				<Tile theme={theme} kind="cpu" label="CPU" sub="load" value={percent(snapshot.cpuAverage)} level={levelOf(snapshot.cpuAverage, settings.load)} history={history.cpu} />
				<Tile theme={theme} kind="temp" label="Temp" sub="package" value={degrees(cpu.temp)} level={levelOf(cpu.temp, settings.temp)} history={history.temp} />
				<Tile
					theme={theme}
					kind="ram"
					label="RAM"
					sub={`${gib(memory.used)} / ${Math.round(memory.total / 1024 ** 3)} G`}
					value={percent(ramPercent)}
					level={levelOf(ramPercent, settings.ram)}
					history={history.ram}
				/>
				{gpu && <Tile theme={theme} kind="gpu" label="GPU" sub={gpu.name} value={percent(gpu.busy)} level="calm" history={history.gpu} />}
			</div>
			<div className="det">
				{cpu.cores.length > 0 && (
					<Row k="Cores" theme={theme}>
						{cpu.cores.map((temp, index) => (
							<span key={index}>
								{index > 0 && ' '}
								<Colored value={String(Math.round(temp))} level={levelOf(temp, settings.temp)} />
							</span>
						))}
						°
					</Row>
				)}
				{snapshot.fanRpm != null && (
					<Row k="Fan" theme={theme}>
						{grouped(snapshot.fanRpm)} rpm
					</Row>
				)}
				{snapshot.nvmeTemp != null && (
					<Row k="NVMe" theme={theme}>
						{degrees(snapshot.nvmeTemp)}
					</Row>
				)}
				<Row k="Cache / free" theme={theme}>
					{gib(memory.cache)} / {gib(memory.free)} G
				</Row>
				{memory.swapTotal > 0 && (
					<Row k="Swap" theme={theme}>
						{gib(memory.swapUsed)} / {gib(memory.swapTotal)} GiB
					</Row>
				)}
				{gpu?.freqMhz != null && (
					<Row k="GPU clock" theme={theme}>
						{gpu.freqMhz}
						{gpu.maxMhz != null && ` / ${gpu.maxMhz}`} MHz
					</Row>
				)}
				{nvidia && (
					<Row k={nvidia.name} theme={theme}>
						{percent(nvidia.busy)} · {degrees(nvidia.temp)}
						{nvidia.memUsed != null && nvidia.memTotal != null && ` · ${size(nvidia.memUsed * 1024 ** 2)}/${size(nvidia.memTotal * 1024 ** 2)}`}
					</Row>
				)}
				{disk && (
					<Row k={`Disk ${disk.mount}`} theme={theme}>
						{diskSize(disk.free)} free
					</Row>
				)}
				{terminal && ramPercent != null && (
					<Row k="ram" theme={theme}>
						<Meter value={ramPercent} /> {percent(ramPercent)}
					</Row>
				)}
			</div>
		</>
	);
}
