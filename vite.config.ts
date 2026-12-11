import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { readFileSync } from 'node:fs';

const { version } = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf8'));

// Tauri expects a fixed port in dev and serves the built files from dist/.
export default defineConfig({
	plugins: [react()],
	define: { __APP_VERSION__: JSON.stringify(version) },
	clearScreen: false,
	server: { port: 1420, strictPort: true },
	build: { target: 'es2022', outDir: 'dist', emptyOutDir: true },
});
