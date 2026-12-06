# H→V backend selection

## Decision

Build cddlib by default. The optional native Cargo feature `lrs` also builds the vendored
GPL-2.0-or-later lrslib; no source is downloaded at build time. `co_bounds::AutoBackend` and
`co_poly::h_to_v_with` select independently for each dual H-representation. The API can force
`BackendChoice::Cdd` or `BackendChoice::Lrs`; the CLI offers `--backend auto|cdd|lrs`.
A forced `lrs` without the feature returns an error, not a silent fallback.

Remove duplicate rows before selecting and enumerating by default. The API `Redundancy` and CLI
`--redundancy none|duplicates|full` also allow no removal or cddlib canonicalization (full,
equivalent to 1.x `redundant = TRUE`). Duplicate inequalities are identified only up to a
*positive* scale; equations up to either sign. Full removal has LP costs and is not the default.
The original dual remains available for certificates and term construction.

For `lrs` builds, compute features **after** duplicate removal. Let `d` be the estimated effective
dimension, `m` the number of rows, and `ell` the estimated lineality dimension. Choose cddlib
exactly when `d > 12`, all variable coefficients are in `{-1,0,1}`, and either `ell > 0` or
`m > 4*d`. Otherwise choose lrslib. Without `lrs`, auto uses cddlib. Ranks are computed over
the prime 2^61−1 after clearing row denominators. A bad prime may underestimate rational rank;
implicit equations are not counted; these are inexpensive **selection features**, not claims
about exact dimension and not part of the numerical correctness of either backend.

## Measurements informing the rule

The following are thread-CPU milliseconds for H→V on the matrix *after* duplicate removal,
not including selection or reduction; lower is better. They predate the X1 observation-regime
merge and the four new corpus cases; they are not timings of those cases. They are per-backend minima over the
available repeated runs (each measurement itself takes the minimum of at least three repetitions,
or one if a single call exceeds 5 s). The reference machine is the AMD Ryzen 7 4800H in the
P1 baseline; runs were taken on a shared machine, and minima are optimistic. Sources and the
complete table are reproducible from the checked-in `bench/results/backend-selection-data/`
JSONL files using `crates/co-poly/tools/fit_backend_rule.py --markdown` with `run1.jsonl`,
`run2.jsonl`, `run3.jsonl`, `solve1.jsonl`, `features.jsonl` in that order. `corpus/` is the
stored 1.x H-matrix; `solve/` is the 2.0-constructed dual. Both sides are separate instances.

| Instance | effective d | lineality | rows | unit | cdd (ms) | lrs (ms) | auto |
|---|---:|---:|---:|:---:|---:|---:|---|
| solve/confounded_xy/min | 4 | 1 | 8 | yes | 0.337 | 0.0233 | lrs |
| solve/iv_ate/min | 7 | 2 | 16 | yes | 1.87 | 0.210 | lrs |
| corpus/iv_y3_eff1/min | 11 | 2 | 36 | yes | 15.6 | 2.79 | lrs |
| corpus/iv_z4/max | 13 | 4 | 64 | yes | 107 | 982 | cdd |
| solve/iv_med_explicit/min | 15 | 2 | 44 | yes | 19.9 | 27.7 | cdd |
| stretch/ivtern/max | 16 | 3 | 182 | yes | 433 | 23132 | cdd |
| birkhoff/n5 | 16 | 0 | 35 | yes | 101 | 116 | lrs (miss) |
| birkhoff/n6 | 25 | 0 | 48 | yes | 26431 | 13768 | lrs |
| cyclic_polar/d6_m40 | 6 | 0 | 40 | no | 1495 | 411 | lrs |
| random/d8_m40 | 8 | 0 | 56 | no | 6209 | 1344 | lrs |
| cyclic_polar/d14_m18 | 14 | 0 | 18 | no | 82.7 | 53.7 | lrs |

