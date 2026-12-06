# Benchmarks vs causaloptim 1.1.0: 2026-12-06

Written by `bench/compare` (card P1; gates from proposal §4.3, case set from decision D10). Do not edit by hand.

* **Machine (2.0):** AMD Ryzen 7 4800H with Radeon Graphics, 16 logical cores, linux
* **Baseline (1.1.0):** `bench/baseline-1.1.0.json`, AMD Ryzen 7 4800H with Radeon Graphics, 16 logical cores, 30.8 GB; R version 4.5.3 (2026-03-11); causaloptim 1.1.0, rcdd 1.6.1, igraph 2.1.4; generated 2026-12-05 08:11:52 CET
* **Command:** `bench/compare --subset fast --criterion target/p2-x1-default-fast --out target/p2-x1-default-fast.md --json target/p2-x1-default-fast.json`
* **Criterion output:** `target/p2-x1-default-fast` (median of the samples)
* **Subset:** fast (13 cases, 35 checks); **tolerance:** 10 %; **baseline scale:** 1.000 (fixed: reference machine)

**Gate: PASS.** 35 checks at or below 1.1.0, 0 within the noise tolerance, 0 regressions.

* worst `e2e` ratio: 0.378 (`iv_z4`)
* worst `enum_lower` ratio: 0.843 (`iv_y3_true`)
* worst `enum_upper` ratio: 0.828 (`iv_ate`)

Ratio = 2.0 / (1.1.0 × scale). `e2e`: 2.0 parse → bounds (one `co_bounds::solve` with the default backend `AutoBackend`, i.e. cddlib, or cddlib/lrslib per dual polyhedron in a build with the `lrs` feature; observable constraints included) vs 1.1.0 `create_causalmodel + create_linearcausalproblem + optimize_effect_2`. `lower`/`upper`: co-poly's enumeration path `h_to_v_with` (duplicate-row removal, backend selection, H→V) on the stored dual H-representation vs rcdd `scdd` on the same matrix (`dual.min` / `dual.max`). 1.1.0 times are medians of 5 `system.time` runs, so values of a few ms are at R's 1 ms timer resolution.

| case | e2e 1.1.0 (ms) | e2e 2.0 (ms) | ratio | lower scdd (ms) | lower 2.0 (ms) | ratio | upper scdd (ms) | upper 2.0 (ms) | ratio | verdict | note |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---|
| `hyperarc_iv` | 60.00 | 4.39 | 0.073 | 2.00 | 1.50 | 0.752 | 2.00 | 1.53 | 0.765 | ok |  |
| `iv_ate` | 92.00 | 5.23 | 0.057 | 3.00 | 1.99 | 0.664 | 2.00 | 1.66 | 0.828 | ok |  |
| `iv_contaminated` | 163 | 0.034 | 0.000 | | | | | | | ok | expected error: both fail; time to the diagnostic |
| `iv_monotone` | 75.00 | 2.87 | 0.038 | 2.00 | 1.07 | 0.534 | 2.00 | 0.977 | 0.489 | ok |  |
| `iv_y3_true` | 360 | 33.86 | 0.094 | 20.00 | 16.85 | 0.843 | 15.00 | 12.07 | 0.805 | ok |  |
| `iv_z4` | 978 | 370 | 0.378 | 190 | 154 | 0.809 | 152 | 108 | 0.709 | ok |  |
| `med_nde` | 308 | 6.16 | 0.020 | 8.00 | 2.58 | 0.322 | 8.00 | 2.27 | 0.284 | ok |  |
| `med_nde_arvid` | 259 | 4.03 | 0.016 | 5.00 | 1.64 | 0.329 | 5.00 | 1.57 | 0.314 | ok |  |
| `med_xleft_implicit` | 155 | 4.18 | 0.027 | | | | | | | ok | path completion: 1.1.0 fails (time to the error), 2.0 solves it |
| `mr_ternary_iv` | 264 | 34.21 | 0.130 | 18.00 | 14.36 | 0.798 | 13.00 | 10.20 | 0.785 | ok |  |
| `ods_iv` | 355 | 8.98 | 0.025 | 10.00 | 4.43 | 0.443 | 7.00 | 2.83 | 0.404 | ok |  |
| `rj_med_cde0` | 286 | 7.11 | 0.025 | 6.00 | 3.09 | 0.516 | 6.00 | 2.83 | 0.472 | ok |  |
| `two_ivs` | 2092 | 363 | 0.173 | 186 | 153 | 0.820 | 147 | 109 | 0.740 | ok |  |
