# causaloptim2 0.1.0

## Bug fixes

* `evaluate()` and `solve_at()` snap floating-point probability inputs to the simplex within `prob_tol` (default `1e-9`), warning W402 when values change. This intentionally replaces strict rejection of near-normalized doubles; use `prob_tol = 0` for the former behavior. Exact rational inputs, counts, and data remain strict.
* R double conversion tries a 15-digit round-trip decimal before falling back to 17 digits.
