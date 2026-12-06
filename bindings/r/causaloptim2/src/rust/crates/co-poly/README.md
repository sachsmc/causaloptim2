# co-poly

Exact polyhedral computation for causaloptim2 (card E3): exact rationals, H↔V conversion, redundancy removal and exact
LP, over a vendored cddlib. **Licence: GPL-2.0-or-later** (`COPYING`), because it vendors cddlib (decision D2).

| 1.x (rcdd) | co-poly |
|---|---|
| `scdd(hrep)` | `h_to_v(&HRep) -> VRep` |
| `scdd(vrep)` | `v_to_h(&VRep) -> HRep` |
| `redundant(m)` | `canonicalize_h` / `canonicalize_v` → `Canonical { rep, implied_linearity, redundant, new_position }`; `remove_redundancy` |
| `lpcdd(hrep, objgrd, objcon, minimize)` | `solve_lp(&Lp) -> LpSolution { status, optimum, primal, dual, primal_direction, dual_direction }` |
| character matrices of `"p/q"` | `Rational` (wraps `num_rational::BigRational`; serde as canonical `"p/q"` / `"p"`) |

## Types

* `Rational`: exact, always reduced. Its `Display` and serde form is `"p/q"`, or `"p"` for integers, which is exactly
  what GMP and rcdd print. Parsing accepts an optional sign and unreduced `p/q` with `q ≠ 0`, and rejects decimals.
* `HRep { dim, rows, linearity }`: each row `(r_0, …, r_d)` means `r_0 + r·x ≥ 0`, or `= 0` when its 0-based index is
  in `linearity`. This is cdd's `[b, −A]` layout. `HRep::from_rcdd_rows` reads rcdd matrices, which have a leading
  `"0"`/`"1"` flag column; that is how the corpus stores the dual H-representations.
* `VRep { dim, generators }`: an ordered list of `Generator::{Point, Ray, Line}`, meaning
  `conv(points) + cone(rays) + span(lines)`. `to_cdd_rows`, `to_rcdd_rows`, `from_rcdd_rows` convert to and from
  cdd's `[1, x]` / `[0, x]` rows.
* Both types read and write cdd's `.ine` and `.ext` text formats (`from_ine`, `to_ine`, `from_ext`, `to_ext`).

## Backends

`PolyBackend` is the trait with `h_to_v`, `v_to_h`, `canonicalize_h`, `canonicalize_v` and `solve_lp`. `Cdd` is the
only implementation and is what `default_backend()` returns; the free functions use it. P2 adds lrslib as another
implementation behind a feature flag. Implementations must be exact and `Send + Sync`.

## cddlib: build, global state, threads

* **Build.** `build.rs` compiles `vendor/cddlib` at commit `a6fd62f` with `-DGMPRATIONAL`, together with the generated
  floating-point twins and `csrc/shim_cdd.c`. It needs no network (see `vendor/README.md`).
  * Feature `gmp` (the default) links the system GMP (`-lgmp`; on Debian/Ubuntu, `libgmp-dev`). With
    `GMP_PREFIX=<prefix>` set, it links `<prefix>/lib/libgmp.a` statically instead.
  * Feature `mini-gmp` compiles the vendored mini-gmp. It is exact but about 8× slower, so use it only as a fallback.
  * For `wasm32-unknown-unknown` the C code is compiled against wasi-sdk's sysroot (`WASI_SYSROOT`). The final crate
    supplies `malloc` and the WASI stubs, as described in `spec/decisions/wasm.md` (card B2).
* **FFI.** Rationals cross the boundary as decimal strings, and matrices and LPs as opaque pointers. Rust never touches
  `mpq_t`.
* **Global state.** cddlib has global arithmetic constants (`dd_zero`, `dd_one`, …, plus the `ddf_*` twins), plus
  statistics counters and solver choices that are written during every computation.
  * The constants are initialised once per process (`std::sync::Once`) and never freed.
  * **Every** cddlib call, including matrix construction, reading and freeing, runs under one process-wide `Mutex`.
  * Concurrent callers queue, so this backend gives no parallelism across polyhedra. A poisoned lock is recovered,
    because a Rust panic cannot leave cddlib's state half-written.
  * cddlib and GMP abort the process on out-of-memory.
* **Exactness and order.** H→V uses `dd_DDMatrix2Poly2(M, dd_LexMin)`, so its output is row-for-row rcdd's `scdd`
  output, including rays, lines and their order. The single exception: for a non-empty *cone* (every `b_i = 0`), cddlib
  omits the apex, and `h_to_v` appends the origin as a point. The causaloptim dual H-representations are never cones.
* **LP sign convention**, which is cddlib's and rcdd's. Write input row `i` as `(b_i, −A_i)` and the objective as
  `c_0 + c·x`. At an optimum, `c = Σ y_i A_i` and `optimum = c_0 + Σ y_i b_i`. On inequality rows, `y_i ≥ 0` when
  maximising and `y_i ≤ 0` when minimising; on equality rows `y_i` is free. `LpSolution::check_optimal` verifies a
  solution exactly.

## Tests and evidence

`cargo test -p co-poly` (about 25 s in debug) runs:

* **`tests/corpus.rs`**, the E3 acceptance tests against all 34 `ok` corpus cases (`corpus/cases/*.expected.json`).
  * **H→V:** both dual H-representations of each case give the stored rcdd vertex set exactly (68/68). The other
    rows are also identical, rays and lines included, in rcdd's order.
  * **LP:** the exact primal LP `min/max c0·q s.t. R q = (1, p), q ≥ 0` attains the stored lower/upper bound at every
    sample point. The dual-side LP over the stored H-representation does too. Every optimum comes with a verified
    dual certificate.
    * The infeasible `iv_ate` extra point gives `Inconsistent` with a verified Farkas certificate.
    * The primal LPs of `iv_med_explicit` (|q| = 256, about 2.6 s each in both cddlib and rcdd) run at 3 points by
      default; `cargo test -p co-poly --release -- --ignored` runs all of them.
  * **Redundancy removal** keeps every vertex set.
* **`tests/rcdd_parity.rs`** compares against rcdd 1.6.1 output in `tests/data/`, produced by `tools/rcdd_reference.R`
  and by the F4 dump.
  * The `lpcdd` status, optimum, primal, dual and Farkas direction are identical.
  * `scdd` V→H output is row for row identical. `two_ivs`, which takes minutes, is in an ignored test.
  * IV-ternary H→V is row for row identical.
  * `redundant` gives the same canonical rows and implied linearities. With duplicate input rows, which copy survives
    can differ from the older cddlib bundled in rcdd.
* **`tests/api.rs`** covers hand-checked small cases: rays and lines, empty polyhedra and the whole space,
  unbounded and infeasible LPs, serde, and 8 threads calling concurrently.

**Benchmark.** Run `cargo run --release -p co-poly --example bench_ivtern` against
`Rscript crates/co-poly/tools/rcdd_bench_ivtern.R`. Both take the median of 7 runs on the IV-ternary dual
H-representations. Results are in `BENCH.md`.
