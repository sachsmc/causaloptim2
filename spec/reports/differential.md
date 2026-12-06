# Differential testing against causaloptim 1.1.0 — preliminary E6 report

**Status: incomplete.** The run meets the numerical sample and property-test targets, but the original hard cases listed below have not all been independently classified and the corpus contains representative reproducers, not one case for each discrepant generated problem. Do not treat this report as completion of E6.

## Run and outcomes

The inherited run used generator version 1, explicit sides, seeds 1000–1899 and 2000–2399, and `--max-p 96`. The 1.x model/LP/optimization pipeline was limited to 60 seconds; 308 of the 1,300 problems timed out. The driver uses stock 1.1.0 for the initial comparison and F3's extractor for 20 rational points. Version 2 fixes the generator's smaller `max-p` cap; this run's cap of 96 does not alter its variable-count range.

| Outcome | Problems |
|---|---:|
| Both solve: terms and observable constraints agree; lower and upper agree at all 20 points | 635 |
| Both reject | 110 |
| Only 2.0 solves | 230 |
| Equal values at 20 points but terms or observable constraints differ | 7 |
| Some bound value differs | 5 |
| 2.0 comparison timed out | 5 |
| 1.x timed out | 308 |

Four of the five 2.0 comparison timeouts were rerun with observable-constraint computation disabled: their bounds and terms agree at all 20 points, but observable constraints were not compared. `gen-1075` still timed out. These four partial results are not included in the 635 full comparisons. The individual original records and automated triage are in `spec/evidence/differential/{run1,run2}.jsonl` and `triage.json`; `corpus/tools/diff_run.py` and `diff_triage.py` describe their generation. Triage references created with `--relax-checks` modify 1.x query checks and are **not** stock 1.x results.

## Discrepancy triage — provisional

The automated triage assigns the 247 potential discrepancies (230 + 7 + 5 + 5) as follows; counts are per generated problem, not distinct root causes. They require further independent review.

| Class / explanation | Count |
|---|---:|
| 1.x bug: condition-6 check crashes | 153 |
| 1.x bug: non-binary monotone-edge handling | 13 |
| 1.x bug: path completion rejected | 2 |
| 1.x bug: empty bounds, zero objective | 20 |
| Spec-defined difference: left-side intervention check | 53 |
| Confirmed 2.0 bug | 0 |
| Unexplained or incomplete comparison | 6 |

The zero-objective classifications use the compiled objective's exact coefficients, not merely sampled zeros. Multiple bugs can occur in one case; the triage chooses one primary cause. `diff-1` through `diff-7` cover representative graph-check, path, monotonicity and empty-bound cases. The expected files for relaxed, explicitly nested or rewritten-monotonicity runs are alternative references, not stock outputs; their provenance is recorded in each `differential` block.

`gen-1075` has a nonzero 2.0 objective (12 of 96 coefficients); stock 1.x returned empty bounds. A reduced model preserving this behavior is `diff-6`: 1.x on its explicitly nested query agrees exactly with 2.0 at all 20 points. The original 2.0 solve still exceeds the comparison timeout, so this is evidence for, not a completed verification of, the original case. `gen-2185` is rejected by stock 1.x with `invalid argument type`; its reduced reproducer `diff-7` matches 2.0 when the two graph checks are relaxed, but the relaxed original timed out. The other four incomplete comparisons were value-matched with constraints disabled as described above. No classification of those six as fully verified is claimed.

## Properties

On the current generator, `cargo test --release -p co-bounds --test properties -- --nocapture --test-threads=1` passed with **2,000 solved problems for each side mode** (4,000 total), testing validity and exact primal-LP tightness at a dense and a sparse rational point for each problem (8,000 points). The run deliberately limits this suite to at most four variables, 16 observable cells and 64 response types for tractability; automatic-side expansion over the cap is rejected and replaced by another generated problem. It is not a coverage claim for all models up to the generator's default limit. Monotonicity occurred in 507 automatic and 459 explicit problems in the initial generated batches. The random proptest stream is not seeded by this invocation; proptest and seed-based top-ups report failures with their generated model.

`cargo test -p co-bounds --test corpus -- --nocapture` passed 45/45 runnable cases after adding the seven E6 cases. A subsequent `cargo test --workspace --no-fail-fast` failed in the co-model report snapshot and co-query's hard-coded count; both were fixed and their individual test targets passed. The complete workspace suite has not yet been rerun after those fixes (two existing co-poly slow tests are ignored by default).

## Remaining work

1. Finish classification of the original six incomplete cases, including exact observable-constraint comparison for the four partial retries, and check the provisional automated classifications independently.
2. Add every discrepant generated problem as its own corpus case, or obtain an explicit scope decision allowing representative root-cause reproducers. The current seven cases do not meet that literal requirement.
3. Run the E5 harness on all added cases, rerun the complete workspace suite, and replace this preliminary report with verified class counts.
