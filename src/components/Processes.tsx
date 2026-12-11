import { useEffect, useState } from 'react';
import * as api from '../lib/api';
import { cn, size } from '../lib/format';
import type { ProcGroup, Sort, Theme } from '../lib/types';

const ROWS = 8;
/** After SIGTERM, how long to wait before offering SIGKILL. */
const GRACE_MS = 3000;

type Ending = { phase: 'ending' } | { phase: 'stuck'; pids: number[] };

interface Props {
	processes: ProcGroup[];
	theme: Theme;
	sort: Sort;
	onSort: (sort: Sort) => void;
}

export function Processes({ processes, theme, sort, onSort }: Props) {
	const terminal = theme === 'terminal';
	// Keyed by group name: rows are recreated every second.
	const [ending, setEnding] = useState<Record<string, Ending>>({});
	const rows = [...processes].sort((a, b) => (sort === 'cpu' ? b.cpu - a.cpu : b.mem - a.mem)).slice(0, ROWS);

	// Forget groups that are gone.
	useEffect(() => {
		setEnding((current) => {
			const names = new Set(processes.map((group) => group.name));
			const next = Object.fromEntries(Object.entries(current).filter(([name]) => names.has(name)));
			return Object.keys(next).length === Object.keys(current).length ? current : next;
		});
	}, [processes]);

	const end = async (group: ProcGroup) => {
		setEnding((current) => ({ ...current, [group.name]: { phase: 'ending' } }));
		await api.endProcesses(group.pids, false);
		setTimeout(async () => {
			const alive = await api.processesAlive(group.pids);
			setEnding((current) => {
				const next = { ...current };
				if (alive.length) next[group.name] = { phase: 'stuck', pids: alive };
				else delete next[group.name];
				return next;
			});
		}, GRACE_MS);
	};

	const forceQuit = async (name: string, pids: number[]) => {
		const alive = await api.endProcesses(pids, true);
		setEnding((current) => {
			const next = { ...current };
			if (alive.length) next[name] = { phase: 'stuck', pids: alive };
			else delete next[name];
			return next;
		});
	};

	const header = (key: Sort, label: string) => (
		<button type="button" className={cn('sort', sort === key && 'on')} onClick={() => onSort(key)}>
			{label}
			{sort === key ? (terminal ? '▾' : ' ▾') : ''}
		</button>
	);

	return (
		<div className="ptable">
			<div className="pr th">
				<span>{terminal ? 'name' : 'Process'}</span>
				{header('cpu', terminal ? 'cpu' : 'CPU')}
				{header('mem', terminal ? 'mem' : 'RAM')}
				<span />
			</div>
			{rows.length === 0 && <div className="pempty">{terminal ? 'reading…' : 'Reading processes…'}</div>}
			{rows.map((group) => {
				const state = ending[group.name];
				return (
					<div key={group.name} className={cn('pr', state && 'ending')}>
						<span className="pname" title={`${group.name} · pid ${group.pids.slice(0, 6).join(', ')}${group.pids.length > 6 ? '…' : ''}`}>
							{group.name}
							{group.detail && <small className="sub">{group.detail}</small>}
						</span>
						{state?.phase === 'stuck' ? (
							<button type="button" className="force" onClick={() => forceQuit(group.name, state.pids)}>
								{terminal ? '[force quit]' : 'Force quit'}
							</button>
						) : (
							<>
								<span>{state ? (terminal ? '…' : 'ending') : `${Math.round(group.cpu)}%`}</span>
								<span>{size(group.mem)}</span>
							</>
						)}
						{group.own && !state ? (
							<button type="button" className="k" title={`End ${group.name} (SIGTERM)`} aria-label={`End ${group.name}`} onClick={() => end(group)}>
								✕
							</button>
						) : (
							<span />
						)}
					</div>
				);
			})}
		</div>
	);
}
