# Differential testing against causaloptim 1.1.0 (E6)

## Run and outcomes

The historical run used generator version 1, explicit sides, seeds 1000–1899 and 2000–2399, and `--max-p 96`. The stock 1.1.0 model/LP/optimization pipeline was limited to 60 seconds; its 20 evaluation points are exact rational distributions drawn by F3's extractor. Generator version 2 subsequently fixed the smaller `max-p` cap, and the current generator is version 3 (`GENERATOR_VERSION` in `crates/co-gen/src/lib.rs`). To preserve the actual version-1 inputs and outputs, `spec/evidence/differential/runs.tar.gz` contains the original problems, stock and alternative 1.x references, comparisons, summaries and triage caches. The compact `run1.jsonl` and `run2.jsonl` are the corresponding per-problem outcome records.

| Outcome | Problems |
|---|---:|
| Both solve; lower and upper values agree at all 20 points, as do term sets and observable constraints | 639 |
| Both reject | 110 |
| Only 2.0 solves | 230 |
| Values agree at all 20 points, but terms or observable constraints differ | 7 |
| A bound value differs | 5 |
| 2.0 comparison times out | 1 |
| 1.x times out | 308 |
| Total | 1,300 |

The 639 agreements include four originally timed-out comparisons rerun without the optional primal-LP cross-check; their terms, values, model matrices and observable constraints all agree. The comparisons with 1.x use exact arithmetic; count agreement at sample points is not a proof of global equivalence. Modified 1.x references used in triage (`--relax-checks`, explicit nesting, or rewritten monotonicity) are **not stock results**.

## Discrepancy triage

The 243 records in `spec/evidence/differential/triage.json` are counted by generated problem, assigning one primary class; several have secondary causes. The full generated case for each is in `corpus/cases/diff-<n>.*`, mapped by `corpus/tools/diff_cases.json`. Seven additional cases are reduced reproducers and four are the recovered agreements, for 254 `diff-*` cases altogether.

| Primary class / cause | Count |
|---|---:|
| 1.x bug: Condition-6 check crashes | 163 |
| 1.x bug: non-binary monotone-edge handling | 12 |
| 1.x bug: path-completed query rejected | 2 |
| 1.x bug: empty bounds with identically zero objective | 10 |
| Spec-defined difference: left-side intervention check | 55 |
| Spec-defined difference: silent path completion (D4) | 1 |
| Confirmed 2.0 bug in this run | 0 |
| Total | 243 |

The automated triage yields 186 / 55 / 2 (1.x bug / semantic / unexplained). Two manual original-model probes classify the remaining two by root cause only; they **do not** establish full bound or observable-constraint parity:

* `gen-1075` (`diff-253`): stock 1.x has an identically zero objective (0/96 nonzero coefficients); the 2.0 parent-normal objective has 12/96 nonzero coefficients for `N(K(Z=...))`. Stock 1.x returns empty bounds. This is the D4 silent path-completion difference. The explicitly nested reduced case `diff-6` agrees with 1.x at all 20 points; the original explicit-reference run timed out.
* `gen-2185` (`diff-254`): stock 1.x errors at `if(any(!chkpaths))` with `invalid argument type`; 2.0 compiles and solves the original objective. The archived pre-X1 2.0 comparison reports 20/20 exact primal-LP agreements, but the relaxed original 1.x run timed out, so that is not 1.x bound parity. Reduced case `diff-7` agrees at all 20 points after relaxing the two graph checks.

The stock R call stacks/objective and 2.0 compiled-objective outputs are in `spec/evidence/differential/original-probes.txt`; reproduce them with `Rscript corpus/tools/diff_probe.R corpus/cases/diff-253.cobound` (or `diff-254`) and `cargo run --release -p co-bounds --example diff_compile -- corpus/cases/diff-253.cobound` (or `diff-254`). The original cases' corpus references retain the stock errors and test 2.0 bounds against exact primal LPs, with observable constraints disabled; they do not claim 1.x parity. A class count of zero for 2.0 bugs is a finding from this run, not a guarantee of correctness.

## Properties and corpus verification

After merging the X1 observation-regime changes, `cargo test --release -p co-bounds --test properties -- --nocapture --test-threads=1` passed **2,000 solved problems per side mode** (4,000 total), with one dense and one sparse exact rational point per problem (8,000 points). At each point it checks validity `L(Pq) ≤ αᵀq ≤ U(Pq)` and tightness against the exact co-poly primal LP. The deterministic proptest seeds and top-up seeds are recorded in the test. The suite intentionally caps models at four variables, 16 observable cells and 64 response types; it does not establish coverage of every permitted 2–6-variable, 4,096-type model. Automatic-side expansion and non-linear explicit-side queries can be rejected and replaced; rejections are reported by code. The initial 2,000-case batches had 477 and 461 monotonicity-restricted solved models for automatic and explicit sides respectively.