On 170 timed instances (68 stored corpus duals, 72 solve-time duals, 2 stretch, 7 other
0/1-degenerate, 21 other synthetic), this rule's worst slowdown against a per-instance oracle
is 1.144× and geometric mean is 1.0008×, ignoring dispatch cost. Always cdd has worst 19.97×
and geometric mean 7.1006×; always lrs has worst 53.48× and geometric mean 1.1629×. These
are **in-sample** results, not predictive guarantees; corpus cases and their sides are strongly
correlated. The grid search's in-sample optimal row-density threshold is approximately 1.95–2.15,
but the chosen conservative threshold 4 leaves sparse bounded 0/1 systems on lrs: Birkhoff n5
is a small miss, while n6 is faster with lrs. There are no timed bounded unit-coefficient cases
above four rows per dimension with effective dimension above 12, so that branch is extrapolation,
not a validated decision boundary. Lineality catches the large causal duals including the
44-row IV-mediator dual. Remeasure before treating this rule as general-purpose.

The fitting data were gathered while the implementation was in progress, **before** the final
lrslib cache reset and overflow-backtracking fix; they should be interpreted as exploratory timings,
not exact measurements of the final binary. After the fixes, an independent one-run check of the
actual solve-time duals (the `final-*.jsonl` files, not used in the fit) gave:

| Instance | cdd (ms) | lrs (ms) | choice |
|---|---:|---:|---|
| solve/iv_ate/min | 2.002 | 0.218 | lrs |
| solve/iv_ate/max | 1.642 | 0.225 | lrs |
| solve/iv_med_explicit/min | 21.358 | 22.114 | cdd |
| solve/iv_med_explicit/max | 21.686 | 21.179 | cdd (miss) |
| solve/iv_z4/min | 173.622 | 694.645 | cdd |
| solve/iv_z4/max | 118.116 | 735.048 | cdd |

This check suggests that the two IV-mediator timings are now close; it does not validate the
rule on all inputs. After merging X1, the same measurement on the four new solve-time duals
(one run, not used in the fit) gave:

| Instance | cdd min/max (ms) | lrs min/max (ms) | choice |
|---|---:|---:|---|
| iv_bivariate | 1.893 / 1.703 | 0.198 / 0.193 | lrs |
| iv_experimental_arm | 2.217 / 1.924 | 0.194 / 0.239 | lrs |
| iv_missing_cell | 1.797 / 1.523 | 0.183 / 0.185 | lrs |
| iv_missing_x1_z1 | 1.129 / 1.044 | 0.0803 / 0.0785 | lrs |

Raw records are the `x1-*.jsonl` files. A pre-fix cyclic-polar d16/m20 generator overflowed i64 in release mode:
that one old record is excluded by the fitting script. The generator now uses `BigInt`. The
older inputs and raw records are retained to make the exclusion auditable.

Full redundancy removal does not automatically help: for example on the stored iv_ate/min dual,
the measured cdd enumeration took about 1.80 ms, versus about 6.28 ms for canonicalization plus
1.29 ms for the reduced enumeration (`run3.jsonl`). On other inputs it may help; users can opt in.

## Verification and reproduction

* `cargo test --workspace --features lrs`: the backend integration test compares exact canonical
  term sets and observable constraints across all 42 corpus models (40 solvable, two expected
  errors), multiple backend selections and reduction options; co-poly compares all 76 stored duals.
* `cargo bench -p co-bench --features lrs --bench corpus`, followed by `bench/compare`, exercises
  the actual auto/reduction path against the P1 1.1.0 baseline; see the separate gate reports in
  `bench/results/`. The `x1`-suffixed lrs report is the post-merge run (106 gated checks plus
  12 informational measurements); the unsuffixed report records the earlier corpus. Gate timings
  are wall-clock Criterion medians, not the CPU figures above.
  The archived Criterion `benchmark.json`/`estimates.json` files are sufficient to reproduce
  the reports: extract `criterion-*.zip` under `bench/results/backend-selection-data/` into
  separate directories using `python3 -m zipfile -e`, then pass the extracted directories via
  repeated `bench/compare --criterion <directory>` arguments (add `--subset fast` for the two
  default-build fast archives).
* Generate new measurements with `cargo run --release -p co-poly --features lrs --example
  backend_bench -- OUT.jsonl [FILTER]` and `cargo run --release -p co-bench --features lrs
  --example solve_duals -- OUT.jsonl [FILTER]`. The exhaustive synthetic run can take a long time;
  `SKIP_LRS_OVER` skips estimates likely to be expensive. Check complete output and use repeated
  runs, not just the best observed result, when tuning future rules.
