# Decision memo: exact vertex enumeration in WebAssembly (card F4)

**Status:** recommendation, ready for review.
**Date:** 2026-12-04.
**Evidence:** `spikes/wasm-cdd/` (run `spikes/wasm-cdd/run.sh`). Raw numbers are in
`spikes/wasm-cdd/results/measurements.jsonl` and the toolchain versions in `results/env.txt`.
**Feeds:** E3 (co-poly), B2 (co-wasm), B3 (R package), B5 (Python package). It retires the "GMP/cddlib/lrslib in WASM"
row of the proposal's §9 risk table.

## Decision

1. **Library: cddlib with exact rationals (`GMPRATIONAL`) and full GMP, on every target, including wasm32.**
   - lrslib is not used in P1.
   - mini-gmp is kept only as a correctness-preserving fallback feature.
2. **WASM toolchain: wasi-sdk (clang) plus Rust's `wasm32-unknown-unknown` target plus wasm-bindgen.**
   - We do not use Emscripten.
   - The C code is compiled with the `cc` crate from co-poly's `build.rs`.
   - GMP for wasm is built once per CI cache key with `scripts/build_gmp_wasm.sh` (generic C, no assembly).
3. **Measured result.** On the hardest baseline H-representation, this build reproduces rcdd's output exactly: the same
   165 vertices, 108 rays and 3 lines, with identical lineality basis and vertex representatives. That holds natively
   and in wasm.
   - Native timing matches rcdd.
   - In wasm the enumeration is 1.25× slower than native.
   - The wasm module is 340 KiB, or 133 KiB gzipped.

## Test input

The case is "IV ternary Z and X" from `bench/r-baseline/bench2.R`: |q| = 216, |p| = 18, with 165 bound terms per side.
`spikes/wasm-cdd/assets/dump.R` builds the model with causaloptim 1.1.0. It then writes both dual H-representations
(`ivtern_min.ine`, `ivtern_max.ine`; each 216 inequalities in R^18), exactly as `causaloptim:::opt_effect` constructs
them. Alongside them it writes rcdd 1.6-1's `scdd()` output (`*.rcdd.ext`) and rcdd's timing.

Each dual polyhedron has 165 vertices, 108 extreme rays and a 3-dimensional lineality space.

**Correctness check.** `scripts/compare.py` uses Python's `fractions`:

- vertices must be equal as exact rational vectors;
- rays must be equal after scaling so the first nonzero entry has |x| = 1;
- lines must span the same space (compared via the RREF basis).

A second, weaker check compares the generators modulo the lineality space. Every cddlib build passed the strict check.

## Measurements

Platform: AMD Ryzen 7 4800H, Ubuntu 22.04, Rust 1.90.0, wasi-sdk 34 (clang 23.1), Node v24.13.0, wasm-bindgen 0.2.130.

Timing method:

- Times cover the enumeration call only, from loading the rational matrix to having the generator matrix back as
  strings. They exclude process start-up and wasm compilation, which takes under 20 ms.
- cddlib numbers are the median of 3 runs; lrslib numbers are a single run (about 15–25 s each).
- The wasip1 sizes are a whole command module, including Rust's std and formatting. The wasm-bindgen sizes are the
  library module a web app would ship. Neither was run through `wasm-opt`.

