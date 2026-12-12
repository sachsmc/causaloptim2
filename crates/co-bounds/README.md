# co-bounds

Symbolic bounds for a `.cobound` model (card E5): the dual construction of causaloptim 1.x `opt_effect`, vertex
enumeration through a pluggable backend, the bound AST of `spec/bound-result.schema.json`, canonical normalization,
exact and `f64` evaluation, observable constraints and provenance. The `causaloptim2` CLI (`crates/co-cli`) is a thin
layer over this crate.

```rust
use co_bounds::{solve, CddBackend, SolveOptions};
let model = co_model::Model::from_path("corpus/cases/iv_ate.cobound")?;
let solved = solve(&model, &SolveOptions::default(), &CddBackend)?;   // feature `cdd`
println!("{}", solved.result.to_json_pretty());                        // bound-result JSON
```

## Pipeline (`solve`)

1. `co_lp::compile`: sides, response types, `OnlyR`, `P`, α, constraint rows `B q (≤|=) d`, merged columns.
2. `dual::DualProblem` per side, in the dual coordinates `y = [y₀, y_P, y_B]`: `y₀ 1 + Pᵀy_P + Bᵀy_B ≤ α`, `y_≤ ≤ 0`
   (lower bound; the upper bound negates). This is `opt_effect` with its normalisation row first, generalised to
   equality and inequality constraint rows.
3. `PolyBackend::h_to_v` (cddlib through co-poly with the `cdd` feature). Each vertex `y` is the term
   `y₀ + d·y_B + p·y_P`; the lower bound is the max of the terms, the upper bound the min.
4. Canonical terms (`normalize::Domain`): the dual polyhedron has a lineality space whenever the observables satisfy
   identities (cells of a stratum sum to one, plus any equations of the model's observable polytope), so a vertex, and
   its term, is only defined modulo those identities. Every term is reduced to the unique representative that is zero
   at the pivots of a reduced basis of the identities, with the pivots on the *last* observables of the engine order
   (the last cell of each stratum). Terms are then sorted (coefficients by symbol, then the constant) and deduplicated.
   Two terms are equal on the model iff their canonical forms are equal, so term-set comparisons do not depend on the
   backend's choice of representative, on row order or on column merging.
5. Observable constraints (`observable`): without constraint rows, V→H of the columns of `P` (1.x
   `create_causalmodel`). With constraint rows the observable set is `{P q : q ≥ 0, 1ᵀq = 1, B q (≤|=) d}`; its valid
   inequalities are, by Farkas' lemma, the images `(y₀ + d·y_B, y_P)` of the recession cone of the lower-bound dual, so
   they are read off the dual's rays and lines and made irredundant by the backend (the corpus harness checks that this
   path equals V→H on every unconstrained case). Facets are reduced modulo the identities and scaled to primitive
   integer vectors. Standard probability constraints are flagged and omitted from the bound result, as in 1.x.
6. `BoundResult` with the observable dictionary (engine order), sharpness label and reasons, `model_used`, and
   provenance (`model_hash` = `sha256:` of the canonical model JSON of `spec/README.md` §4; checked against
   `spec/examples/balke-pearl.cobound` and, through `spec/tools/validate.py`, every corpus case).

## Export (`export`, card B1)

`export::export(&BoundResult, Format, &ExportOptions)` renders a bound result as LaTeX (`P`/`Pr`, `full` or
`subscript` notation, `cases`/`align`, lowercase `max`/`min` unless `uppercase`), MathML, Markdown, plain text (a
report, or `style = 1x` for the 1.x `MAX {...}` strings with 1.x parameter names) and JSON, or generates R
(vectorised; `NAME(data, ...)` takes data-frame columns), Python (NumPy), JavaScript, Stan (a `functions` block,
observables as one `vector p`) and Julia functions `NAME_lower`, `NAME_upper`, `NAME_check`. Everything is
generated from the exact AST. Math uses the display form, code the identifier form `p_X_1_Y_0__Z_1`, and every
generated file lists the observable dictionary and the model hash in its comments. CLI:
`causaloptim2 export <bounds.json> --format <fmt> [--out FILE] [options]`.

Interventional observables of experimental arms (card X1, bound-result 1.1 `do`) are written `P(Y = 1 \mid
\mathrm{do}(X = 1))` in LaTeX/MathML (`p_{Y=1 \mid \mathrm{do}(X=1)}` in subscript notation; a result with an arm never
gets the compact legend), `p[Y=1|do(X=1)]` in Markdown/text and `p_Y_1__do_X_1` in code. The 1.x text style keeps the
identifier symbols for such results, since 1.x names `pXY_Z` cannot express an intervention.

