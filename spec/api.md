# causaloptim2 cross-language API (spec v1.0.0)

Decisions D3 (full programmatic R and Python APIs), D8 (one name, `causaloptim2`) and D11 (methodologists:
intermediates, matrices, LP export, batch use and simulation helpers are first-class). This document fixes the **names
and shapes** that cards B2 (WASM/Tauri), B4 (R), B5 (Python), A1–A5 (app, via the engine section) and D2 (tutorials)
implement. Data formats: [`cobound.schema.json`](cobound.schema.json),
[`bound-result.schema.json`](bound-result.schema.json), [`observable-naming.md`](observable-naming.md),
[`query-language.md`](query-language.md).

## 0. Conventions

* **Packages.** R: `library(causaloptim2)`. Python: `import causaloptim2 as co`. Both wrap the same Rust core (extendr /
  PyO3). Both are GPL-2.0-or-later because they bundle cddlib (D2).
* **Naming.** Functions are `snake_case` in both languages, with identical names wherever both languages have the
  function. Python classes are `CapWords`. R objects are S3 classes with the `co_` prefix. Arguments have the same names
  in both languages. Python uses keyword arguments; in R, arguments after the first are named by convention.
* **Values are immutable.** Builder functions return a new model (R: copy semantics; Python: methods return a new
  `Model`, and the same functions also exist at module level). So `m2 <- add_constraint(m, "…")` and
  `m2 = m.add_constraint("…")`.
* **Core objects.**

  | Concept | R class | Python class | Serialized as |
  |---|---|---|---|
  | model (graph + constraints + query + regime + parameters) | `co_model` | `Model` | `.cobound` |
  | compiled problem (response types, P, α, LP) | `co_problem` | `Problem` | via `export_lp()` / `explain_data` |
  | bound result | `co_bounds` | `Bounds` | bound-result JSON |
  | certificates | `co_certificates` | `Certificates` | `certificates` member of the bound result |
  | evaluation result | `co_evaluation` (a data frame) | `Evaluation` (with `.to_pandas()`) | engine `evaluate` response |

* **Exact numbers.** The engine is exact. At the language boundary:
  * R: `exact = FALSE` (the default) returns doubles. `exact = TRUE` returns `gmp::bigq` vectors/matrices (gmp is in
    Suggests). Character rationals (`"1/3"`) are accepted wherever rationals are input.
  * Python: `exact=False` returns `float` / NumPy arrays. `exact=True` returns `fractions.Fraction` (scalars, lists, or
    NumPy object arrays). `Fraction`, `int` and `"1/3"` strings are accepted as input.
* **Observables.** Inputs keyed by observables accept the identifier form (`p_X_1_Y_0__Z_1`), the display form
  (`p[X=1,Y=0|Z=1]`), or the 1.x name (`p10_1`, only via `from_causaloptim()` objects). Outputs use the identifier
  form, with display names as labels.
* **Errors.** Every failure raises an error carrying the engine's diagnostics (`code`, `message`, optional source
  `span`, `fix`). R: a condition of class `co_error` with a `$diagnostics` data frame. Python: `co.EngineError` with
  `.diagnostics` (list of dicts). Codes are those of `query-language.md` §3 plus model codes `M###` (E2), construction
  codes `L2##` (E4, `co_lp::codes`) and solve codes `B3##` (E5, `co_bounds::codes`: `B301` backend failure, `B302` a
  dual polyhedron without vertices, `B303` no query, `B304` canonical model not buildable, `B305` contradictory
  constraints, `B306` hyperarc work limit exceeded (P3), `B307` hyperarc requested for a model with symbolic
  parameters (P3)) and the certificate code `C401` (a certificate could not be produced or does not verify; CLI) and the
  certificate warning `W401` (the bound result was produced by a different engine version than the one verifying it;
  verification still runs, §7), and `W402` (probabilities were snapped to the simplex; the message reports the
  largest absolute change as an exact rational).
  Pruning is solve-time only and is skipped for parameterised models (the dominance LP runs over the observable
  polytope only); `provenance.options.prune` records what actually ran, so it is `false` there. It is also `false`
  when the pruning work budget is exceeded; warning `W302` explains the skip, and `provenance.options.prune_skipped_reason`
  is `"budget_exceeded"`. Both sides are returned completely
  unpruned, not partially pruned. This retains the original bounds and their original sharpness label.

### Sensitivity grid implementation (X2)

The Rust engine exposes `co_bounds::evaluate_with_parameters(bounds, probabilities, parameters)` for an exact point and
`co_bounds::evaluate_parameter_grid(bounds, probabilities, points)` for an ordered sequence of parameter maps. Each grid point has its own success or error: a point outside the declared ranges or the joint observable–parameter feasibility domain is not a bound. All declared parameters and observables must be supplied. The R package exposes `evaluate_bounds(bounds, probs, parameters)` and `evaluate_parameter_grid(bounds, probs, points)`; the Python package (B5) exposes `evaluate_with_parameters(bounds, probs, parameters)` and `evaluate_parameter_grid(bounds, probs, points)` with the same engine semantics and the shapes given in §4 — named parameter maps, stable input order, per-point errors, never substituted defaults and never bounds for infeasible points. The engine JSON API (§12) exposes both operations over WASM and Tauri. (The CLI implements the single-point form: a JSON data file with `probabilities` and `parameters`.)

## 1. Graph and model construction

**Graph strings.** Statements are separated by `;` or newlines:

```
graph_spec ::= stmt ( (";" | NEWLINE) stmt )*
stmt       ::= node ( "->" node )+          /* directed chain: Z -> X -> Y          */
             | node ( "<->" node )+         /* bidirected arcs, each a latent set of size 2 */
             | "{" IDENT ( "," IDENT )+ "}" /* one latent set over the members       */
             | node                         /* declare an isolated variable          */
node       ::= IDENT ( "[" LEVELS "]" )?   /* optional number of levels, default 2  */
```

Example: `"Z -> X -> Y; X <-> Y"`, or `"Z[3] -> X -> Y; {X, M, Y}"`. A variable mentioned with different level counts
is an error. Monotone edges and sides are set with the functions below, not in the string.

