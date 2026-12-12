# Dominance pruning performance

## Baseline profile (P3, before P4 changes)

Reproduce the baseline on an isolated copy of commit `ba3ec20`: copy `crates/co-bounds/examples/pruning_profile.rs` and the fixtures from `spec/evidence/pruning/` into that copy, then run `cargo run --release -p co-bounds --example pruning_profile -- spec/evidence/pruning/gen-7795.cobound`. The profiler solves without pruning then runs the original `prune_bound` on each side with a backend that logs LP dimensions and aborts after three LP completions per side. Wall times on the shared host, one run; the abort is intentional, not a full prune result. The fixture is E6's generated smoke model.

* `gen-7795`: unpruned solve 1.511 s; 40 merged response columns, 64 observable rows, 0 general constraint rows; 256 lower and 4,096 upper terms. The first three lower dominance LPs each had 41 variables, 296 constraint rows, and 12,432 rational matrix entries; `CddBackend::lp` including exact GMP solving and exact optimality verification took 0.028, 0.025, and 0.026 s, respectively. Four attempted calls on the lower side took 0.118 s including setup and the cap abort. The first three upper LPs each had 41 variables, 4,136 rows, and 173,712 entries; exact solve and verification took 0.248, 0.228, and 0.230 s, respectively. Four attempted calls on the upper side took 1.218 s including setup and cap abort. Up to 256 and 4,096 term LPs, respectively, may be needed, plus feasibility LPs when no feasible witness is found. E6 reported >15 minutes for the full prune; this bounded experiment does not independently measure that runtime. Raw log: `spec/evidence/pruning/gen-independent-profile.log`.
* Each LP reconstructs the same 40 nonnegativity rows and simplex equality and compares a candidate against nearly all remaining terms; dense BigRational differences and conversion to cddlib rationals are repeated. Exact witnesses are searched afresh per side, and the public backend has no warm-start interface. The observed number of completed LPs is three per side, not a full-run count.
* `diff-253` (E6 fixture, `--no-observables`): unpruned solve 721.875 s under load; 72 merged columns, 96 observable rows, 0 general constraint rows and 64/46,656 lower/upper terms. All 64 lower terms were certified active with **zero LPs** in 0.002 s. The first three upper dominance LPs had 73 variables, 46,728 rows and 3,457,872 rational entries apiece. Their exact GMP solves plus exact verification took 6.407, 5.894 and 5.738 s; total upper pruning until the intentionally aborted fourth call was 33.844 s including substitution, witnesses and matrix construction. There can be up to 46,656 upper LPs; the full run was not measured. The first three rebuild essentially the same simplex and 46,655 competing-term rows. The upper-side estimate is 161,330,476,032 rational cells before deletions; both sides total 161,331,120,128. The warning threshold would skip before these allocations. Raw log: `spec/evidence/pruning/diff-baseline-profile.log`.

## P4 design and checks

* An exact pairwise certificate checks the candidate against each currently retained term at every response-simplex vertex; dominance on the full simplex implies dominance on its constrained subset. The candidate is removed in the original sequential order. Thus tied alternatives retain the same last representative as P3, and unresolved candidates still use the original exact LP. `pairwise_certificates_avoid_lps_and_keep_last_tie` exercises both max and min cases using a backend that errors on any LP: the two deletions are certified without LP calls. The existing witness search already supports strict-activity early exits; no backend warm-start interface exists. Scaling terms was not used because scaling an affine bound term changes the bound in general.
* Both sides are budgeted together **before** entering `prune_bound`, including substitution and witness setup. The estimate and limitations are specified in `spec/api.md`. If it exceeds the budget, neither side is pruned, `prune` in provenance is false, and `W302` is emitted. The estimate is a deterministic matrix-work guard, not an exact runtime limit; a single unusually difficult exact LP can still be costly.
* On `gen-7795`, three alternating release CLI runs on the shared machine took 1.560, 1.627 and 1.559 s without pruning; the default took 1.551, 1.589 and 1.570 s. All six returned identical unpruned terms (256/4096); all three default runs reported W302 and the budget-exceeded provenance reason. The estimate was 714,706,944 cells versus the default 4,000,000. Raw results and warning: `spec/evidence/pruning/gen-timing.jsonl` and `gen-warnings.log`.
* Compared the P3 `ba3ec20` CLI built from `git archive ba3ec20` to this branch's release CLI, with `--prune` on both: all 40 solvable corpus cases in this checkout have byte-identical canonical JSON lower/upper bounds; neither side skipped pruning. Hashes and reproduction script are in `spec/evidence/pruning/terms-compare.log` and `compare_terms.py`. `CO_REDUCTIONS_REPORT=1 cargo test -p co-bounds --release --test reductions_acceptance -- --nocapture` passed; `bench/results/reductions-acceptance.md` was unchanged, including all term counts. E6 has not merged, so its 254 `diff-*` cases are not part of these 40; they must not be represented as covered by this check.
* E6's unmerged `diff_compare` remains `prune: false` by default to preserve historical reference-comparison behavior; changing it here would touch an unmerged sibling branch and cannot be verified until E6 lands.
* B5 merged during P4. The Python adapter was regenerated from the R dispatch; `co.solve` and `Model.solve` accept `prune_budget`. The seven budget-specific Python tests pass, including W302, both unpruned bounds, invalid inputs, NumPy integer input and the subprocess timeout path. Python's default suite passed 66 tests with 16 explicitly slow cases skipped; its Python/R corpus cross-check gave 38 identical results and two matching errors.