| option | build | min-case s | max-case s | wasm size (gzip) | vertices / rays / lines | = rcdd exactly |
|---|---|---:|---:|---:|---|---|
| rcdd 1.6 (R, cddlib + GMP) | native x86_64 | 0.987 | 0.508 | | 165 / 108 / 3 | reference |
| **cddlib + full GMP** | native x86_64 (system GMP 6.2.1) | **0.935** | **0.512** | | 165 / 108 / 3 | **yes** |
| **cddlib + full GMP** | wasm32-wasip1, Node 24 WASI (GMP 6.3.0) | 1.170 | 0.638 | 440 KiB (161 KiB) | 165 / 108 / 3 | **yes** |
| **cddlib + full GMP** | **wasm32-unknown-unknown + wasm-bindgen, Node 24** | **1.165** | **0.633** | **340 KiB (133 KiB)** | 165 / 108 / 3 | **yes** |
| cddlib + mini-gmp 6.3.0 | native x86_64 | 7.706 | 3.978 | | 165 / 108 / 3 | yes |
| cddlib + mini-gmp 6.3.0 | wasm32-wasip1, Node 24 WASI | 9.448 | 5.047 | 277 KiB (102 KiB) | 165 / 108 / 3 | yes |
| cddlib + mini-gmp 6.3.0 | wasm32-unknown-unknown + wasm-bindgen, Node 24 | 14.517 | 7.522 | 183 KiB (72 KiB) | 165 / 108 / 3 | yes |
| lrslib 7.3a hybrid (64/128-bit → GMP) | native x86_64 | 15.938 | 16.611 | | 165 / 108 / 3 | yes¹ |
| lrslib 7.3a hybrid (64/128-bit → GMP) | wasm32-wasip1, Node 24 WASI | 19.039 | 24.341 | 651 KiB (243 KiB) | 165 / 108 / 3 | yes¹ |
| lrslib 7.3a hybrid (64/128-bit → mini-gmp) | native x86_64 | 15.188 | 15.781 | | 165 / 108 / 3 | yes¹ |
| lrslib 7.3a hybrid (64/128-bit → mini-gmp) | wasm32-wasip1, Node 24 WASI | 22.343 | 20.321 | 509 KiB (189 KiB) | 165 / 108 / 3 | yes¹ |

¹ lrs emitted 2,460 ray rows, of which 2,352 were duplicates ("Duplicate rays may be present"). After de-duplication
its output equals rcdd's exactly. lrs never left 64-bit arithmetic on this input, so the GMP and mini-gmp lrs builds
differ only by noise.

### What the numbers say

- **Full GMP in wasm is cheap.** Even GMP's portable C code (no assembly) runs only 1.25× slower than native GMP with
  x86-64 assembly. The wasm-bindgen path and the WASI path perform the same.
- **mini-gmp is about 8× slower than GMP natively, and 8–13× slower in wasm.** It fails the proposal's
  "vertex enumeration no slower than rcdd" gate by a wide margin. On the wasm-bindgen path it also suffers from
  allocator overhead: it allocates far more often than GMP, and every allocation goes through Rust's allocator (see
  build notes).
  - We could not profile it here (`perf_event_paranoid`).
  - Its only advantage is a 0.2 MB smaller module and zero build complexity.
- **lrslib is 17–32× slower than cddlib natively here, and 16–38× slower in wasm.** It visits about 650,000 bases for 165 vertices, the degenerate 0/1
  case that §3.4 of the proposal anticipated. It is also awkward to use as a library in wasm:
  - its API is file-based, and overflow restarts go through `mkstemp` temp files;
  - it needs `setjmp.h`, `getrusage` and signal handling patched out.

  It remains a candidate for P2 to benchmark natively on large-output problems, not for P1 or the web.
- **Exactness holds everywhere.** rcdd also uses cddlib's double description with lexmin row order, so every cddlib
  build reproduces rcdd bit for bit. That includes the lineality basis and the vertex representatives, not just the set
  modulo lineality. This matters for E3's acceptance test ("vertex sets identical to rcdd `scdd`"). It also means bound
  expressions are evaluated on the same vertex coordinates as in 1.x.

## Pure-Rust exact options (survey)

None of these was measured on vertex enumeration. No pure-Rust double-description or reverse-search crate exists under
a licence compatible with D2, so nothing pure-Rust could replace cddlib in this spike.