| Purpose | R | Python | Notes |
|---|---|---|---|
| model from a graph string | `model(graph, levels = NULL, query = NULL, constraints = NULL)` | `co.model(graph, levels=None, query=None, constraints=None)` | `levels`: named integer vector / dict; overrides `[k]` annotations |
| model from igraph | `from_igraph(g, levels = "levels", latent = "latent")` | — | Vertex attribute `levels` (or 1.x `nvals`). Latent vertices (attribute `latent`, or names starting with `U` as in 1.x) become latent sets over their children. |
| model from networkx | — | `co.from_networkx(G, levels="levels", latent="latent")` | `nx.DiGraph`; same attribute conventions |
| back to a graph object | `to_igraph(m)` | `m.to_networkx()` | Latent sets become latent vertices `U1, U2, …` |
| inspect | `variables(m)`, `edges(m)`, `latent_sets(m)`, `monotone_edges(m)` | `m.variables`, `m.edges`, `m.latent_sets`, `m.monotone_edges` | Data frames / lists of dicts |
| edit | `add_edge(m, from, to)`, `remove_edge()`, `add_latent(m, members)`, `remove_latent()`, `set_levels(m, levels, labels = NULL)` | same names as `Model` methods | |
| monotone edges | `set_monotone(m, edges)` with edges as `"Z -> X"` strings | `m.set_monotone(edges)` | `query-language.md` §6.2 |
| observation regime | `set_observation(m, regime = "joint", ...)` | `m.set_observation(regime="joint", **fields)` | e.g. `regime = "selection", condition = list(S = 1)`; `regime = "marginal", tables = list(list(variables = c("X", "Z")), list(variables = c("Y", "Z")))`; `arms = list(list(do = list(X = 1), observe = "Y"))` (card X1; fields as in `observation-regimes.md`) |
| side override | `set_sides(m, left, right)`; `set_sides(m, NULL)` restores automatic | `m.set_sides(left, right)` | |
| metadata | `set_metadata(m, title = , description = , citation = )` | `m.set_metadata(...)` | |
| checks | `check_model(m)` | `m.check()` | Diagnostics table: DAG, Conditions 1–4 for the chosen partition, latent sets that span sides, suggested fixes |
| side assignment | `sides(m, alternatives = FALSE)` | `m.sides(alternatives=False)` | Chosen partition. With `alternatives`, all admissible partitions and their sizes (proposal §3.3) |
| drawn vs used | `model_used(m)` | `m.model_used()` | Merged latent sets, added confounding, sharpness consequence (A4) |
| size estimate | `model_size(m)` | `m.size()` | Estimated \|q\| and \|p\| before compiling |

## 2. Query and constraints

| Purpose | R | Python | Notes |
|---|---|---|---|
| set the query | `set_query(m, query)` | `m.set_query(query)` | String in the grammar; shorthands allowed |
| constraints | `add_constraint(m, constraint)`, `set_constraints(m, constraints)`, `constraints(m)` | `m.add_constraint(c)`, `m.set_constraints(cs)`, `m.constraints` | One string per constraint |
| parameters (A3) | `add_parameter(m, name, lower, upper, default = NULL)` | `m.add_parameter(name, lower, upper, default=None)` | Rationals |
| parse only | `parse_query(text)`, `parse_constraint(text)` | `co.parse_query(text)`, `co.parse_constraint(text)` | Typed AST as nested list / dataclasses; no model needed; parse diagnostics with spans |
| canonical text | `canonical_query(text)` | `co.canonical_query(text)` | `print∘parse` (`query-language.md` §8) |
| expanded form | `expand_query(m)` | `m.expand_query()` | Shorthand expansion + path completion (PNF); the string stored as `query_expanded` |
| interventional matrices | `intervention_paths(m)` | `m.intervention_paths()` | For each counterfactual event: the forced (variable, path, level) entries of `A` (`query-language.md` §5.2) |
| admissibility | `check_query(m)` | `m.check_query()` | `OnlyR` result per term; diagnostics (Q120 with explanation) |
| shorthand list | `shorthands()` | `co.shorthands()` | Names, options, expansions (`query-language.md` §4.3) |

## 3. Solve

| Purpose | R | Python | Notes |
|---|---|---|---|
| solve | `solve(m, backend = "auto", prune = TRUE, hyperarc = FALSE, certificates = FALSE, timeout = Inf, prune_budget = NULL)` | `co.solve(m, backend="auto", prune=True, hyperarc=False, certificates=False, timeout=None, prune_budget=None)` (also `m.solve(...)`) | Returns `co_bounds` / `Bounds`. `backend`: `"auto"`, `"cddlib"`, `"lrslib"`, `"native"`. Errors on inadmissible models. R: implemented as the S3 method `solve.co_model` of the base generic `solve()`, so `base::solve(matrix)` is unaffected. |
| batch | `solve_many(models, ..., parallel = TRUE)` | `co.solve_many(models, ..., parallel=True)` | List in, list out; failures are returned as error objects, not raised |
| numeric-exact value at data | `solve_at(m, probs, exact = FALSE, prob_tol = 1e-9)` | `co.solve_at(m, probs, exact=False, prob_tol=1e-9)` | Exact LP at the snapped p (lower/upper values without vertex enumeration; proposal §3.3 step 4); see §4 |
| bound accessors | `lower_terms(b)`, `upper_terms(b)`, `observables(b)`, `observable_constraints(b)`, `sharpness(b)`, `provenance(b)` | `b.lower`, `b.upper`, `b.observables`, `b.observable_constraints`, `b.sharpness`, `b.provenance` | Term tables with exact coefficients |
| equality | `same_bounds(b1, b2)` | `co.same_bounds(b1, b2)` | Term-set equality after canonical normalization (proposal §4.1) |
| printing | `print(b)`, `format(b, notation = "display")` | `print(b)`, `b.format(notation="display")` | Display-form observables |