## Measured P3/P4 pruning work across the corpus

Release CLIs were built from isolated `git archive` copies of P3 `ba3ec20` and P4 `996666c`, with separate Cargo target directories. Benchmark-only instrumentation in each copy times the actual `prune_bound` calls in the solve pipeline and counts **feasibility LPs**, **dominance LPs**, and P4 candidate removals by the pairwise certificate; tracked production code was not changed. Each number below is one shared-host wall-clock observation, with P3/P4 execution order alternated between cases. Times sum lower and upper `prune_bound` calls, including substitution, witness search, LP construction/solve and instrumentation, but exclude enumeration, the budget preflight and the rest of solve. Sub-millisecond differences and aggregate differences are not reliable speedup estimates. Raw per-side nanosecond measurements, LP candidate indices, output hashes, exact models and reproduction scripts are in `spec/evidence/pruning/corpus-measurements.jsonl`, `additional-measurements.jsonl`, `measure_corpus.py`, and `measure_additional.py`.

All **46** cases below actually pruned on both versions: the 40 solvable cases from `corpus/cases` and its two fixture models, plus all six separately maintained `corpus/relaxation` models. All canonical lower/upper output hashes agree between versions. In **every row**, both sides together used **0 P3 dominance LPs, 0 P4 dominance LPs and 0 P4 pairwise certificates**, so the measured pairwise pre-filter LPs avoided are **0**, not the number of terms or the budget estimate. Both versions also used **0 feasibility LPs** on every row. Witness search resolved these cases before pairwise filtering could help. Across all 46 cases the single-run summed pruning times were 77.469 ms (P3) and 76.153 ms (P4), including 56.306/55.548 ms in witness search and 19.348/19.003 ms in substitution; the remainder is other pruning work and measurement overhead. These observations do not demonstrate a pairwise speedup on this corpus.

| Case | P3 pruning ms | P4 pruning ms | P3/P4 dominance LPs; pairwise avoided |
|---|---:|---:|---:|
| confounded_x3_1v0 | 0.030 | 0.027 | 0/0; 0 |
| confounded_x3_2v0 | 0.030 | 0.029 | 0/0; 0 |
| confounded_x3_2v1 | 0.030 | 0.029 | 0/0; 0 |
| confounded_xy | 0.040 | 0.026 | 0/0; 0 |
| hyperarc_iv | 0.093 | 0.088 | 0/0; 0 |
| interventional_direct | 0.121 | 0.122 | 0/0; 0 |
| iv_ate | 0.279 | 0.273 | 0/0; 0 |
| iv_bivariate | 0.459 | 0.440 | 0/0; 0 |
| iv_complier_defier | 0.031 | 0.030 | 0/0; 0 |
| iv_experimental_arm | 0.131 | 0.114 | 0/0; 0 |
| iv_med_explicit | 0.684 | 0.655 | 0/0; 0 |
| iv_med_implicit | 0.645 | 0.661 | 0/0; 0 |
| iv_missing_cell | 0.283 | 0.258 | 0/0; 0 |
| iv_missing_x1_z1 | 0.121 | 0.061 | 0/0; 0 |
| iv_monotone | 0.034 | 0.039 | 0/0; 0 |
| iv_single_z1 | 0.278 | 0.289 | 0/0; 0 |
| iv_y3_eff1 | 2.460 | 2.478 | 0/0; 0 |
| iv_y3_eff2 | 2.384 | 2.489 | 0/0; 0 |
| iv_y3_true | 2.351 | 2.427 | 0/0; 0 |
| iv_yx_order | 0.093 | 0.088 | 0/0; 0 |
| iv_z4 | 19.886 | 19.446 | 0/0; 0 |
| meas_error_outcome | 0.061 | 0.036 | 0/0; 0 |
| med_cde | 0.096 | 0.079 | 0/0; 0 |
| med_cde_mono | 0.040 | 0.036 | 0/0; 0 |
| med_nde | 0.126 | 0.134 | 0/0; 0 |
| med_nde_arvid | 0.095 | 0.050 | 0/0; 0 |
| med_nde_mono | 0.047 | 0.046 | 0/0; 0 |
| med_total | 0.031 | 0.032 | 0/0; 0 |
| med_total_alt | 0.034 | 0.039 | 0/0; 0 |
| med_xleft_explicit | 0.044 | 0.031 | 0/0; 0 |
| med_xleft_implicit | 0.032 | 0.038 | 0/0; 0 |
| mr_ternary_iv | 3.584 | 3.153 | 0/0; 0 |
| ods_case_control | 0.113 | 0.032 | 0/0; 0 |
| ods_iv | 0.765 | 0.925 | 0/0; 0 |
| rj_med_cde0 | 0.078 | 0.081 | 0/0; 0 |
| rj_med_cde1 | 0.092 | 0.080 | 0/0; 0 |
| rj_med_nde0 | 0.127 | 0.129 | 0/0; 0 |
| rj_med_nde1 | 0.150 | 0.136 | 0/0; 0 |
| two_ivs | 20.703 | 20.790 | 0/0; 0 |
| unconfounded_xy | 0.037 | 0.046 | 0/0; 0 |
| relaxation/bellot_iv_zx | 0.032 | 0.038 | 0/0; 0 |
| relaxation/bellot_iv_zx_joint | 0.030 | 0.037 | 0/0; 0 |
| relaxation/bellot_mediated_chain | 0.039 | 0.041 | 0/0; 0 |
| relaxation/bellot_pair_chain_pns | 0.045 | 0.033 | 0/0; 0 |
| relaxation/bellot_pair_chain_py1 | 0.032 | 0.048 | 0/0; 0 |
| relaxation/bellot_two_ivs | 20.573 | 19.992 | 0/0; 0 |

