# Path completion: the 1.1.0 failures, their root cause, and the fix (card E4)

Hand-written. The evidence is produced by the following commands (all deterministic):

```
Rscript spec/tools/path_completion_1x.R                                 # 1.1.0, unmodified and with patched path finders
python3 spec/tools/complete.py                                          # Rule P vs the 1.1.0 completion, brute force
cargo test -p co-lp --lib -- path_completion non_root_base             # co-lp on the same graphs
CO_LP_UPDATE_REPORT=1 cargo test -p co-lp --release --test corpus       # corpus parity -> co-lp-corpus.md
```

The normative rule is Rule P, `spec/query-language.md` §5. This report explains why causaloptim 1.1.0 rejects
`p{Y(X = 1) = 1}` in the two golden-corpus cases `iv_med_implicit` and `med_xleft_implicit`, and how co-lp avoids the
problem.

## 1. The two corpus cases

| Case | DAG (1.x) | sides | 1.1.0 on `p{Y(X = 1) = 1}` | 1.1.0 on the explicit nesting `p{Y(M(X = 1), X = 1) = 1}` |
|---|---|---|---|---|
| `iv_med_implicit` | `Z -> X -> M -> Y`, `X -> Y`, `Ur -> {X, M, Y}` | L = {Z}, R = {X, M, Y} | error: *Specified effect does not imply a linear objective function!* | valid (`iv_med_explicit`) |
| `med_xleft_implicit` | `X -> M1 -> Y`, `X -> Y`, `Ur -> {M1, Y}` | L = {X}, R = {M1, Y} | same error | valid (`med_xleft_explicit`) |

Under Rule P both implicit queries mean the explicit nesting: the parent-normal form of `Y(X = 1)` is
`Y(M(X = 1), X = 1)` (query-language.md §5.3). That event depends only on the response functions of M and Y, which are
on the R side, so `OnlyR` holds and Prop. 3 gives a linear objective. 1.1.0's own documentation of
`create_effect_vector` describes the same intent: an incomplete query propagates the intervention "through the
mediators, so that they are set to their 'natural' values under this intervention" (RJ paper §4).

## 2. Root cause: two different path finders, both incomplete

