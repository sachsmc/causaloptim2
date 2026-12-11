// Print imports of a compiled wasm-bindgen binary.
import { readFile } from 'node:fs/promises';

if (!process.argv[2]) throw new Error('usage: node scripts/inspect_wasm_imports.mjs <module.wasm>');
const module = await WebAssembly.compile(await readFile(process.argv[2]));
console.log(WebAssembly.Module.imports(module).map(({ module, name }) => `${module}.${name}`).join('\n') || '(none)');