The base name `NAME` is checked by `export::code::check_name(name, format)`: `[A-Za-z][A-Za-z0-9_]*`, not a
reserved word of any target language and not a builtin that any generated file calls (`c`, `list`, `Math`, `float`,
…; the unit test `free_identifiers_are_rejected` scans the generated code to keep that list complete), so a name
valid for one code format is valid for all, except that Stan also rejects Stan Math library function names
(`mean`, `log`, …, list from `stanc --dump-stan-math-signatures` in `src/export/stan_math_functions.txt`) and the
probability suffixes `_lpdf`, `_cdf`, …. In Julia, a name equal to a `Base` function that the session has already
used (e.g. `sort`) cannot be redefined in `Main`; include the file into a module or pick another name.

## Reductions (card P3)

* **Dominance pruning (`SolveOptions::prune`, default `true`; CLI `--prune`/`--no-prune`).** After the canonical
  unpruned bound is built, `dominance::prune_bound` drops a term when an exact LP shows it is never strictly active
  over `{P q : q ≥ 0, 1ᵀq = 1, B q (≤|=) d}` (witness search over the simplex may prove a term active without an LP;
  a missed witness always falls back to the LP, never to deletion). The unpruned bound stays available as
  `DualSide::unpruned_bound`, with `kept_indices` / `old_to_new` mapping old to new indices and
  `DualSide::result_term_of_vertex` giving the result-bound index of a dual vertex (`None` if its term was pruned).
  `provenance.options.prune` records what actually ran. For a model with symbolic parameters pruning is
  skipped (the dominance LP runs over the observable polytope only and does not handle
  `parameter_coefficients` or the joint (observable, δ) domain), so `provenance.options.prune` is
  `false` there and `kept_indices`/`old_to_new` are the identity.
* **Hyperarc encoding (`SolveOptions::hyperarc_max_work: Option<u64>`, default `None`; CLI `--hyperarc`).**
  `Compiled::hyperarc_encoding(limit)` (co-lp) groups full response types into fibers of
  (hyperarc, `P` column, `B` column) and returns side-specific LPs whose per-fiber objective coefficient is the
  minimum (lower) or maximum (upper) over the fiber, so each LP has the same optimum as the full LP in its direction.
  `Solved::hyperarc` carries the encoding (`groups`, `fiber_of`, `lower`/`upper`, per-side representatives);
  `DualSide::problem` is then the dual of the side's hyperarc LP, while the full LP remains in `Solved::compiled`.
  Exceeding the limit is diagnostic `B306`. Combining hyperarc with a model that declares symbolic
  parameters is rejected with `B307` (the hyperarc duals lack the full-LP coordinates the sensitivity
  construction needs). `matrices::{to_json, to_csv}` export the hyperarc LPs, representatives
  and both the pruned and unpruned vertex→term maps.
