// Load the wasm-bindgen (--target nodejs) package and enumerate an .ine file through it.
// usage: node run_bindgen.mjs <pkg-dir> <input.ine> <output.ext> [reps]
import { createRequire } from "node:module";
import { readFile, writeFile } from "node:fs/promises";
import path from "node:path";

const [pkg, input, output, repsArg] = process.argv.slice(2);
const reps = Number(repsArg ?? 3);
const require = createRequire(import.meta.url);
const t0 = performance.now();
const m = require(path.resolve(pkg, "wasm_cdd_spike.js"));
const loadMs = performance.now() - t0;
const text = await readFile(input, "utf8");
const times = [];
let out;
for (let r = 0; r < reps; r++) {
  const t = performance.now();
  out = m.enumerate_ine(text);
  times.push((performance.now() - t) / 1000);
}
await writeFile(output, out);
times.sort((a, b) => a - b);
console.log(JSON.stringify({
  backend: "wasm-bindgen (nodejs target)", input, reps, load_ms: +loadMs.toFixed(1),
  median_s: +times[Math.floor(reps / 2)].toFixed(6), min_s: +times[0].toFixed(6),
}));
