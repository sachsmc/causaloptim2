# spikes/wasm-cdd: card F4

This is a throwaway prototype. It answers one question: can exact vertex enumeration (cddlib or lrslib with exact
arithmetic) run as WebAssembly, called from Rust, and still give rcdd's exact output? The conclusions are in
[`spec/decisions/wasm.md`](../../spec/decisions/wasm.md).

The crate is **not** a workspace member. It has its own `[workspace]` table, and the root `Cargo.toml` excludes
`spikes`. Its licence is GPL-2.0-or-later because it statically links cddlib and lrslib.

## Reproduce

```sh
spikes/wasm-cdd/run.sh          # about 10 min; writes results/{measurements.jsonl,table.md,env.txt}
REPS=5 SKIP_LRS=1 spikes/wasm-cdd/run.sh
ASSETS=1 spikes/wasm-cdd/run.sh # also regenerate assets/ from causaloptim + rcdd (needs R)
```

`run.sh` fetches pinned sources into `.cache/` (gitignored), checking sha256 for the tarballs and using a fixed git
commit for cddlib:

- GMP 6.3.0;
- lrslib 7.3a;
- cddlib at commit `a6fd62f`.

If they are missing, it also installs wasi-sdk 34 under `~/.local/opt` and wasm-bindgen-cli 0.2.130 under
`~/.local/bin`. Nothing is installed system-wide. On the native side it uses the system libgmp.

## Layout

| path | what |
|---|---|
| `assets/dump.R` | Builds the "IV ternary Z and X" model (`bench/r-baseline/bench2.R`) and writes the dual H-representation exactly as `causaloptim:::opt_effect` constructs it (`ivtern_{min,max}.ine`, 216 × 18). It also writes rcdd's `scdd()` output (`*.rcdd.ext`, plus a canonical `*.rcdd.txt`) and rcdd's timing |
| `build.rs` | Compiles cddlib or lrslib, plus the arithmetic chosen by the feature, with the `cc` crate. It ports cddlib's `SED_GMP` step that generates the `_f` (floating) copy |
| `csrc/shim_cdd.c` | A string-based C shim over cddlib, so the Rust code does not depend on the arithmetic |
| `csrc/mini/gmp.h` | Maps `gmp.h` onto mini-gmp + mini-mpq |
| `csrc/wasm-shims/` | `mkstemp` and an empty `setjmp.h` for lrslib on WASI |
| `src/lib.rs` | Rust FFI. For `wasm32-unknown-unknown` it also routes C `malloc`/`free` to Rust's allocator and stubs the wasi-libc syscalls, so the module has no imports. Also holds the wasm-bindgen export |
| `src/main.rs` | CLI `spike <in.ine> <out.ext> [reps]`. Prints the median and min time of the enumeration step as JSON |
| `scripts/compare.py` | Checks the output against rcdd. Vertices must match exactly as rational vectors, rays after normalisation, lines as a span. Also does a check modulo lineality |
| `scripts/run_wasi.mjs`, `run_bindgen.mjs`, `run_unknown.mjs` | Node 24 runners for the WASI command module, the wasm-bindgen package and the raw cdylib |
| `scripts/build_gmp_wasm.sh` | Builds full GMP for `wasm32-wasip1` with wasi-sdk |

Features (choose exactly one backend): `cdd-gmp`, `cdd-mini`, `lrs-gmp`, `lrs-mini`, plus `bindgen`.
