# causaloptim2 0.1.0

## New features

* `solve()` gains a `prune_budget` argument: a cap on the estimated dense rational LP cells spent on dominance pruning, across both bounds (engine default 4,000,000). Exceeding the cap skips pruning of both sides with warning W302, `provenance$options$prune_skipped_reason` is `"budget_exceeded"`, and both bounds are returned unpruned.
* `read_bounds()` and `from_json()` validate bound results that embed their model (schema 1.4, as written by the command-line interface and the engine): the embedded model's canonical hash must match `provenance$model_hash` (otherwise error M001), and the embedded model is restored on the result, so evaluation and certificates work without the original `.cobound` file.

## Bug fixes

* `evaluate()` and `solve_at()` snap floating-point probability inputs to the simplex within `prob_tol` (default `1e-9`), warning W402 when values change. This intentionally replaces strict rejection of near-normalized doubles; use `prob_tol = 0` for the former behavior. Exact rational inputs, counts, and data remain strict.
* R double conversion tries a 15-digit round-trip decimal before falling back to 17 digits.
