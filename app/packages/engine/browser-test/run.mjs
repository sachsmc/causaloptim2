// End-to-end test: real package + built wasm in Chromium, under Vite dev and production.
// Run from repo root after building the WASM, native CLI and engine package:
// PATH=/home/micsac/.nvm/versions/node/v24.13.0/bin:$PATH node app/packages/engine/browser-test/run.mjs
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtemp, rm } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from '@playwright/test';
import { build, createServer, preview } from 'vite';

const fixture = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(fixture, '../../../..');
const cli = path.join(root, 'target/release/causaloptim2');
const corpus = path.join(root, 'corpus/cases/iv_ate.cobound');
const native = spawnSync(cli, ['solve', corpus, '--format', 'json', '--include-model'], {
  encoding: 'utf8',
});
assert.equal(native.status, 0, `native CLI failed: ${native.stderr || native.error}`);
const expected = JSON.parse(native.stdout);
const outDir = await mkdtemp(path.join(process.env.TMPDIR || os.tmpdir(), 'engine-browser-'));
const config = {
  configFile: false,
  root: fixture,
  base: '/engine-integration/',
  logLevel: 'warn',
  server: { host: '127.0.0.1', port: 0, fs: { allow: [root] } },
  preview: { host: '127.0.0.1', port: 0 },
  build: { outDir, emptyOutDir: true },
};
let browser;
async function check(name, url) {
  const page = await browser.newPage();
  const errors = [];
  const wasmResponses = [];
  let workers = 0;
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text());
  });
  page.on('worker', () => workers++);
  page.on('response', (response) => {
    if (new URL(response.url()).pathname.endsWith('.wasm'))
      wasmResponses.push({ url: response.url(), status: response.status() });
  });
  try {
    await page.goto(url);
    await page
      .locator('#result[data-status="done"], #result[data-status="error"]')
      .waitFor({ timeout: 120_000 });
    const status = await page.locator('#result').getAttribute('data-status');
    const text = await page.locator('#result').textContent();
    assert.equal(status, 'done', `${name}: ${text}\nconsole: ${errors.join('\n')}`);
    const result = JSON.parse(text);
    assert.deepStrictEqual(
      result.solve,
      expected,
      `${name}: browser bounds differ from native CLI`,
    );
    assert.deepStrictEqual(
      JSON.parse(result.exported.text),
      expected,
      `${name}: exported bounds differ from native CLI`,
    );
    assert.ok(
      wasmResponses.length >= 2 && wasmResponses.every((r) => r.status === 200),
      `${name}: expected successful wasm fetch on both workers: ${JSON.stringify(wasmResponses)}`,
    );
    assert.ok(workers >= 2, `${name}: expected two real workers, got ${workers}`);
    assert.deepStrictEqual(errors, [], `${name}: browser errors`);
    console.log(
      `${name}: iv_ate full JSON equals native CLI; JSON export matches; ${result.cancelled.name}; collateral ${result.other.name}; worker generations ${result.generationBefore} -> ${result.generationAfter}; ${workers} Chromium workers, ${wasmResponses.length} successful wasm fetches`,
    );
  } finally {
    await page.close();
  }
}
try {
  browser = await chromium.launch({
    headless: true,
    ...(process.env.CHROMIUM_PATH ? { executablePath: process.env.CHROMIUM_PATH } : {}),
  });
  console.log(`Chromium ${browser.version()} (headless)`);
  const dev = await createServer(config);
  try {
    await dev.listen();
    await check('Vite dev', dev.resolvedUrls.local[0]);
  } finally {
    await dev.close();
  }
  await build(config);
  const server = await preview(config);
  try {
    await check('Vite production', server.resolvedUrls.local[0]);
  } finally {
    await new Promise((resolve, reject) =>
      server.httpServer.close((error) => (error ? reject(error) : resolve())),
    );
  }
} finally {
  if (browser) await browser.close();
  await rm(outDir, { recursive: true, force: true });
}
