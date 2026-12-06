# Pruning and hyperarc acceptance

Command: `CO_REDUCTIONS_REPORT=1 cargo test -p co-bounds --release --test reductions_acceptance -- --nocapture`

All comparisons use exact rationals. Each random point is an integer-weighted mixture of eight exact LP vertices of the response simplex intersected with all compiled constraints; 32 points per solved case. Hyperarc uses a 10,000,000 work limit. Columns show unpruned → pruned term counts. Sample checks compare reductions against the current unpruned solve, not golden reference values.

| Case | Lower | Upper | Samples | Random | Status |
|---|---:|---:|---:|---:|---|
| confounded_x3_1v0 | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| confounded_x3_2v0 | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| confounded_x3_2v1 | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| confounded_xy | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| hyperarc_iv | 4 → 4 | 4 → 4 | 20 | 32 | pass | 
| interventional_direct | 3 → 3 | 3 → 3 | 20 | 32 | pass | 
| iv_ate | 8 → 8 | 8 → 8 | 21 | 32 | pass | 
| iv_bivariate | 10 → 10 | 10 → 10 | 20 | 32 | pass | 
| iv_complier_defier | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| iv_contaminated | — | — | 0 | 0 | expected unsupported query | 
| iv_experimental_arm | 4 → 4 | 4 → 4 | 21 | 32 | pass | 
| iv_med_explicit | 18 → 18 | 18 → 18 | 20 | 32 | pass | 
| iv_med_implicit | 18 → 18 | 18 → 18 | 20 | 32 | pass | 
| iv_missing_cell | 8 → 8 | 8 → 8 | 20 | 32 | pass | 
| iv_missing_x1_z1 | 2 → 2 | 2 → 2 | 20 | 32 | pass | 
| iv_monotone | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| iv_single_z1 | 8 → 8 | 8 → 8 | 20 | 32 | pass | 
| iv_treated_nonlinear | — | — | 0 | 0 | expected unsupported query | 
| iv_y3_eff1 | 52 → 52 | 52 → 52 | 20 | 32 | pass | 
| iv_y3_eff2 | 52 → 52 | 52 → 52 | 20 | 32 | pass | 
| iv_y3_true | 52 → 52 | 52 → 52 | 20 | 32 | pass | 
| iv_yx_order | 4 → 4 | 4 → 4 | 20 | 32 | pass | 
| iv_z4 | 112 → 112 | 112 → 112 | 20 | 32 | pass | 
| meas_error_outcome | 2 → 2 | 2 → 2 | 20 | 32 | pass | 
| med_cde | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| med_cde_mono | 2 → 2 | 1 → 1 | 20 | 32 | pass | 
| med_nde | 3 → 3 | 3 → 3 | 20 | 32 | pass | 
| med_nde_arvid | 2 → 2 | 2 → 2 | 20 | 32 | pass | 
| med_nde_mono | 4 → 4 | 1 → 1 | 20 | 32 | pass | 
| med_total | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| med_total_alt | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| med_xleft_explicit | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| med_xleft_implicit | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| mr_ternary_iv | 39 → 39 | 39 → 39 | 21 | 32 | pass | 
| ods_case_control | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| ods_iv | 10 → 10 | 10 → 10 | 20 | 32 | pass | 
| rj_med_cde0 | 1 → 1 | 1 → 1 | 21 | 32 | pass | 
| rj_med_cde1 | 1 → 1 | 1 → 1 | 21 | 32 | pass | 
| rj_med_nde0 | 3 → 3 | 3 → 3 | 21 | 32 | pass | 
| rj_med_nde1 | 3 → 3 | 3 → 3 | 21 | 32 | pass | 
| two_ivs | 112 → 112 | 112 → 112 | 20 | 32 | pass | 
| unconfounded_xy | 1 → 1 | 1 → 1 | 20 | 32 | pass | 
| constrained_iv (additional) | 13 → 11 | 6 → 6 | 0 | 32 | pass | 

Completed: 40 corpus cases, 807 corpus sample/extra points, 1312 random feasible points (including additional constrained IV); 0 failed cases.

