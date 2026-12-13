# causaloptim2

Exact causal bounds via a Rust engine with exact-rational vertex enumeration
(vendored cddlib and lrslib, bundled through `co-poly`). The 2.0 API
exposes the whole engine: models, queries, intermediates, LP files,
certificates, data evaluation, bootstrap and code generation.

```r
library(causaloptim2)

m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
m
#> <co_model> Z, X, Y
#>   edges: Z -> X, X -> Y
#>   latent: {X, Y}
#>   query: ATE(X -> Y)
#>   model hash: sha256:…

b <- solve(m)
b
#> Query:    ATE(X -> Y)
#> Expanded: p{Y(X = 1) = 1} - p{Y(X = 0) = 1}
#>
#> Lower bound = MAX { … }
#> Upper bound = MIN { … }
```

Bounds are exact: `evaluate()` takes probabilities as doubles, as character
rationals (`"171/991"`), as counts, or as individual-level data, and returns
the bound at every row.

```r
evaluate(b, probs = c(
  p_X_0_Y_0__Z_0 = "171/991", p_X_0_Y_0__Z_1 = "134/991",
  p_X_1_Y_0__Z_0 = "311/991", p_X_1_Y_0__Z_1 = "103/991",
  p_X_0_Y_1__Z_0 = "302/991", p_X_0_Y_1__Z_1 = "357/991",
  p_X_1_Y_1__Z_0 = "207/991", p_X_1_Y_1__Z_1 = "397/991"
))
#>       lower     upper lower_term upper_term valid
#> 1 -0.4268416 0.3067608          6          4  TRUE
```

Pass probabilities as character rationals (`"p/q"`) for exactness. Doubles
are read as their shortest decimal representation instead, so `171/991`
as a double is first rounded to binary and then read back as that
decimal — not as the exact fraction; use the character form above. `evaluate()`
and `solve_at()` snap doubles within `prob_tol = 1e-9` to the simplex and warn
when changed; `prob_tol = 0` restores strict checks. Exact inputs are never snapped.

## The rest of the API

| Task | Functions |
|---|---|
| Build and edit a model | `model()`, `from_igraph()`, `to_igraph()`, `add_edge()`, `remove_edge()`, `add_latent()`, `remove_latent()`, `set_levels()`, `set_monotone()`, `set_observation()`, `set_sides()`, `set_metadata()` |
| Inspect | `variables()`, `edges()`, `latent_sets()`, `monotone_edges()`, `sides()`, `model_used()`, `model_size()`, `check_model()` |
| Query and constraints | `set_query()`, `add_constraint()`, `set_constraints()`, `parse_constraint()`, `constraints()`, `add_parameter()`, `parse_query()`, `canonical_query()`, `expand_query()`, `intervention_paths()`, `check_query()`, `shorthands()` |
| Solve | `solve()`, `solve_many()`, `solve_at()`, `lower_terms()`, `upper_terms()`, `observables()`, `observable_constraints()`, `sharpness()`, `provenance()`, `same_bounds()` |
| Data | `evaluate()`, `observable_probs()`, `check_observable_constraints()`, `as_function()`, `bootstrap()` |
| Covariates | `condition_bounds()`, `average_bounds()`, `average_bounds_discrete()`, `stratified_predictions()`, `average_bounds_predicted()`, `bootstrap_averaged()`, `covariate_bounds()`, `audit_covariate()` (vignette "Covariates and bounds") |
| Intermediates | `compile_model()`, `response_types()`, `p_matrix()`, `objective()`, `lp()`, `dual_vertices()`, `explain()` |
| Certificates | `certificates()`, `certify_at()`, `verify_certificate()` |
| Export | `export()` (LaTeX, MathML, Markdown, text, JSON, R, Python, JS, Stan, Julia), `latex()`, `export_lp()` (cdd `.ine`, lrs, MPS, CPLEX LP) |
| Simulation | `sample_distribution()`, `sample_distribution_rational()`, `simulate_bounds()`, `random_model()` |
| Input and output | `read_cobound()`, `write_cobound()`, `read_bounds()`, `write_bounds()`, `to_json()`, `from_json()`, `model_hash()` |
| causaloptim 1.x | `from_causaloptim()`, `parameter_names_1x()` |

For a sensitivity model with declared parameters, `solve()` and
`solve_cobound()` produce a schema 1.2 result. Use
`evaluate_bounds(b, probs, parameters = c(delta = "1/2"))` with all observable
and parameter coordinates. `evaluate_parameter_grid(b, probs, points)` takes
a list of parameter maps and returns a `result` or an `error` for each point,
in input order. Both use exact rational arithmetic and reject points outside
the joint domain, even if each parameter is within its declared range.

## Migrating from causaloptim 1.x

`from_causaloptim()` takes a 1.x igraph (with its `leftside`, `latent`,
`nvals` and `edge.monotone` attributes), a `causalmodel` or a
`linearcausalproblem`, and returns an ordinary 2.0 model:

```r
g <- igraph::graph_from_literal(Z -+ X, X -+ Y, Ur -+ X, Ur -+ Y)
g <- igraph::set_vertex_attr(g, "nvals", value = c(2, 2, 2, 2))
m <- from_causaloptim(g, effectt = "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}")
evaluate(solve(m), probs = c(p00_0 = "1/10", p10_0 = "2/10", p00_1 = "1/10",
  p10_1 = "2/10", p01_0 = "2/10", p01_1 = "2/10", p11_0 = "1/10", p11_1 = "0"))
```

The 1.x parameter names (`p00_0`, …) work on converted models, and
`export(b, "text", style = "1x")` writes the bounds as the 1.x `MAX {…}` /
`MIN {…}` strings, which 1.x `interpret_bounds()` can read. See
`vignette("migrating-from-causaloptim")` for the differences (name rules,
path completion, exactness, and unmeasured outcomes).

License: GPL-2.0-or-later (decision D2; bundles cddlib and lrslib).
