# Observation regimes (Tier A2, card X1; `.cobound` schema 1.1)

Which linear functionals of the distribution of the model's variables are data. The default, `joint`, observes the full
joint distribution: the cells `p(W_R = w_R | W_L = w_L)` of Sachs et al. Prop. 2. The other regimes observe less (marginal
tables, selected or missing cells), or more (experimental arms). Proposal §5, A2.

Schema: `$defs/observation` of [`cobound.schema.json`](cobound.schema.json). Engine: `co_model::observation`
(parsing, validation and normal form), `co_lp::matrices::build_p` and `co_lp::compile` (the matrix `M` and the arm rows),
`co_bounds::solve` (testable implications and the sharpness reason). Tests: `crates/co-bounds/tests/observation.rs`
(random-instance properties) and six corpus cases (§8).

## 1. Normal form and the linear program

Every regime is reduced to the same normal form:

* a list of **observed tables**. A table observes the cells `p{T_R = t_R | T_L = t_L}` of its variables `T` that satisfy its
  `condition` and no pattern in its `missing_cells`. Here `T_R` and `T_L` are the table's outcome-side and conditioning-side
  variables (the split is made after side assignment). Each cell is a sum of joint cells within **one** conditioning
  stratum, so it is a 0/1 linear functional of `p(W_R | W_L)`, and hence of `q`;
* a list of **experimental arms**. An arm `do(V = v)` observing `O` gives `p{O(V = v) = o}` for every level combination `o`
  of `O`. Each such cell is the probability of a counterfactual event, `α_j q`, with `α_j` built exactly like the
  objective of the query (path completion, `OnlyR`).

The observed vector is `m = M q`. `M` stacks the table rows and then the arm rows, and is 0/1. The feasible set is

    { q ∈ Δ : M q = m }   (plus any constraint rows B q ≤/= d),

and the bounds are the extremes of `α_Q q` over it, computed with the same dual construction as for the joint regime. Rows
of `M` that are zero for every response type (structural zeros) are dropped and reported (`L205`). A row that occurs in
two tables (the same cell) is kept once.

| regime | tables | arms |
|---|---|---|
| `joint` (default) | one table with every declared variable | optional `arms` (1.1) |
| `selection` `{condition}` | one table with every variable, restricted to `condition` | optional `arms` (1.1) |
| `marginal` `{tables}` (1.1) | the listed tables | optional `arms` |
| `missing_cells` `{cells}` (1.1) | one table with every variable, minus the cells | optional `arms` |
| `experimental` `{arms}` (1.1) | none (no observational data) | required |

## 2. Theory: validity and tightness (Lean L1)

Proposition 4 carries over to linear observation maps. The Lean development `/home/micsac/Code/causaloptim-lean`,
chapter 8 `CausalOptim/Observation.lean` ("Extension: linear observation maps and data fusion (Tier A2)", card L1, merged in
causaloptim-lean `main` 5ad31a2), proves:

| Statement | Lean theorem |
|---|---|
| The feasible set `{q : K P q = m}` is compact | `Bound.isCompact_feasibleSetObs` |
| Validity and tightness for an observation map `m = K p` | `Bound.proposition4Obs_valid`, `Bound.proposition4Obs_tight` |
| Dual certificates (dual constraint `y ᵥ* (K*P) + z + u ᵥ* B ≤ α`; bound `y⬝m + z + u⬝d`) | `Bound.dual_certificate_le_lowerBoundObs`, `Bound.upperBoundObs_le_dual_certificate` |
| `K = 1` recovers Prop. 4 | `Bound.feasibleSetObs_one`, `Bound.lowerBoundObs_one`, `Bound.upperBoundObs_one`, `Bound.compatibleObs_one_iff` |
| Experimental arms (data fusion): rows stacked as `[B; A; −A] ≥ [d; e; −e]`, one free multiplier `v` per experimental row, bound `y⬝m + z + u⬝d + v⬝e` | `Bound.compatibleFused_iff`, `Bound.proposition4Fused_valid`, `Bound.proposition4Fused_tight`, `Bound.dual_certificate_le_lowerBoundFused`, `Bound.upperBoundFused_le_dual_certificate`, `Bound.addEqVec_le_iff` |

