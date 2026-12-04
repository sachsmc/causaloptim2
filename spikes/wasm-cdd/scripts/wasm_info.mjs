// Probe: print the memory section limits and imports of a wasm module.
import { readFile } from "node:fs/promises";
const buf = new Uint8Array(await readFile(process.argv[2]));
let p = 8;
const leb = () => { let r = 0, s = 0, b; do { b = buf[p++]; r |= (b & 0x7f) << s; s += 7; } while (b & 0x80); return r >>> 0; };
while (p < buf.length) {
  const id = buf[p++]; const len = leb(); const end = p + len;
  if (id === 5) { const n = leb(); for (let i = 0; i < n; i++) { const f = leb(); const min = leb(); const max = (f & 1) ? leb() : null; console.log("memory flags", f, "min pages", min, "max pages", max); } }
  p = end;
}
const m = await WebAssembly.compile(buf);
console.log(WebAssembly.Module.imports(m).map(i => i.module + "." + i.name).join("\n"));
