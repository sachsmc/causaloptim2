# bench/

Benchmarks and the CI performance gate against causaloptim 1.1.0 (card **P1**). The gates come from proposal §4.3. The
case set is decision **D10**: the models in the causaloptim 1.1.0 test suite, i.e. the 38 baselined cases in
`corpus/cases/`. The 4 observation-regime cases added by card **X1** (`iv_bivariate`, `iv_experimental_arm`,
`iv_missing_cell`, `iv_missing_x1_z1`) cannot be expressed in 1.1.0 and have no baseline. They are benchmarked, and
`bench/compare` lists them under "Informational", but they never enter the gate and are never counted as missing.

| path | what |
|---|---|
| `baseline-1.1.0.json` | causaloptim 1.1.0 timings for every corpus case (card **F3**, see below) |
| `machine-reference.json` | calibration benchmark time on the baseline machine (used by `--scale auto`) |
| `compare` | the comparison and gate tool, a wrapper around `crates/co-bench/src/bin/compare.rs` |
| `results/<date>.md` | per-case ratio tables written by `bench/compare` |
| `r-baseline/` | the earlier causaloptim 1.1.0 timing scripts (proposal §1.3), kept as is; the F3 baseline supersedes them |

## The 1.1.0 baseline

For every corpus case, `baseline-1.1.0.json` (card F3) records the median of 5 runs of elapsed seconds (`system.time`)
for:

* `create_causalmodel`;
* `create_linearcausalproblem`;
* `optimize_effect_2`;
* the two `rcdd::scdd` calls inside `optimize_effect_2` (`scdd_min_s` for the lower bound, `scdd_max_s` for the upper).

`total_s` is the sum of the first three. The file also records the machine: CPU, cores, memory, and the R, rcdd and
igraph versions. Expected-error and path-completion cases record the stage at which they fail.

## What is measured

The criterion benchmark is `crates/co-bench/benches/corpus.rs`, with ids `<group>/<case>`:

* `e2e/<case>`: parse the `.cobound` text (already in memory), then run `co_bounds::solve` with `AutoBackend`.
  This selects cddlib by default and may select lrslib when the `lrs` feature is enabled.
  This covers construction, both vertex enumerations, canonical terms and the observable constraints: one
  `causaloptim2 solve` without file I/O.
  * **1.1.0 counterpart:** `total_s`.
  * Expected-error cases (`iv_contaminated`, `iv_treated_nonlinear`) are timed to the diagnostic; 1.1.0 is timed to
    its error.
  * Path-completion cases (`iv_med_implicit`, `med_xleft_implicit`): 1.1.0 is timed to its error, while 2.0 solves
    the case.
  * `interventional_direct` and `meas_error_outcome` run the fixtures in `crates/co-bounds/tests/data/`, which
    express the 1.x model's unobserved variable as a `marginal` observation regime (card X1).
* `enum_lower/<case>`, `enum_upper/<case>`: `co_poly::h_to_v_with` with auto selection and duplicate-row removal on the dual H-representation stored in
  `corpus/cases/<case>.expected.json`. `dual.min` gives the lower bound and `dual.max` the upper.
  * **1.1.0 counterpart:** `scdd_min_s` / `scdd_max_s`, which is `rcdd::scdd` on the same matrix with the options
    that `opt_effect()` passes (adjacency and incidence on).
* `calibration/bigint`: a fixed exact-integer workload (Bareiss elimination of a 28×28 matrix with `num-bigint`). It
  uses no workspace code and exists only for `--scale auto`.

For each case and metric, `bench/compare` computes `ratio = 2.0 / (1.1.0 × scale)` and classifies it:

* **ok:** `ratio ≤ 1` (meets the requirement);
* **noise:** `1 < ratio ≤ 1 + tolerance` (10 % by default); passes;
* **regression:** `ratio > 1 + tolerance`; the gate fails.

Exit status:

* **0**: pass;
* **1**: at least one regression;
* **2**: incomplete data (a required benchmark has no estimate), or a usage error.

The gate logic is tested in `crates/co-bench/tests/gate.rs`. The tests write output in criterion's layout with injected
slowdowns and run the real binary. They run as part of `cargo test --workspace` (`rust.yml`).

## Running

```sh
cargo bench -p co-bench --bench corpus                        # every case: 107 gated benchmarks + 12 informational (X1), about 8 minutes
bench/compare                                                 # writes bench/results/<today>.md, exits 0/1/2

CO_BENCH_SUBSET=fast cargo bench -p co-bench --bench corpus   # the CI subset (FAST_SUBSET in co-bench)
bench/compare --subset fast
```

Options (see `bench/compare --help`):

* `--criterion DIR` (repeatable);
* `--baseline`, `--out`, `--json`, `--date`;
* `--subset all|fast`, `--tolerance 0.10`;
* `--scale <factor>|auto`, `--machine-reference`, `--update-machine-reference`.

### Backend selection (card P2)

`e2e` solves with `co_bounds::AutoBackend::default()` and the default `SolveOptions` (duplicate-row removal), and the
`enum_*` groups time the production enumeration path `co_poly::h_to_v_with(h, BackendChoice::Auto,
Redundancy::Duplicates)`. In the default build `Auto` is always cddlib. Build with `--features lrs` to include the
vendored lrslib and the per-problem selection (`spec/decisions/backend-selection.md`); CI gates both builds.
`CO_BENCH_BACKENDS=1` adds the ungated groups `enum_cdd_*` (plain cddlib on the stored matrix, the P1 measurement)
and, with `--features lrs`, `enum_lrs_*` (plain lrslib).

