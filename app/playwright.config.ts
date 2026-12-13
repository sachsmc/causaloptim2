import { defineConfig, devices } from '@playwright/test';

const PORT = 4173;

// Smoke and flow tests run against the production web build (`vite build` + `vite preview`),
// i.e. the same bundle the WASM web app ships.
export default defineConfig({
  testDir: './e2e',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['github'], ['html', { open: 'never' }]] : 'list',
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    trace: 'retain-on-failure',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
  webServer: {
    // In CI the WASM pkg is downloaded from wasm.yml, so skip build:wasm (build:web).
    command: process.env.CI ? 'pnpm build:web && pnpm preview' : 'pnpm build && pnpm preview',
    url: `http://127.0.0.1:${PORT}`,
    reuseExistingServer: !process.env.CI,
    timeout: 180_000,
  },
});