The E5 harness passed **296/296 cases**, including all 254 `diff-*` cases, in eight independent process shards (`CO_CORPUS_SHARDS=8`, `CO_CORPUS_SHARD=0..7`, release build) with the same per-case assertions, **on the tree merged with `master` at ba3ec20 (B2), which includes P3** (LP dominance pruning on by default). Each shard checked 37 cases; the slowest took 565 s (shard 7, `diff-253`) and 457 s (shard 0, `diff-254`); the other six took 10–18 s. For `diff-253` and `diff-254`, those assertions check 20/20 exact primal-LP optima without observable-constraint parity, not agreement with missing 1.x bounds. For these two `stock_error_primal` cases the harness also sets `prune: false`: the primal-LP check evaluates the bound at exact points and needs no minimal term list, while P3's LP dominance pruning of `diff-253`'s 46,656 upper-bound terms did not finish in 55 minutes (unpruned: about 7.5 minutes). Every other case runs with the default options, pruning included.

On that merged tree, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace --no-fail-fast` (E5 shard 1 selected; 73 test binaries, 0 failed) passed, and the release properties run was repeated: 2,000 solved problems per side mode, 8,000 exact points (`properties.log`). The original 42-case C1 certificate suite is unchanged (`cert-corpus.log`). Two tests added by other cards iterate over all of `corpus/cases`; they were scoped so that the 254 generated cases do not run through them: `reductions_acceptance` then skipped `diff-*` (this was narrowed later to only `diff-253`/`diff-254`, see the next section), and `sharpness_labels` does not require guarantee labels for `diff-*` models. The E3 and C1 fixed-baseline suites likewise stay scoped to their original 42 cases; the new differential fixtures are exercised by E5 instead. Logs are in `spec/evidence/differential/verification/` (`shard-0..7.log`, `shards.log`, `workspace.log`, `properties.log`, `fmt.log`, `clippy.log`, `status.log`).

## Slow suite (opt-in) and default-run times

`diff-253` and `diff-254` (`differential.reference = stock_error_primal`, ~46k-term bounds) are out of the default E5 run. `crates/co-bounds/tests/corpus.rs` selects cases with `CO_SLOW_CORPUS`:

| Command | Cases | Wall time (release, this machine) |
|---|---|---|
| `cargo test --release -p co-bounds --test corpus` (default) | 294 | **70 s** single process (44 s per shard with `CO_CORPUS_SHARDS=2`) |
| `CO_SLOW_CORPUS=1 CO_CORPUS_SHARDS=2 CO_CORPUS_SHARD=<0 or 1> cargo test --release -p co-bounds --test corpus` | 2 | 776 s and 562 s (one case per shard) |
| `CO_SLOW_CORPUS=all cargo test --release -p co-bounds --test corpus` | 296 | 980 s single process (before this change the only mode: ~980 s) |

The harness asserts 296 cases in the directory, 2 slow cases, and 294 / 2 / 296 selected cases in the three modes, so a shrinking corpus fails in every mode; sharding applies to the selected set. The slow cases keep `prune: false` and `observable_constraints: false` (exact primal-LP check). `reductions_acceptance` now skips only these two cases (`CO_REDUCTIONS_SLOW=1` includes them) instead of all 254 `diff-*` cases, so ~252 differential cases get the three-way check by default: 345 s in release, 535 s in debug (`reductions-narrowed-*.log`). Logs: `spec/evidence/differential/verification/corpus-*.log`.

## R-driver smoke run

`cargo test` does not exercise the R and Python tooling, so a fresh differential run is part of the verification. `python3 corpus/tools/diff_run.py --out target/smoke --seed 7777 --count 40 --gen-args "--max-p 96" --jobs 6` on the merged tree (the driver's `main()` guard now accepts X3's changed last line of `extract.R`, as does `extract_fixtures.R`) gave 40 problems and 0 driver errors: 22 agree exactly (terms, 20 points, observable constraints); 5 are rejected by both; 7 are solved only by 2.0 (all 1.x graph-check rejections: "invalid argument type" or "children on the leftside"); 1 has equal values with the D-OC1 observable-constraint difference; 5 are 1.x timeouts (`spec/evidence/differential/verification/driver-smoke-summary.json`). `diff_compare` solves with `prune: false` by default, as the recorded runs did, because P3's LP pruning took over 15 minutes on one of these problems (`gen-7795`; 3 s without it); `--prune` enables it.

## Reproduction

At the repository root, build `cargo build --release -p co-cli -p co-bounds --example diff_compare`, then extract the historical data with `mkdir -p target/e6 && tar -xzf spec/evidence/differential/runs.tar.gz -C target/e6`. `python3 corpus/tools/diff_run.py --out target/e6/run1 --stages summary` and the analogous run2 command regenerate the outcome summaries. `python3 corpus/tools/diff_triage.py --out target/e6/retriage.json target/e6/run1 target/e6/run2 --jobs 6` regenerates the automated triage; add the two independently recorded original-model classifications described above. `python3 corpus/tools/diff_cases.py` rebuilds corpus fixtures from the extracted reference files and, for the reduced cases, the R driver. The default E5 test (294 cases) is `cargo test --release -p co-bounds --test corpus -- --nocapture`; the full 296-case E5 test is the same command with `CO_SLOW_CORPUS=all` (or run the slow suite alone with `CO_SLOW_CORPUS=1`). In any mode, `CO_CORPUS_SHARDS=8 CO_CORPUS_SHARD=N` for each N from 0 to 7, in independent processes, shards the selected cases. A sharded run cannot update the corpus timing report.
