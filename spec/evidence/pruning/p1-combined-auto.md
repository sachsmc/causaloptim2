# Benchmarks vs causaloptim 1.1.0: 2026-12-11

Written by `bench/compare` (card P1; gates from proposal §4.3, case set from decision D10). Do not edit by hand.

* **Machine (2.0):** AMD Ryzen 7 4800H with Radeon Graphics, 16 logical cores, linux
* **Baseline (1.1.0):** `bench/baseline-1.1.0.json`, AMD Ryzen 7 4800H with Radeon Graphics, 16 logical cores, 30.8 GB; R version 4.5.3 (2026-03-11); causaloptim 1.1.0, rcdd 1.6.1, igraph 2.1.4; generated 2026-12-05 08:11:52 CET
* **Command:** `bench/compare --criterion target/pruning/criterion-full1 --criterion target/pruning/criterion-repeat --criterion target/pruning/criterion-repeat2 --scale auto --out target/pruning/p1-combined-auto.md --json target/pruning/p1-combined-auto.json`
* **Criterion output:** `target/pruning/criterion-full1`, `target/pruning/criterion-repeat`, `target/pruning/criterion-repeat2` (3 runs; per benchmark the minimum of the per-run medians)
* **Subset:** all (38 cases, 106 checks); **tolerance:** 10 %; **baseline scale:** 1.146 (auto: calibration 1.05 ms here / 0.92 ms on the reference machine)

**Gate: PASS.** 105 checks at or below 1.1.0, 1 within the noise tolerance, 0 regressions.

* worst `e2e` ratio: 0.366 (`iv_z4`)
* worst `enum_lower` ratio: 0.827 (`confounded_x3_2v1`)
* worst `enum_upper` ratio: 1.029 (`iv_yx_order`)

Ratio = 2.0 / (1.1.0 × scale). `e2e`: 2.0 parse → bounds (one `co_bounds::solve` with the default backend `AutoBackend`, i.e. cddlib, or cddlib/lrslib per dual polyhedron in a build with the `lrs` feature; observable constraints included) vs 1.1.0 `create_causalmodel + create_linearcausalproblem + optimize_effect_2`. `lower`/`upper`: co-poly's enumeration path `h_to_v_with` (duplicate-row removal, backend selection, H→V) on the stored dual H-representation vs rcdd `scdd` on the same matrix (`dual.min` / `dual.max`). 1.1.0 times are medians of 5 `system.time` runs, so values of a few ms are at R's 1 ms timer resolution.