1.1.0 completes an incomplete potential outcome in two places, with two different functions. Completion is triggered
in both when the top-level outcome has a parent that is not a top-level argument (Y's parent M here). Then every
directed path from each base variable (X) to the outcome that is not written explicitly gets the base variable's
value.

| Where | Used for | Path finder | Paths it returns from X to Y |
|---|---|---|---|
| `check_linear_objective` (`R/check-linearity.R:154`) | the linearity check that raises the error | `check_parents(parent_lookup, cc, outcome)` (`R/graph-utilities.R:365`) | stops at the first parent equal to the base variable (`else if(from %in% parents) c(from, prev)`), so when X is a parent of Y it returns only `X -> Y` and never `X -> M -> Y` |
| `create_effect_vector` (`R/translation-modules.R:341`) | `c0` (α) | `find_all_paths(respvars, cc, outcome)` (`R/utils.R:535`) | extends every path from the outcome up to a **root** before keeping the paths that start at the base variable, so it only finds paths from a base variable that is a root of the graph; for any other base variable it returns nothing |

Output of `Rscript spec/tools/path_completion_1x.R` (1.1.0, R 4.5.3):

```
== iv_med: implicit p{Y(X = 1) = 1}, explicit p{Y(M(X = 1), X = 1) = 1} ==
parents: X <- {Z}; M <- {X}; Y <- {X,M}; Z <- {}
check_parents(X, Y):  X -> Y
find_all_paths(X, Y): 
find_all_paths(Z, Y): Z -> X -> Y | Z -> X -> M -> Y
1.1.0 check_linear_objective: implicit FALSE, explicit TRUE
1.1.0 analyze_graph(implicit): error: Specified effect does not imply a linear objective function!
check_parents patched: check_linear_objective(implicit) TRUE
check_parents patched: analyze_graph(implicit): ok; c0 identical to explicit: FALSE; R identical: TRUE
both patched: find_all_paths(X, Y): X -> Y | X -> M -> Y
both patched: analyze_graph(implicit): ok; c0 identical to explicit: TRUE; R identical: TRUE

== med_xleft: implicit p{Y(X = 1) = 1}, explicit p{Y(M(X = 1), X = 1) = 1} ==
parents: M <- {X}; Y <- {M,X}; X <- {}
check_parents(X, Y):  X -> Y
find_all_paths(X, Y): X -> Y | X -> M -> Y
1.1.0 check_linear_objective: implicit FALSE, explicit TRUE
1.1.0 analyze_graph(implicit): error: Specified effect does not imply a linear objective function!
check_parents patched: check_linear_objective(implicit) TRUE
check_parents patched: analyze_graph(implicit): ok; c0 identical to explicit: TRUE; R identical: TRUE
both patched: find_all_paths(X, Y): X -> M -> Y | X -> Y
both patched: analyze_graph(implicit): ok; c0 identical to explicit: TRUE; R identical: TRUE

== iv_chain: implicit p{Y(X = 1) = 1}, explicit p{Y(M(X = 1)) = 1} ==
parents: X <- {Z}; M <- {X}; Y <- {M}; Z <- {}
check_parents(X, Y):  X -> M -> Y
find_all_paths(X, Y): 
find_all_paths(Z, Y): Z -> X -> M -> Y
1.1.0 check_linear_objective: implicit TRUE, explicit TRUE
1.1.0 analyze_graph(implicit): ok; c0 identical to explicit: FALSE; R identical: TRUE
check_parents patched: check_linear_objective(implicit) TRUE
check_parents patched: analyze_graph(implicit): ok; c0 identical to explicit: FALSE; R identical: TRUE
both patched: find_all_paths(X, Y): X -> M -> Y
both patched: analyze_graph(implicit): ok; c0 identical to explicit: TRUE; R identical: TRUE
```

("patched" replaces the function in the causaloptim namespace of that R process by an all-paths walk; nothing is
installed.)

What happens, case by case:

* **Why the check fails (both corpus cases).** `check_parents` returns only `X -> Y`, so in the check M is evaluated
  with X natural on `X -> M`. With X on the L side (`med_xleft`), or X depending on the L-side Z (`iv_med`), the event
  then depends on the L-side response function. The `table(vars, vars2)` test then finds an R type for which the event
  holds under some L-side types but not others, and the query is declared nonlinear. This is the `check_parents` vs
  `create_effect_vector` inconsistency named on the card.
* **`med_xleft`: one bug.** X is a root, so `find_all_paths` is right and `create_effect_vector` would build the correct
  `c0`; only the check is wrong. Fixing `check_parents` alone gives the explicit nesting's `c0` and `R`.
* **`iv_med`: two bugs.** X has the parent Z, so `find_all_paths(X, Y)` is empty and `create_effect_vector` completes
  nothing. Fixing only `check_parents` makes 1.1.0 accept the query **and return a wrong `c0`** (M natural). Both path
  finders must be fixed to get the explicit nesting's `c0`.
* **`iv_chain` (not in the corpus): a silent wrong answer in 1.1.0.** In `Z -> X -> M -> Y` (latent `Ur -> {X, M, Y}`,
  L = {Z}) X is not a parent of Y, so `check_parents` finds the full path `X -> M -> Y` and the check passes. But
  `find_all_paths` finds no path from the non-root X, so `c0` is built with no completion at all. With
  nothing forced on an existing path, `Y` is evaluated factually, which depends on Z. The resulting `c0` has 36 ones
  out of 64 (the union over Z's response function of the factual event `Y = 1`), while `p{Y(M(X = 1)) = 1}` has 32. 1.1.0
  silently returns bounds on that objective. This is deviation D4 in query-language.md §5.7.

There is a third, independent difference: `create_effect_vector` and `check_linear_objective` both use the value of
the base variable's *first* occurrence for every completed path (D3). It plays no role in these cases.

## 3. The fix in co-lp

co-lp has **one** implementation of path completion, used for every purpose:

* `pnf::interventional_matrix` and `eval::compile_term` implement Rule P (§5.1–5.2). A term is compiled once into a
  `Program` (in `eval.rs`) that evaluates `eval(T, r)`, which equals Lean `Query.hEval A_T r V []`. The `heval`
  oracles in `src/tests.rs` and `tests/proptest_lp.rs` check this identity by brute force on the worked examples and on
  random DAGs and nested terms (400 cases per run). They also check that the program of the parent-normal form
  (`pnf::pnf_term`) is the same function.
* In `compile()`, each probability term of the query and of the probability constraints becomes one
  `eval::ProbProgram`, compiled once (`compile.rs`, step 2). The **same** program object is passed to
  `onlyr::check_only_r` (the admissibility decision, step 4) and to `indicator` (the columns of α and B, step 5). The
  check and the objective therefore cannot disagree about the meaning of a query, which is the failure mode of 1.1.0.
* No path enumeration is needed. Rule P walks the parents recursively with a context term (`h(U; C)` in §5.1), so
  there is no list of paths that can be truncated (`check_parents`) or restricted to roots (`find_all_paths`).
* The expanded form shown to the user (`Compiled::query_expanded`) is the parent-normal form, printed with co-query's
  canonical printer. For both corpus cases it is `p{Y(M(X = 1), X = 1) = 1}` (with `M1` for `med_xleft`).

## 4. Results

From `spec/reports/co-lp-corpus.md` (regenerated by the corpus test; the test asserts every "equal" and every verdict below):

| case | 1.x status | P rows × columns (merged) | P vs 1.x `R` | α vs 1.x `c0` | OnlyR vs 1.x linearity |
|---|---|---|---|---|---|
| `iv_med_explicit` | ok | 16 × 256 (44) | equal | equal | both linear |
| `iv_med_implicit` | expected_error | 16 × 256 (44) | equal to `iv_med_explicit` | equal to `iv_med_explicit` | **OnlyR accepts, 1.x rejects** |
| `med_xleft_explicit` | ok | 8 × 64 (16) | equal | equal | both linear |
| `med_xleft_implicit` | expected_error | 8 × 64 (16) | equal to `med_xleft_explicit` | equal to `med_xleft_explicit` | **OnlyR accepts, 1.x rejects** |

* Both expected-error cases now compile. Their `P` and α equal, exactly, the 1.x `R` and `c0` of the explicitly nested
  case on the same graph, matched by observable symbol and response-type name. The unit test
  `path_completion_cases_expand_and_match_explicit_nesting` also checks that the whole compiled problem (column names,
  `P`, α and `B`) of the implicit query equals that of the explicit one.
* These are the only two corpus cases where the co-lp OnlyR decision differs from the 1.x linearity verdict, and in
  both co-lp accepts strictly more. **Justification:** the Rule-P meaning of the query is the explicit nesting, which
  1.x itself accepts as linear. The expanded event depends only on R-side response functions (`OnlyR` holds, which the
  enumeration verifies), so Lean `Query.AtomicQuery.proposition3` applies and α = 𝟙_{Γ_R(Q)} is the correct linear
  objective. The 1.x rejection comes only from the truncated path list of `check_parents` (§2).
* The two genuinely nonlinear cases are rejected by both: `iv_treated_nonlinear` (`p{Y(X = 1) = 1; X = 1}`; the
  factual `X = 1` depends on Z) and `iv_contaminated` (`Y(X = 1)` with `Z -> Y`; Rule P keeps Z natural on `Z -> Y`).
  co-lp reports Q120 and names the event and the L-side variable.
* `iv_chain`: the unit test `non_root_base_variable_is_completed_where_1x_silently_was_not` checks that co-lp
  expands `p{Y(X = 1) = 1}` to `p{Y(M(X = 1)) = 1}`, gives the same compiled problem as the explicit nesting, and
  α has 32 ones (1.1.0's `c0`: 36).

## 5. Spec changes made with this report

* `spec/query-language.md` §5.5: the root cause now covers both path finders (it previously described `find_all_paths`
  as returning all directed paths from each base variable).
* §5.7: new deviation D4 (completion triggered for a base variable with an observed parent). It also qualifies the
  claim about unaffected inventory strings, and notes that a 1.x query hit by D4 cannot be converted by
  `from_causaloptim()`.
* `spec/tools/complete.py`: `matrix_1x` (the reference for 1.1.0's completion, used by `from_causaloptim()` and card E6)
  now models the root-only behaviour of `find_all_paths`. `python3 spec/tools/complete.py` still passes, and it now
  reports that `Y(X = 1)` on the IV + mediator graph differs from 1.1.0's completion.

## 6. A second silent D4 failure in the corpus: `interventional_direct` (card E5)

Found by the co-bounds corpus harness (card E5), which runs this case from a fixture with hidden latent copies
(`crates/co-bounds/tests/data/interventional_direct.cobound`; the corpus has no `.cobound` for it, so co-lp's corpus run
in §4 did not cover it). Evidence, stock 1.1.0:

```
Rscript spec/evidence/interventional_direct/idir1.R    # c0 vs the correct alpha; saves $IDIR_RDS (default $TMPDIR/idir.rds)
Rscript spec/evidence/interventional_direct/idir2.R    # 20,000 random models: validity of the 1.x bounds
Rscript spec/evidence/interventional_direct/idir3.R    # 1.1.0 on the explicit nesting
Rscript corpus/tools/extract_fixtures.R                # 1.x reference data for the explicit nesting
```

* **Model.** `A -> Am -> M -> Y`, `A -> Ay -> Y`, latent `Ul -> {A, Am, Ay}`, `Ur -> {M, Y}`; Am and Ay are latent copies
  of A (their response functions are restricted to the identity). L = {A, Am, Ay}, R = {M, Y}.
* **Query.** `p{Y(Ay = 1, Am = 1) = 1} - p{Y(Ay = 0, Am = 1) = 1}`. Rule P: `Y(Ay = a, M(Am = 1))`.
* **What 1.1.0 does.** Y's parent M is not named, so completion is triggered with base variables Ay and Am. Am has the
  parent A, so `find_all_paths(respvars, "Am", "Y")` is `NULL` (§2) and `Am = 1` never reaches M: `create_effect_vector`
  evaluates M at its natural value `M(Am = A)` and takes the union over the left-side A. `check_parents` does find
  `Am -> M -> Y`, so `check_linear_objective` returns TRUE and no error is raised.
* **Effect on `c0`.** 12 of 64 coefficients differ from the correct α, all on M-complier and M-defier types; all 64 equal
  the "M natural, union over A" hypothesis exactly.
* **Effect on the bounds.** In 20,000 random models (q ~ Dirichlet, p = Rq) the 1.x lower bound is exactly the correct
  one, but the true effect lies above the 1.x upper bound in 140 models (0.7 %), by up to 0.59. **The 1.x upper bound is
  invalid.** The bounds from the 1.x `R` with the corrected `c0` contain the truth in every model.
* **Explicit nesting.** 1.1.0 accepts `p{Y(Ay = 1, M(Am = 1)) = 1} - p{Y(Ay = 0, M(Am = 1)) = 1}`, its `c0` equals the
  correct α, and its upper bound is MIN{p00_0 + p01_0 − p01_1 + p10_0 + p10_1, 1 − p00_1 − p01_1,
  2 − 2p00_1 − p01_1 − p10_0 − p10_1} (the implicit query gives MIN{2p00_0 + p01_0 − p01_1 + p10_0, p00_0 + p01_0,
  1 − p00_1 + p01_0 − p10_0}).
* **Comparator.** `corpus/tools/extract_fixtures.R` runs the F3 extractor (`process_case`, unchanged) on the explicit
  nesting with the same custom model and the sampling seed of `interventional_direct` (so the 20 sample points are the
  same) and writes `crates/co-bounds/tests/data/interventional_direct_explicit.expected.json`. The co-bounds corpus
  harness compares the implicit case with it (terms, 20 points, active terms, observable constraints) and with the
  explicit nesting solved by co-bounds, exactly like the §1 cases. The corpus data of the implicit query
  (`corpus/cases/interventional_direct.expected.json`) are kept unchanged; against them the harness requires equal
  lower terms and lower bounds at all 20 points, and reports the upper bound (equal at 0 of 20 points).
