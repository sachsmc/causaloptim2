# Observable probability validity

The solver records `extensions.x-normalized-observable-groups` as arrays of observable
symbols. Each array contains a single table, conditioning configuration and intervention
arm. For base observables, a sum is recorded only when the compiled observable matrix
proves that it equals one on every response-type column. It is not inferred from the
largest displayed level, so a missing-cell or partial table is not mistaken for a complete
distribution. Conditioning and averaging rewrite these groups along with the observables.
Averaging also records the complete covariate weight distribution, even when the base
result predates this metadata. In a nested average, each inner weight group belongs to
its own outer conditioning context; weights from different contexts are never summed together.

The shared evaluator checks each supplied probability lies in [0,1], sums disjoint supplied
cells within each table/conditioning configuration/arm to at most one, and requires each
recorded group whose cells are all supplied to sum to one. Missing cells are not filled
with zeros. Model-specific testable implications remain in `observable_constraints` and
`violations`; standard probability problems are reported separately as
`probability_violations`. These are necessary checks, not a complete membership test.
Parameterized evaluations still require exact membership in their joint LP domain. The
standalone generated `_check` functions check listed model implications, not these standard
probability checks; use shared `evaluate` when validation is required.

All comparisons use exact rational arithmetic. Exact input (rational strings, bigq, Fraction,
counts and data) is never adjusted. For binary-float probabilities, `evaluate` and `solve_at`
use `prob_tol` (default 1e-9): near-zero negatives are clamped, proven complete groups within
tolerance of one are divided by their exact sum, and other strata are rescaled only if their
sum exceeds one within tolerance. W402 reports the largest adjustment; all subsequent bounds
and LP witnesses use the snapped point. Set `prob_tol=0` for strict checking. This does not
repair model-specific testable implications or other incompatibilities.

Old bound-result files without the extension lack enough information to distinguish
complete from partial tables, so the evaluator checks individual values and the
within-stratum upper bound only; sub-unit totals may escape detection. Re-solve the model
to obtain normalization metadata. Older averaged results may contain base groups but
lack the weight group; regenerate them with `average_bounds`. Nested result files must
similarly include a separate weight group per conditioning context to check those sums.
No correctness claim for metadata can be made if a bound file is modified by an untrusted
author; normal result provenance applies.
