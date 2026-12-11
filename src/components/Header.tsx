import { cn } from '../lib/format';
import type { Tab, Theme } from '../lib/types';

interface Props {
	theme: Theme;
	tab: Tab;
	onTab: (tab: Tab) => void;
	onToggleTheme: () => void;
	onRefresh: () => void;
	onSettings: () => void;
}

const TABS: Tab[] = ['overview', 'processes'];

export function Header({ theme, tab, onTab, onToggleTheme, onRefresh, onSettings }: Props) {
	const terminal = theme === 'terminal';
	return (
		<div className="hdr">
			<div className="tabs" role="tablist">
				{TABS.map((name) => (
					<button key={name} type="button" role="tab" aria-selected={tab === name} className={cn(tab === name && 'on')} onClick={() => onTab(name)}>
						{terminal ? (tab === name ? `[${name}]` : name) : name[0].toUpperCase() + name.slice(1)}
					</button>
				))}
			</div>
			<div className="icons">
				<IconButton label={terminal ? 'Switch to the tonal theme' : 'Switch to the terminal theme'} onClick={onToggleTheme}>
					{terminal ? '[t]' : <span className="mono">&gt;_</span>}
				</IconButton>
				<IconButton label="Refresh" onClick={onRefresh}>
					{terminal ? '[r]' : <RefreshIcon />}
				</IconButton>
				<IconButton label="Settings" onClick={onSettings}>
					{terminal ? '[s]' : <GearIcon />}
				</IconButton>
			</div>
		</div>
	);
}

export function IconButton({ label, onClick, children }: { label: string; onClick: () => void; children: React.ReactNode }) {
	return (
		<button type="button" className="icon" title={label} aria-label={label} onClick={onClick}>
			{children}
		</button>
	);
}

function RefreshIcon() {
	return (
		<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
			<path d="M21 12a9 9 0 1 1-2.64-6.36" />
			<path d="M21 3v6h-6" />
		</svg>
	);
}

function GearIcon() {
	return (
		<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
			<circle cx="12" cy="12" r="3" />
			<path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1Z" />
		</svg>
	);
}
