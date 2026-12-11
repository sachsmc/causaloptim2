// Ambient declarations for modules that are generated / provided by the
// host app and may not exist at typecheck time in this package.
//
// `../pkg/co_wasm.js` is covered by pkg/co_wasm.d.ts (placeholder until
// wasm-bindgen generates the real one).

declare module '@tauri-apps/api/core' {
  export function invoke<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T>;
}
