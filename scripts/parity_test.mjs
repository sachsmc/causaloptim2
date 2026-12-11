// Node 24: compare the complete WASM solve result with native CLI JSON.
// Run after `scripts/build_wasm.sh` and `cargo build --release -p co-cli`.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { readFileSync, mkdtempSync, writeFileSync, rmSync } from 'node:fs';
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
  const native = spawnSync(cli, ['solve', file, '--format', 'json', '--include-model'], { encoding: 'utf8' });
  assert.equal(native.status, 0, `${id}: CLI ${native.stderr}`);
  assert.deepStrictEqual(result.result, JSON.parse(native.stdout), `${id}: WASM differs from CLI`);
  console.log(`${id}: full JSON identical`);
}
console.log(`${cases.length}/${cases.length} full JSON comparisons passed`);

// Self-contained results: real certificate generation, verification and privacy.
const tmp = mkdtempSync('target/b2-parity-');
try {
  for (const id of ['confounded_xy', 'iv_ate']) {
    const file = `corpus/cases/${id}.cobound`;
    const model = JSON.parse(readFileSync(file, 'utf8'));
    const native = spawnSync(cli, ['solve', file, '--format', 'json', '--certificates'], { encoding: 'utf8' });
    assert.equal(native.status, 0, native.stderr);
    const nativeResult = JSON.parse(native.stdout);
    const wasmResult = JSON.parse(wasm.solve(JSON.stringify({api_version:'1', model, options:{certificates:true}})));
    assert.equal(wasmResult.ok, true, JSON.stringify(wasmResult.diagnostics));
    assert.deepStrictEqual(wasmResult.result, nativeResult, `${id}: certified WASM/CLI differ`);
    const fileResult = path.join(tmp, `${id}.json`);
    writeFileSync(fileResult, JSON.stringify(nativeResult));
    const verify = spawnSync(cli, ['verify', fileResult, '--format', 'json'], {encoding:'utf8'});
    assert.equal(verify.status, 0, verify.stderr);
    assert.equal(JSON.parse(verify.stdout).ok, true);
    const generated = JSON.parse(wasm.certificates(JSON.stringify({api_version:'1', bounds:nativeResult})));
    assert.equal(generated.ok, true, JSON.stringify(generated.diagnostics));
    const at = generated.result.sharpness[0].at;
    const point = JSON.parse(wasm.certificates(JSON.stringify({api_version:'1', bounds:nativeResult, at})));
    assert.equal(point.ok, true, JSON.stringify(point.diagnostics));
    assert.ok(point.result.sharpness.every(w => w.origin === 'data'));
    const withPoint = structuredClone(nativeResult);
    withPoint.certificates.sharpness.push(...point.result.sharpness);
    const unknown = structuredClone(point.result.sharpness[0]);
    delete unknown.origin;
    withPoint.certificates.sharpness.push(unknown);
    const stripped = JSON.parse(wasm._export(JSON.stringify({api_version:'1', bounds:withPoint, format:'json', options:{strip_data_certificates:true}})));
    assert.equal(stripped.ok, true, JSON.stringify(stripped.diagnostics));
    assert.ok(JSON.parse(stripped.result.text).certificates.sharpness.every(w => w.origin === 'attained'));
    const tampered = structuredClone(nativeResult);
    tampered.model.variables[0].levels += 1;
    for (const method of ['certificates', '_export']) {
      const req = method === '_export' ? {api_version:'1', bounds:tampered, format:'json'} : {api_version:'1', bounds:tampered};
      assert.equal(JSON.parse(wasm[method](JSON.stringify(req))).ok, false, `${method} accepted tampered model`);
    }
    console.log(`${id}: embedded certified parity, verify, certify_at, stripping and tamper checks passed`);
  }
} finally { rmSync(tmp, {recursive:true, force:true}); }

// Exercise option wiring in the actual Node/WASM binary, with matching CLI flags.
for (const [options, flags] of [
  [{ prune: false }, ['--no-prune']],
  [{ hyperarc: true }, ['--hyperarc']],
  [{ backend: 'cddlib', prune: true }, ['--backend', 'cdd', '--prune']],
]) {
  const file = 'corpus/cases/iv_ate.cobound';
  const model = JSON.parse(readFileSync(file, 'utf8'));
  const actual = JSON.parse(wasm.solve(JSON.stringify({ api_version: '1', model, options })));
  const native = spawnSync(cli, ['solve', file, '--format', 'json', '--include-model', ...flags], { encoding: 'utf8' });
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