| crate (version) | licence | pure Rust / wasm32-unknown-unknown | verdict |
|---|---|---|---|
| `num-rational` 0.4.2 + `num-bigint` | MIT OR Apache-2.0 | yes / yes | **Use for exact rationals in the MIT crates** (co-lp exact simplex, co-cert, co-bounds AST): small numbers, permissive, builds everywhere |
| `dashu-ratio` 0.6.1 (`dashu` 0.6.2) | MIT OR Apache-2.0 | yes / yes | Faster alternative to num for big operands. Only switch if profiling of co-lp demands it |
| `ibig` 0.3.6 | MIT OR Apache-2.0 | yes / yes | Superseded by dashu. Skip |
| `malachite-q` 0.15.0 | LGPL-3.0-only | yes / yes | **Do not use in the MIT core.** The proposal named it, but LGPL-3.0-only static linking in MIT crates and wasm bundles brings relinking obligations. Replace with num-rational |
| `rug` 1.30 / `gmp-mpfr-sys` 1.7.1 | LGPL-3.0+ | no (GMP via autotools) | Fails to build for wasm32-unknown-unknown (reported upstream). Its Windows build needs MSYS2/MinGW. Not needed: co-poly links GMP directly |
| `howzat` 0.4.0 | AGPL-3.0-only | yes (DD and LRS, with a dashu or rug backend) | **Excluded by licence.** It would make the app AGPL and cannot enter the MIT core. It is the only pure-Rust DD found; it was not benchmarked |
| `cddlib-sys` 0.3.7 / `cddlib-rs` | GPL-2.0-or-later / AGPL-3.0-only | no (vendors cddlib 0.94n; GMP via gmp-mpfr-sys) | Not used. The `-sys` crate drags in gmp-mpfr-sys and bindgen, and neither handles wasm. The spike's own `build.rs` (about 180 lines) replaces it |
| `lrslib-sys` 0.3.3 | GPL-2.0-or-later | no | Not needed (see lrslib above) |

A native Rust double-description implementation stays optional and later, as §3.4 says. It is only worth writing for a
permissive build or for exploiting problem structure.

## Recommendation: how to build and vendor it

### co-poly (E3): one `build.rs` for every target

- **Vendor cddlib** (GPL-2.0-or-later, with `COPYING`) under `crates/co-poly/vendor/cddlib/`. Pin it to the
  spike-tested commit `a6fd62f`, or to the 0.94n release if E3's corpus check passes with it.
