// Node 24: compare the complete WASM solve result with native CLI JSON.
// Run after `scripts/build_wasm.sh` and `cargo build --release -p co-cli`.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import path from 'node:path';

const require = createRequire(import.meta.url);
const pkg = process.argv[2] ?? 'target/wasm-bindgen/co-wasm';
const cli = process.argv[3] ?? 'target/release/causaloptim2';
const wasm = require(path.resolve(pkg, 'co_wasm.js'));
const cases = ['unconfounded_xy', 'confounded_xy', 'iv_ate', 'med_total', 'two_ivs'];
assert.match(process.versions.node, /^24\./, 'requires Node 24');
for (const id of cases) {
  const file = `corpus/cases/${id}.cobound`;
  const model = JSON.parse(readFileSync(file, 'utf8'));
  const result = JSON.parse(wasm.solve(JSON.stringify({ api_version: '1', model })));
  assert.equal(result.ok, true, `${id}: ${JSON.stringify(result.diagnostics)}`);
  const native = spawnSync(cli, ['solve', file, '--format', 'json'], { encoding: 'utf8' });
  assert.equal(native.status, 0, `${id}: CLI ${native.stderr}`);
  assert.deepStrictEqual(result.result, JSON.parse(native.stdout), `${id}: WASM differs from CLI`);
  console.log(`${id}: full JSON identical`);
}
console.log(`${cases.length}/${cases.length} full JSON comparisons passed`);

// Exercise option wiring in the actual Node/WASM binary, with matching CLI flags.
for (const [options, flags] of [
  [{ prune: false }, ['--no-prune']],
  [{ hyperarc: true }, ['--hyperarc']],
  [{ backend: 'cddlib', prune: true }, ['--backend', 'cdd', '--prune']],
]) {
  const file = 'corpus/cases/iv_ate.cobound';
  const model = JSON.parse(readFileSync(file, 'utf8'));
  const actual = JSON.parse(wasm.solve(JSON.stringify({ api_version: '1', model, options })));
  const native = spawnSync(cli, ['solve', file, '--format', 'json', ...flags], { encoding: 'utf8' });
  assert.equal(actual.ok, true, JSON.stringify(actual.diagnostics));
  assert.equal(native.status, 0, native.stderr);
  assert.deepStrictEqual(actual.result, JSON.parse(native.stdout));
  console.log(`iv_ate ${JSON.stringify(options)}: full JSON identical`);
}

const covModel = JSON.parse(readFileSync('crates/co-cov/tests/data/jonzon_base.cobound', 'utf8'));
const cov = JSON.parse(wasm.covariates(JSON.stringify({ api_version: '1', model: covModel, covariate: 'W', levels: 2 })));
assert.equal(cov.ok, true, JSON.stringify(cov.diagnostics));
assert.equal(cov.result.role, 'ancillary');
assert.equal(cov.result.co.status, 'not_applicable');
console.log('covariates: ancillary WASM call succeeded');
