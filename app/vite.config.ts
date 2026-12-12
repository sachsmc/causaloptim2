import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

const repoRoot = fileURLToPath(new URL('..', import.meta.url));

// One UI for the web build and the Tauri shell (decision D1). The mock engine and the
// project-file schema are read from ../spec, so the dev server may serve files above app/.
//
// `base` comes from VITE_BASE (default `/`): GitHub Pages serves the project
// under `/<repo>/`, so the Pages build sets `VITE_BASE=/causaloptim2/`
// (see .github/workflows/release.yml). The desktop shell and the dev server
// keep the default. Share links live in the URL hash, so they decode
// regardless of `base`.
export default defineConfig({
  plugins: [react()],
  base: process.env.VITE_BASE ?? '/',
  clearScreen: false,
  server: { port: 5173, strictPort: true, fs: { allow: [repoRoot] } },
  worker: { format: 'es' },
  build: { target: 'es2022', sourcemap: true, chunkSizeWarningLimit: 1600 },
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
    css: false,
  },
});