```sh
for r in 1 2 3; do CRITERION_HOME="$PWD/target/crit-lrs$r" cargo bench -p co-bench --features lrs --bench corpus; done
bench/compare --criterion target/crit-lrs1 --criterion target/crit-lrs2 --criterion target/crit-lrs3
```

### Shared machines: use repeated runs

Other processes inflate individual criterion medians.

In the first P1 run, the load average reached 6 from other kanban workers, and 13 enumeration checks came out at 1.2–1.8×
rcdd. Timed interleaved and alone (`target/crit-full`, kept as a cautionary example), the same matrices were all below
rcdd. For example, `two_ivs` lower took 147 ms against rcdd's 186 ms.

Keep each run in its own directory and pass all of them. For each benchmark, `compare` takes the **minimum of the
per-run medians**. `CRITERION_HOME` must be an absolute path, because cargo runs the benchmark from `crates/co-bench`.
CI does the same with two runs of the fast subset.

```sh
for r in 1 2 3; do CRITERION_HOME="$PWD/target/crit-run$r" cargo bench -p co-bench --bench corpus; done
bench/compare --criterion target/crit-run1 --criterion target/crit-run2 --criterion target/crit-run3
```

### Demonstrating the gate with an injected slowdown

`CO_BENCH_INJECT="<group>/<case>=<factor>[,…]"` makes the benchmark busy-wait after each call of the listed benchmarks,
until `factor ×` the call's own time has passed. This is a real slowdown of the measured code path:

```sh
CO_BENCH_SUBSET=fast CO_BENCH_INJECT="e2e/iv_ate=30,enum_upper/two_ivs=2" \
  CRITERION_HOME="$PWD/target/crit-inject" cargo bench -p co-bench --bench corpus
bench/compare --subset fast --criterion target/crit-inject --out target/inject.md; echo "exit $?"   # exit 1
```

The recorded output of this command is in `results/2026-12-05-injected.md`. That was a single run on the shared
machine under heavy load, so besides the two injected checks (`e2e/iv_ate` 4.6×, `enum_upper/two_ivs` 2.6×) many
uninjected enumeration checks also came out above 1.1. This is the contention effect described above, not a property
of the code: the same benchmarks pass in the repeated-run results (`results/2026-12-05.md`). The deterministic
demonstration is `crates/co-bench/tests/gate.rs`, which injects slowdowns into synthetic criterion output and checks
that only the injected checks fail.

## CI

* `.github/workflows/rust.yml` runs `cargo test --workspace`, which includes the gate tests.
* `.github/workflows/bench.yml`:
  * runs the fast subset on `ubuntu-latest`, then `bench/compare --subset fast --scale auto`;
  * fails on any regression of more than 10 %;
  * uploads the markdown, the JSON and `target/criterion` as an artifact.

`--scale auto` rescales the baseline by (calibration time here) / (calibration time on the reference machine), read from
`machine-reference.json`. This is only an approximation: R (1.1.0) and Rust (2.0) do not scale identically across CPUs.
So the CI gate is a regression alarm, and the authoritative comparison is a full run on the reference machine,
committed under `results/`.

The fast subset includes the two largest enumerations, `two_ivs` and `iv_z4`. Both sides run the same cddlib algorithm
there, so the margin is smallest (ratio ≈ 0.8). If these checks flake on hosted runners, investigate before raising the
tolerance.

## Machine notes

The reference machine produced both the baseline and the committed results:

* TUXEDO Pulse 15, **AMD Ryzen 7 4800H** (8 cores / 16 threads), 30.8 GB;
* Ubuntu 22.04, Linux 6.8.0-101041-tuxedo;
* rustc 1.90.0, gcc 11.4.0, system GMP 6.2.1 (co-poly's default `gmp` feature links `libgmp.so`);
* R 4.5.3, causaloptim 1.1.0, rcdd 1.6.1, igraph 2.1.4;
* no CPU pinning, default frequency governor; other kanban workers share the machine (see above).

Further notes:

* 1.1.0 times are medians of `system.time`, so they have R's 1 ms resolution. Baselines of 1–3 ms (the small
  enumerations) are quantised: a recorded `0.002` means somewhere in 1.5–2.5 ms. criterion measures 2.0 at µs
  resolution.
* co-poly with a static GMP (`GMP_PREFIX`, the redistributable configuration) is about 5–8 % faster than the default
  dynamic link (`crates/co-poly/BENCH.md`). The committed results use the default build.
* The "stretch" suite of proposal §4.3 (problems taking ≥ 10 s in 1.1.0) is empty for the D10 set. The slowest corpus
  case is `two_ivs`, at 2.09 s.

## Updating the baseline

Only on the reference machine, and only on purpose: a new corpus case, or a new version of R, rcdd or causaloptim.

1. Run `Rscript corpus/tools/extract.R`. It regenerates `corpus/cases/*.expected.json` and `bench/baseline-1.1.0.json`
   (see `corpus/README.md`). Check `git diff corpus/cases`: the bounds must not change.
2. On the same machine, in the same session, re-record the calibration:
   ```sh
   CRITERION_HOME="$PWD/target/crit-calib" cargo bench -p co-bench --bench corpus -- calibration
   bench/compare --criterion target/crit-calib --update-machine-reference --out target/scratch.md
   ```
   (The compare step exits 2 because only the calibration was run. The reference file is written anyway.)
3. Run the full benchmark with repeated runs, as above. Commit the new `bench/results/<date>.md` together with the
   baseline.
4. If the corpus gained or lost cases, update:
   * `FAST_SUBSET` in `crates/co-bench/src/lib.rs`, if needed;
   * the check count in `crates/co-bench/tests/gate.rs` (`38 + 68`), and the informational case list there if the
     new case has no 1.1.0 baseline;
   * the corpus harness in `crates/co-bounds/tests/corpus.rs`.
