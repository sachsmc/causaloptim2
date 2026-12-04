// Run the wasm32-unknown-unknown cdylib (the module kind wasm-bindgen produces for the
// browser) in Node: no WASI runtime. The module's remaining wasi_snapshot_preview1
// imports (pulled in by wasi-libc, which gives cddlib/GMP their libc) are stubbed here.
// usage: node run_unknown.mjs <module.wasm> <input.ine> <output.ext> [reps]
import { readFile, writeFile } from "node:fs/promises";
import { argv } from "node:process";

const [wasmPath, input, output, repsArg] = argv.slice(2);
const reps = Number(repsArg ?? 3);
const mod = await WebAssembly.compile(await readFile(wasmPath));
const wasiImports = WebAssembly.Module.imports(mod).filter((i) => i.module !== "env");
let memory;
const stub = {
  fd_write: (fd, iovs, n, nwritten) => { // forward stdout/stderr text, count bytes
    const v = new DataView(memory.buffer); let total = 0, s = "";
    for (let k = 0; k < n; k++) {
      const p = v.getUint32(iovs + 8 * k, true), l = v.getUint32(iovs + 8 * k + 4, true);
      s += new TextDecoder().decode(new Uint8Array(memory.buffer, p, l)); total += l;
    }
    if (s) process.stderr.write(s);
    v.setUint32(nwritten, total, true); return 0;
  },
  proc_exit: (c) => { throw new Error(`proc_exit(${c})`); },
  clock_time_get: (id, prec, out) => {
    new DataView(memory.buffer).setBigUint64(out, BigInt(Math.round(performance.now() * 1e6)), true); return 0;
  },
};
const imports = {};
for (const i of wasiImports) {
  imports[i.module] ??= {};
  imports[i.module][i.name] = stub[i.name] ?? (() => 52); // ENOSYS for anything else
}
const inst = await WebAssembly.instantiate(mod, imports);
memory = inst.exports.memory;
const text = new TextEncoder().encode(await readFile(input, "utf8"));
const times = [];
let out;
for (let r = 0; r < reps; r++) {
  const p = inst.exports.spike_alloc(text.length);
  new Uint8Array(memory.buffer, p, text.length).set(text);
  const t0 = performance.now();
  const n = inst.exports.spike_enumerate(p, text.length);
  times.push((performance.now() - t0) / 1000);
  if (n < 0) throw new Error("spike_enumerate failed");
  out = new TextDecoder().decode(new Uint8Array(memory.buffer, inst.exports.spike_out_ptr(), n));
}
await writeFile(output, out);
times.sort((a, b) => a - b);
console.log(JSON.stringify({
  backend: "wasm32-unknown-unknown cdylib", input, reps,
  median_s: +times[Math.floor(reps / 2)].toFixed(6), min_s: +times[0].toFixed(6),
  wasi_imports: wasiImports.map((i) => i.name),
}));
