# Differential testing against causaloptim 1.1.0 (E6)

## Run and outcomes

The historical run used generator version 1, explicit sides, seeds 1000–1899 and 2000–2399, and `--max-p 96`. The stock 1.1.0 model/LP/optimization pipeline was limited to 60 seconds; its 20 evaluation points are exact rational distributions drawn by F3's extractor. Generator version 2 subsequently fixed the smaller `max-p` cap. To preserve the actual version-1 inputs and outputs, `spec/evidence/differential/runs.tar.gz` contains the original problems, stock and alternative 1.x references, comparisons, summaries and triage caches. The compact `run1.jsonl` and `run2.jsonl` are the corresponding per-problem outcome records.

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

The E5 harness passed **296/296 cases**, including all 254 `diff-*` cases, in eight independent process shards with the same per-case assertions. Each shard checked 37 cases; the slowest took 642 seconds. For `diff-253` and `diff-254`, those assertions check 20/20 exact primal-LP optima without observable-constraint parity, not agreement with missing 1.x bounds. The original 42-case C1 certificate suite also passed (1,096 terms, 805 sample points with witnesses). The E3 and C1 fixed-baseline suites remain scoped to their original 42 cases; the new differential fixtures are exercised by E5 instead. The post-merge `cargo test --workspace --no-fail-fast` passed with E5 shard 1 selected; two existing slow co-poly tests were ignored. Logs are in `spec/evidence/differential/verification/`. After merging current `master` (which added the covariates, sensitivity and V1/P2/X2 work), `cargo test --workspace --no-fail-fast` (E5 shard 1 selected) and the release properties run (2,000 solved problems per side mode, 8,000 exact points) were repeated and passed; see `post-master-workspace.log` and `post-master-properties.log`. The eight-shard 296/296 E5 run was done before this merge; the merge touched only `co-cli` (`Gen` next to `Covariates`), `co-bounds/src/lib.rs` module list and `Cargo.lock`.

## Reproduction

At the repository root, build `cargo build --release -p co-cli -p co-bounds --example diff_compare`, then extract the historical data with `mkdir -p target/e6 && tar -xzf spec/evidence/differential/runs.tar.gz -C target/e6`. `python3 corpus/tools/diff_run.py --out target/e6/run1 --stages summary` and the analogous run2 command regenerate the outcome summaries. `python3 corpus/tools/diff_triage.py --out target/e6/retriage.json target/e6/run1 target/e6/run2 --jobs 6` regenerates the automated triage; add the two independently recorded original-model classifications described above. `python3 corpus/tools/diff_cases.py` rebuilds corpus fixtures from the extracted reference files and, for the reduced cases, the R driver. The full E5 test is `cargo test --release -p co-bounds --test corpus -- --nocapture`; alternatively run `CO_CORPUS_SHARDS=8 CO_CORPUS_SHARD=N` for each N from 0 to 7, in independent processes. A sharded run cannot update the corpus timing report.
