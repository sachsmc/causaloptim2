// Run a wasm32-wasip1 command module under Node's built-in WASI.
// usage: node run_wasi.mjs <module.wasm> <args...>
// Paths in args are host paths under the spike dir; the spike dir is preopened as
// "/spike" and /tmp as "/tmp" (lrs writes overflow-restart files there), and every arg
// starting with the spike dir is rewritten. Prints compile time to stderr.
import { readFile } from "node:fs/promises";
import { WASI } from "node:wasi";
import { argv, exit } from "node:process";
import path from "node:path";
import os from "node:os";

const [wasmPath, ...rest] = argv.slice(2);
const spikeDir = path.resolve(path.dirname(new URL(import.meta.url).pathname), "..");
const mapArg = (a) => {
  if (!a.includes("/")) return a; // plain values (e.g. rep counts) pass through
  const abs = path.resolve(a);
  return abs.startsWith(spikeDir) ? "/spike" + abs.slice(spikeDir.length) : a;
};
const wasi = new WASI({
  version: "preview1",
  args: [path.basename(wasmPath), ...rest.map(mapArg)],
  env: {},
  preopens: { "/spike": spikeDir, "/tmp": os.tmpdir() },
  returnOnExit: true,
});
const t0 = performance.now();
const mod = await WebAssembly.compile(await readFile(wasmPath));
const t1 = performance.now();
const inst = await WebAssembly.instantiate(mod, wasi.getImportObject());
process.stderr.write(`compile_ms=${(t1 - t0).toFixed(1)}\n`);
const code = wasi.start(inst);
if (process.env.SPIKE_MEMDEBUG) process.stderr.write(`memory_bytes=${inst.exports.memory.buffer.byteLength}\n`);
exit(code ?? 0);
