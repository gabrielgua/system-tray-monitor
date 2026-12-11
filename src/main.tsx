import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { inTauri } from './lib/api';
import './styles.css';

// In a plain browser, show the popover on a wallpaper-like backdrop for previewing.
if (!inTauri) document.body.classList.add('browser-preview');

createRoot(document.getElementById('root')!).render(
	<StrictMode>
		<App />
	</StrictMode>,
);