| case | e2e 1.1.0 (ms) | e2e 2.0 (ms) | ratio | lower scdd (ms) | lower 2.0 (ms) | ratio | upper scdd (ms) | upper 2.0 (ms) | ratio | verdict | note |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---|
| `confounded_x3_1v0` | 53.00 | 2.35 | 0.039 | 2.00 | 0.999 | 0.436 | 2.00 | 0.837 | 0.365 | ok |  |
| `confounded_x3_2v0` | 52.00 | 2.35 | 0.040 | 2.00 | 1.80 | 0.784 | 2.00 | 0.889 | 0.388 | ok |  |
| `confounded_x3_2v1` | 49.00 | 2.26 | 0.040 | 2.00 | 1.90 | 0.827 | 2.00 | 0.899 | 0.392 | ok |  |
| `confounded_xy` | 28.00 | 1.02 | 0.032 | 1.00 | 0.374 | 0.326 | 1.00 | 0.603 | 0.526 | ok |  |
| `hyperarc_iv` | 60.00 | 4.33 | 0.063 | 2.00 | 1.53 | 0.668 | 2.00 | 1.83 | 0.800 | ok |  |
| `interventional_direct` | 464 | 6.29 | 0.012 | 8.00 | 2.51 | 0.274 | 7.00 | 2.28 | 0.285 | ok | 1.1.0 mis-completes the query (D4); 2.0 solves the correct query from the co-bounds fixture (marginal observation regime) |
| `iv_ate` | 92.00 | 5.99 | 0.057 | 3.00 | 2.11 | 0.613 | 2.00 | 1.59 | 0.695 | ok |  |
| `iv_complier_defier` | 127 | 3.60 | 0.025 | 2.00 | 1.72 | 0.750 | 2.00 | 1.06 | 0.461 | ok |  |
| `iv_contaminated` | 163 | 0.032 | 0.000 | | | | | | | ok | expected error: both fail; time to the diagnostic |
| `iv_med_explicit` | 1591 | 58.59 | 0.032 | 136 | 18.70 | 0.120 | 150 | 22.23 | 0.129 | ok |  |
| `iv_med_implicit` | 1143 | 57.52 | 0.044 | | | | | | | ok | path completion: 1.1.0 fails (time to the error), 2.0 solves it |
| `iv_monotone` | 75.00 | 2.78 | 0.032 | 2.00 | 1.09 | 0.475 | 2.00 | 0.939 | 0.410 | ok |  |
| `iv_single_z1` | 78.00 | 5.21 | 0.058 | 3.00 | 2.14 | 0.623 | 2.00 | 1.61 | 0.703 | ok |  |
| `iv_treated_nonlinear` | 71.00 | 0.042 | 0.001 | | | | | | | ok | expected error: both fail; time to the diagnostic |
| `iv_y3_eff1` | 366 | 56.11 | 0.134 | 20.00 | 16.46 | 0.718 | 15.00 | 11.66 | 0.678 | ok |  |
| `iv_y3_eff2` | 378 | 42.62 | 0.098 | 20.00 | 17.73 | 0.774 | 16.00 | 12.14 | 0.662 | ok |  |
| `iv_y3_true` | 360 | 34.68 | 0.084 | 20.00 | 18.30 | 0.798 | 15.00 | 12.82 | 0.745 | ok |  |
| `iv_yx_order` | 167 | 4.40 | 0.023 | 2.00 | 1.52 | 0.664 | 2.00 | 2.36 | 1.029 | noise (≤ tolerance) |  |
| `iv_z4` | 978 | 410 | 0.366 | 190 | 161 | 0.740 | 152 | 105 | 0.602 | ok |  |
| `meas_error_outcome` | 52.00 | 1.34 | 0.023 | 1.00 | 0.406 | 0.354 | 1.00 | 0.330 | 0.287 | ok | 2.0 runs the co-bounds fixture (marginal observation regime; no corpus .cobound) |
| `med_cde` | 308 | 7.70 | 0.022 | 8.00 | 3.39 | 0.370 | 7.00 | 2.66 | 0.332 | ok |  |
| `med_cde_mono` | 97.00 | 3.39 | 0.030 | 2.00 | 1.09 | 0.475 | 2.00 | 1.07 | 0.465 | ok |  |
| `med_nde` | 308 | 6.05 | 0.017 | 8.00 | 4.56 | 0.497 | 8.00 | 2.30 | 0.250 | ok |  |
| `med_nde_arvid` | 259 | 4.15 | 0.014 | 5.00 | 2.73 | 0.476 | 5.00 | 1.63 | 0.284 | ok |  |
| `med_nde_mono` | 113 | 2.75 | 0.021 | 2.00 | 0.899 | 0.392 | 3.00 | 0.853 | 0.248 | ok |  |
| `med_total` | 236 | 4.24 | 0.016 | 7.00 | 1.49 | 0.186 | 7.00 | 1.46 | 0.183 | ok |  |
| `med_total_alt` | 234 | 4.45 | 0.017 | 7.00 | 1.56 | 0.194 | 8.00 | 1.47 | 0.161 | ok |  |
| `med_xleft_explicit` | 225 | 5.78 | 0.022 | 7.00 | 1.54 | 0.192 | 8.00 | 1.48 | 0.161 | ok |  |
| `med_xleft_implicit` | 155 | 3.98 | 0.022 | | | | | | | ok | path completion: 1.1.0 fails (time to the error), 2.0 solves it |
| `mr_ternary_iv` | 264 | 38.77 | 0.128 | 18.00 | 14.20 | 0.688 | 13.00 | 10.18 | 0.683 | ok |  |
| `ods_case_control` | 62.00 | 1.05 | 0.015 | 2.00 | 0.398 | 0.173 | 1.00 | 0.646 | 0.564 | ok |  |
| `ods_iv` | 355 | 9.45 | 0.023 | 10.00 | 4.33 | 0.378 | 7.00 | 4.68 | 0.583 | ok |  |
| `rj_med_cde0` | 286 | 7.50 | 0.023 | 6.00 | 3.23 | 0.470 | 6.00 | 3.83 | 0.556 | ok |  |
| `rj_med_cde1` | 256 | 8.00 | 0.027 | 6.00 | 5.50 | 0.800 | 6.00 | 2.92 | 0.424 | ok |  |
| `rj_med_nde0` | 266 | 6.17 | 0.020 | 6.00 | 2.98 | 0.433 | 6.00 | 2.15 | 0.312 | ok |  |
| `rj_med_nde1` | 266 | 6.74 | 0.022 | 7.00 | 2.60 | 0.324 | 7.00 | 2.81 | 0.350 | ok |  |
| `two_ivs` | 2092 | 614 | 0.256 | 186 | 152 | 0.711 | 147 | 168 | 0.997 | ok |  |
| `unconfounded_xy` | 30.00 | 0.796 | 0.023 | 1.00 | 0.186 | 0.162 | 1.00 | 0.237 | 0.207 | ok |  |

## Informational (no 1.1.0 baseline; not gated)

Corpus cases added after the 1.1.0 baseline, e.g. the card X1 observation regimes, which 1.1.0 cannot express.

| case | e2e 2.0 (ms) | lower 2.0 (ms) | upper 2.0 (ms) |
|---|---:|---:|---:|
| `iv_bivariate` | 5.67 | 3.18 | 1.77 |
| `iv_experimental_arm` | 6.53 | 2.21 | 2.01 |
| `iv_missing_cell` | 5.03 | 1.78 | 1.54 |
| `iv_missing_x1_z1` | 3.24 | 1.18 | 1.06 |