- **Generate the floating-point twin in `build.rs`.** cddlib's GMP library also contains a floating-point copy
  (`ddf_*`, used to warm-start its LPs), generated by a `sed` script in `lib-src/Makefile.gmp.am`. `build.rs` ports
  that script (13 ordered string replacements; see the spike's `sed_gmp`). The alternative is to vendor the generated
  `*_f.c`/`*_f.h`.
- **Compile with `cc`:**
  - cddlib's 6 `.c` files, their 6 `_f.c` twins and `setoper.c`;
  - a small C shim;
  - all with `-DGMPRATIONAL`.
- **Keep the FFI string-based or opaque.** Rationals cross the boundary as `"p/q"` (`mpq_set_str`/`mpq_get_str`), and
  matrices as opaque pointers. Rust then never touches `mpq_t` layout or C-ABI struct passing, which keeps the same Rust
  code valid for GMP, mini-gmp and every wasm ABI. If profiling shows string conversion matters, E3 can switch to
  `mpz` numerator/denominator limbs.
- **Use `dd_DDMatrix2Poly2(M, dd_LexMin, &err)` + `dd_CopyGenerators`.** The lexmin row order is required to match
  rcdd's output bit for bit.
- **Serialise all cddlib calls behind one global `Mutex`.** cddlib keeps global state: constants set by
  `dd_set_global_constants()` and statistics counters that are incremented on every call. So it is not thread-safe.
  This matters for Tauri's multithreaded engine.
- **Choose the arithmetic with features:**
  - `gmp` (default):
    - with `GMP_PREFIX` unset, link the system GMP (`pkg-config gmp`, falling back to `-lgmp`);
    - with `GMP_PREFIX=<prefix>` set, link `<prefix>/lib/libgmp.a` statically.
  - `mini-gmp` (fallback): compile the two vendored files `mini-gmp.c` and `mini-mpq.c` from GMP 6.3.0. It is exact
    and dependency-free, but about 8× slower. Use it for platforms where GMP cannot be built, never as the default.
- **Licence.** co-poly is GPL-2.0-or-later already (F1). GMP and mini-gmp are dual LGPL-3.0+/GPL-2.0+, which is
  compatible with D2.

### Web build (B2): `wasm32-unknown-unknown` + wasm-bindgen

**Toolchain.** Install wasi-sdk 34 as a plain tarball, with no sudo and no emsdk; CI caches it. Point `cc` at it:

```sh
CC_wasm32_unknown_unknown=$WASI_SDK_PATH/bin/clang
AR_wasm32_unknown_unknown=$WASI_SDK_PATH/bin/llvm-ar
```

**What `build.rs` does for `wasm32-unknown-unknown`, all proven in the spike:**

1. It compiles the C as `wasm32-wasip1` objects (`--target=wasm32-wasip1 --sysroot=$WASI_SDK_PATH/share/wasi-sysroot`;
   the later flag overrides cc's target). It then links wasi-sdk's `libc.a` to give cddlib and GMP a libc. The C ABI is
   the same, and only scalars and pointers cross it.
2. It links full GMP from `GMP_PREFIX`. That GMP is produced by `spikes/wasm-cdd/scripts/build_gmp_wasm.sh`:
   `configure --host=none --disable-assembly --disable-shared` with wasi-sdk clang, plus
   `-D_WASI_EMULATED_SIGNAL -D_WASI_EMULATED_GETPID`. The build takes about 35 s, and `libgmp.a` is 0.8 MB. B2 should
   move the script to `scripts/` and cache its output keyed on (GMP version, wasi-sdk version). It also links
   `libwasi-emulated-signal.a` and `libwasi-emulated-getpid.a`, which GMP's `raise(SIGFPE)` path needs.

**What co-wasm must provide** (in the spike these live in `src/lib.rs`):

- **The C allocator.** co-wasm defines `malloc`/`calloc`/`realloc`/`free`, forwarding to Rust's global allocator with a
  16-byte size header. If wasi-libc's own dlmalloc is linked into the cdylib instead, *every* C allocation fails.
- **WASI stubs.** co-wasm defines the `__imported_wasi_snapshot_preview1_*` symbols that wasi-libc calls (`fd_write`,
  `clock_time_get`, `proc_exit`, …) as stubs. The final module then has **no imports** other than wasm-bindgen's own,
  so it drops into a Vite/Web Worker bundle without any WASI shim. The import list is in
  `results/imports-bindgen-cdd-gmp.txt`.

**Result.** The spike's `#[wasm_bindgen] fn enumerate_ine(&str) -> Result<String, String>` reproduced rcdd exactly
when run with `wasm-bindgen --target nodejs` under Node 24. B2's worker package is the same shape with real types.

### Native app (Tauri) and Python wheels (B5): static GMP

- **Build GMP 6.3.0 from the pinned tarball in CI** with
  `--enable-static --disable-shared --with-pic --enable-fat`, then pass `GMP_PREFIX`.
  - `--enable-fat` is required for redistributable binaries. Without it, GMP tunes its assembly to the build machine's
    CPU and can crash with SIGILL on users' older CPUs.
  - For wheels, this runs inside cibuildwheel or maturin-action before `maturin build`.
- **macOS:** the same recipe works with Apple clang (`scripts/build_gmp_native.sh`; `--enable-fat` only on x86_64,
  arm64 uses GMP's generic arm64 code).
- **Windows:** vcpkg's `gmp` port (MSVC for C, clang for the assembly), static library with the dynamic CRT, in
  `release.yml`. `co-poly/build.rs` also accepts an MSYS2/MinGW `libgmp.a` (the gmp-mpfr-sys route; untested,
  not used in CI). The `mini-gmp` feature stays as an opt-in fallback only: the macOS and
  Windows apps shipped with it at first and were slower than the web app.
- **Python sdists** fall back to the system GMP.
- **Licensing:** wheels and the app are GPL-2.0-or-later (D2) and ship the GMP and cddlib licence texts.

### R package (B3): system GMP, as rcdd does

- **GMP:** declare `SystemRequirements: GMP (https://gmplib.org)`, exactly like rcdd 1.6-1, which links the system
  `libgmp.so`. Every CRAN build platform provides GMP: Rtools on Windows, the CRAN macOS recipes, and `libgmp-dev` on
  Linux.
- **Rust and C sources:** vendor the Rust crates with `cargo vendor`, as CRAN's Rust policy requires. cddlib's C sources
  are part of the vendored co-poly crate.
- **Compiler and linking:** `Makevars` exports R's `CC` and `CFLAGS` so `cc` uses R's compiler. `build.rs` links
  `-lgmp` (via `pkg-config` where available).
- **Licence:** GPL (>= 2).

## Risks

| risk | likelihood / impact | mitigation |
|---|---|---|
| wasm32 4 GiB memory cap, single thread in the browser | Low for the test-suite models; this case used about 2.6 MiB of linear memory. Medium for P2 stretch models | Show the model-size meter before computing. Offer "run in desktop app / CLI" for big models (§9 fallback). The engine runs in a Web Worker so the UI never blocks; cancel by terminating the worker |
| C code calls `exit()`/`abort()` (GMP out of memory, cddlib fatal errors) | Low | In the browser this becomes a wasm trap: the worker reports an error and is re-instantiated. Natively, keep cddlib calls on code paths that return error codes |
| libc mix-ups in wasm linking | Hit twice in the spike | (1) With `wasm32-wasip1`, never put wasi-sdk's lib directory on the linker search path: rust-lld then takes wasi-sdk's `libc.a` over Rust's self-contained one and `malloc` breaks. Copy only the `libwasi-emulated-*.a` archives. (2) With `wasm32-unknown-unknown`, route C allocation to Rust's allocator (above). Pin wasi-sdk 34, and re-run the spike test whenever wasi-sdk or Rust is bumped |
| Allocator speed on `wasm32-unknown-unknown` | Low with GMP (same speed as WASI); 1.5× with mini-gmp | B2 may try a faster global allocator if profiles show allocation hot spots |
| Windows GMP toolchain for Tauri (MSVC) and Python wheels | Medium | MSYS2-built `libgmp.a` (the gmp-mpfr-sys approach) or vcpkg `gmp`. Last resort: the `mini-gmp` feature, which is exact but about 8× slower |
| Non-V8 browsers | Low; not measured (only Node 24/V8) | The modules use only bulk-memory, extended-const, multivalue, mutable-globals, nontrapping-fptoint, reference-types and sign-ext (read from the `target_features` section). Current Firefox and Safari support all of them; extended-const is the newest (Safari 16.4, Firefox 112). A1/B2 Playwright runs should cover Firefox and WebKit |
| cddlib not thread-safe | Certain, unless handled | Global `Mutex` in co-poly. Parallelism comes from running separate models in separate processes or workers |
| Upstream drift (cddlib master vs rcdd's bundled copy) | Low | rcdd matched the pinned commit exactly here. E3 checks the whole corpus |
| lrslib for P2 | n/a for P1 | Not wasm-friendly as a library, and 16–38× slower on this degenerate input. Benchmark natively in P2 only |

## Facts for downstream cards

- **E3:** dual H-rep construction: copy `assets/dump.R::dual_hrep` (identical to `causaloptim:::opt_effect`).
  - **Rational type.** co-poly's public exact rational type should wrap `num_rational::BigRational`. That way the MIT
    crates (co-lp, co-cert, co-bounds) share one pure-Rust type that also builds for wasm. GMP stays inside the C
    boundary, and values convert through the canonical `"p/q"` strings, which are also the serde form.
  - Generator rows come out as `[t | x]`: t = 1 is a vertex, t = 0 a ray, and rows in `linset` are lines.
  - A full native cddlib+GMP build compiles in about 10 s with `cc`.
  - The comparison oracle is `spikes/wasm-cdd/scripts/compare.py`.
- **B2:** Rust target `wasm32-unknown-unknown`; wasm-bindgen 0.2.130 (CLI at `~/.local/bin/wasm-bindgen`); wasi-sdk 34
  at `~/.local/opt/wasi-sdk-34.0-x86_64-linux`.
  - Node v24 is at `/home/micsac/.nvm/versions/node/v24.13.0/bin`.
  - The Node `--target nodejs` loader pattern is in `scripts/run_bindgen.mjs`.
- **B3/B5:** GMP 6.3.0 tarball sha256 `a3c2b802…d538898`; lrslib 7.3a tarball sha256 `7fb16ad5…bded6a6`.
