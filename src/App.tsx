import { AnimatePresence, motion } from 'motion/react';
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Header } from './components/Header';
import { Overview } from './components/Overview';
import { Processes } from './components/Processes';
import { SettingsView } from './components/Settings';
import * as api from './lib/api';
import { mockSettings } from './lib/mock';
import { ago, cn } from './lib/format';
import type { Settings, Snapshot, View } from './lib/types';

/** Window width: the 336px card plus 14px each side for its shadow (popover.rs WIDTH). */
const WINDOW_WIDTH = 364;
const SIDE_MARGIN = 14;

export function App() {
	const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
	const [settings, setSettings] = useState<Settings>(mockSettings);
	// ?view=settings opens Settings in the browser preview.
	const [view, setView] = useState<View>(api.inTauri ? 'main' : ((new URLSearchParams(location.search).get('view') as View) ?? 'main'));
	// Bumped each time the popover opens, so the entrance animation replays.
	const [openCount, setOpenCount] = useState(0);
	const [originX, setOriginX] = useState(WINDOW_WIDTH - 48);
	const [closing, setClosing] = useState(false);
	const rootRef = useRef<HTMLDivElement>(null);

	useEffect(() => {
		api.getSnapshot().then(setSnapshot);
		api.getSettings().then(setSettings);
		const unlisteners = [
			api.onSnapshot(setSnapshot),
			api.onShown(({ view: nextView, originX: nextOrigin }) => {
				setView(nextView);
				setOriginX(nextOrigin);
				setClosing(false);
				api.getSettings().then(setSettings);
				api.getSnapshot().then(setSnapshot);
				// requestAnimationFrame doesn't run while the window is hidden, so this
				// starts the opening animation on the first frame actually on screen.
				requestAnimationFrame(() => setOpenCount((count) => count + 1));
			}),
			api.onHiding(() => setClosing(true)),
		];
		const onKey = (event: KeyboardEvent) => {
			if (event.key === 'Escape') api.hidePopover();
		};
		window.addEventListener('keydown', onKey);
		return () => {
			window.removeEventListener('keydown', onKey);
			unlisteners.forEach((promise) => promise.then((unlisten) => unlisten()));
		};
	}, []);

	// Keep the native window exactly as tall as the popover.
	useLayoutEffect(() => {
		const element = rootRef.current;
		if (!element) return;
		const observer = new ResizeObserver(() => api.setPopoverHeight(Math.ceil(element.getBoundingClientRect().height)));
		observer.observe(element);
		return () => observer.disconnect();
	}, []);

	const change = useCallback((next: Settings) => {
		setSettings(next);
		api.saveSettings(next).then(setSettings);
	}, []);

	const theme = settings.theme;
	const terminal = theme === 'terminal';

	return (
		// The shadow must stay inside the window's transparent margin: 14px to
		// the sides, up to 26px down (padding: 8px top, 28px bottom).
		<div ref={rootRef} className="root" style={{ width: WINDOW_WIDTH }}>
			{/* Same opening and closing as claude-usage-tray: grows out of the button. */}
			<motion.div
				key={openCount}
				className={cn('card', terminal ? 's-term' : 's-flat')}
				style={{ transformOrigin: `${originX - SIDE_MARGIN}px 0px` }}
				initial={{ opacity: 0, scale: 0.86, y: -18 }}
				animate={closing ? { opacity: 0, scale: 0.96, y: -6 } : { opacity: 1, scale: 1, y: 0 }}
				transition={
					closing
						? { duration: 0.1, ease: 'easeIn' }
						: {
								type: 'spring',
								stiffness: 380,
								damping: 30,
								mass: 0.8,
								opacity: { duration: 0.15 },
							}
				}
			>
				<AnimatePresence mode="wait" initial={false}>
					<motion.div
						key={view}
						initial={{ opacity: 0, x: view === 'settings' ? 16 : -16 }}
						animate={{ opacity: 1, x: 0 }}
						exit={{ opacity: 0, x: view === 'settings' ? -16 : 16 }}
						transition={{ duration: 0.18 }}
					>
						{view === 'settings' ? (
							<SettingsView settings={settings} onChange={change} onBack={() => setView('main')} onQuit={api.quitApp} />
						) : (
							<>
								<Header
									theme={theme}
									tab={settings.tab}
									onTab={(tab) => change({ ...settings, tab })}
									onToggleTheme={() =>
										change({
											...settings,
											theme: terminal ? 'tonal' : 'terminal',
										})
									}
									onRefresh={api.refreshNow}
									onSettings={() => setView('settings')}
								/>
								{!snapshot ? (
									<div className="loading">{terminal ? 'reading sensors…' : 'Reading sensors…'}</div>
								) : settings.tab === 'processes' ? (
									<Processes processes={snapshot.processes} theme={theme} sort={settings.sort} onSort={(sort) => change({ ...settings, sort })} />
								) : (
									<Overview snapshot={snapshot} settings={settings} theme={theme} />
								)}
								<div className="foot">
									<span>
										{snapshot
											? terminal
												? `upd ${ago(snapshot.updatedAt).replace(' ago', '')} · every 1s`
												: `Updated ${ago(snapshot.updatedAt)}`
											: ''}
									</span>
									<button type="button" className="link" onClick={api.openSystemMonitor}>
										{terminal ? 'system-monitor ↗' : 'Open System Monitor ↗'}
									</button>
								</div>
							</>
						)}
					</motion.div>
				</AnimatePresence>
			</motion.div>
		</div>
	);
}
