# causaloptim2: proposal for a rewrite

*Revised 2026-12-04 with decisions D1–D14. Sources reviewed: `~/Code/causaloptim` (R package v1.1.0, HEAD `ba6a131`),
`~/Code/causaloptim-lean` (HEAD `e034fa3`), Sachs et al. (JCGS 2023) and its supplement, Jonzon, Sachs & Gabriel
(R Journal 2023, RJ-2023-083), Jonzon, Gabriel, Sjölander & Sachs (arXiv:2502.03156v2), and Bellot (arXiv:2611.33950v1;
future project, §10).*

---

## 0. Summary

Rebuild causaloptim as **causaloptim2**: **one exact-arithmetic engine written in Rust**, with several front ends on top
of it:

* a **desktop app** (Tauri) and a **zero-install web app**. Both share one TypeScript UI. The desktop app runs the engine
  natively; the web app runs it as WebAssembly in a Web Worker;
* a **CLI**;
* **R and Python packages** (`causaloptim2`) that call the same engine. They have a full programmatic API for methods
  work, and bounds derived in the app can be loaded and applied to data with no re-derivation.

Bounds become **structured objects** (an exact-rational AST plus provenance and certificates) instead of strings. LaTeX,
R, Python, JS, Stan and JSON exporters are generated from that AST.

Correctness rests on three things:

1. a golden corpus built from every existing known-bound test;
2. differential testing against causaloptim 1.1.0 at exact rational points;
3. certificates (validity: dual feasibility; sharpness: primal witness).

Performance target: the end-to-end pipeline is no slower than 1.1.0 on any test-suite model, and the vertex enumeration
step is no slower than rcdd/cddlib. In the measured baseline, R model construction, not cddlib, dominates the runtime of
most problems (see §1.3).

Extensions in 2.0 are **Tier A only**: those provably inside the linear framework. Tier B research and the Bellot (2026)
criterion are future projects.

Covariate averaging (Jonzon et al. 2025) becomes a first-class workflow that reports covariate-marginal,
covariate-averaged and covariate-optimal bounds side by side, plus validity and sharpness audits grounded in that paper's
Propositions 1–2.

---

## Decisions log (2026-12-04)

| # | Decision | Effect on this document |
|---|---|---|
| D1 | WASM web app + Tauri desktop app, sharing one TypeScript UI | §3, §3.5 |
| D2 | Core crates MIT; bundled cddlib/lrslib make the shipped app, R package and Python wheels GPL-2+ | §3.4, §9 |
| D3 | R and Python packages with a **full programmatic API**, not loaders only | §3.6 |
| D4 | 2.0 scope is **Tier A (A1–A4) only**. All Tier B research (B1, B2, mpLP critical regions) goes to future projects | §5, §8 |
| D5 | Covariates: symbolic averaging for discrete S in the app; continuous S via user-supplied predictions plus bootstrap CIs in R/Python. **No Levis et al. influence-function estimators** | §6 |
| D6 | Extend `causaloptim-lean` alongside the rewrite. **No Lean export of certificates** (§4.4 dropped) | §4.4, §11 |
| D7 | Quarto book that links to the Verso/Lean site | §7 |
| D8 | Name: **causaloptim2** for the app, the CLI, the R package (a new CRAN package; `causaloptim` 1.x stays as is) and the Python package | throughout |
| D9 | New monorepo `~/Code/causaloptim2`; new Rust (`rcoder`) and TypeScript (`tcoder`) worker profiles | §12 |
| D10 | Benchmark and performance-gate set = **the models in the existing causaloptim test suite** | §4.3 |
| D11 | Audience includes **methodologists** writing new methods papers: intermediate objects, matrices, LP exports, batch/CLI use and simulation helpers are first-class | §3.5, §3.6 |
| D12–14 | **Bellot (2026) implementation deferred to a future project** (hyperedge semantics, pinning, root blocks, data-weighted objectives, outreach). The 2.0 data model stores confounding in a forward-compatible way, but 2.0 semantics are the Sachs et al. conditions | §3.1, §3.3, §10 |

---

## 1. Review of the current system

### 1.1 Pipeline (R package)

| Step | Function(s) | Implementation |
|---|---|---|
| Graph input | Shiny app (`inst/shiny/interface`, d3 v3 `graph-creator.js`), `initialize_graph` | igraph with vertex attributes `leftside`, `latent`, `nvals` and edge attributes `rlconnect`, `edge.monotone`; the user places variables in left/right boxes with `Ul`/`Ur` |
| Response functions | `create_response_function` | One R closure per response type, built with `switch(paste0(parents))` |
| Constraint pruning | `create_q_matrix` | `expand.grid` plus `merge` to drop response-type combinations that violate the parsed constraints (`parse_constraints`) |
| Causal model | `create_causalmodel` | `R` matrix via a recursive `gee_r` over every (response-type row × variable); the linearity flag `linear.if.true` comes from a table check; observable constraints come from `rcdd::scdd` V→H |
| Query | `parse_effect`, `check_linear_objective`, `create_effect_vector` | Text is split on `+`/`-` and turned into nested lists via `eval(parse())`; missing paths are filled in; `c0` gets ±1 coefficients |
| Bounds | `optimize_effect_2` → `opt_effect` | Dual H-representation → `rcdd::scdd` exact vertex enumeration → strings of the form `"\nMAX {\n ... \n}\n"` |
| Use | `interpret_bounds`, `latex_bounds` | Regex re-parsing of the bound strings into an R function or LaTeX |
| Certificates (new in 1.1.0) | `prepare_certificates`, `cell_certificate[_at_p]`, `verify`, `mint_at` | Dual vertex = validity witness; tight-basis or restricted-LP primal = sharpness witness; exact rationals; equality constraints only |

### 1.2 What to keep

* The theory, and the method's guarantees under Conditions 1–6.
* **Exact rational arithmetic** end to end.
* The nested, path-dependent counterfactual language, e.g. `p{Y(M(X = 0), X = 1) = 1}`.
* Categorical variables. Monotonicity and other response-type restrictions.
* Derivation of **testable observable constraints** (e.g. IV inequalities), and `check_constraints_violated`.
* The **computational linearity checks**. These already go beyond the syntactic conditions: the outcome-dependent-sampling
  test (`S = 1` only) passes through them.