The two nonlinear corpus queries `iv_contaminated` and `iv_treated_nonlinear` failed as expected before pruning on both versions. The parameterized `corpus/sensitivity/iv_defiers` solved with pruning disabled on both versions, so has no pruning time or LP count. These three exclusions were checked and recorded in `additional-measurements.jsonl`. The E6 `diff-*` corpus is not in this checkout.

To rerun without overwriting evidence or previous builds, choose a fresh directory and fresh output paths; the auxiliary and synthetic scripts use the archived, instrumented binaries built by the first command:

```sh
export PRUNING_MEASURE_WORK="$PWD/target/pruning/measure-rerun"
python3 spec/evidence/pruning/measure_corpus.py target/pruning/rerun-corpus.jsonl
python3 spec/evidence/pruning/measure_additional.py target/pruning/rerun-additional.jsonl spec/evidence/pruning/constrained-iv.cobound
python3 spec/evidence/pruning/run_pairwise_control.py target/pruning/rerun-control.jsonl
```

Two supplementary, explicitly non-corpus controls show what these counters do and do not establish. The constrained-IV fixture from `reductions_acceptance.rs` ran **13/3 lower/upper dominance LPs in both P3 and P4**, with **0 pairwise removals**, and took 37.905/52.810 ms for the two sides combined in these single runs; both emitted identical bound hashes (`additional-constrained-measurements.jsonl`). On a synthetic three-term/two-column tie example adapted from the unit test, P3 executed two dominance LPs per max/min side; P4 directly pairwise-certified those same two candidate indices on each side, executing zero LPs and keeping the same last representative. Single-call max/min pruning times were 0.225/0.102 ms for P3 and 0.053/0.015 ms for P4; this control is not a corpus performance result. Its exact input, raw output, and runner are `pairwise_control.rs`, `pairwise-control.jsonl`, and `run_pairwise_control.py` in the evidence directory.

### `gen-7795` timeout and fallback caveat

The reviewer independently ran the P4 CLI on `gen-7795` with `--prune --prune-budget 18446744073709551615` and a 600-second timeout: it was killed at 600 seconds with exit 124. That observation is reviewer-reported, not a completed pruning time or LP count from the bounded profiler above. **The requested runtime criterion is met for this case only via the default budget fallback**, which skips both pruning calls and returns the unpruned terms with W302; it is not met by a demonstrated completed full prune, nor can the LPs avoided on that unfinished full run be quantified from these measurements. The default-path wall timings above include the entire solve, not a measured full-pruning runtime. `diff-253` likewise has only the explicitly capped P3 profile, not a completed pre/post comparison.

## P1 performance gate

The full Criterion run with default pruning initially **failed** four enumeration-only checks on the busy shared host (worst ratio 1.342; worst end-to-end ratio 0.420). An automatic-calibration comparison combining that full run with targeted repetitions passed all 106 checks (105 at or below baseline, one within 10% tolerance); scale 1.146, worst end-to-end ratio 0.366. The comparison takes the minimum per-benchmark median across available runs, and only the four initially failing checks were repeated, with a second repeat of one check. This is not an independent full-corpus rerun and the passing result must be read with that selection and the original failure in mind. The enumeration benchmarks are independent of pruning; end-to-end uses default `SolveOptions` and pruning enabled. Reports, retry logs and the compact Criterion input archive are under `spec/evidence/pruning/` (`p1-full1.md`, `p1-combined-auto.md`, `p1-repeat*.log`, `criterion-runs.tar.gz`).

The reviewer independently ran the full gate on the merged tree under load around 17: one enumeration-only check failed (`enum_lower/iv_yx_order`, ratio 1.623); all end-to-end checks passed, with worst ratio 0.758. That full rerun does not establish an overall P1 gate pass, despite the selected-retry aggregate above.
