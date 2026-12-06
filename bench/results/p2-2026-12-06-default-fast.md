# Benchmarks vs causaloptim 1.1.0: 2026-12-06

Written by `bench/compare` (card P1; gates from proposal §4.3, case set from decision D10). Do not edit by hand.

* **Machine (2.0):** AMD Ryzen 7 4800H with Radeon Graphics, 16 logical cores, linux
* **Baseline (1.1.0):** `bench/baseline-1.1.0.json`, AMD Ryzen 7 4800H with Radeon Graphics, 16 logical cores, 30.8 GB; R version 4.5.3 (2026-03-11); causaloptim 1.1.0, rcdd 1.6.1, igraph 2.1.4; generated 2026-12-05 08:11:52 CET
* **Command:** `bench/compare --subset fast --criterion target/p2-fast-default --criterion target/p2-fast-default-2 --out target/p2-fast-default-combined.md`
* **Criterion output:** `target/p2-fast-default`, `target/p2-fast-default-2` (2 runs; per benchmark the minimum of the per-run medians)
* **Subset:** fast (13 cases, 35 checks); **tolerance:** 10 %; **baseline scale:** 1.000 (fixed: reference machine)

**Gate: PASS.** 35 checks at or below 1.1.0, 0 within the noise tolerance, 0 regressions.

* worst `e2e` ratio: 0.583 (`iv_z4`)
* worst `enum_lower` ratio: 0.912 (`iv_y3_true`)
* worst `enum_upper` ratio: 0.990 (`iv_y3_true`)

Ratio = 2.0 / (1.1.0 × scale). `e2e`: 2.0 parse → bounds (one `co_bounds::solve` with the default backend `AutoBackend`, i.e. cddlib, or cddlib/lrslib per dual polyhedron in a build with the `lrs` feature; observable constraints included) vs 1.1.0 `create_causalmodel + create_linearcausalproblem + optimize_effect_2`. `lower`/`upper`: co-poly's enumeration path `h_to_v_with` (duplicate-row removal, backend selection, H→V) on the stored dual H-representation vs rcdd `scdd` on the same matrix (`dual.min` / `dual.max`). 1.1.0 times are medians of 5 `system.time` runs, so values of a few ms are at R's 1 ms timer resolution.

| case | e2e 1.1.0 (ms) | e2e 2.0 (ms) | ratio | lower scdd (ms) | lower 2.0 (ms) | ratio | upper scdd (ms) | upper 2.0 (ms) | ratio | verdict | note |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---|
| `hyperarc_iv` | 60.00 | 5.12 | 0.085 | 2.00 | 1.64 | 0.819 | 2.00 | 1.61 | 0.807 | ok |  |
| `iv_ate` | 92.00 | 5.76 | 0.063 | 3.00 | 2.16 | 0.718 | 2.00 | 1.77 | 0.884 | ok |  |
| `iv_contaminated` | 163 | 0.034 | 0.000 | | | | | | | ok | expected error: both fail; time to the diagnostic |
| `iv_monotone` | 75.00 | 3.38 | 0.045 | 2.00 | 1.14 | 0.571 | 2.00 | 1.15 | 0.577 | ok |  |
| `iv_y3_true` | 360 | 57.62 | 0.160 | 20.00 | 18.23 | 0.912 | 15.00 | 14.86 | 0.990 | ok |  |
| `iv_z4` | 978 | 570 | 0.583 | 190 | 163 | 0.856 | 152 | 139 | 0.915 | ok |  |
| `med_nde` | 308 | 6.61 | 0.021 | 8.00 | 2.75 | 0.344 | 8.00 | 2.52 | 0.315 | ok |  |
| `med_nde_arvid` | 259 | 4.53 | 0.018 | 5.00 | 1.72 | 0.345 | 5.00 | 1.68 | 0.337 | ok |  |
| `med_xleft_implicit` | 155 | 4.36 | 0.028 | | | | | | | ok | path completion: 1.1.0 fails (time to the error), 2.0 solves it |
| `mr_ternary_iv` | 264 | 35.92 | 0.136 | 18.00 | 15.17 | 0.843 | 13.00 | 11.38 | 0.875 | ok |  |
| `ods_iv` | 355 | 9.40 | 0.026 | 10.00 | 4.58 | 0.458 | 7.00 | 3.01 | 0.430 | ok |  |
| `rj_med_cde0` | 286 | 7.63 | 0.027 | 6.00 | 3.20 | 0.533 | 6.00 | 3.35 | 0.558 | ok |  |
| `two_ivs` | 2092 | 387 | 0.185 | 186 | 162 | 0.869 | 147 | 118 | 0.801 | ok |  |
