# Benchmarks vs causaloptim 1.1.0: 2026-12-11

Written by `bench/compare` (card P1; gates from proposal §4.3, case set from decision D10). Do not edit by hand.

* **Machine (2.0):** AMD Ryzen 7 4800H with Radeon Graphics, 16 logical cores, linux
* **Baseline (1.1.0):** `bench/baseline-1.1.0.json`, AMD Ryzen 7 4800H with Radeon Graphics, 16 logical cores, 30.8 GB; R version 4.5.3 (2026-03-11); causaloptim 1.1.0, rcdd 1.6.1, igraph 2.1.4; generated 2026-12-05 08:11:52 CET
* **Command:** `bench/compare --criterion target/pruning/criterion-full1 --out target/pruning/p1-full1.md --json target/pruning/p1-full1.json`
* **Criterion output:** `target/pruning/criterion-full1` (median of the samples)
* **Subset:** all (38 cases, 106 checks); **tolerance:** 10 %; **baseline scale:** 1.000 (fixed: reference machine)

**Gate: FAIL.** 102 checks at or below 1.1.0, 0 within the noise tolerance, 4 regressions.

* worst `e2e` ratio: 0.420 (`iv_z4`)
* worst `enum_lower` ratio: 1.342 (`iv_y3_true`)
* worst `enum_upper` ratio: 1.180 (`iv_yx_order`)

Ratio = 2.0 / (1.1.0 × scale). `e2e`: 2.0 parse → bounds (one `co_bounds::solve` with the default backend `AutoBackend`, i.e. cddlib, or cddlib/lrslib per dual polyhedron in a build with the `lrs` feature; observable constraints included) vs 1.1.0 `create_causalmodel + create_linearcausalproblem + optimize_effect_2`. `lower`/`upper`: co-poly's enumeration path `h_to_v_with` (duplicate-row removal, backend selection, H→V) on the stored dual H-representation vs rcdd `scdd` on the same matrix (`dual.min` / `dual.max`). 1.1.0 times are medians of 5 `system.time` runs, so values of a few ms are at R's 1 ms timer resolution.