A bound result under a regime other than plain `joint` carries the sharpness reason `regime_linear_map`. Its theorem is
`CausalOptim.Bound.proposition4Obs_tight`, or `CausalOptim.Bound.proposition4Fused_tight` when there are arms.

**Scope, as proved, and how the engine stays inside it:**

* **`K` acts on `p(w_R | w_L)`.** Missing cells and marginal tables within a conditioning stratum are covered directly.
* **Tables pooled across conditioning strata are not supported.** Suppose a table omits a conditioning-side variable that is
  not a deterministic function of the other conditioning-side variables. Its cells would then be `Σ_l p(l) p(… | l)`, with
  data-dependent weights. L1 covers this only when the marginal `p(l)` is a known coefficient of `K`, and then tightness does not
  guarantee that the extremal models reproduce that marginal. The engine never builds such rows:
  * with automatic sides, the omitted variable moves to the outcome side (info `L207`, a valid relaxation of the model, as
    for `OnlyR`);
  * with fixed sides, it is an error (`L209`).

  A conditioning-side variable that is a deterministic function of the others (exactly one response function left, e.g. a
  latent copy `Am = A`) may be omitted: the strata where it disagrees with that function have probability zero and are
  dropped.
* **Experimental arms need `OnlyR`.** Every arm cell is analysed like the query (path completion, `OnlyR`), and the
  automatic side assignment includes the arm outcomes. An arm that is not `OnlyR` for the final sides is rejected (`Q120`).
  With fixed sides, an arm that observes a conditioning-side variable is rejected by the Condition 5 check (`M103`).
* **Selection is not covered as such.** L1 does not cover selection (outcome-dependent sampling) when the data are known
  only conditionally on `S = 1`. The `selection` regime reproduces the causaloptim 1.x assumption (§4). Under that assumption
  the known quantities are population cells, so the regime is the joint table with every unselected cell missing: a
  missing-cells map, which L1 covers. The sharpness message of a selection result states this assumption.

## 3. Regimes

### 3.1 `joint` (default)

```json
"observation": {"regime": "joint"}
```

The full joint distribution of all declared variables. An absent `observation` means `joint`. With `arms` (1.1) it is
observational plus experimental data (§3.5).

### 3.2 `selection`

```json
"observation": {"regime": "selection", "condition": {"S": 1}}
```

Only the cells with the given levels are observed (§4).

### 3.3 `marginal` (1.1)

```json
"observation": {"regime": "marginal", "tables": [{"variables": ["X", "Z"]}, {"variables": ["Y", "Z"]}]}
```

Only the listed tables are observed. The example is Ramsahai's "bivariate" IV observation `{P(X, Z), P(Y, Z)}`
(Jonzon et al. 2025, arXiv:2502.03156, §3). A table may also carry:

* `condition`, to observe one stratum or a selection within the table. The condition variables are added to the table, so
  `{"variables": ["Y"], "condition": {"Z": 0}}` observes `p{Y | Z = 0}` only;
* `missing_cells`, partial assignments over the table's variables.

A declared variable that is in no table is **unobserved**. This is how a latent outcome measured with error
(`meas_error_outcome`) or latent copies of a treatment (`interventional_direct`) are written. Those two 1.x models were
handled by the provisional `extensions."x-hidden"` of card E5. That extension is gone: the fixtures in
`crates/co-bounds/tests/data` now use the `marginal` regime, and `causaloptim2 solve`, `check` and `matrices` all see the
regime because it is applied in `co_lp::compile`.

A table with no outcome-side variable describes only the conditioning side. It carries no information about the bounds
and is ignored (info `L210`).

### 3.4 `missing_cells` (1.1)

```json
"observation": {"regime": "missing_cells", "cells": [{"X": 1, "Y": 0, "Z": 1}]}
```

The joint table with every cell that matches one of the partial assignments unobserved. `{"X": 1, "Z": 1}` removes both
cells with `X = 1` in stratum `Z = 1`, and only their sum, `1 − p[X=0,Y=0|Z=1] − p[X=0,Y=1|Z=1]`, remains known. This is
the 1.x input of a `p.vals` subset. `corpus/tools/extract_x1.R` checks that 1.x run on the subset gives the same `R` and
the same dual vertices as the row-deletion map.