The pruning budget defaults to 4,000,000 estimated dense rational LP cells across both sides. For each side with `m` terms, `n` response columns and `c` constraint rows, the preflight estimate is `m * (n + c + m) * (n + 2)` (saturating on overflow). This uses the worst-case number and size of the sequential dominance LPs; witnesses and deletions may make actual work much smaller. It excludes at most one feasibility LP per side as well as preprocessing. This is a deterministic work estimate, **not** a time limit or a bound on simplex pivots. Set Rust `SolveOptions::prune_budget`, CLI `--prune-budget N`, or engine JSON `options.prune_budget` to a non-negative integer. R accepts integers through `2^53-1` or `NULL` for the default; Python accepts integers through `2^64-1` or `None`. The engine JSON option must be an integer and is omitted for the default; JavaScript callers should use safe integers. Non-default budgets are recorded in `provenance.options.prune_budget`. Rust, Python, or CLI callers can use `2^64-1` to remove the practical cap. The budget does not limit compilation, enumeration, observable constraints or certificates; an underlying solve can still be slow.


## 4. Evaluate on data

All evaluation functions accept exactly one of `probs`, `counts` or `data`, and are vectorized over rows.

| Purpose | R | Python | Input shapes |
|---|---|---|---|
| evaluate bounds | `evaluate(b, probs = NULL, counts = NULL, data = NULL, exact = FALSE, prob_tol = 1e-9)` | `co.evaluate(b, probs=None, counts=None, data=None, exact=False, prob_tol=1e-9)` (also `b.evaluate(...)`) | `probs`: named vector / dict over observables, or a data frame with one column per observable (one row per scenario), or a joint-probability table (columns = variables + `prob`). `counts`: a table / data frame with variable columns and a `count` (or `n`) column, or a named vector of cell counts. `data`: individual-level data frame with one column per observed variable (levels as integers or as factors with the model's labels) |
| result | data frame / `Evaluation` | | Columns `lower`, `upper`, `lower_term`, `upper_term` (index of the active term), `valid` (all observable constraints hold), `violations` (list of violated constraints) |
| observable probabilities | `observable_probs(m_or_b, counts = , data = )` | `co.observable_probs(...)` | The p vector the bounds use (conditional cells per the regime) |
| testable implications | `check_observable_constraints(b, probs = , counts = , data = , tol = 0)` | `co.check_observable_constraints(...)` | Port of `check_constraints_violated` |
| bound as a function | `as_function(b)` | `b.as_function()` | R closure / Python callable `f(probs) -> (lower, upper)` |
| evaluate at one parameter point | `evaluate_bounds(bounds, probs, parameters)` | `co.evaluate_with_parameters(bounds, probs, parameters, exact=False)` (also `b.evaluate_with_parameters(probs, parameters, exact=False)`) | §0 X2 note; §12 for the JSON form. `parameters` is a named map over **every** declared parameter (no defaults). Values accept `Fraction` / `int` / `"1/3"` / `float` (§0 exact numbers). An infeasible or invalid point raises `co.EngineError` — it never returns null bounds. |
| evaluate a parameter grid | `evaluate_parameter_grid(bounds, probs, points)` | `co.evaluate_parameter_grid(bounds, probs, points, exact=False)` (also `b.evaluate_parameter_grid(probs, points, exact=False)`) | §0 X2 note; §12 for the JSON form. Returns `list[GridPointResult]` with fields `index`, `result` (`Evaluation` or `None`), `error` (`co.EngineError` or `None`): exactly one of `result`/`error` is set, entries follow input order, `points=[]` gives `[]`. `exact=False` returns floats, `exact=True` returns `fractions.Fraction`s. The grid `error` carries the diagnostic code (`infeasible` vs `invalid`) in `EngineError.code` / `diagnostics[0].code`. |

**Probability inputs.** Rational strings, `bigq`, `Fraction`, counts and data are checked exactly; they are
never snapped. If any supplied observable is a binary float, the R and Python entry points pass `prob_tol`
(default `1e-9`) to the exact engine. It clamps values in `[-tol, 0)` to zero; values outside
`[-tol, 1+tol]` remain violations. A fully supplied group proved to sum to one is divided by its exact
sum when that sum differs from one by at most `tol`. Other supplied cells in a stratum are divided by
their sum only when it lies in `(1, 1+tol]`; sub-unit strata are unchanged. Missing cells are not
invented, and conditioning configurations and experimental arms stay separate. If anything changes,
W402 reports the largest absolute change. Bounds, LPs and witnesses use the snapped point. Outside tolerance,
`evaluate` reports probability violations and `solve_at` raises `C401`; `prob_tol=0` restores strict behavior.
Testable-implication checking remains separate. Old bound files lacking normalization metadata cannot detect
all incomplete totals. CLI `causaloptim2 eval --prob-tol 1e-9` applies this rule to JSON-number observables;
string-only and counts/data inputs stay exact. The engine JSON `evaluate` accepts an optional rational string
`prob_tol` (default `"0"`); the bindings' `solve_at` request also accepts it.

## 5. Bootstrap

| Purpose | R | Python | Notes |
|---|---|---|---|
| bootstrap CIs | `bootstrap(b, data, n_boot = 1000, level = 0.95, method = "percentile", strata = NULL, seed = NULL)` | `co.bootstrap(b, data, n_boot=1000, level=0.95, method="percentile", strata=None, seed=None)` | Nonparametric bootstrap of individual-level `data` (or of `counts`, multinomial). Returns point bounds, the CI for the lower bound (lower limit) and the upper bound (upper limit), `method ∈ {"percentile", "basic"}`, and the replicates. Covariate-averaged bounds: §10 |

## 6. Intermediate objects (methodologists, D11)

| Purpose | R | Python | Returns |
|---|---|---|---|
| compile | `compile_model(m, hyperarc = FALSE, merge_columns = TRUE)` | `co.compile_model(m, hyperarc=False, merge_columns=True)` (also `m.compile()`) | `co_problem` / `Problem`. Note: in the core engine the hyperarc encoding is solve-time only (`SolveOptions::hyperarc_max_work`, `Compiled::hyperarc_encoding(limit)`), because the encoding is side-specific; the facade-level `hyperarc` compile option maps to `hyperarc_encoding` for `sizes` |
| response types | `response_types(problem)` | `problem.response_types()` | One row per (merged) R-side response type: code, response function of each R-side variable as a table, familiar label where one exists (`complier`, `never-taker`, …), and the 1.x `q` name |
| P matrix | `p_matrix(problem, type = "P", exact = FALSE)` | `problem.p_matrix(type="P", exact=False)` | `type ∈ {"P", "Pstar", "Lambda"}` (Prop. 2: `p = Pq`, `ΛP = P*`). Rows are named by observable, columns by response type |
| objective | `objective(problem, exact = FALSE)` | `problem.objective(exact=False)` | α (and constant `c_0`) with response-type names; one column per query term plus the total |
| LP | `lp(problem, exact = FALSE)` | `problem.lp(exact=False)` | List / dict: `A_eq`, `b_eq` (symbolic in p), `A_ineq`, `b_ineq` (response-type and A3 constraints), `objective`, `sense`, `variable_names`, `row_names` |
| dual vertices | `dual_vertices(problem, side = c("lower", "upper"), exact = TRUE)` | `problem.dual_vertices(side="lower", exact=True)` | Vertices of the dual polyhedron and the bound term each maps to (before pruning) |
| observable constraints | `observable_constraints(problem)` | `problem.observable_constraints()` | Same as in the bound result, plus the H-representation in matrix form |
| explain | `explain(problem)` | `problem.explain()` | The `explain_data` structure (§11) as a list / dict |

## 7. Certificates

| Purpose | R | Python | Notes |
|---|---|---|---|
| all certificates | `certificates(b_or_problem, side = c("lower", "upper"))` | `co.certificates(b_or_problem, side=("lower", "upper"))` | Validity (dual vector per term) and sharpness witnesses (primal per term), exact. Port of `prepare_certificates` + `cell_certificate`. Inequality and equality constraint rows are supported |
| at the user's data | `certify_at(m_or_b, probs, side = c("lower", "upper"))` | `co.certify_at(m_or_b, probs, side=...)` | Port of `mint_at` / `cell_certificate_at_p` (restricted LP) |
| verify | `verify_certificate(cert, probs = NULL)` | `co.verify_certificate(cert, probs=None)` | Exact re-check; returns `TRUE`/`True` or the failing rows |

Engine (card C1, `crates/co-cert`, MIT): `co_cert::certify` / `attach_certificates` (all terms; fills the bound result's
`certificates`), `certify_at` (witnesses for the active terms at `p`), `verify_bound_result` with `lp_of_result` (exact
re-check from the bound result and its model, no LP solved), `mint_at` (exact primal LP at `p`), and the 1.x vertex API
`prepare_certificates`, `cell_certificate`, `cell_certificate_at_p`, `verify`. CLI: `causaloptim2 solve --certificates`,
`causaloptim2 verify <bounds.json>` (the bounds file alone is enough when it embeds its model, see below; `--model
<file.cobound>` verifies against an external model instead). JSON shape: `bound-result.schema.json` `$defs/certificates`.

#### Embedded model and certificate verification (schema 1.4)

A bound result may carry the full model it was solved from in the top-level `model` member (bound-result schema 1.4; the
`.cobound` document verbatim, presentation fields included). The canonical hash of that embedded model is required:
`provenance.model_hash` must equal the canonical model hash (`spec/README.md` §4) of the embedded `model`, and readers,
`validate.py` and certificate verification recompute it on every read/verify path — a tampered or mismatched embedded model
fails validation and certificate verification even if the certificates themselves check out. Presentation fields
(`metadata`, `layout`, `extensions`, variable labels and notes) travel with the embedded model and are preserved verbatim
in the raw input, but they are ignored by the canonical hash, so they never change `model_hash`.

Certificate requests over a bounds-only result reconstruct and verify, never trust: given `bounds` alone, the engine
rebuilds the LP from the embedded model (or from an explicitly supplied `model`), re-derives the validity certificates
and sharpness witnesses for the selected side(s) and verifies them exactly against that LP. Stored certificates are never
returned unverified. If neither an embedded model nor a supplied `model` is available, the request is rejected with
`C401`. If `provenance.engine_version` differs from the running engine's version, the response carries warning `W401`
(producing engine vs running engine) and verification still runs and may succeed.

Every sharpness witness carries an `origin` tag (an additional property of the sharpness item; the schema permits
additional properties and documents the enum, `$defs/certificates` in `bound-result.schema.json`): generic witnesses
produced by `solve --certificates` are tagged `origin: "attained"`; witnesses produced at one data point (`certify_at`,
the engine `certificates` call with `at`) are explicitly tagged `origin: "data"`. Witnesses written by older versions
carry no `origin`: their provenance is uncertain, so privacy-stripping treats them conservatively (below).

Export privacy: `export --strip-data-certificates` (CLI) and the engine `export` options `strip_data_certificates` /
`strip_data_specific_certificates` remove data-specific sharpness witnesses (`origin: "data"`), and — conservatively, for
privacy — old untagged witnesses whose origin cannot be established. Generic `origin: "attained"` witnesses, validity
certificates and `unattained` entries are kept, as is the embedded model. Stripping is the way to publish bounds without
leaking the data point a witness was computed at; validity certificates contain no data-specific information.

## 8. Export

| Purpose | R | Python | Formats |
|---|---|---|---|
| bounds as text or code | `export(b, format, file = NULL, ...)` | `co.export(b, format, file=None, **opts)` | `"latex"` (options `prob = "P"` or `"Pr"`, `env = "cases"` or `"align"`, `notation = "full"` (`P(X = 1 \| Z = 0)`) or `"subscript"` (`p_{1\|0}` plus a legend), `standalone`, `uppercase`), `"mathml"` (`prob`, `notation`, `standalone`, `uppercase`), `"markdown"` (`math = TRUE` for LaTeX blocks), `"text"` (`style = "report"` or `"1x"`, the causaloptim 1.x `MAX {...}` strings with 1.x parameter names, whose digit order is `order =` the 1.x graph variable order), `"json"` (bound-result), `"r"`, `"python"`, `"js"`, `"stan"`, `"julia"` (generated functions `NAME_lower`, `NAME_upper`, `NAME_check`, `NAME` named by `name =` (default `"bounds"`), observables as arguments in identifier form, the dictionary and model hash in comments). Rust: `co_bounds::export::{export, ExportOptions, Format}`; CLI: `causaloptim2 export <bounds.json> --format ...` (with `--strip-data-certificates` for the §7 privacy stripping) |
| LaTeX shortcut | `latex(b, prob = "P")` | `co.latex(b, prob="P")` | Same as `export(b, "latex")` |
| LP files | `export_lp(problem, format, file = NULL, side = "lower", at = NULL)` | `co.export_lp(problem, format, file=None, side="lower", at=None)` | `"cdd_ine"` (dual H-rep, as fed to cddlib), `"lrs"`, `"mps"`, `"lp"` (CPLEX LP; numeric at `at = probs`), `"json"` |

Engine MPS and CPLEX LP exports require `options.at` with all observables and accept `options.side`. They export the
numeric primal LP, not the dual H-representation. Rational coefficients and RHSs are represented exactly by integer
row scaling and a free objective-value variable `z`; solution software may still use floating-point arithmetic.
Response columns are `q0`, `q1`, … in compiled column order. MPS uses free format and the `OBJSENSE` extension;
readers that ignore or do not support `OBJSENSE` must explicitly set the requested objective sense. Symbolic model
parameters are not supported by numeric export.

Rust `co_bounds::export::export_any` accepts schema 1.0 affine and schema 1.1 averaged
results; `export` remains the affine API. Averaged exports retain the weighted sums of
stratum-specific maxima/minima. Generated functions treat a zero-weight stratum as zero.
Mapping-based wrappers (R, Python, JavaScript and Julia) permit omitted conditional cells
for zero-weight strata; positional calls, including Stan, must supply placeholders (`NA`
in R or `NaN` in the other languages) for unavailable cells. Implications involving
unavailable cells are skipped; standard probability constraints are not checked. The legacy
`1x` text style cannot represent averaged bounds and is rejected; use `--style report` instead.

## 9. Simulation helpers

| Purpose | R | Python | Notes |
|---|---|---|---|
| random observable distribution | `sample_distribution(m, n = 1, sampler = NULL)` | `co.sample_distribution(m, n=1, sampler=None)` | Draws q from `sampler` (default uniform on the simplex), returns p = Pq (named by observables; `n` rows). Port of 1.x `sample_distribution` |
| exact rational version | `sample_distribution_rational(m, n = 1, denominator = 1000L)` | `co.sample_distribution_rational(m, n=1, denominator=1000)` | q with rational entries on a grid; exact p. Port of `sample_distribution_rational`; used by the corpus (F3) |
| simulate bounds | `simulate_bounds(m, b = NULL, n_sim = 1000, sampler = NULL)` | `co.simulate_bounds(m, b=None, n_sim=1000, sampler=None)` | For each replicate: random q, the true query value α'q, and the bounds at p = Pq. Data frame with `truth`, `lower`, `upper`, `width`, `covered`. Port of 1.x `simulate_bounds` (computes `b` if `NULL`) |
| random problems | `random_model(n_vars = 4, max_levels = 2, seed = NULL)` | `co.random_model(...)` | The differential-testing generator (E6) |

## 10. Covariates (Jonzon et al. 2025; proposal §6; card V1/V2)

| Purpose | R | Python | Notes |
|---|---|---|---|
| conditional bound | `condition_bounds(b, covariate, level = 0L)` | `co.condition_bounds(b, covariate, level=0)` | The base bound with every observable conditioned on `S = s` (no new enumeration). Returns a bound whose observables carry `S` in `given` |
| covariate-averaged, discrete S (symbolic) | `average_bounds(b, covariate, levels)` | `co.average_bounds(b, covariate, levels)` | Symbolic `L̄ = Σ_s p(s) L_s` (kind `average`; an exported bound like any other: `evaluate`, `bootstrap`, `export` accept it) |
| covariate-averaged, continuous S | `average_bounds_predicted(b, predictions, weights = NULL, check = TRUE, tol = 1e-6)` | `co.average_bounds_predicted(b, predictions, weights=None, check=True, tol=1e-6)` | `predictions`: one row per unit with the fitted conditional observable probabilities p̂(·\|S_i), one column per observable of `b` named by the F2 identifier (the display form is accepted too). Returns `n⁻¹ Σ_i L(p̂(·\|S_i))` and its upper counterpart (optionally weighted), in double precision: a `co_averaged` / `AveragedBounds` with `lower`, `upper`, `n`, `weights`, `unit` (per-unit `lower`, `upper`, `valid`) and `n_invalid` (units whose predicted distribution violates the model's testable implications). Predictions are checked with the engine's rules (`check`): each cell in [0, 1] (within `tol`); each group in the bound's `x-normalized-observable-groups` sums to 1 within `tol`; and each stratum of cells with the same (event variable set, conditioning set, `do()` intervention) sums to at most `1 + tol`. Cells of different marginal tables or arms need not share a total. Constant predictions reproduce `evaluate(b, probs)` |
| the `(b, predictions)` form | `average_bounds(b, predictions)` | `co.average_bounds(b, predictions)` | **Name settled:** `average_bounds` takes `(b, covariate, levels)` (symbolic) or `(b, predictions)` (a data frame / matrix as the second argument, or `predictions =` by name; same as `average_bounds_predicted`). The two forms cannot be mixed |
| discrete-S convenience | `average_bounds_discrete(b, covariate, data, levels = NULL, n_boot = 0, level = 0.95, method, seed, strata)` | `co.average_bounds_discrete(b, covariate, data, levels=None, n_boot=0, ...)` | Wrapper over the symbolic average: builds it, evaluates it at individual-level `data` (a column named by `covariate` with zero-based levels or a factor) and optionally bootstraps over rows. Returns `bounds`, `estimate`, `bootstrap` |
| per-stratum predictions | `stratified_predictions(b, data, covariate)` | `co.stratified_predictions(b, data, covariate)` | Observable probabilities estimated inside each unit's own stratum; `average_bounds_predicted` of them equals the symbolic average at the data |
| bootstrap for the above | `bootstrap_averaged(b, data, fit, n_boot = 1000, level = 0.95, method = c("percentile", "basic"), strata = NULL, weights = NULL, seed = NULL, on_error = c("error", "skip"), ...)` | `co.bootstrap_averaged(b, data, fit, n_boot=1000, level=0.95, method="percentile", strata=None, weights=None, seed=None, on_error="error", **fit_kwargs)` | `fit(data, ...) -> predictions` (one row per row of its data) is user-supplied and refit in each nonparametric replicate (rows resampled with replacement, within `strata` if given). Percentile (or basic) intervals for the lower and the upper averaged bound, as in `bootstrap`; result is a `co_bootstrap` / `BootstrapResult` plus `estimate` and `n_failed`. No influence-function estimators (D5) |
| three bounds side by side | `covariate_bounds(m, covariate, role = c("ancillary", "placed"), data = NULL, base = NULL, levels = NULL, samples = 200, seed = 1, counts = NULL)` | `co.covariate_bounds(m, covariate, role=None, data=None, levels=None, samples=200, seed=1, base=None, counts=None)` | `cm` (marginal), `ca` (averaged), `co` (optimal, only if the S-augmented model is admissible in 2.0; otherwise `co_status = "unavailable"` with diagnostics; `"not_applicable"` for an ancillary covariate), each with its guarantee label, the hint, the comparison at data and the audits. The role follows from whether `m` contains `covariate`; give `base` explicitly when deleting S changes the model |
| audits | `audit_covariate(m, covariate, probs = NULL, n_sample = 100, ...)` | `co.audit_covariate(m, covariate, probs=None, n_sample=100, ...)` | Prop. 2 sharpness audit (`ca` vs `co`, exact gap, counterexample distribution) and the validity audit: the `audit` member of `covariate_bounds` |

Vignette "Covariates and bounds" (R, `bindings/r/causaloptim2/vignettes/covariates-and-bounds.Rmd`) and its Python
counterpart (`bindings/python/examples/covariates_and_bounds.py`) reproduce settings a–f of the paper (cm, ca, co or
"unavailable", validity audit, sharpness audit; Figure 4 has co unavailable). The bootstrap coverage simulation is
`inst/scripts/covariate-coverage.R` (R) and `bindings/python/examples/covariate_coverage.py` (Python): 95% percentile
intervals covered the true averaged bounds at 0.950/0.933 (R) and 0.940/0.937 (Python) over 300 data sets of n = 500
(200 replicates, MC s.e. ≈ 0.014). The predictions API is binding-level (no engine op): the evaluation is vectorized
double-precision linear algebra on the bound's exported terms.

Rust core (card V1, crate `co-cov`, MIT): `co_cov::condition_bounds(&BoundResult, covariate, level)`,
`co_cov::average_bounds(&BoundResult, covariate, levels) -> AnyBoundResult` (bound kind `average`, bound-result schema
1.1; evaluate with `co_bounds::eval::evaluate_any`, render with `co_bounds::text::render_any`),
`co_cov::covariate_bounds(&CovariateRequest, &CovariateOptions, &dyn PolyBackend) -> CovariateAnalysis` (cm, ca, co,
the graphical hint, the comparison at data, and both audits in one call; `audit_covariate` is its `audit` member),
`co_cov::api::covariates` (engine JSON, §12). CLI: `causaloptim2 covariates`. A covariate is `placed` when the model
contains it and `ancillary` otherwise. co is computed only when the S-augmented model is admissible without side
relaxation (Conditions 1–2 with OnlyR); otherwise `co.status = "unavailable"` with the engine's diagnostics. The
validity hint is labelled "hint, not a guarantee". Results on the paper's settings: `spec/reports/covariates.md`.

The Rust option `CovariateOptions.solve.observable_constraints = false` leaves co's observable constraints
unchecked: an empty Rust `at_data.co_violations` (JSON `at_data.violations.co`) is not evidence of compatibility and no at-data sharpness verdict is
issued. `CoStatus::constraints_checked()` (JSON `co_constraints_checked`) exposes whether co constraints were
computed. Sampled verdicts remain independent. Signed endpoint gaps are `co.lower - ca.lower` and
`ca.upper - co.upper`: positive gaps mean ca is wider; negative gaps mean ca is narrower. The audit keeps
`counterexample` for positive gaps and `narrower_counterexample` for negative gaps, including exact observed and
response-type distributions and, when computed, a co endpoint witness. A negative gap establishes ca invalidity
only when co is sharp; equality at samples is reported only when both endpoints agree at every used draw.

## 11. IO and 1.x conversion

| Purpose | R | Python | Notes |
|---|---|---|---|
| read/write project | `read_cobound(path)`, `write_cobound(m, path)` | `co.read_cobound(path)`, `co.write_cobound(m, path)` | Validates against `cobound.schema.json` plus the normative checks. Writes 2-space-indented UTF-8 JSON and keeps `metadata`/`layout`/`extensions` |
| read/write results | `read_bounds(path)`, `write_bounds(b, path)` | `co.read_bounds(path)`, `co.write_bounds(b, path)` | bound-result JSON. `read_bounds()` → `evaluate()` needs no re-derivation (proposal §0). A schema 1.4 result with an embedded `model` round-trips verbatim; on read its canonical hash is required to match `provenance.model_hash` (§7) |
| JSON strings | `to_json(x)`, `from_json(text)` | `x.to_json()`, `co.from_json(text)` | Model or bounds, dispatched on content |
| model hash | `model_hash(m)` | `m.model_hash()` | `"sha256:…"` per `README.md` §4 |
| 1.x conversion | `from_causaloptim(x, effectt = NULL, constraints = NULL)` | `co.from_causaloptim(graph, effectt, constraints=None)` | R: `x` is a 1.x `linearcausalproblem` (from `analyze_graph`/`create_linearcausalproblem`), a `causalmodel`, or an igraph with 1.x attributes (`leftside`, `latent`, `nvals`, `edge.monotone`). Python: `graph` is a 1.x-style edge list such as `"Z -+ X, X -+ Y, Ur -+ X, Ur -+ Y"`, or a dict exported by R `to_json(from_causaloptim(...))`. Returns the model plus `renames` (variable names changed for the 2.0 name rule) and `rewrites` (queries rewritten so that 2.0 path completion reproduces 1.1.0's, `query-language.md` §5.7). 1.x `Ul`/`Ur` vertices become latent sets, and `leftside` becomes a `sides` override only if it differs from the automatic assignment |
| 1.x parameter names | `parameter_names_1x(b)` | `b.parameter_names_1x()` | Map from the 1.x `p00_1` names to observable symbols (only when every level is a single digit) |

## 12. Engine API (JSON in, JSON out): WASM and Tauri

The app (card A1 builds against a mock; B2 implements) talks to the engine only through these functions. Each takes
one JSON request string and returns one JSON response string.

* **WASM** (`co-wasm`, `wasm-bindgen`, in a Web Worker): `export function compile(request: string): string` and so on,
  published as `@causaloptim2/engine` with generated TypeScript types.
* **Tauri**: commands `engine_compile`, `engine_solve`, … with the same JSON payloads.
* **Rust core**: `co_wasm::api::{compile, solve, …}(request: &str) -> String`, thin wrappers over typed functions in the
  core crates.

**Envelope.** Request: `{"api_version": "1", …function fields…}`. Response:
`{"api_version": "1", "ok": true, "result": …, "diagnostics": [ … warnings … ]}` or
`{"api_version": "1", "ok": false, "diagnostics": [ … ]}`. A diagnostic is
`{"code": "Q101", "severity": "error" | "warning" | "info", "message": "…", "span": {"start": 4, "end": 5} | null,
"path": "/query" | "/constraints/0" | "/edges/2" | null, "fix": "…" | null, "theorem": "…" | null}`. Here `span` gives
UTF-16 code-unit offsets into the string at JSON-pointer `path` (CodeMirror positions), and `theorem` is a Lean name
for condition explanations.

**Long-running calls** (`solve`, `certificates`) accept `"timeout_ms"`. In the worker they post progress messages
`{"type": "progress", "phase": "construct" | "enumerate" | "prune" | "certify", "fraction": 0.4}`. Cancellation
terminates the worker (WASM) or calls `engine_cancel(job_id)` (Tauri; each request may carry `"job_id"`). Note the
limit: on the native (Tauri) backend, `engine_cancel` cannot interrupt an in-flight cdd vertex enumeration — a job
already enumerating in cdd runs to completion rather than being aborted mid-enumeration.

| Function | Request fields | `result` |
|---|---|---|
| `compile` | `model` (a .cobound object), `options` (`hyperarc`, `merge_columns`) | `{"model_hash", "query_expanded", "constraints_canonical", "sides": {"left", "right"}, "alternatives": [...], "model_used": {...}, "sizes": {"n_response_types", "n_observables"}, "only_r": [{"term", "holds"}], "sharpness_preview": {...}}`. Never enumerates vertices: cheap enough to run on every edit for live diagnostics |
| `solve` | `model`, `options` (`backend`, `prune`, `prune_budget`, `hyperarc`, `certificates`, `timeout_ms`, `omit_model`, `include_model`); by default the result embeds the full model (`model` member, raw input preserved verbatim, schema 1.4) — `omit_model: true` or `include_model: false` suppresses it, `include_model: true` forces it, giving both is an error; the CLI mirrors this: `causaloptim2 solve --certificates` embeds by default, with `--omit-model` to suppress and `--include-model` to force embedding even without `--certificates` (core `solve()` in §3 does not embed; callers opt in via `embed_model`) | a bound-result object (`bound-result.schema.json`) §7 |
| `evaluate` | `bounds` (bound-result), exactly one of `probabilities` (`{symbol: rational or number}` or an array of such), `counts` (`{"variables": [...], "rows": [[levels..., count], ...]}`), `rows` (individual data: `{"variables": [...], "rows": [[levels...], ...]}`); `exact`; optional rational string `prob_tol` (default `"0"`; §4) | Affine: `{"rows": [{"lower", "upper", "lower_term", "upper_term", "lower_active", "upper_active", "valid", "violations": [index...]}]}`. Averaged: rows have `lower`, `upper`, `lower_detail`, `upper_detail`, `valid`, `violations`; details recursively contain `{value, active}` or `{value, strata: [{level, weight, bound}]}`. A zero-weight stratum has `bound: null`. Rationals are strings when `exact`, numbers otherwise |
| `evaluate_with_parameters` | `bounds` (a schema 1.2 parameterized bound result), `probabilities` (one object, exactly the result's observables), `parameters` (named map of every declared parameter; see below), `exact` | one evaluation row `{"lower", "upper", "lower_term", "upper_term", "lower_active", "upper_active", "valid", "violations"}` (rational strings when `exact`, numbers otherwise). `valid` is always `true` and `violations` empty: the joint domain is checked before evaluating, so an infeasible, missing/unknown-parameter or otherwise invalid point fails the call (`ok: false`, diagnostic code `infeasible` / `invalid`) and is never returned as bounds |
| `evaluate_parameter_grid` | `bounds` (schema 1.2), `probabilities` (one object; validated once at request level, not per point), `points` (array of named parameter maps, possibly empty), `exact` | `{"points": [{"index", "result", "error"}...]}` with **one entry per input point, in input order** (`index` = position in the request array). `result` is an evaluation row as above or `null`; `error` is `{"code": "infeasible" \| "invalid", "message": <Rust error string>}` or `null` — exactly one is non-null. A malformed `probabilities` object (missing/unknown observables) fails the whole request (`ok: false`, diagnostic code `invalid_request`), not each point |
| `export` | `bounds` or `model` (for LP formats); `format` (`latex`, `mathml`, `markdown`, `text`, `json`, `r`, `python`, `js`, `stan`, `julia`, `cdd_ine`, `lrs`, `mps`, `lp`); `options`, including `strip_data_certificates` / `strip_data_specific_certificates` (privacy stripping of §7; a no-op for formats that emit no certificates) | `{"text", "mime", "filename"}` |
| `explain_data` | `model`, `steps` (subset of `response_types`, `p_matrix`, `alpha`, `lp`, `dual_vertices`, `term_map`), `limits` (max rows/cols) | `{"response_types": {"columns", "rows", "labels"}, "p_matrix": {"row_names", "col_names", "entries" (sparse [i, j, value])}, "alpha": {...}, "lp": {...}, "dual_vertices": {...}, "term_map": [{"vertex", "bound", "term", "constant", "coefficients", "parameter_coefficients"}] (the last three give the bound-term expression the vertex yields, from the same default-options solve; absent when the term was pruned), "citations": [{"step", "proposition", "theorem"}]}`. Entries as rational strings |
| `certificates` | `model`, or `bounds` alone (LP reconstructed from the embedded `model`, or from an explicitly supplied `model`; neither → `C401`), optional `at` (probabilities; the witness produced is tagged `origin: "data"`), `side`. A producing-engine version mismatch yields warning `W401` and verification still runs (§7) | the `certificates` object of the bound-result schema (§7) |
| `covariates` | `model` (the S-augmented model, covariate placed, or the base model for role ancillary), optional `base` (the base model for a placed covariate; default: `model` with S deleted), `covariate`, `levels` (role ancillary), optional `data` (`{"counts": …}` or `{"rows": …}` over the observed variables including S), `samples`, `seed`, `exact` | `co_cov::CovariateAnalysis::to_json`: `{"covariate", "levels", "role", "cm" (bound result), "ca" (bound result with `average` nodes, schema 1.1), "co": {"status": "available" \| "unavailable" \| "not_applicable", "result" \| "reason"}, "hint" ({"label", "holds", "checks"}), "at_data", "audit", "verdicts": {"ordering", "validity", "sharpness"}, "notes"}`. Card V1; Rust `co_cov::api::covariates(request, backend)`. Codes `V501` input, `V502` engine |
| `check` *(also exposed)* | `model` | `{"diagnostics": [...]}` only: graph and condition checks for the graph editor (A2), without the query |
| `parse` *(also exposed)* | `text`, `start` (`"query"` or `"constraint"`), optional `model` for name resolution | `{"canonical", "ast", "diagnostics"}` for the query editor (A3) |
| `version` *(also exposed)* | — | `{"engine_version", "schema_versions": {"cobound", "bound_result"}, "backends": [...], "api_version": "1"}` |

The R and Python packages call the same core functions directly, without JSON round trips. Their results are identical
to the engine API once the embedded-model option is accounted for (core `solve()` does not embed; the engine `solve`
embeds by default, §7 — pass `omit_model` for a byte-identical core result): the corpus tests (B4/B5) compare
`to_json(solve(m))` with the engine's `solve` output with embedding omitted.

### Parameter grids over JSON (X2)

**Status.** Rust (`co_bounds::evaluate_with_parameters` / `evaluate_parameter_grid`, `crates/co-bounds/src/eval.rs`),
R (`evaluate_bounds(bounds, probs, parameters)`, `evaluate_parameter_grid(bounds, probs, points)`, the CLI
single-point form), Python (B5, §4: `evaluate_with_parameters` / `evaluate_parameter_grid`) and the engine JSON
functions (native, WASM and Tauri) **implement** the semantics below.
R's per-point shape — a list of entries each with `result` and `error`, exactly one of which is null — is the shape
the JSON form mirrors. Python's per-point `error` is a `co.EngineError` carrying the diagnostic code
(`infeasible` vs `invalid`), whereas R's is the message string.

**Parameter maps.** A parameter map is a JSON object keyed by parameter name: `{"delta": "1/2", "unused": "1/4"}`.
Values are canonical integer or rational strings (`"0"`, `"1/2"`), finite decimal strings (including exponent notation,
such as `"0.25"` or `"2.5e-1"`), or JSON numbers. Decimal input is read exactly without binary floating-point
conversion (`"0.1"` or `0.1` → `1/10`); string fractions remain canonical and reduced (`"2/4"` is invalid).
Decimal strings use the user-data parser, including its optional sign, surrounding whitespace, and exponent magnitude
limit of 4096. They are exact inputs, not eligible for probability snapping; `exact` selects the *output* encoding
only. A map must contain every parameter declared by the
bound result and no others — missing or unknown names are point errors (code `invalid`), and parameter defaults are
never substituted. `probabilities` obeys the same encoding rules and must contain exactly the result's observables.

**Per-point errors.** `evaluate_parameter_grid` never aborts on a bad point and never answers an infeasible point with
bounds. Code `infeasible` (`message` `"infeasible joint point"`) means the point lies outside a declared range or
violates the joint domain — including when every parameter is in range but the joint observable–parameter point is
not; code `invalid` covers missing/unknown parameters and unparsable values, with the Rust error string as `message`.
`evaluate_with_parameters` promotes the same failures to `ok: false` with one diagnostic of code `infeasible` /
`invalid`, and reports request-level problems (malformed `bounds`/`probabilities`) with code `invalid_request`.

**Worked example** (model `Z -> X -> Y`, latent set `{X,Y}`, query `ATE(X -> Y)`, constraint `p{X(Z = 0) = 1} == delta`,
parameters `delta ∈ [0,1]`, `unused ∈ [1/4,1/2]` — `unused` occurs in no term — every observable probability `1/4`).
Substitute the schema 1.2 result from solving that model with cddlib and default redundancy for the `bounds` placeholder;
term indices are zero-based and refer to that particular result (other backends may order terms differently):

```json
{"api_version": "1", "bounds": "<substitute solved schema 1.2 result>",
 "probabilities": {"p_X_0_Y_0__Z_0": "1/4", "p_X_1_Y_0__Z_0": "1/4",
                   "p_X_0_Y_1__Z_0": "1/4", "p_X_1_Y_1__Z_0": "1/4",
                   "p_X_0_Y_0__Z_1": "1/4", "p_X_1_Y_0__Z_1": "1/4",
                   "p_X_0_Y_1__Z_1": "1/4", "p_X_1_Y_1__Z_1": "1/4"},
 "points": [{"delta": "1/2", "unused": "1/4"}, {"delta": "0", "unused": "1/4"}, {"delta": "1/2", "unused": "1/2"}],
 "exact": true}
```

response:

```json
{"api_version": "1", "ok": true, "diagnostics": [], "result": {"points": [
  {"index": 0, "result": {"lower": "-1/2", "upper": "1/2", "lower_term": 1, "upper_term": 4,
                          "lower_active": [1, 5, 6, 7], "upper_active": [4, 5, 6, 7], "valid": true, "violations": []},
   "error": null},
  {"index": 1, "result": null, "error": {"code": "infeasible", "message": "infeasible joint point"}},
  {"index": 2, "result": {"lower": "-1/2", "upper": "1/2", "lower_term": 1, "upper_term": 4,
                          "lower_active": [1, 5, 6, 7], "upper_active": [4, 5, 6, 7], "valid": true, "violations": []},
   "error": null}]}}
```

Point 1 (`delta = 0`) cannot realise `p{X(Z = 0) = 1} == 0` against the given probabilities, so it is an error, not a
bound; the order of the entries [0, 1, 2] matches the request. Pinned by `crates/co-bounds/tests/api_grid_example.rs`,
`crates/co-engine/tests/parameter_api.rs` (JSON) and `bindings/r/causaloptim2/tests/testthat/test-parameters.R`.