| case | e2e 1.1.0 (ms) | e2e 2.0 (ms) | ratio | lower scdd (ms) | lower 2.0 (ms) | ratio | upper scdd (ms) | upper 2.0 (ms) | ratio | verdict | note |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---|
| `confounded_x3_1v0` | 53.00 | 2.35 | 0.044 | 2.00 | 0.999 | 0.500 | 2.00 | 0.837 | 0.418 | ok |  |
| `confounded_x3_2v0` | 52.00 | 2.35 | 0.045 | 2.00 | 1.80 | 0.898 | 2.00 | 0.889 | 0.444 | ok |  |
| `confounded_x3_2v1` | 49.00 | 2.26 | 0.046 | 2.00 | 1.90 | 0.948 | 2.00 | 0.899 | 0.449 | ok |  |
| `confounded_xy` | 28.00 | 1.02 | 0.036 | 1.00 | 0.374 | 0.374 | 1.00 | 0.603 | 0.603 | ok |  |
| `hyperarc_iv` | 60.00 | 4.33 | 0.072 | 2.00 | 1.53 | 0.765 | 2.00 | 1.83 | 0.917 | ok |  |
| `interventional_direct` | 464 | 6.29 | 0.014 | 8.00 | 2.51 | 0.314 | 7.00 | 2.28 | 0.326 | ok | 1.1.0 mis-completes the query (D4); 2.0 solves the correct query from the co-bounds fixture (marginal observation regime) |
| `iv_ate` | 92.00 | 5.99 | 0.065 | 3.00 | 2.11 | 0.702 | 2.00 | 1.59 | 0.797 | ok |  |
| `iv_complier_defier` | 127 | 3.60 | 0.028 | 2.00 | 1.72 | 0.860 | 2.00 | 1.06 | 0.528 | ok |  |
| `iv_contaminated` | 163 | 0.032 | 0.000 | | | | | | | ok | expected error: both fail; time to the diagnostic |
| `iv_med_explicit` | 1591 | 58.59 | 0.037 | 136 | 18.70 | 0.137 | 150 | 22.23 | 0.148 | ok |  |
| `iv_med_implicit` | 1143 | 57.52 | 0.050 | | | | | | | ok | path completion: 1.1.0 fails (time to the error), 2.0 solves it |
| `iv_monotone` | 75.00 | 2.78 | 0.037 | 2.00 | 1.09 | 0.545 | 2.00 | 0.939 | 0.470 | ok |  |
| `iv_single_z1` | 78.00 | 5.21 | 0.067 | 3.00 | 3.42 | 1.141 | 2.00 | 1.61 | 0.805 | **REGRESSION** |  |
| `iv_treated_nonlinear` | 71.00 | 0.042 | 0.001 | | | | | | | ok | expected error: both fail; time to the diagnostic |
| `iv_y3_eff1` | 366 | 56.11 | 0.153 | 20.00 | 16.46 | 0.823 | 15.00 | 11.66 | 0.777 | ok |  |
| `iv_y3_eff2` | 378 | 42.62 | 0.113 | 20.00 | 17.73 | 0.887 | 16.00 | 12.14 | 0.759 | ok |  |
| `iv_y3_true` | 360 | 34.68 | 0.096 | 20.00 | 26.84 | 1.342 | 15.00 | 12.82 | 0.854 | **REGRESSION** |  |
| `iv_yx_order` | 167 | 4.40 | 0.026 | 2.00 | 1.52 | 0.762 | 2.00 | 2.36 | 1.180 | **REGRESSION** |  |
| `iv_z4` | 978 | 410 | 0.420 | 190 | 161 | 0.848 | 152 | 105 | 0.690 | ok |  |
| `meas_error_outcome` | 52.00 | 1.34 | 0.026 | 1.00 | 0.406 | 0.406 | 1.00 | 0.330 | 0.330 | ok | 2.0 runs the co-bounds fixture (marginal observation regime; no corpus .cobound) |
| `med_cde` | 308 | 7.70 | 0.025 | 8.00 | 3.39 | 0.424 | 7.00 | 2.66 | 0.380 | ok |  |
| `med_cde_mono` | 97.00 | 3.39 | 0.035 | 2.00 | 1.09 | 0.544 | 2.00 | 1.07 | 0.533 | ok |  |
| `med_nde` | 308 | 6.05 | 0.020 | 8.00 | 4.56 | 0.570 | 8.00 | 2.30 | 0.287 | ok |  |
| `med_nde_arvid` | 259 | 4.15 | 0.016 | 5.00 | 2.73 | 0.545 | 5.00 | 1.63 | 0.326 | ok |  |
| `med_nde_mono` | 113 | 2.75 | 0.024 | 2.00 | 0.899 | 0.449 | 3.00 | 0.853 | 0.284 | ok |  |
| `med_total` | 236 | 4.24 | 0.018 | 7.00 | 1.49 | 0.213 | 7.00 | 1.46 | 0.209 | ok |  |
| `med_total_alt` | 234 | 4.45 | 0.019 | 7.00 | 1.56 | 0.223 | 8.00 | 1.47 | 0.184 | ok |  |
| `med_xleft_explicit` | 225 | 5.78 | 0.026 | 7.00 | 1.54 | 0.220 | 8.00 | 1.48 | 0.185 | ok |  |
| `med_xleft_implicit` | 155 | 3.98 | 0.026 | | | | | | | ok | path completion: 1.1.0 fails (time to the error), 2.0 solves it |
| `mr_ternary_iv` | 264 | 38.77 | 0.147 | 18.00 | 14.20 | 0.789 | 13.00 | 10.18 | 0.783 | ok |  |
| `ods_case_control` | 62.00 | 1.05 | 0.017 | 2.00 | 0.398 | 0.199 | 1.00 | 0.646 | 0.646 | ok |  |
| `ods_iv` | 355 | 9.45 | 0.027 | 10.00 | 4.33 | 0.433 | 7.00 | 4.68 | 0.668 | ok |  |
| `rj_med_cde0` | 286 | 7.50 | 0.026 | 6.00 | 3.23 | 0.538 | 6.00 | 3.83 | 0.638 | ok |  |
| `rj_med_cde1` | 256 | 8.00 | 0.031 | 6.00 | 5.50 | 0.917 | 6.00 | 2.92 | 0.486 | ok |  |
| `rj_med_nde0` | 266 | 6.17 | 0.023 | 6.00 | 2.98 | 0.496 | 6.00 | 2.15 | 0.358 | ok |  |
| `rj_med_nde1` | 266 | 6.74 | 0.025 | 7.00 | 2.60 | 0.372 | 7.00 | 2.81 | 0.401 | ok |  |
| `two_ivs` | 2092 | 614 | 0.294 | 186 | 152 | 0.815 | 147 | 173 | 1.175 | **REGRESSION** |  |
| `unconfounded_xy` | 30.00 | 0.796 | 0.027 | 1.00 | 0.186 | 0.186 | 1.00 | 0.237 | 0.237 | ok |  |

## Regressions

* `enum_lower/iv_single_z1`: 3.42 ms vs 3.00 ms (× scale 1.000): ratio 1.141 > 1.10
* `enum_lower/iv_y3_true`: 26.84 ms vs 20.00 ms (× scale 1.000): ratio 1.342 > 1.10
* `enum_upper/iv_yx_order`: 2.36 ms vs 2.00 ms (× scale 1.000): ratio 1.180 > 1.10
* `enum_upper/two_ivs`: 173 ms vs 147 ms (× scale 1.000): ratio 1.175 > 1.10

## Informational (no 1.1.0 baseline; not gated)

Corpus cases added after the 1.1.0 baseline, e.g. the card X1 observation regimes, which 1.1.0 cannot express.

| case | e2e 2.0 (ms) | lower 2.0 (ms) | upper 2.0 (ms) |
|---|---:|---:|---:|
| `iv_bivariate` | 5.67 | 3.18 | 1.77 |
| `iv_experimental_arm` | 6.53 | 2.21 | 2.01 |
| `iv_missing_cell` | 5.03 | 1.78 | 1.54 |
| `iv_missing_x1_z1` | 3.24 | 1.18 | 1.06 |
