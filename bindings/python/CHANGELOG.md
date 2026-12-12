# Changelog

## Unreleased

- `evaluate()` and `solve_at()` snap float-origin probabilities within `prob_tol` (default `1e-9`) and emit W402 if values change. This intentionally replaces strict rejection of near-normalized floats; `prob_tol=0` restores strict behavior. Rational strings, `Fraction`, counts and data remain exact.
