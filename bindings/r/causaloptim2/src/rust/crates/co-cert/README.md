# co-cert

Exact validity and sharpness certificates for causal bounds (card C1). This is a port of `R/certification.R` from
causaloptim 1.1.0, extended to inequality constraint rows. The crate is MIT: its LPs go through
`co_bounds::PolyBackend::lp`, so it does not link cddlib itself.

```rust
use co_bounds::{solve, CddBackend, SolveOptions};
let mut s = solve(&model, &SolveOptions::default(), &CddBackend)?;
co_cert::attach_certificates(&mut s, &CddBackend)?;          // fills s.result.certificates
let lp = co_cert::lp_of_result(&model, &s.result)?;          // the LP, rebuilt from the model
let report = co_cert::verify_bound_result(&s.result, &lp);   // exact re-check, no LP solved
```

From the CLI: `causaloptim2 solve --certificates model.cobound --out b.json`, then
`causaloptim2 verify b.json --model model.cobound` (exit 1 with `C401` diagnostics if anything fails).

## The LP and the certificates

`BoundsLp` holds the LP: minimise (lower bound) or maximise (upper bound) `αᵀq` subject to `q ≥ 0`, `1ᵀq = 1`,
`P q = p`, `B_≤ q ≤ d_≤` and `B_= q = d_=`. Its dual vectors use the coordinates of `co_bounds::DualProblem`,
`y = [y₀, y_P, y_B]`. The term of `y` is `y₀ + d·y_B + p·y_P`.

* **Validity, per term, for every `p`.** The certificate is a `y` that is dual feasible: for the lower bound,
  `y₀ + P_jᵀy_P + B_jᵀy_B ≤ α_j` for every column `j` and `y_l ≤ 0` for every `≤` row; for the upper bound, `≥` and
  `y_l ≥ 0`. Its term must equal the published term exactly (`validity_certificate`, `verify_validity`). Weak duality
  is Lean `CausalOptim.Bound.dual_certificate_le_lowerBound` / `upperBound_le_dual_certificate`, with `u = −y_B` and
  Lean's rows `B q ≥ d`. Finding the certificate:
  * Without constraint rows, `y` is the term itself (checked, not assumed).
  * With constraint rows, `y_P = t_P` and `y₀ = t₀ − d·y_B`. The term's dual vertex supplies `y_B`, and an LP over
    `y_B` is the fallback. The canonical term can differ from the vertex's term by an identity of the observable set
    that comes from the constraint rows, which a column identity cannot absorb.
* **Sharpness, per term, at a point `p`.** The witness is a `q` with `q ≥ 0`, `1ᵀq = 1`, `P q = p`, the constraint rows
  satisfied and `αᵀq = t(p)` (`term_witness`, `verify_witness`). Together with validity it proves that `t(p)` is the
  exact LP optimum at `p`. The witness comes from the LP restricted to the face where `t` is attained,
  `Σ_j (α_j − t₀ − t_P·P_j) q_j = 0`:
  * Without constraint rows this is 1.x's restriction to the tight columns.
  * With rows the coefficients have no sign, so the single equation is kept.

  `certify` gives one witness per term, at the midpoint of two vertices of that face (`p = P q`). `certify_at` gives
  witnesses for the active terms at the user's `p`.
* **Unattained terms.** With constraint rows, co-bounds does not prune dominated terms, so a term can be attained
  nowhere on the model. Such terms are listed in `certificates.unattained`. This is computed exactly (the face LP is
  infeasible) but not certified.
* **Vertex API, the 1.x port.** The functions are `prepare_certificates`, `cell_certificate`, `cell_certificate_at_p`,
  `verify` and `mint_at`:
  * `cell_certificate` enumerates the tight-basis witnesses `q_B(p) = E_B⁻¹ rhs(p)`. `E` is the equality system: the
    normalisation, the rows of `P`, and the equality rows plus the `≤` rows active at the vertex.
  * It enumerates at most 5000 bases (`MAX_COMBINATIONS`). Above that it returns one canonical basis and marks the
    certificate incomplete.
  * `verify` returns 1.x's four checks (`nonneg`, `feasible`, `dual`, `match`).
  * `mint_at` solves the exact primal LP at `p` and returns its primal and dual certificates. Both are checked.

Every check is exact rational arithmetic and needs no LP. LPs are used only to *find* certificates, and everything
found is verified before it is returned.

## JSON (`spec/bound-result.schema.json`, `$defs/certificates`)

```json
{"validity":   [{"bound": "lower", "term": 0, "dual": {"1": "1", "p_X_0_Y_0__Z_0": "-1", "constraint 0": "-1"}}],
 "sharpness":  [{"bound": "lower", "term": 0, "method": "restricted_lp", "at": {"p_X_0_Y_0__Z_0": "1/2"},
                 "primal": {"X:complier Y:always-taker": "1/2"}}],
 "unattained": [{"bound": "upper", "term": 3}]}
```

* `dual` is keyed by `"1"` (`y₀`), the observable symbols (`y_P`) and `"constraint <i>"`, where `<i>` indexes the
  model's `constraints` (`y_B`).
* `primal` is keyed by the LP's response-type (column) names.
* Zero entries are omitted, except in `at`, which lists every observable.
* `term` indexes `lower.terms` / `upper.terms`.
* `lp_of_result` rebuilds the LP from the model and `provenance.options` (`merge_columns`, `relax_sides`).
  It first checks `provenance.model_hash`. The observation regime (`.cobound` 1.1, card X1) is part of the model;
  results that record the provisional `hidden` option of card E5 are rejected.

## Deviations from causaloptim 1.1.0

* **Inequality constraints** are certified. 1.x rejected `obj$iqR` / `obj$iqb`. An inequality row only adds the sign
  condition on its multiplier, plus its complementary slackness in the witnesses.
* **Selections are exact.** Independent rows and bases are chosen by exact elimination; 1.x used a floating-point QR
  for selection.
* **Term-level certificates.** The bound result certifies the published canonical terms, not the dual vertices. The
  vertex API keeps 1.x's per-vertex view.
* **No normalisation row in `p`.** 1.x's `p` vector starts with the normalisation right-hand side `1`. Here `p` is
  indexed by the observables, and `1ᵀq = 1` is a separate row with multiplier `y₀`.

## Tests

* `tests/certification.rs`: the cases of `test-certification.R`, with a mapping table in the module docs.
* `tests/corpus.rs`: every term of the 36 solvable corpus cases has a verifying validity certificate and a witness.
  The certificates survive the JSON round trip and re-verify from the JSON and the model. At all 726 stored sample
  and extra points inside the model, both sides have verifying witnesses that agree with `mint_at` and the 1.x
  values. The one stored point outside the model (`iv_ate`, test-certification.R:169) has no witness, and `mint_at`
  reports the LP infeasible there.
* `tests/inequalities.rs`: seven models with constraint rows. Three of them bind (they need nonzero inequality
  multipliers). The file also covers the hint-free LP path and tampered certificates.