### 3.5 Experimental arms: `arms` (1.1) and `experimental`

```json
"observation": {"regime": "joint", "arms": [{"do": {"X": 1}, "observe": ["Y"]}]}
"observation": {"regime": "experimental", "arms": [{"do": {"X": 0}, "observe": ["Y"]}, {"do": {"X": 1}, "observe": ["Y"]}]}
```

Each arm gives P(O(V = v) = o) for all level combinations `o` of `observe` (disjoint from `do`). The cells enter as rows
`α_j q = e_j` of `M`. Their observables are named `p[Y=1|do(X=1)]` / `p_Y_1__do_X_1`
([`observable-naming.md`](observable-naming.md) §7), carried as `do` in the bound result (bound-result schema 1.1). The
writer emits `schema_version` 1.1.0 only when some observable has `do`, so every result that 1.0 can express stays 1.0. Arms can be added to
any regime. The `experimental` regime has arms and no observational table.

## 4. Selection reproduces causaloptim 1.x exactly

causaloptim 1.1.0 expresses outcome-dependent sampling by restricting `p.vals` to `S = 1`
(`tests/testthat/test-known-bounds.R`, test "IV with outcome dependent sampling", from Gabriel, Sachs and Sjölander,
JASA 2022, result 3):

```r
graph <- initialize_graph(graph_from_literal(X -+ Y, Y -+ S, Ur -+ X, Ur -+ Y, Ur -+ S))
p.vals <- expand.grid(X = 0:1, Y = 0:1, S = 1)
create_causalmodel(graph, respvars = NULL, p.vals = p.vals, prob.form = list(out = c("X", "Y", "S"), cond = NULL))
```

**The 1.x assumption, reproduced:** the known quantities are the **population probabilities of the selected cells**,
`p{X = x, Y = y, S = 1}` (with an IV, `p{X = x, Y = y, S = 1 | Z = z}`). They are not the distribution conditional on
`S = 1`: the selected cells do not sum to one, and their sum `P(S = 1 | W_L = w_L)` is treated as known. In the normal form
(§1) this is the joint table with every cell outside the condition missing. If the sampling fraction is unknown, the
user must not pass `P(· | S = 1)` as these cells: the bounds would be computed for the wrong data.

`{"regime": "selection", "condition": {"S": 1}}` gives exactly the 1.x model. The corpus cases `ods_case_control` and
`ods_iv` (both 1.x tests) match 1.x term for term:

* `ods_case_control`: 1 / 1 terms, `MAX{-1 + p001_ + p111_}`, `MIN{1 - p101_ - p011_}`;
* `ods_iv`: 10 / 10 terms, identical sets;

with exact bounds at all 20 sample points (`spec/reports/co-bounds-corpus.md`). A condition on conditioning-side
variables observes only those strata.

## 5. Testable implications (observable constraints)

The observable constraints are the facets of the polytope `{M q : q ∈ Δ}`. Without constraint rows they come from V→H of
the columns of `M`, and with constraint rows from the extreme rays of the dual (Farkas). The engine and the bound
result list them without the standard constraints. Those are stated per **stratum key** (`co_lp::Observable::stratum_key`):
the variables of the event, the conditioning configuration and the arm. Cells with the same key are cells of one
distribution, so non-negativity and "the cells sum to one" (where that holds on the domain) are standard. For the joint
regime the key groups cells by conditioning configuration, exactly as 1.x does.

New regimes bring new implications. With one arm `do(X = 1)` on the IV model (`iv_experimental_arm`), for example, the
bound result lists `p[X=1,Y=0|Z=z] ≤ p[Y=0|do(X=1)]` for each `z`, and six more inequalities that link the arm to the
observational table. Data that contradict the arm are flagged by `causaloptim2 eval` and `co_bounds::eval::evaluate`.

## 6. Diagnostics

