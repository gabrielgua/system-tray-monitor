import { cn } from '../lib/format';
import type { Settings, Theme, Threshold } from '../lib/types';
import { IconButton } from './Header';

interface Props {
	settings: Settings;
	onChange: (settings: Settings) => void;
	onBack: () => void;
	onQuit: () => void;
}

export function SettingsView({ settings, onChange, onBack, onQuit }: Props) {
	const terminal = settings.theme === 'terminal';
	const set = <K extends keyof Settings>(key: K, value: Settings[K]) => onChange({ ...settings, [key]: value });
	const label = (text: string) => (terminal ? text.toLowerCase().replace('°c', '°C') : text);

	return (
		<div className="settings">
			<div className="hdr">
				<IconButton label="Back" onClick={onBack}>
					{terminal ? '[<]' : '‹'}
				</IconButton>
				<span className="title">{terminal ? 'settings' : 'Settings'}</span>
			</div>

			<div className="group">
				<div className="srow">
					<span>{label('Theme')}</span>
					<div className="seg">
						{(['tonal', 'terminal'] as Theme[]).map((theme) => (
							<button key={theme} type="button" className={cn(settings.theme === theme && 'on')} onClick={() => set('theme', theme)}>
								{terminal ? theme : theme[0].toUpperCase() + theme.slice(1)}
							</button>
						))}
					</div>
				</div>
			</div>

			<div className="group">
				<div className="ghead">
					<span>{label('Colors')}</span>
					<span className="hint">{terminal ? 'amber / red' : 'amber · red from'}</span>
				</div>
				<ThresholdRow title={label('CPU temperature')} unit="°C" max={110} value={settings.temp} onChange={(temp) => set('temp', temp)} />
				<ThresholdRow title={label('CPU load')} unit="%" max={100} value={settings.load} onChange={(load) => set('load', load)} />
				<ThresholdRow title={label('RAM')} unit="%" max={100} value={settings.ram} onChange={(ram) => set('ram', ram)} />
			</div>

			<div className="group">
				<div className="srow">
					<span>{label('Notifications')}</span>
					<Toggle on={settings.notifications} onChange={(value) => set('notifications', value)} terminal={terminal} />
				</div>
				<div className={cn('checks', !settings.notifications && 'off')}>
					<Check label={label('CPU at 95 °C for 30 s')} on={settings.notifyTemp} onChange={(value) => set('notifyTemp', value)} terminal={terminal} />
					<Check label={label('RAM and swap nearly full')} on={settings.notifyMemory} onChange={(value) => set('notifyMemory', value)} terminal={terminal} />
					<Check label={label('Disk under 10% free')} on={settings.notifyDisk} onChange={(value) => set('notifyDisk', value)} terminal={terminal} />
				</div>
			</div>

			<div className="group">
				<div className="srow">
					<span>{label('Launch at login')}</span>
					<Toggle on={settings.launchAtLogin} onChange={(value) => set('launchAtLogin', value)} terminal={terminal} />
				</div>
			</div>

			<div className="foot">
				<span>system-tray-monitor {__APP_VERSION__}</span>
				<button type="button" className="link quit" onClick={onQuit}>
					{terminal ? '[quit]' : 'Quit'}
				</button>
			</div>
		</div>
	);
}

function ThresholdRow({ title, unit, max, value, onChange }: { title: string; unit: string; max: number; value: Threshold; onChange: (value: Threshold) => void }) {
	return (
		<div className="srow">
			<span>{title}</span>
			<span className="pair">
				<Stepper value={value.amber} min={1} max={value.red} unit={unit} tone="amber" onChange={(amber) => onChange({ ...value, amber })} />
				<Stepper value={value.red} min={value.amber} max={max} unit={unit} tone="red" onChange={(red) => onChange({ ...value, red })} />
			</span>
		</div>
	);
}

function Stepper({ value, min, max, unit, tone, onChange }: { value: number; min: number; max: number; unit: string; tone: 'amber' | 'red'; onChange: (value: number) => void }) {
	const step = (delta: number) => onChange(Math.min(max, Math.max(min, Math.round(value) + delta)));
	return (
		<span className={cn('stepper', tone)}>
			<button type="button" aria-label="Lower" onClick={() => step(-5)}>
				−
			</button>
			<b>
				{Math.round(value)}
				{unit === '%' ? '%' : '°'}
			</b>
			<button type="button" aria-label="Raise" onClick={() => step(5)}>
				+
			</button>
		</span>
	);
}

function Toggle({ on, onChange, terminal }: { on: boolean; onChange: (value: boolean) => void; terminal: boolean }) {
	if (terminal) {
		return (
			<button type="button" role="switch" aria-checked={on} className="tswitch" onClick={() => onChange(!on)}>
				{on ? '[on ]' : '[off]'}
			</button>
		);
	}
	return (
		<button type="button" role="switch" aria-checked={on} className={cn('switch', on && 'on')} onClick={() => onChange(!on)}>
			<span />
		</button>
	);
}

function Check({ label, on, onChange, terminal }: { label: string; on: boolean; onChange: (value: boolean) => void; terminal: boolean }) {
	return (
		<button type="button" className={cn('check', on && 'on')} onClick={() => onChange(!on)}>
			<span className="box">{terminal ? (on ? '[x]' : '[ ]') : on ? '✓' : ''}</span>
			<span>{label}</span>
		</button>
	);
}