* The known-bounds tests (Balke–Pearl IV, Cai et al. CDE, Sjölander NDE, monotone mediation, two IVs, IV with
  outcome-dependent sampling, Sina's ordering bug) and the certification tests.
* The hyperarc-encoding work (Markham et al.; Shridharan & Iyengar 2023): the same sharp bounds with |H| ≤ |R| LP variables.

### 1.3 What to fix: measured issues

Baseline on this machine with causaloptim 1.1.0 (`~/.hermes/cache/scratch/coreview/bench*.R`):

| Problem | \|q\| | \|p\| | `analyze_graph` | `optimize_effect_2` | Terms L/U |
|---|---:|---:|---:|---:|---:|
| confounded X→Y | 8 | 4 | 0.05 s | 0.00 s | 1/1 |
| IV, binary | 16 | 8 | 0.11 s | 0.01 s | 8/8 |
| IV, ternary Z | 32 | 12 | 0.29 s | 0.04 s | 39/39 |
| IV, ternary X | 72 | 12 | 0.41 s | 0.04 s | 10/10 |
| mediator, NDE | 64 | 8 | 0.36 s | 0.02 s | 3/3 |
| two IVs | 64 | 16 | **2.31 s** | 0.38 s | 112/112 |
| two IVs + 1 monotonicity | 48 | 16 | **1.65 s** | 0.12 s | 67/67 |
| IV + mediator (explicit nesting) | 256 | 16 | **1.77 s** | 0.31 s | 18/18 |
| IV, ternary Z and X | 216 | 18 | **2.12 s** | **1.78 s** | 165/165 |

Findings:

1. **Model construction in interpreted R dominates** small and medium problems. It evaluates R closures per cell in nested
   loops. A compiled bitset enumerator should be 10–100× faster.
2. **Conditions are checked inconsistently.** In 1.1.0, `p{Y(X = 1) = 1}` is rejected as "does not imply a linear
   objective" for (a) the IV + mediator DAG and (b) the mediator DAG with X on the left. The explicitly nested
   `p{Y(M(X = 1), X = 1) = 1}` works. `create_effect_vector` fills in missing paths, but `check_linear_objective` uses a
   different path routine (`check_parents`). These are exactly the bugs differential testing will catch.
3. **String representations everywhere.**
   * Parameter names like `p00_1` become ambiguous once a variable has ≥ 10 levels.
   * `interpret_bounds` and `latex_bounds` re-parse with regex.
   * Bounds cannot be exported in machine-readable form, and contain no provenance.
4. **`parse_effect` uses `eval(parse())` on user text.** This is a code-injection risk in a hosted app. The parser also has
   no error positions, and only ±1 coefficients are possible (the RJ paper notes "unit coefficients only").
5. **The model actually used is invisible.** Worst-case confounding within each side is always imposed, regardless of the
   DAG drawn. If the user omits a `Ur` arc, the bounds are still valid but may not be sharp (Corollary 2), and the user is
   never told. The left/right/`Ul`/`Ur` construction is also a modelling burden that the software could carry instead.
6. **Inequality constraints (`iqR`/`iqb`) are only partially supported.** Certification rejects them.
7. **Output is not simplified.** Terms that never attain the max/min over the observable polytope are not pruned. Nothing
   reports which term is active for a given dataset.
8. **Deployment** needs R + shiny + rcdd (GPL) + igraph, with ~1 MB of vendored JS and d3 v3; the hosted version runs on
   shinyapps.io.

### 1.4 The Lean library and how a rewrite should use it

Already proven, sorry-free:

* Prop. 1: canonical partitions.
* Prop. 2: `p = Pq`, `ΛP = P*`, and completeness via `condObs_realizable`.
* Prop. 3: binary α. It is stated for the **semantic** condition `Query.OnlyR` ("the query event is determined by the
  R-side response functions"), which is weaker than the syntactic Conditions 5–6.
* Corollary 1.
* Prop. 4: validity and tightness. The proof uses the extreme value theorem plus realizability; no duality is needed.
* Weak-duality certificates.
* The §6.1 worked example.

Not yet proven:

* the finite max-over-vertices *form* of the bounds;
* anything about covariates;
* the extensions below.

The rewrite should:

* **use `OnlyR` as its query admissibility test**, checked exactly by enumeration (Tier A1);
* **link every user-facing claim** ("valid", "sharp", "valid but not guaranteed sharp") to a named theorem in the Verso
  site;
* optionally **export Lean-checkable validity certificates** for small problems (§4.4).

---

## 2. Requirements → design principles

| Requirement | Design response |
|---|---|
| Easy install | Signed installers (Win/macOS/Linux) with no runtime dependencies, plus a static web app (WASM) needing no install; project files and shareable URLs |
| Slick, informative UI | Graph editor with *live* condition checking and highlighted offending elements; automatic side assignment; a "model used vs. model drawn" overlay; a query editor with autocomplete, inline errors and a plain-English rendering |
| Robust, fast backend | Rust core; exact rationals (GMP-backed or `malachite`); pluggable vertex-enumeration backends; golden corpus + differential + property tests; CI benchmark gates |
| Useful output | Bound AST with provenance hash; LaTeX/MathML/Markdown; generated R/Python/JS/Stan/Julia functions; JSON for R/Python loaders; evaluation on data with CI support |
| Documentation & pedagogy | Quarto book (theory, tutorials, gallery of known bounds, limitations); in-app "explain this step" panels tied to Props 1–4 and to Lean theorem names |
| Extensions | Tier A (provable, linear) shipped in 2.0; Tier B as flagged research modules; covariate workflow per Jonzon et al. |

---

## 3. Proposed architecture

```
                   ┌──────────────────────────── UI (TypeScript, React or Svelte) ────────────────────────────┐
                   │ Graph editor (xyflow) · Query editor (CodeMirror 6 + custom grammar) · Results/Explain  │
                   └───────────────┬───────────────────────────────────────────────┬───────────────────────────┘
                     Tauri IPC (native, multithreaded)            wasm-bindgen in Web Worker (web app)
                                   │                                               │
 ┌──────────────────────────────── co-core (Rust workspace) ────────────────────────────────────────────────┐
 │ co-model   DAG + latent confounding, auto side assignment, condition checker with explanations        │
 │ co-query   grammar/parser (spans, diagnostics), counterfactual semantics, OnlyR check                  │
 │ co-lp      response types (bitsets), P / α / constraint matrices, column merging, hyperarc encoding    │
 │ co-poly    exact LP (rational simplex) + vertex enumeration backends: cddlib | lrslib | native        │
 │ co-bounds  bound AST, dominance pruning, active-region info, evaluation (f64 & exact), exporters       │
 │ co-cert    validity/sharpness certificates (port of certification.R) + Lean export                     │
 │ co-cov     covariate-conditional / averaged / optimal bounds and audits                                │
 │ co-cli     command line: `causaloptim solve problem.cobound --format latex`                            │
 └──────────────┬─────────────────────────────────────────────┬───────────────────────────────────────────┘
        extendr (R package)                            PyO3/maturin (Python package)
```

### 3.1 Data model

* **`*.cobound` project file** (versioned JSON). It holds:
  * variables (name, levels, labels);
  * directed edges;
  * latent confounding, stored as explicit latent sets ("hyperedges"; a bidirected arc is a set of size 2), so the future
    Bellot project (§10) needs no schema break. **In 2.0 the semantics are the Sachs et al. ones:** all confounding within
    a side is merged into one worst-case latent (Conditions 3–4). Wherever the drawn model asserts less confounding, the
    result is labelled "valid; sharpness not guaranteed (Corollary 2)" (A4);
  * observation regimes (observational, selected, marginal, experimental);
  * constraints and the query.

  The `Ul`/`Ur` convention is removed from the user-facing model. Side assignment is derived and shown.
* **Bound result.** Lower and upper bounds, each a max or min over affine terms. Each term has exact rational coefficients
  over named observables. The result also carries:
  * an **observable dictionary** mapping each symbol to its event, e.g. `p[X=1,Y=0 | Z=1]`, so naming is unambiguous for
    any number of levels;
  * the model hash, engine version and options;
  * certificates;
  * per-term active-region information (optional).

### 3.2 Query and constraint language

* A formal grammar (EBNF, implemented with `chumsky` or `pest`) that is a **superset of the current syntax**, so existing
  queries parse unchanged.
* Additions:
  * rational coefficients, e.g. `0.5*p{...}` or `1/2 p{...}`;
  * named shorthands that expand visibly: `ATE(X -> Y)`, `CDE(X -> Y | M = 0)`, `NDE`, `NIE`, `PNS`, compliers, ...;
  * implicit path completion with *one* consistent semantics, always shown in expanded form;
  * conditional queries with observed denominators (Tier B1).
* Constraint forms:
  * response-type restrictions, e.g. `X(Z = 1) >= X(Z = 0)` and monotone-edge toggles;
  * **linear constraints on counterfactual probabilities**, optionally with **symbolic sensitivity parameters** (Tier A3),
    e.g. `p{X(Z = 1) = 0; X(Z = 0) = 1} <= delta`.
* No `eval`: the parser produces a typed AST, and diagnostics carry source spans for the editor.

### 3.3 Engine pipeline

1. **Compile.** Parse; resolve names and levels; expand shorthands.
2. **Check.** Graph is a DAG; automatic side assignment (below); Conditions 1–4 hold for the chosen partition; the query
   satisfies `OnlyR` (exact). Each failed check produces a structured explanation and a suggested fix.
3. **Construct.** Enumerate R-side response types as compact integer codes. Build `P` (or `P*`/Λ), α, and the constraint
   rows. Merge identical columns (generalizing `reduce.sets`). Optionally use the hyperarc encoding.
4. **Solve.**
   * *Symbolic mode*: dual polyhedron → exact vertex enumeration → terms.
   * *Numeric-exact mode*: an exact rational LP at given data. It is used for evaluation, audits, Tier B1, and problems
     too large for symbolic enumeration.
5. **Simplify.** LP-based dominance pruning over the observable polytope: drop terms that never attain the max. Optionally
   record each term's active region.
6. **Certify.** Validity and sharpness witnesses. Sharpness at user data uses the restricted LP of
   `cell_certificate_at_p`.
7. **Export** to the formats listed in §3.6.

> **2.0 uses the side assignment below.** Bellot's c-component pipeline (§10.2) is the planned replacement in a future
> project (D12–14).

**Automatic side assignment.** *This is the planner's derivation; it must be verified, ideally in Lean, before release.*

* Condition 1 forces the R side to be descendant-closed. Condition 2 forces it to be a union of districts (c-components).
* So for a query with outcome set O, take **R\* = the smallest descendant-closed union of districts containing O**. Put
  everything else on the left. Then check Condition 6/`OnlyR`. If that fails, enlarge R; enlarging R is always a valid
  relaxation.
* The UI shows the chosen partition, any alternative admissible partitions, and what each one costs.
* Conditions 3–4 (worst-case confounding within each side) are imposed. Wherever the drawn DAG asserts *less*
  confounding, the overlay marks the added arcs as "assumptions not used". The result is then labelled "valid; sharpness
  not guaranteed (Corollary 2)".

### 3.4 Vertex enumeration backends

* `cddlib` via FFI gives parity with rcdd (double description, exact).
* `lrslib` (reverse search, low memory, built-in exact arithmetic with GMP fallback, parallel `mplrs`) is a candidate for
  large outputs. The dual polytopes here are highly degenerate 0/1 systems, a case where reverse search can lose to double
  description. **Choose per problem from benchmarks, not a priori.**
* A native Rust double-description implementation is optional and later. It is only needed for a permissive (non-GPL)
  build or for exploiting problem structure such as symmetry and 0/1 columns.
* **Performance research track:** multi-parametric-LP critical-region enumeration restricted to the observable polytope.
  It outputs only non-dominated terms, together with their active regions, and could avoid enumerating irrelevant dual
  vertices entirely.
* Licensing: cddlib and lrslib are GPL-2+. rcdd is already GPL, but bundling either library into an app binary makes the
  distributed binary GPL. See decision D2.

### 3.5 Apps and UI

* **Graph pane.**
  * Draw nodes and edges; set levels per variable; draw confounding as bidirected arcs; toggle monotone edges.
  * Left/right shading is computed automatically.
  * Conditions are evaluated live and offending edges and nodes are highlighted. For example: *"Edge M → Z goes from the
    outcome side to the conditioning side (Condition 1). Fix: move Z to the outcome side, or delete the edge."*
  * A model-size meter shows estimated |q|, |p| and a complexity warning *before* computing. This replaces today's
    "multilevel variables may have a large impact".
* **Query pane.**
  * CodeMirror with variable and level autocomplete, live parsing, and inline diagnostics.
  * A rendered-math preview and a plain-English reading.
  * A template gallery (ATE, CDE, NDE, PNS, compliers, ...) and an `OnlyR` badge.
* **Constraints pane.** Text and toggles. Shows which response types each constraint removes, e.g. "defiers removed".
* **Results pane.**
  * Rendered bounds; a toggle between pruned and unpruned terms; term counts.
  * A **"use my data"** panel: enter counts or probabilities or upload CSV. It returns point bounds and the active term,
    checks testable implications (violations flagged), and gives bootstrap intervals.
  * Plots of bounds against a sensitivity parameter.
  * Export menu.
* **Explain mode.** Step-through panels:
  1. response-type table (with familiar names such as compliers or never-takers where applicable);
  2. the `P` matrix heat-map;
  3. α;
  4. the LP;
  5. dual vertices → bound terms.

  Each step cites the proposition and the Lean theorem.
* **Projects and sharing.** `.cobound` files; URL-encoded projects for the web app; a gallery of the published examples.
* Testing: Playwright end-to-end tests replace `test-server.R`.

### 3.6 Outputs

LaTeX (`cases`/`align`, choice of `P`/`Pr` notation), MathML, Markdown, plain text, JSON, and generated code for R
(vectorized), Python (NumPy), JavaScript, Stan and Julia.

The **R and Python packages** offer:

* `read_cobound()` → bound object → `evaluate(data | counts | probabilities)`;
* a check of the observable constraints;
* bootstrap CIs;
* covariate averaging (§6).

**R and Python packages (D3, D8, D11).** `causaloptim2` is a new CRAN package wrapping the Rust core via extendr (CRAN
accepts vendored Rust crates), plus a PyPI package of the same name via PyO3/maturin. `causaloptim` 1.x stays on CRAN
unchanged, so no shims are needed. Both packages expose the full engine:

* build graphs, queries and constraints in code (igraph/networkx/string input);
* compute bounds in batch;
* access intermediate objects: response types, `P`, α, the LP, dual vertices, certificates;
* export LPs (cdd `.ine`, lrs, MPS/LP, JSON);
* simulation helpers (ports of `sample_distribution`, `sample_distribution_rational` and `simulate_bounds`);
* evaluate bounds on data and compute bootstrap CIs;
* covariate averaging;
* `read_cobound()`/`write_cobound()`;
* `from_causaloptim()`, which converts 1.x graphs, effects and constraints so old analyses can be re-run.

**Licensing:** because the packages vendor cddlib, the R package and Python wheels are GPL-2+ (D2).

---

## 4. Correctness and performance plan

### 4.1 Golden corpus

Convert each case in `test-known-bounds.R`, `test-certification.R`, `test-check-linearity.R`, `test-inequalities.R`,
`test-processing.R`, the vignettes (example-code, hyperarc, certification) and the RJ-paper examples (mediation,
Mendelian randomization) into `corpus/*.cobound` + expected bounds.

Compare by:

1. **term-set equality** after canonical normalization (term order and printing ignored);
2. **exact rational evaluation** at random points from the model, using a port of `sample_distribution_rational`.

### 4.2 Differential and property testing

* **Random problem generator:** DAGs up to ~6 variables with 2–4 levels, plus queries and constraints. Compare against
  causaloptim 1.1.0 where 1.1.0 succeeds, at exact rational points. Every discrepancy is triaged as a 1.1.0 bug or a 2.0
  bug and becomes a corpus entry. Two known cases are already in §1.3, finding 2.
* **Validity property:** for random q, `L(Pq) ≤ αᵀq ≤ U(Pq)`, checked exactly.
* **Tightness property:** at random feasible p, the exact LP optimum equals the symbolic bound.
* **Certificate property:** every term has a verified dual certificate. Sharpness witnesses verify at sampled p.

### 4.3 Performance gates (CI)

* For each corpus problem: 2.0 end-to-end ≤ 1.1.0 end-to-end, and 2.0 vertex enumeration ≤ rcdd `scdd` on the same
  H-representation.
* Track a "stretch" suite of problems that are slow today (≥ 10 s in 1.1.0) to quantify the gains from hyperarc
  encoding, column merging and backend choice.

### 4.4 Proof-carrying bounds — dropped (D6)

*Not in scope. Kept for reference only.*

For small problems, emit a Lean file containing the concrete `P`, `c` and the dual vectors. It proves validity of each
term through `Bound.dual_certificate_le_lowerBound` / `upperBound_le_dual_certificate`, with entries checked by
`norm_num`/`decide`. Sharpness certificates would come later, if at all.

---

## 5. Extensions beyond Propositions 2–3: an honest scoping

General **symbolic sharp** bounds outside the linear class would require symbolic nonlinear (polynomial) optimization.
Cylindrical algebraic decomposition, the general tool for that, is doubly exponential, so it is out of scope. What *is*
possible:

> **2.0 scope (D4, D12–14): Tier A1–A4 only.** Tier B and the Bellot-based tiers in §10.4 are future projects.

### Tier A: provable within the linear framework (propose for 2.0)

* **A1. Semantic query admissibility (`OnlyR`) in place of syntactic Conditions 5–6.**
  * The Lean `proposition4_valid` / `proposition4_tight` already take `Q.OnlyR J` as their hypothesis.
  * `OnlyR` is decidable by enumeration over response types, so any query whose event is determined by the R-side
    response functions gets valid and tight bounds, even if it breaks the syntactic conditions.
  * Strictly broader than Conditions 5–6, with no new theory needed.
* **A2. General linear observation maps and data fusion.**
  * The observed quantities may be any linear functionals of q. Examples:
    * selection (only `S = 1` observed; outcome-dependent sampling);
    * missing or partially observed cells;
    * marginal tables (Ramsahai-style "bivariate" IV observations);
    * experimental-arm data `p(y | do(x))`, possibly combined with observational data.
  * The feasible set becomes `{q ∈ Δ : M q = m}`. Validity and tightness follow from the same compactness + realizability
    argument as Prop. 4. This needs a short Lean generalization of `Bound.lean`.
  * Today's code handles some of these ad hoc (`p.vals` subsets). 2.0 makes them a declared, checked part of the model.
* **A3. Symbolic sensitivity parameters in linear constraints.**
  * Example: "proportion of defiers ≤ δ".
  * The parameters enter the dual objective linearly, so the bounds are max/min of affine functions in (p, δ). They are
    valid and sharp for each fixed δ, with plots over δ in the UI.
* **A4. Explicit relaxation for DAGs outside the class.**
  * Embed the drawn model in the nearest admissible supermodel (Corollary 2, already in the R code implicitly).
  * Report exactly which assumptions were dropped.
  * Label the bounds "valid, not guaranteed sharp". The current software does this silently.

### Tier B: research tracks (prototype in numeric-exact mode; symbolic where feasible)

* **B1. Objectives with observed weights.**
  * Applies to queries whose event depends on L-side variables through observed marginals:
    * marginal effects when a left-side covariate has arrows into the R side;
    * ETT-type queries with a non-empty left side (Condition 6(iii)).
  * The objective `Σ_s p(s) α_sᵀ q` is linear in q, with data-dependent coefficients.
  * *Numerically* it is one exact LP per dataset, which is valid and sharp.
  * *Symbolically* it is a parametric-objective LP: piecewise, rational in p(s), feasible for small left sides.
  * This is precisely the **covariate-optimal** bound for left-side covariates (§6), so B1 and the covariate workflow
    reinforce each other.
* **B2. Numeric sharp bounds for genuinely nonlinear models.**
  * Applies to independent latent components that cannot be merged without losing assumptions (more than two sides, or
    downstream districts).
  * Approach: polynomial optimization with valid outer bounds and a reported optimality gap, in the spirit of
    Duarte et al.'s automated approach.
  * Large scope. Optional module, after 2.0.

**Out of scope:** continuous outcomes without discretization; general symbolic CAD.

---

## 6. Covariate averaging (Jonzon, Gabriel, Sjölander & Sachs 2025)

Key facts the software must respect:

* **Prop. 1:** pointwise-valid conditional bounds `{L_s}` average to a valid bound `L̄ = ∫ L_s dP_S`.
* **Prop. 2:** `L̄` is sharp **iff** `{L_s}` is *uniformly* sharp. A single `P_V` must make every stratum's bound
  approximately attained simultaneously; pointwise sharpness is not enough.
* Covariate-averaged bounds can be **wider** than covariate-marginal ones (simulation settings d, f).
* Covariate-optimal bounds (S included in the DAG and solved with causaloptim) are always contained in both.

Workflow in the app ("Add covariate"):

1. The user adds covariate(s) S and picks a role:
   * **ancillary**: position unspecified. This is Levis et al.'s model, with assumptions 1–2 only;
   * **placed in the DAG**.
2. The engine reports three bounds side by side, each with its guarantee label:
   * **cm** (covariate-marginal): the base bound, ignoring S;
   * **ca** (covariate-averaged): `L̄ = Σ_s p(s) L_s(p(· | s))`;
   * **co** (covariate-optimal): S in the DAG.
3. **Computing `L_s` needs no new vertex enumeration.** It is the base bound with every observable conditioned on
   `S = s`. For discrete S, `L̄` is a symbolic expression and is exported like any other bound.
4. **Continuous or high-dimensional S** (R/Python packages):
   * the user supplies fitted conditional-probability predictions `p̂(· | S_i)` from any model;
   * the package computes `n⁻¹ Σ_i L(p̂(· | S_i))` with bootstrap CIs;
   * influence-function-based estimators (Levis et al. 2023) are not planned (D5).
5. **Validity check (S placed in the DAG).**
   * Pointwise validity requires the conditional model given `S = s` to satisfy the base model's assumptions.
   * A sufficient graphical criterion would be: no collider path through S connecting the L-side and R-side latent
     structure, i.e. U_L ⫫ U_R | S in the augmented graph, and S does not open paths into the instrument. *This is the
     planner's derivation and needs proof.*
   * The paper's setting f, valid in simulation but violating such a criterion, shows that the criterion is only
     sufficient. Until it is proven, validity is reported as "checked by audit" rather than "guaranteed".
6. **Sharpness audit (Prop. 2, made computational).**
   * Compute `co` only when the S-augmented DAG satisfies Conditions 1–6 (with A1). Otherwise report "co not available in
     2.0". That case needs a data-weighted objective: B1 / Bellot, a future project.
   * Compare it exactly with `ca`, at the user's data and across sampled `P_V`.
   * Report "ca is sharp at these data" or "ca is not sharp: gap = ...", with an exact counterexample distribution.
7. **Lean.** Formalize finite-S versions of Props 1–2. These are short arguments given the existing `Probability/Finite`
   library.

---

## 7. Documentation and pedagogy

* **Quarto book** (renders R and Python, deploys to GitHub Pages). Chapters:
  1. what bounds are and when to use them;
  2. response functions;
  3. linear relations;
  4. queries;
  5. the LP and its dual;
  6. what "valid" and "sharp" mean, including pointwise vs. uniform;
  7. the admissible class and its limits;
  8. relaxations;
  9. covariates;
  10. extensions;
  11. a gallery of known bounds with derivations reproduced live.
* Every theorem statement links to the Verso/Lean page that proves it. The Lean repo stays separate, and the book links to
  it.
* In-app contextual help uses the same source fragments, so docs and app cannot drift.
* A "Limitations" page states plainly what is not supported and why.

---

## 8. Roadmap (preview of the Kanban breakdown)

| Phase | Deliverable | Exit criterion |
|---|---|---|
| P0 Spec | `.cobound` schema, query grammar (EBNF), bound-result schema, golden corpus extracted from the R tests, baseline benchmarks | Corpus round-trips through 1.1.0; schema reviewed |
| P1 Engine parity | co-model (side assignment + Conditions 1–6 / OnlyR checks) / co-query / co-lp / co-poly (cddlib) / co-bounds core; CLI | 100 % of the corpus matches exactly; differential tests green |
| P2 Performance | lrslib backend, column merging, hyperarc encoding, dominance pruning | All performance gates pass; stretch-suite report |
| P3 Certificates | co-cert port incl. inequality constraints | Certificate property tests green |
| P4 App | UI (graph, query, constraints, results, explain), Tauri shell, WASM web build | Playwright E2E on corpus examples; installers on 3 OSes |
| P5 Outputs & bindings | Exporters; `causaloptim2` R package (full API + `from_causaloptim()`); Python package | Every 1.x vignette example reproduced through `from_causaloptim()` with identical bounds |
| P6 Tier A extensions | A1 (in P1), A2 observation maps, A3 sensitivity parameters, A4 relaxation report + Lean lemma for A2 | Each extension has a theorem link + corpus cases |
| P7 Covariates | cm/ca/co workflow, audits, R/Python averaging with CIs, Lean Props 1–2 (finite S) | Reproduces the arXiv:2502.03156 examples and simulation settings a–f |
| P8 Docs | Quarto book + in-app help | All chapters published; every claim linked |
| ~~P9 Research~~ | Deferred to future projects (D4, D12–14): B1, B2, mpLP critical regions, all of §10 | — |

---

## 9. Risks

| Risk | Mitigation |
|---|---|
| GMP/cddlib/lrslib in WASM | Fall back to native-only for big problems; lrslib's built-in arithmetic avoids GMP; prototype the WASM build in P0 |
| GPL licensing of bundled backends | Decide up front (D2); keep the core MIT and isolate GPL backends behind a feature flag |
| CRAN acceptance of a Rust-backed package | Follow the CRAN Rust policy (vendored crates, offline build); prior art exists |
| Automatic side assignment wrong in edge cases | Verify against the corpus and a brute-force partition search; Lean lemma (L3); the user can override |
| Covariate validity criterion unproven | Ship as "audit" until proven; never label "guaranteed" without a theorem |
| Scope creep from Tier B | Behind flags, separate milestones, explicit decision memos |
| (Future project) Bellot (2026) is a v1 preprint with terse proofs | Rely only on the sufficiency direction for "sharp" labels and formalize those lemmas first (§10.6) |

---

## 10. Addendum: Bellot (2026), "A Graphical Criterion for Linear Causal Bounds" (arXiv:2611.33950v1)

> **Future project, not 2.0 scope (D12–14).** The section is kept as the starting brief for that project. The only 2.0
> obligations it creates:
>
> * the forward-compatible latent-set storage in `.cobound` (§3.1);
> * Bellot's four "outside the Sachs class" graphs as A4 corpus cases (card X3). Three must be labelled "valid; sharpness
>   not guaranteed": the mediated chain, Z ↔ X, and the pair chain. Two independent instruments is labelled sharp, because
>   Corollary 2 concerns Condition 4 (R side) only: L-side confounding does not affect the conditional bounds. *Planner's
>   reading of JCGS Cor. 2 and Lean `proposition4_tight` (uniform μL); X3 verifies it.* **Verified (X3):** Cor. 2 is
>   stated for Condition 4 only (JCGS §5), and `proposition4_tight` attains the bounds via `compatible_of_feasible`,
>   whose μL is uniform on the product of the L-side response-function spaces (independent L-side response functions),
>   which every drawn L-side structure allows. Cases: `corpus/relaxation/`; labels: `corpus/sharpness-labels.json`.

### 10.1 What the paper does

* **Setting.**
  * Discrete variables; a positive observational table.
  * Latent confounding as **hyperedges**, with distinct hyperedges carrying independent latents.
  * **At most two hyperedges per c-component.**
  * "Linear" queries: linear combinations of counterfactual events, optionally divided by an observed probability.
* **Theorem 1.** The sharp bounds equal one LP for every positive table (with infeasibility exactly when the table is not
  reproducible) **iff** three tests hold:
  1. every *removed* (unread) c-component is **saturated**;
  2. every *remaining* c-component is **covered**: it is unconfounded, one hyperedge, or two hyperedges with a root block;
  3. the objective is **linear** after the reductions below.
* **Reductions that do the work:**
  * Lemma 1, **pinning**: an unconfounded variable evaluated in at most one world enters only through the observed kernel
    `P(V | pa)`.
  * **Removal** of unread c-components.
  * Lemma 2, two latents in one c-component: the realizable laws are exactly `R_S1 ⊥ R_S2`. This is linear (eq. 6) when
    `S1` consists of roots.
  * Prop. 2: dropping non-ancestors.
  * Def. 8: replacing functionals that lie in the constraint row space by data.
* **Prop. 1.** Zero restrictions (e.g. monotonicity) and "anchored" linear inequalities with data-fixed coefficients
  (Tan MSM, anchored Rosenbaum, c-dependence, MTS) keep the problem an LP.
* **Software: `partialid`.** A Python package (BSD-3, `0.1.0a5` alpha) that solves numerically with HiGHS/CVXPY and
  returns `tight=True/False`. The paper says explicitly that symbolic closed forms are out of scope: *"It returns numbers,
  not symbolic bounds."*
* **Relation to Sachs et al. Prop. 2.** Strictly contained (Sec. B.4, E.1). Four graphs are an LP under Thm. 1 but outside
  causaloptim's class:

  | Graph | Interval |
  |---|---|
  | Mediated chain X ↔ W → Y | [0.470, 0.570] |
  | Two independent instruments | [0.397, 0.789] |
  | Instrument with Z ↔ X | Balke–Pearl [0.283, 0.615] |
  | Pair chain (two hyperedges), PNS | [0, 0.6] |

**Independently checked here** (`~/.hermes/cache/scratch/coreview/bellot_check.R`, exact arithmetic):

| Check | Result | Matches Bellot |
|---|---|---|
| Pair chain, exact LP with constraint (25) (rcdd `lpcdd`) | PNS ∈ [0, 3/5]; P(Y₁=1) ∈ [7/20, 17/20] | Yes |
| Same graph, one hyperedge, causaloptim 1.1.0 | PNS ∈ [0, 0.65]; P(Y₁=1) ∈ [0.35, 0.85] | Yes |
| Mediated chain, ATE: causaloptim's forced one-hyperedge relaxation | [−0.48, 0.52] | — |
| Mediated chain, ATE: sharp bound with Y pinned (`(κ₁ − κ₀) × Manski bounds of X → W`) | [−0.08, 0.12] | Yes |

On this example, causaloptim's relaxation is about 5× wider than the sharp bound.

### 10.2 Effect on the plan: classifier and pipeline (replaces §3.3 "automatic side assignment")

Compile step 2 becomes Bellot's pipeline on the hyperedge model:

1. **Trim.** Restrict to the closure of the query variables under ancestors and c-components (Bellot Prop. 2).
2. **Identify.** If the query is point-identified (ID algorithm), return the *symbolic* identifying functional, e.g. the
   front-door formula, as a degenerate bound.
3. **Pin** unconfounded single-world variables (Lemma 1). Their c-factor properness, e.g. `P(y | x, w) = P(y | w)`, becomes
   a **testable implication**.
4. **Remove** unread components. Check saturation: reachability, the cross-edge test, and no two-sided blindness. Improper
   c-factors become testable implications. This completes the observable-constraint checking that today only covers the
   R side given L.
5. **Check covering** of the remaining components. A root block in a two-hyperedge component gives constraint (6).
6. **Check linearity** (Def. 8), via row-space reduction. This generalizes our `OnlyR` (A1).
7. **Classify and route:**

   | Class | Route |
   |---|---|
   | point | ID formula |
   | symbolic LP, K = 1 | today's vertex-enumeration path |
   | symbolic data-weighted, K > 1 | §10.5 |
   | numeric-exact LP | data-dependent coefficients |
   | bilinear or polynomial | merge-hyperedge relaxation (valid, labelled "not certified sharp"), optional outer bounds |

The UI's condition panel explains failures in Bellot's terms, with his witness constructions as the "why". Examples:
*"Y is evaluated in two worlds, so it cannot be pinned; PNS here is bilinear."* *"Neither latent contains both variables
that have parents, so the feasible set is not convex."*

### 10.3 Data model and UI

* **Hyperedges are first-class.** Two overlapping bidirected arcs mean **two independent latents**, which is narrower than
  one shared latent; one oval means one latent. This changes the bounds:
  * pair-chain PNS is [0, 0.6] with two hyperedges and [0, 0.65] with one;
  * the instrument with Z ↔ X is unchanged at [0.283, 0.615].

  The UI must show which semantics is in force. It should offer a one-click **"conservative: merge into one latent"**
  toggle that shows both intervals.
* The model-size meter and the explain mode should show **degree**: the number of free latent factors after pinning and
  removal (Bellot Table 1).

### 10.4 Revised extension tiers (replaces §5 lists)

**Core / Tier A** (provable, LP; ship in 2.0):

* **A0. Observed-denominator queries** (ETT, PN, PS as conditionals). Dividing by an observed probability is a positive
  rescaling (Def. 8). Trivial and symbolic. Moved from Tier B1.
* **A1′. Linearity by row-space reduction** (Def. 8), generalizing `OnlyR`.
* **A2. General linear observation maps.** Unchanged.
* **A3. RHS sensitivity parameters.** Symbolic. Unchanged.
* **A4. Merge-hyperedge relaxation** for uncovered or bilinear cases. Now precisely defined: merge latents until covered.
* **A5. Relaxed Condition 3.** The L side need not share one latent; unread components need only be saturated.
  * **causaloptim already returns the same bounds if the user adds `Ul`**. The gap is in the stated theorem, not the
    numbers. Two independent instruments are the canonical example.
  * Needs a small Lean lemma. Gain: correct testable implications (e.g. `Z1 ⊥ Z2`).
* **A6. Pinning** (Lemma 1). Numerically exact as an LP immediately. Symbolic via §10.5.
  * Unlocks unconfounded mediators and outcomes, and instruments read in the factual world.
  * Also shrinks the LP: the mediated chain drops from 64 to 8 response types.
* **A7. Two-hyperedge components with a root block** (Lemma 2, Cor. 3).
  * **Cor. 3(b): Z ↔ X (no Z ↔ Y) leaves Balke–Pearl unchanged** for any query that depends only on `R_Y`. Recognize this
    as a reduction to an existing symbolic problem.
  * The pair chain is symbolic via §10.5.
* **A8. Point identification** short-circuit with a symbolic ID formula.
* **A9. Anchored sensitivity models** (Tan MSM, MTS, c-dependence): numeric-exact, plus `bound_path` plots over Λ.
  Symbolic for fixed Λ when the conditional parameterization makes them data-free (§10.5).

**Tier B** (research):

* B1′. Symbolic data-weighted objectives for K > 2 (§10.5).
* B2. Bilinear/polynomial sharp bounds (Bellot's degree ≥ 2: mediated PNS, the triangle, ≥ 3 hyperedges). Outer bounds by
  McCormick/branch-and-bound, with a certified gap.
* B3. The open question of a graphical criterion for ≥ 3 hyperedges (Bellot B.3). A possible joint theory/Lean project.

### 10.5 Engine generalization: data-weighted objectives via joint projection

*Planner's derivation (standard Farkas/projection); verify each step, including against K = 1 parity.*

Pinning (κ = `P(V | pa)`), left-side covariates (weights `p(s)`), root-block components (weights `P(S1)`, after
reparameterizing `q(r1, ·) = P(S1 = r1) q_{r1}(·)`), and anchored sensitivity models (after conditioning on the treatment)
all share one form:

* bound = `min / max Σ_k w_k(p) · c_kᵀ q` over the data-free polytope `{q ≥ 0 : A q = b(p)}`;
* `w(p)` is a short vector of observed probabilities or kernels.

Proposed method:

1. **Project.** Let `M(b) = {(c_kᵀ q)_k : A q = b, q ≥ 0}`. Its H-representation `{m : G m + H b ≥ 0}` is the facet set of
   the cone generated by the stacked columns `[C; A]`. That is **one V→H conversion with cddlib**: the same operation
   `create_causalmodel` already uses for observable constraints, with the K objective rows stacked on top.
2. **K = 1 recovers today's method.** Facets with a positive m-coefficient are the lower-bound terms; negative, the upper
   terms; zero, the testable observable constraints. Bounds and testable implications come out of one enumeration.
   *Parity with `optimize_effect_2` on the corpus is the acceptance test.*
3. **K > 1.** The bound is the support function of `M(b)` in direction `w(p)`. The exported object is "`min wᵀm` subject
   to `G m + H p ≥ 0`". It can be evaluated by a K-dimensional exact LP, which is trivial in generated R/Python/JS code.
4. **K = 2** (binary pinned parent or binary covariate). The bound is a closed form by enumerating the vertices of a
   symbolic polygon, i.e. piecewise expressions. Example: mediated chain ATE = `(κ₁ − κ₀) × [bound on ATE of X on W]`,
   with the sign split.
5. **The bound-result schema** (§3.1) gains a `SupportFunction{G, H, w}` variant alongside `MaxOfAffine`/`MinOfAffine`.

### 10.6 Correctness, Lean and covariates

* **Corpus.** Add Bellot's tables and intervals (Sec. 4, Tables 5, 7, 8; Cor. 3) as exact-rational corpus cases. Add the
  negative cases (mediated PNS, the triangle, the Example 12 descendant) as "must classify as non-LP" tests.
* **Differential testing against `partialid`.** It is an independent implementation, pip-installable, and floating-point,
  so comparisons use a tolerance. Run it on random problems inside the Thm. 1 class, and also against Autobounds where
  feasible.
* **Lean** (in priority order). This needs a refactor from the L/R split to a hyperedge/c-component SCM.
  1. A5, Condition 3 relaxation: a small change to `Bounds.lean`.
  2. Lemma 1, pinning.
  3. Lemma 2 and Cor. 3(b).
  4. Prop. 2, non-ancestors.
  5. Covering → polytope (Lemma 8, sufficiency).
  6. Necessity (Lemmas 5–7): lowest priority, used only for messaging.

  Formalizing a v1 preprint's sufficiency claims is valuable in itself and could be a joint contribution.
* **Covariates (§6).**
  * When S is an unconfounded root (or otherwise pinnable), the covariate-optimal bound "co" is a Bellot LP with weights
    `p(s)`. That is exactly A6/§10.5, so the Prop. 2 sharpness audit of "ca" becomes computable in more settings.
  * Task: run the classifier on the six simulation settings (a–f) of arXiv:2502.03156 and record which "co" bounds are
    LP, symbolic or bilinear.

### 10.7 Positioning

* **partialid:** numeric only; broad, composable assumption catalogue; Python.
* **causaloptim 2:** symbolic bounds over Bellot's extended class wherever K is small, plus exact arithmetic,
  certificates, a GUI and Lean-backed claims.

Adopting Bellot's criterion as the classifier, while keeping symbolic output as the product's core, makes the two
complementary rather than competing.

---

## 11. Kanban breakdown (draft board `causaloptim2`)

### 11.1 Conventions

* **Repo and workspaces.**
  * Repo: `~/Code/causaloptim2`. Each card runs in a git worktree (`.worktrees/<task_id>`, branch `wt/<task_id>`) off
    `master`.
  * Lean cards run in `~/Code/causaloptim-lean` worktrees. They symlink `.lake/packages` to the main checkout's to avoid
    rebuilding Mathlib.
* **Title prefix** by stage: F foundations, E engine, P performance, C certificates, B bindings/outputs, X Tier A
  extensions, V covariates, A app, L Lean, D docs.
* **Review/merge protocol.**
  * Workers finish with `kanban_request_review`, not `kanban_complete`.
  * The reviewer (default profile, `sdlc-review` skill) verifies the card, merges `wt/<id>` into `master`, then completes
    it. Children therefore always branch from a master that contains their parents.
  * This avoids the "child worktree lacks parent commits" problem.
* **Every body carries:**
  * absolute evidence paths (this proposal, the 1.1.0 sources, the reference scripts);
  * exact acceptance commands;
  * "planner's derivation, verify" labels where applicable.
* **Toolchain facts for bodies:**
  * cargo 1.90 is in `~/bin`;
  * system node is v12, so prepend `/home/micsac/.nvm/versions/node/v24.13.0/bin` to PATH;
  * R with causaloptim 1.1.0 + rcdd is installed;
  * Lean is v4.31.0 / Mathlib v4.31.0, `autoImplicit := false`.

### 11.2 Cards

| ID | Title (short) | Assignee | Depends on | Key acceptance |
|---|---|---|---|---|
| F1 | Monorepo scaffold: Cargo workspace (co-model, co-query, co-lp, co-poly, co-bounds, co-cert, co-cov, co-cli, co-wasm), `app/`, `bindings/{r,python}`, `corpus/`, `bench/`, `docs/`, `spec/`, pinned toolchain, CI (fmt/clippy/test) | rcoder | — | `cargo test --workspace` green; CI config committed |
| F2 | Spec v1: `cobound.schema.json`, `bound-result.schema.json`, `query-grammar.ebnf` (superset of the 1.x syntax, one documented path-completion rule), observable naming, `spec/api.md` (cross-language API names) | rcoder | F1 | Schemas validate example files; every effect/constraint string in the 1.x tests and vignettes is listed and hand-checked against the EBNF |
| F3 | Golden corpus and baseline from causaloptim 1.1.0 (`corpus/tools/extract.R`). Per test-suite model: `.cobound` + `expected.json` (parameters, R, c0, H-rep, exact bound terms, observable constraints, 20 rational sample points with exact values); per-step timings → `bench/baseline-1.1.0.json`; known-failing queries recorded as expected errors | acoder | F2 | Covers every `analyze_graph`/`create_causalmodel` call in `tests/testthat` + `test-graphs/` + vignettes + RJ examples (reported count); schema-valid; deterministic re-run |
| F4 | WASM spike: cddlib + exact arithmetic (GMP / mini-gmp / lrs arithmetic) on wasm32, called from Rust; timing and size on the ternary-IV H-rep; decision memo | rcoder | F1 | `spec/decisions/wasm.md` with measured numbers and a recommendation |
| E1 | co-query: parser (spans, diagnostics), typed AST, pretty-printer | rcoder | F2, F3 | Parses all corpus strings; print∘parse round trip; fuzz test |
| E2 | co-model: graph model, latent-set storage, DAG checks, auto side assignment + override, Conditions 1–4 with explanations and fixes, drawn-vs-used diff | rcoder | F2 | Brute-force partition search agrees with the auto assignment on all corpus graphs |
| E3 | co-poly: exact rationals, vendored cddlib FFI (H↔V), exact LP | rcoder | F1, F3, F4 | Vertex sets identical to rcdd `scdd` on every corpus H-rep |
| E4 | co-lp: response types (bitsets), constraint pruning, P/P*/Λ, α via path-dependent semantics, **A1 OnlyR check**, column merging | rcoder (goal mode) | E1, E2 | Matrices equal to 1.1.0 up to permutation on the corpus; the two known 1.1.0 path-completion failures now succeed and are documented |
| E5 | co-bounds + CLI: bound AST, canonical normalization, exact/f64 evaluation, JSON, provenance, observable constraints, `causaloptim2 solve/check/eval` | rcoder (goal mode) | E3, E4 | **100 % corpus parity** (term sets + exact values at sample points) |
| E6 | Differential and property testing vs 1.1.0 (R driver); validity and tightness properties; triage report | rcoder | E5 | `spec/reports/differential.md`; every discrepancy is a new corpus case |
| P1 | Benchmarks + CI gates on the test-suite models vs `baseline-1.1.0.json` | rcoder | E5 | Gate: end-to-end ≤ 1.1.0, enumeration ≤ rcdd, per model |
| P2 | lrslib backend (feature flag), backend selection, redundancy removal | rcoder | P1 | Same bounds as cddlib on the corpus; selection justified by benchmarks |
| P3 | Hyperarc encoding option, LP-based dominance pruning of terms, active-term identification | rcoder | P2 | Pruned bounds equal unpruned at all sample points; the hyperarc vignette's equality reproduced |
| C1 | co-cert: port `certification.R`, including inequality constraints | rcoder | E5 | `test-certification.R` expectations reproduced; certificate property tests |
| B1 | Exporters: LaTeX (notation options), MathML, Markdown, text, JSON; codegen for R, Python, JS, Stan, Julia | rcoder | E5 | Generated code executed (Rscript, python3, node) equals exact values |
| B2 | co-wasm + Tauri command layer; generated TS types; `@causaloptim2/engine` worker package | rcoder | E5, F4, B1 | Node test solves 5 corpus models through WASM |
| B3 | R package skeleton via extendr, vendored crates, GPL-2+ | rcoder | E5, B1 | `R CMD check --as-cran` clean (Linux), offline build |
| B4 | R API: full programmatic API per `spec/api.md`, bootstrap CIs, simulation helpers, LP export, intermediate objects, `from_causaloptim()`, pkgdown | acoder | B3, C1 | Every 1.x vignette example reproduced via `from_causaloptim()` with identical bounds |
| B5 | Python package (PyO3/maturin) mirroring B4 | rcoder | B4 | pytest parity with the R API on the corpus; wheels build in CI |
| X1 | A2: observation regimes (marginal tables, selection S = 1, experimental arms, missing cells) | rcoder | E5 | Outcome-dependent-sampling test reproduced; new corpus cases; links to L1 |
| X2 | A3: symbolic sensitivity parameters in constraint RHS | rcoder | X1 | δ = 0 reproduces the monotone-IV bounds; exact checks over a δ grid |
| X3 | A4: relaxation report and sharpness labels (Corollary 2: Condition 4 decides) | rcoder | X2 | Bellot's mediated chain, Z ↔ X and pair chain labelled "valid; sharpness not guaranteed"; two independent IVs labelled sharp; 1.1.0 intervals reproduced |
| V1 | co-cov: conditional bounds, symbolic averaged bound for discrete S, marginal/averaged/optimal comparison, sharpness and validity audits | rcoder | E5, C1 | arXiv:2502.03156 examples reproduced wherever the covariate-optimal bound is admissible in 2.0 |
| V2 | R/Python averaging for continuous S + bootstrap; simulation-settings a–f vignette | acoder | V1, B4, B5 | Vignette builds; table of which settings are covered |
| A1 | App scaffold: React + TS + Vite, Tauri 2 shell, mock engine API from schema, project open/save, Playwright | tcoder | F2 | Desktop and web builds start; E2E smoke test |
| A2 | Graph editor (React Flow): levels, confounding arcs, monotone edges, side shading, live diagnostics, model-size meter | tcoder | A1, B2 | E2E: draw IV, see the diagnostics, fix them |
| A3 | Query/constraint editors: CodeMirror 6 + Lezer grammar, autocomplete, inline diagnostics, KaTeX preview, plain-English reading, templates | tcoder | A2, B2 | E2E on 10 corpus queries |
| A4 | Results and data panes: bounds (pruned toggle), exports, use-my-data (counts/CSV, active term, testable implications), δ plots, certificates | tcoder | A3, B1, C1, X2 | E2E: corpus model → bounds → evaluate CSV |
| A5 | Explain mode + methodologist panel (response types, P heat-map, α, LP, dual vertices → terms, matrix/LP export), help from shared doc fragments | tcoder | A4, D1 | Each step cites a proposition and a Lean theorem |
| A6 | Release pipeline: installers (Win/macOS/Linux), web build to Pages, URL sharing, corpus example gallery | tcoder | A5, V3 | CI artifacts for 3 OSes; E2E on the corpus examples |
| V3 | App covariate workflow (add covariate, role, three bounds side by side, audits) | tcoder | V1, A4 | E2E on an IV + binary-S example |
| L1 | Lean: Prop. 4 for linear observation maps K∘P and experimental rows (validity, tightness, certificates) | bcoder (opus, goal mode) | — | `lake build` sorry-free; standard axioms only; README table |
| L2 | Lean: covariate Props 1–2 for finite S (averaging preserves validity; averaged sharp ⇔ uniformly sharp) | bcoder (opus, goal mode) | L1 | Same |
| L3 | Lean: partition monotonicity (R ⊆ R′ ⇒ nested bounds) + admissible-partition intersection lemma, or a counterexample. *Planner's derivation* | bcoder (opus, goal mode) | L2 | Same, or a documented counterexample |
| D1 | Quarto book: theory chapters, Limitations, engine ↔ Lean theorem correspondence table | acoder | F2 | Book renders; every claim links to a theorem or citation |
| D2 | Tutorials (app, R, Python, CLI), gallery of known bounds from the corpus, methods-paper workflow chapter | acoder | D1, B4, B5, V2, A6 | Rendered with live code; deployed to Pages |

36 cards.

* **Critical path:** F1 → F2 → F3 → E1/E2 → E4 → E5 → fan-out.
* **Parallel tracks:**
  * F4/E3 alongside E1/E2;
  * the app from A1 on mock APIs alongside the engine;
  * the Lean track L1 → L3 from day one;
  * docs D1 from F2.
* **Serialized to avoid file conflicts:** X1 → X2 → X3; P1 → P2 → P3; A2 → A3; L1 → L2 → L3.
* **Release** is a manual milestone after E6, P3, X3, V2, A6, D2 and L3: a CRAN/PyPI dry run and app RC review.

---

## 12. Worker profiles

| Profile | Status | Model | Takes |
|---|---|---|---|
| `rcoder` | **new** | `claude-opus-5-5` | Rust engine, FFI, WASM, extendr/PyO3 glue, property and differential testing |
| `tcoder` | **new** | `claude-sonnet-5-5` | TypeScript UI, React Flow, CodeMirror/Lezer, Tauri, Playwright, packaging |
| `acoder` | existing | `claude-sonnet-5-5` | R corpus extraction, R API, vignettes, Quarto book |
| `bcoder` | existing | `claude-haiku-5-5` (profile default) | Lean cards with a per-card **`claude-opus-5-5` override** + goal mode, so the profile itself is unchanged |
| `default` | existing | `claude-opus-5-5` | Reviewer/merger (`sdlc-review`) |

**Rationale:**

* **`rcoder` on Opus.** Its cards are correctness-critical (exact arithmetic, unsafe FFI, polyhedral algorithms, parity
  triage) and errors there propagate everywhere. Mechanical cards (F1, B3) can take a per-card Sonnet override.
* **`tcoder` on Sonnet.** UI work is high-volume, follows well-trodden patterns, and is verified by E2E tests.

**Proposed commands** (run only after approval):

```sh
hermes profile create rcoder --clone-from acoder \
  --description "Rust: exact rational arithmetic, polyhedral computation (cddlib/lrslib FFI), WASM, extendr/PyO3 bindings, property/differential testing"
hermes -p rcoder config set model.default claude-opus-5-5
hermes profile create tcoder --clone-from acoder \
  --description "TypeScript front end: React, React Flow, CodeMirror 6/Lezer grammars, KaTeX, Tauri 2, Playwright E2E, packaging"
hermes -p tcoder config set model.default claude-sonnet-5-5
```