| Code | Severity | Meaning |
|---|---|---|
| `M060` | error | malformed observation object (missing or unknown field, empty list) |
| `M061` | error | regime not implemented (supported: joint, selection, marginal, missing_cells, experimental) |
| `M062` | error | undeclared variable or out-of-range level in a condition, table, missing cell or arm (formerly "bad selection condition") |
| `M063` | error | a 1.1 feature (`marginal`, `missing_cells`, `experimental`, `arms`) in a file declaring `schema_version` 1.0.x |
| `L207` | info | the outcome side was enlarged so that no observed table pools conditioning strata (also used for `OnlyR`) |
| `L209` | error | an observed table pools conditioning strata and the sides are fixed |
| `L210` | info | an observed table has no outcome-side variable and is ignored |
| `Q120` | error | an arm cell is not `OnlyR` for the side assignment |
| `M103` | error | with fixed sides, an arm observes a conditioning-side variable (arm outcomes join the query outcomes in Condition 5; the message names the arm, e.g. `/observation/arms/0 observes Z`) |

## 7. Versioning and the model hash

The regimes `marginal`, `missing_cells`, `experimental` and the field `arms` were added in `.cobound` 1.1.0. Every 1.0
file is a 1.1 file with the same meaning. The JSON schema rejects 1.1 features in a file declaring 1.0, and so does the
engine (`M063`). The reader implements 1.1 (`co_model::model::SUPPORTED_MINOR = 1`). The bound result gained the optional
`do` of an observable in 1.1.0 (`co_bounds::ast::SCHEMA_VERSION_1_1`).

In the canonical model of the hash ([`README.md`](README.md) §4), the observation object drops every `description`
(top level, tables, arms) and sorts the name lists `variables` and `observe`. It also sorts the lists `tables`, `cells`,
`missing_cells` and `arms` by the JCS form of their elements, and deduplicates them. Joint and selection objects are
unchanged by this, so no 1.0 hash changes. Reference implementations: `co_bounds::hash::canonical_model` and
`tools/validate.py` (`canonical_observation`).

## 8. Corpus cases and tests

| Case | Regime | Reference data | Terms (lower / upper) |
|---|---|---|---|
| `ods_case_control` | selection `S = 1` | causaloptim 1.1.0 test suite | 1 / 1 |
| `ods_iv` | selection `S = 1` | causaloptim 1.1.0 test suite | 10 / 10 |
| `iv_bivariate` | marginal `{P(X, Z), P(Y, Z)}` (Ramsahai) | 1.x engine on the observation map | 10 / 10 |
| `iv_experimental_arm` | joint + arm `do(X = 1)` observing `Y` | 1.x engine on the observation map | 4 / 4 |
| `iv_missing_cell` | missing cell `(X = 1, Y = 0, Z = 1)` | 1.x on its own `p.vals` subset | 8 / 8 (the Balke–Pearl bounds) |
| `iv_missing_x1_z1` | missing `{X = 1, Z = 1}` (two cells) | 1.x on its own `p.vals` subset | 2 / 2 |

For the four cases without 1.x input syntax, `corpus/tools/extract_x1.R` builds the observation map in R, independently
of the Rust engine:

* a table cell is the sum of the joint rows of 1.x `R` that it pools;
* an arm cell is the 1.x `c0` of `p{O(V = v) = o}`.

The script then runs 1.x `optimize_effect_2()` on the result and checks, at each of 20 seeded sample points
`p = M q`, that the exact LP optima (rcdd `lpcdd`) equal the bounds. Re-running it is deterministic. The four cases are part of every corpus
harness: co-poly (H→V and LP optima), co-lp (`P` and α against `R` and `c0`), and co-bounds E5 parity (terms, values at
the sample points, observable constraints).

`crates/co-bounds/tests/observation.rs` checks the E6 validity and tightness properties on random instances of every
regime: 200 per regime by default, `CO_X1_INSTANCES=<n>` to change. The instances are four base models (binary and
ternary IV, confounded `X → Y` with a selection child, a mediator model) with random selection conditions, marginal tables
(some per stratum, some with missing cells, some pooling the instrument), missing-cell patterns, and arms on top of a random
regime. For each instance and two random `q` (one dense, one sparse) it checks:

* **validity:** `L(Mq) ≤ α_Q q ≤ U(Mq)` exactly, and `Mq` satisfies the observable constraints;
* **tightness:** the exact LP optima over `{q' ∈ Δ : M q' = M q}` equal `L(Mq)` and `U(Mq)`;
* **map semantics:** every row of `M` equals the sum of the joint cells it pools (or the arm cell), computed from the
  joint model with the same sides.