* **Active terms.** `eval::evaluate` returns `lower_term`/`upper_term` (first attaining index, 0-based, in the
  result bound's term list) and `lower_active`/`upper_active` (all attaining indices, exact ties), also in JSON.
  `eval::evaluate_with_parameters` (X2) composes the same indices with the parameter values: its active
  lists are computed over the joint terms including `parameter_coefficients`.

## Deviations from causaloptim 1.1.0

* **D-OC1 (observable constraints).** 1.x drops a facet as "non-negativity" when it has exactly one `-1`
  coefficient and bound 0, without checking the other coefficients (`R/causal-model.R:240`). It therefore hides genuine
  testable implications of monotonicity, e.g. `p[X=1,Y=0|Z=0] ≤ p[X=1,Y=0|Z=1]` in `iv_monotone`. co-bounds lists them
  (3 rows in `iv_monotone`, 1 in `med_cde_mono` and `med_nde_mono`). The full facet sets agree with 1.x on every case.
* **D4 (path completion, `spec/query-language.md` §5.7).** Queries are completed by Rule P (co-lp). 1.1.0 rejects
  `p{Y(X = 1) = 1}` in `iv_med_implicit` and `med_xleft_implicit`, and silently mis-completes
  `interventional_direct` (its upper bound is invalid; `spec/reports/path-completion.md` §6). co-bounds returns the
  1.1.0 bounds of the explicitly nested query in all three cases; the corpus harness compares them with that reference.
* **Terms are printed in canonical form.** They read like the 1.x terms when cddlib's representative is the canonical
  one (e.g. Balke–Pearl) and differ only by identities of the domain otherwise; values on the model are identical.
* **Constraint rows.** 1.x supports only response-type constraints (its `iqR`/`iqb` are never set). Constant
  and parameterized probability constraints are solved. Parameterized results use schema 1.2 with separate parameter
  coefficients, ranges and joint observable–parameter feasibility constraints. Use `evaluate_with_parameters` or
  `evaluate_parameter_grid`; the legacy evaluator rejects these results. JSON export preserves the full
  domain; LaTeX, MathML, Markdown, the text report and the R/Python/JavaScript/Stan/Julia code
  generators render the joint domain and parameter ranges (their `_check` functions enforce them). Only
  the 1.x text style rejects parameterized results (`text style 1x does not support parameterized
  results`), and certificates are not produced for them (co-cert rejects parameterized terms).
  Contradictory constraints are rejected with `B305` (1.x would print bounds for an empty model).

## Diagnostics

Model (`M…`), query (`Q…`, `W…`) and construction (`L…`) codes come from co-model, co-query and co-lp. co-bounds adds
`B301` (backend failure), `B302` (a dual polyhedron without vertices), `B303` (no query), `B304` (canonical model not
buildable) and `B305` (contradictory constraints), and reports `Q121` for parameterised probability constraints.
`B306` (hyperarc construction exceeded its work limit or overflowed; card P3) is reported when
`SolveOptions::hyperarc_max_work` is set and the hyperarc encoding of the compiled LP exceeds it.
`B307` (hyperarc encoding requested for a model with symbolic parameters) is reported when
`SolveOptions::hyperarc_max_work` is set and the model declares parameters: the side-specific hyperarc duals
do not carry the full-LP coordinates `sensitivity::from_enumerated` needs.
(The former provisional `B306` for an invalid hidden variable of `extensions."x-hidden"` was retired
when card X1 replaced that extension by the `.cobound` 1.1 observation regimes, whose diagnostics are
`M060`–`M063` and `L209`/`L210`; `spec/observation-regimes.md`.)

## Licensing

MIT as source. The default build has no co-poly dependency; the non-default `cdd` feature links co-poly (vendored
cddlib, GPL-2.0-or-later), so a binary built with it is GPL-2.0-or-later (`LICENSING.md`).

## Tests

* `cargo test -p co-bounds --test corpus`: corpus parity (42/42 cases: 40 from corpus `.cobound` files, including the
  six observation-regime cases `ods_*` and `iv_bivariate`, `iv_experimental_arm`, `iv_missing_*`; 2 with latent
  variables from fixtures in `tests/data` that use the `marginal` regime; report in `spec/reports/co-bounds-corpus.md`,
  regenerated with `CO_BOUNDS_UPDATE_REPORT=1 … --release`). `tests/data/interventional_direct_explicit.expected.json` is
  1.x reference data written by `Rscript corpus/tools/extract_fixtures.R`. The 296-case corpus is split into a default
  suite (294 cases) and a slow suite (`diff-253`, `diff-254`; `CO_SLOW_CORPUS=1`, or `all` for everything); see `corpus/README.md`.
* `tests/observation.rs` (card X1): validity and tightness of every observation regime on 200 random instances each
  (`CO_X1_INSTANCES=<n>`), the semantics of the observation map against the joint model, experimental-arm testable
  implications, pooled tables (`L207`/`L209`) and `L210`.
* `tests/solve.rs`: tightness against the exact primal LP with `≤`, `≥` and `=` constraint rows, validity for random
  response-type distributions, parameterized solve/`B305`, merged vs unmerged, serde round trip and the normative checks,
  evaluation from counts/JSON/CSV, the intermediates dump.
* `tests/export.rs`: for 10 corpus cases the generated R, Python (NumPy), JavaScript and Julia code, run with
  `Rscript`, `python3` (`<repo>/.venv` with numpy), node ≥ 24 and `julia`, equals exact evaluation at every sample
  point to 1e-12 (and `_check` matches the exact testable implications); the 1.x text style through 1.x
  `interpret_bounds()`; LaTeX through `pdflatex`; MathML parsed as XML; golden snapshots (`UPDATE_GOLDEN=1`),
  including Stan. `CO_EXPORT_REQUIRE_TOOLS=1` turns a missing interpreter into a failure; `CO_STANC=/path/to/stanc`
  also type-checks the Stan output with stanc3. `observation_regime_cases_export` runs the same checks on the four X1
  cases (`iv_experimental_arm` has a `do` observable).
* `cargo run -p co-bounds --release --features cdd --example stage_timings [case …]`: per-stage timings.
