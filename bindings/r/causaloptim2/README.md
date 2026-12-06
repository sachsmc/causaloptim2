# causaloptim2

Exact causal bounds via a Rust engine with exact-rational vertex enumeration
(the vendored cddlib, bundled through `co-poly`).

```r
library(causaloptim2)

b <- solve_cobound(system.file("extdata", "iv_ate.cobound", package = "causaloptim2"))
print(b)
## Sharp bounds for query: p{Y(X = 1) = 1} - p{Y(X = 0) = 1}
## lower = MAX { ... }
## upper = MIN { ... }

evaluate_bounds(b, c(p_X_0_Y_0__Z_0 = "171/991", p_X_0_Y_0__Z_1 = "134/991",
  p_X_1_Y_0__Z_0 = "311/991", p_X_1_Y_0__Z_1 = "103/991",
  p_X_0_Y_1__Z_0 = "302/991", p_X_0_Y_1__Z_1 = "357/991",
  p_X_1_Y_1__Z_0 = "207/991", p_X_1_Y_1__Z_1 = "397/991"))
## $lower  [1] "-423/991"
## $upper  [1] "304/991"
```

Pass probabilities as character rationals ("p/q") for exactness. Doubles
are read as their shortest decimal representation instead, so `171/991`
as a double is first rounded to binary and then read back as that
decimal — not as the exact fraction; use the character form above.

For a sensitivity model with declared parameters, supply all observable and
parameter coordinates: `evaluate_bounds(b, probs, c(delta = "1/2"))`.
The engine rejects points outside the full joint domain, even if each parameter
is within its declared range. `evaluate_parameter_grid(b, probs, list(
c(delta = "0"), c(delta = "1/2")))` evaluates points independently and
returns a `result` or an `error` for each, in input order. Exact rational
strings are supported in both APIs. Term and violation indices are zero-based.

License: GPL-2.0-or-later (decision D2; bundles cddlib).
