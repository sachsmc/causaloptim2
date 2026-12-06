# Query and constraint language: semantics (spec v1.0.0)

Grammar: [`query-grammar.ebnf`](query-grammar.ebnf). Inventory of every 1.x string:
[`syntax-inventory.md`](syntax-inventory.md). Reference tools: [`tools/ebnf.py`](tools/ebnf.py) (recogniser and canonical
printer that read the EBNF directly) and [`tools/complete.py`](tools/complete.py) (path completion, interventional
matrix, Lean `hEval` transcription, brute-force self-test).

This document is normative for cards E1 (parser), E4 (α via path-dependent semantics, OnlyR), E5 (expanded form in
results), X2 (parameters), A3 (editor) and B4/B5 (`from_causaloptim()`).

---

## 1. Start symbols and where strings live

| Start symbol | Used for | 1.x equivalent |
|---|---|---|
| `query` | the target functional: `.cobound` `query`, `set_query()`, `analyze(query=)` | `effectt` (`parse_effect`) |
| `constraint` | one element of `.cobound` `constraints` | one element of `constraints` (`parse_constraints`) |

A `.cobound` file stores the strings as written (they are human-authored). Engines parse them on load.

## 2. Lexical conventions

* **Whitespace** is insignificant between tokens (grammar header). 1.x deleted all whitespace; every 1.x string in the
  inventory has whitespace only between tokens.
* **Variable names**: `[A-Za-z][A-Za-z0-9]*`, case-sensitive, ASCII. This is the one narrowing relative to 1.x (which
  accepted any R name). It makes the observable identifiers of [`observable-naming.md`](observable-naming.md)
  invertible. `from_causaloptim()` renames other names (removing `_`/`.`, appending a numeric suffix on collision) and
  returns the rename map. No inventory string is affected. `IDENT` is not maximal: only keywords must not be followed by
  a letter or digit. The one place where this matters is an NDE/NIE outcome written directly before `via`:
  `NDE(X -> Yvia M)` derives as `NDE(X -> Y via M)` (both `tools/ebnf.py` and co-query accept it).
* **Reserved words** (cannot be variable or parameter names): `p`, `ATE`, `CDE`, `NDE`, `NIE`, `PNS`, `via`. (`p` and
  `via` are reserved to keep diagnostics unambiguous; the grammar alone would allow them in most positions.)
* **Levels** are integers `0 … levels-1` written in decimal. Level labels from the `.cobound` file are display-only and
  never appear in query strings.
* **Numbers** (`NUMBER`) are exact rationals: `2`, `0.5` (= 1/2), `.25` (= 1/4), `1/3`. There are no floats: `0.1` is
  exactly `1/10`. A zero denominator is error `Q103`.
* **Relations**: `>=`, `<=`, `==`, `=` (same as `==`), `>`, `<`, and the typeset `≥` (U+2265), `≤` (U+2264), accepted
  so that formulas copied from papers parse.

## 3. Name resolution and well-formedness

After parsing, the engine resolves names against the model. Each failure is a diagnostic with a source span (E1).

Codes added by card E1. Q001–Q004 and Q006 are syntax errors (the string does not derive from the start symbol, or
exceeds a limit, so there is no AST); Q005 is reported by the well-formedness check, with the AST:

| Code | Condition |
|---|---|
| Q001 | a character that cannot start any token (`_`, `!`, `[`, a Unicode minus, ...) |
| Q002 | unbalanced brackets: an unclosed `(`/`{`, an unmatched `)`/`}`, or a mismatched pair |
| Q003 | a token the grammar does not allow at this position (the message lists what was expected) |
| Q004 | the input ends too early (empty input, dangling operator, missing level, ...) |
| Q005 | a reserved word used as a variable or parameter name (the grammar derives it; §2 forbids it) |
| Q006 | an implementation limit: a level above 2³²−1, or nesting deeper than 64 |

Q103 (zero denominator) is also reported at parse time. Well-formedness and resolution:

| Code | Condition |
|---|---|
| Q101 | unknown variable name |
| Q102 | level out of range for the variable |
| Q103 | zero denominator in a rational literal |
| Q104 | an argument names the term's own outcome (`Y(Y = 1)`) |
| Q105 | conflicting duplicate arguments in one argument list (`M(X = 1, X = 0)`) |
| W106 | identical duplicate arguments (`M(X = 1, X = 1)`): merged, warning |
| W107 | an argument that is not an ancestor of its term's outcome has no effect: dropped, warning |
| Q108 | `parameter` used in a `query` (parameters only appear in `prob_constraint`) |
| Q109 | undeclared parameter (not in `.cobound` `parameters`) |
| Q110 | strict relation `<`/`>` in a `prob_constraint` |
| Q111 | shorthand misuse: option not allowed for this shorthand, duplicate option, X = Y, a mediator equal to X or Y |
| W112 | the same variable appears twice in one event list with different levels (`p{Y = 1; Y = 0}`): the empty event, probability 0; warning |
| Q120 | the query fails `OnlyR` for the partition and the engine does not relax it (E2/E4; the message names the offending term; proposal §3.3 allows enlarging the right side instead) |
| Q121 | probability constraint unsupported by an engine without X2; X2 supports symbolic parameters |

The 1.x graph-specific checks ("cannot intervene on Z1 because it has children on the left side", Condition 6) are
subsumed by the automatic side assignment plus the exact `OnlyR` test (proposal §3.3, Tier A1). They are reported as
Q120 with an explanation, never as parse errors.

## 4. Linear expressions, events and shorthands

### 4.1 Linear expressions

`query ::= lin_expr`. The value of a `lin_expr` is `Σ_k c_k · v_k + c_0`, where each `v_k` is a probability `p{…}` (or
the expansion of a shorthand or group) and `c_k` is the exact rational coefficient (default 1, negated by a preceding
`-`). Constants contribute `c_0` (a constant `c` equals `c · Σ q`). Repeated terms add: in Sina's test,
`p{Y(X=1)=2} + p{Y(X=1)=2}` has coefficient 2. A coefficient multiplies the whole following factor, so
`1/2*(p{A} - p{B})` is `1/2·p{A} − 1/2·p{B}`. Only constant × term products are derivable, so every expression is linear
by construction.

### 4.2 Events

`p{e_1; …; e_n}` is the probability of the conjunction of the events (Lean `AtomicQuery`: `pot` for counterfactual
events, `fact` for factual ones).

* `cf_event`: `V(args) = v`. A potential-outcome statement `h^{A}(R, V) = v`, with `A` built from `args` by the
  path-completion rule (§5). Each `cf_event` has its own intervention, as in 1.x and the paper (`p{W3(W2(W1 = 0)) = 1;
  W2(W1 = 1) = 1}`).
* `obs_event`: `V = v`. A factual statement `g_V(R) = v` (Lean `FactTerm`, `evalR`).

### 4.3 Shorthands

Shorthands are expanded textually **before** path completion. The expansion replaces the shorthand by a parenthesised
`lin_expr`, so coefficients distribute (`2*ATE(X -> Y)` is `2*(p{…} - p{…})`). Engines always report the expansion
(`query_expanded` in the bound result).

Options (after `;`) and defaults:

| Option | Meaning | Default | Allowed in |
|---|---|---|---|
| `treat` | treatment level `t` of X | 1 | all |
| `control` | control level `c` of X | 0 | all |
| `level` | outcome level `y` of Y (PNS: level under treatment) | 1 | all |
| `level0` | outcome level `y0` of Y under control | 0 | PNS |
| `ref` | reference level `r` of X | NDE: `c`; NIE: `t` | NDE, NIE |

Exact expansions (variables `X`, `Y`, mediators `M1 … Mk` in the order written):

| Shorthand | Expansion |
|---|---|
| `ATE(X -> Y)` | `(p{Y(X = t) = y} - p{Y(X = c) = y})` |
| `CDE(X -> Y \| M1 = m1, …, Mk = mk)` | `(p{Y(X = t, M1 = m1, …, Mk = mk) = y} - p{Y(X = c, M1 = m1, …, Mk = mk) = y})` |
| `NDE(X -> Y via M1, …, Mk)` | `(p{Y(X = t, M1(X = r), …, Mk(X = r)) = y} - p{Y(X = c, M1(X = r), …, Mk(X = r)) = y})` |
| `NIE(X -> Y via M1, …, Mk)` | `(p{Y(X = r, M1(X = t), …, Mk(X = t)) = y} - p{Y(X = r, M1(X = c), …, Mk(X = c)) = y})` |
| `PNS(X -> Y)` | `(p{Y(X = t) = y; Y(X = c) = y0})` |

With the defaults, `NDE + NIE = ATE` whenever `M1 … Mk` are all the mediators (`Y(t, M(c)) − Y(c, M(c)) + Y(t, M(t)) −
Y(t, M(c))`). For chained mediators, path completion makes `M2(X = r)` include `M1(X = r)` (§5), which is the joint
natural direct effect. The 1.x NDE and CDE strings of the inventory are exactly these expansions:
`NDE(X -> Y via M)` = `p{Y(X = 1, M(X = 0)) = 1} - p{Y(X = 0, M(X = 0)) = 1}`, and `CDE(X -> Y | M = 0)` =
`p{Y(X = 1, M = 0) = 1} - p{Y(X = 0, M = 0) = 1}`.

## 5. Path completion: the single rule

### 5.1 Statement

A counterfactual term is `T = V(a_1, …, a_k)`. Each argument is either a **set argument** `W = w` or a **nested
argument** `W(…)`, a term with outcome `W`. Write `vars(T)` for the argument variables.

> **Rule P (do()-semantics of nested counterfactuals).** The argument list of `T` is an intervention on the model in
> which `V` is evaluated. A set argument `W = w` fixes `W` to `w`. A nested argument `W(…)` fixes `W` to the value of the
> counterfactual `W(…)`, which is evaluated by the same rule using its own argument list. Every other variable follows
> its structural equation, with the same intervention, so it keeps its natural value under that intervention.
>
> Path form: an assignment written in the argument list of `T` applies to every directed path from `W` to `V` whose
> interior avoids the other variables of `vars(T)`.

Formally, for a response-function profile `r` (one function `r_U` per variable, as in Sachs et al. §3):

```
eval(T, r)   = r_V( h(P; T) for P in pa(V) )                      -- T has outcome V
h(U; C)      = w                  if (U = w) is a set argument of C
             = eval(T_U, r)       if T_U = U(...) is a nested argument of C
             = r_U( h(P; C) for P in pa(U) )   otherwise
```

`h(U; C)` is the value of `U` as seen inside the intervention of context term `C`.

### 5.2 Interventional matrix: Lean `Query.hEval` and paper §4

Sachs et al. (2023) §4 evaluate a potential outcome with a path-indexed **interventional matrix** `A_i`. The entry
`a_{l j}` (for a variable `l` and a path `j` that ends at the outcome) is a forced value or `∅`. The recursion `h^{A_i}`
consults `a_{l j}` first and otherwise recurses into the parents with the path extended.
`CausalOptim/Queries.lean` formalizes this as `Intervention val := (l : Fin n) → List (Fin n) → Option (val l)` and

```lean
def hEval (A : Intervention val) (r : RespAssign G val) (l : Fin n) (path : List (Fin n)) : val l :=
  match A l path with
  | some a => a
  | Option.none => r l (fun j => hEval A r j (l :: path))
```

Here `path` lists the nodes from `l`'s child down to the outcome, and the outcome itself is evaluated at `path = []`.
Neither the paper nor the Lean library says how to obtain `A` from text. That is precisely the job of a completion rule.
Rule P defines `A_T` by walking up a path from the outcome:

* Let the path from the outcome be `u_0 = V, u_1, …, u_m = l`, where each `u_{j+1}` is a parent of `u_j`.
* Start in context `C_0 = T`. For `j = 1 … m−1`:
  * if `u_j` is a set argument of `C_{j−1}`, the walk is cut: `l` is never reached along this path, and the entry is
    irrelevant (`none`);
  * if `u_j` is a nested argument `T_{u_j}` of `C_{j−1}`, set `C_j = T_{u_j}`;
  * otherwise set `C_j = C_{j−1}`.
* `A_T(l, [u_{m−1}, …, u_0]) = some w` iff `(l = w)` is a set argument of `C_{m−1}`. Otherwise it is `none`.

Because the contexts are a function of the path alone, `A_T` is a well-defined `Intervention`. Unfolding `hEval A_T r V
[]` and `eval(T, r)` gives the same recursion: at a nested-argument node neither forces a value, both recurse into the
parents, and the context switches exactly where `A_T` switches. Hence

```
hEval A_T r V [] = eval(T, r)          for every r.
```

A joint event uses one `A` per `cf_event` (Lean `AtomicQuery.pot : List PotTerm`, each with its own `A`). Factual
events use `evalR` (`hEval_none`). `tools/complete.py` checks the identity by brute force over every binary
response-function profile on the worked examples.

**Agreement with the paper's two worked examples (Fig. 2).**

* For `W3(W2(W1 = 0), W1 = 1)`, Rule P gives `A_3(W1, W1→W2→W3) = 0` and `A_3(W1, W1→W3) = 1`, with every other entry
  `∅`. This is the paper's matrix `A_3`.
* For `W3(W2 = 0, W1 = 1)`, it gives `A_3(W1, W1→W3) = 1` and `A_3(W2, W2→W3) = 0`. The entry for `W1→W2→W3` is
  irrelevant because W2 is forced. This is the paper's matrix (which writes `∅` there).

### 5.3 Expanded form: parent-normal form (PNF)

Engines always show the query in **parent-normal form**. In PNF every argument of every term is a parent of that term's
outcome. In PNF the matrix `A` can be read directly off the nesting, with no completion (that is how 1.x evaluates
explicitly nested strings). For a context `C` and a variable `P ∉ vars(C)`:

```
relevant(C, P) = { a ∈ args(C) : var(a) has a directed path to P whose interior avoids vars(C) }

PNF(C), C with outcome V:
  for each parent P of V, in ASCII order of names:
    if P = w is a set argument of C        -> emit  P = w
    if P(...) is a nested argument of C     -> emit  PNF(P(...))
    else if relevant(C, P) is non-empty     -> emit  PNF( P(relevant(C, P)) )
    else                                    -> emit nothing (P keeps its natural value)
  if nothing was emitted, the term is the factual variable V
  (the cf_event `V(...) = v` becomes the obs_event `V = v`).
```

`PNF` terminates because each recursive call is on a proper ancestor. It preserves `eval`: walking upward from a
non-argument parent `P`, the first argument variable reached on any path has a path to `P` whose interior avoids
`vars(C)`, so it is in `relevant(C, P)`. Arguments that are not relevant are never reached first. Arguments that are not
ancestors of the outcome at all disappear (warning W107). `tools/complete.py` checks `eval(T) = eval(PNF(T))` on every
example.

Examples (from `python spec/tools/complete.py`):

| DAG | Written | PNF (expanded form) |
|---|---|---|
| IV Z→X→Y | `Y(Z = 1)` | `Y(X(Z = 1))` |
| mediator X→M→Y, X→Y | `Y(X = 1)` | `Y(M(X = 1), X = 1)` |
| mediator | `Y(M(X = 0), X = 1)` | `Y(M(X = 0), X = 1)` (already PNF) |
| mediator | `Y(M(X = 0))` | `Y(M(X = 0))` (X natural on X→Y) |
| X→M1→M2→Y, X→M2, X→Y | `Y(X = 1)` | `Y(M2(M1(X = 1), X = 1), X = 1)` |
| same | `Y(M2(X = 0), X = 1)` | `Y(M2(M1(X = 0), X = 0), X = 1)` |
| paper Fig. 2(a) | `W3(W2(W1 = 0), W1 = 1)` | `W3(W1 = 1, W2(W1 = 0))` |

### 5.4 Why this rule

1. **It is the standard meaning of the notation.** `Y(M(X = 0), X = 1)` is Pearl's `Y_{x, M_{x*}}`, and `Y(Z = 1)` is
   `Y_{z}` = `Y(X(Z = 1))`. A nested term means the same thing wherever it appears (compositionality). This is what
   makes `M(X = 0)` inside `Y(…, X = 1)` unambiguous without any conflict resolution.
2. **It is what 1.x documents.** RJ paper §4 (`create_effect_vector`): an incomplete query "is interpreted as the user
   intending the effects of the base/intervention variables to be propagated through the mediators, so that they are
   set to their 'natural' values under this intervention". Rule P does exactly this, at every nesting level.
3. **It is a total function from syntax to Lean `Intervention`s** (§5.2), so Prop. 3 (`proposition3`, under `OnlyR`)
   applies to every query unchanged: `α = 𝟙_{Γ_R(Q)}`.
4. **No order dependence.** Argument order is irrelevant (`Y(X = 1, Z(X = 1))` = `Y(Z(X = 1), X = 1)`, as the 1.x test
   asserts).

### 5.5 The 1.1.0 inconsistency explained

1.1.0 builds `α` in `create_effect_vector`, which completes missing paths with `find_all_paths`. But it checks linearity
in `check_linear_objective`, which completes them with `check_parents`. The two path finders disagree, and neither
returns all directed paths from the base variable to the outcome (details and the R evidence in
[`reports/path-completion.md`](reports/path-completion.md)):

* `find_all_paths` extends every path from the outcome up to a root before keeping the paths that start at the base
  variable, so it only finds paths from a base variable that is a **root**; for any other base variable it returns
  nothing and no path is completed.
* `check_parents` stops at the first parent that equals the base variable
  (`else if(from %in% parents) c(from, prev)`). So when X is a direct parent of Y it returns only `X -> Y` and never
  `X -> M -> Y`:

```
> check_parents(list(Z = NULL, X = "Z", M = "X", Y = c("X", "M")), "X", "Y")
 chr [1:2] "X" "Y"
```

In the linearity check M is therefore evaluated at its factual value `M(X)`. That makes the event depend on X's natural
value, so the `table(vars, vars2)` test fails and the query is reported nonlinear.

### 5.6 The two failing 1.x cases under Rule P

Run with `Rscript spec/tools/causaloptim1x_result.R <case>` and `python spec/tools/complete.py`:

| Case | DAG (1.x) | 1.1.0 on `p{Y(X = 1) = 1}` | Rule P expansion | 1.1.0 on the expansion |
|---|---|---|---|---|
| (a) IV + mediator | `Z -> X -> M -> Y`, `X -> Y`, `Ul -> Z`, `Ur -> {X, M, Y}` | error: *does not imply a linear objective* | `p{Y(M(X = 1), X = 1) = 1}` | valid; 18 lower / 18 upper terms |
| (b) mediator, X on the left | `X -> M -> Y`, `X -> Y`, `Ur -> {M, Y}` | error: *does not imply a linear objective* | `p{Y(M(X = 1), X = 1) = 1}` | valid; point-identified: `1 − p[M=0,Y=0\|X=1] − p[M=1,Y=0\|X=1]` = `P(Y = 1 \| X = 1)` |

In both cases the expanded event depends only on `R_M, R_Y` (the R side), so `OnlyR` holds and Prop. 3 gives a linear
objective. 2.0 must therefore return for `p{Y(X = 1) = 1}` exactly the bounds that 1.1.0 returns for the explicit
nesting (card E4's acceptance: "the two known 1.1.0 path-completion failures now succeed and are documented").

### 5.7 Where Rule P differs from 1.1.0 (`create_effect_vector`)

1.1.0's completion works as follows. It takes the explicitly written paths (`list_to_path`). Then, **only if** the
top-level outcome has a parent that is not named at the top level, it gives every unlisted directed path from each
"base" variable (any variable with a set argument anywhere in the term) to the top-level outcome the value of that
variable's **first** occurrence. Its path finder `find_all_paths` only returns paths from a base variable that is a root
of the graph (§5.5). Rule P differs in four situations; `tools/complete.py` shows D1, D2 and D4:

| | Situation | Example (DAG) | 1.1.0 | Rule P |
|---|---|---|---|---|
| D1 | A variable set only inside a nested argument has an unlisted path to the outer outcome | `Y(M(X = 0))` (mediator) | `X -> Y` forced to 0, i.e. `Y(M(X = 0), X = 0)` | X natural on `X -> Y` |
| D2 | A nested term omits a mediator between its own argument and its outcome, while the top level names all parents | `Y(M2(X = 0), X = 1)` with `X -> M1 -> M2` | M1 natural (no completion is triggered) | `M1(X = 0)` |
| D3 | A base variable is set to different values in different places, and completion is triggered | `Y(X = 1, M2(X = 0))` plus an omitted parent of Y | depends on the argument order (first occurrence) | order-independent |
| D4 | Completion is triggered for a base variable that has an observed parent | `Y(X = 1)` with `Z -> X -> M -> Y` | no path is completed: M stays natural, so `α` is not the indicator of `Y(M(X = 1)) = 1`; the linearity check (which uses `check_parents`) still accepts it | `Y(M(X = 1))` |

D2–D4 contradict 1.x's own documented intent (§5.4, item 2). D1 is the standard reading of `Y(M(X = 0))`. D4 is a silent
1.1.0 bug when the linearity check passes (`spec/reports/path-completion.md`, graph `iv_chain`); when X is also a
direct parent of the outcome, 1.1.0 rejects the query instead (§5.6).

**A second silent D4 failure, in the golden corpus: `interventional_direct`** (`tests/testthat/test-check-linearity.R`).
The DAG has latent copies `Am`, `Ay` of the treatment `A` (`A -> Am -> M -> Y`, `A -> Ay -> Y`, response functions of
`Am` and `Ay` restricted to the identity, L = {A, Am, Ay}, R = {M, Y}). The query is
`p{Y(Ay = 1, Am = 1) = 1} - p{Y(Ay = 0, Am = 1) = 1}`; its Rule-P meaning is the explicit nesting
`p{Y(Ay = 1, M(Am = 1)) = 1} - p{Y(Ay = 0, M(Am = 1)) = 1}`. Am is not a root (its parent is A), so
`find_all_paths(respvars, "Am", "Y")` returns `NULL` and `Am = 1` is never pushed onto `Am -> M -> Y`;
`create_effect_vector` evaluates M at its natural value `M(Am = A)` and takes the union over the left-side A, while
`check_linear_objective` (via `check_parents`) finds `Am -> M -> Y` and accepts the query. Stock 1.1.0, evidence in
`spec/evidence/interventional_direct/idir{1,2,3}.R`:

* 12 of the 64 coefficients of 1.x `c0` differ from the correct α, all on M-complier and M-defier types; all 64 equal
  the "M natural, union over A" hypothesis.
* In 20,000 random models of the DAG (q ~ Dirichlet, p = Rq) the 1.x lower bound equals the correct lower bound
  exactly, but the 1.x upper bound differs in both directions, and the true effect lies **above** the 1.x upper bound in
  140 of 20,000 models (by up to 0.59): **the 1.x upper bound is invalid.** Bounds from the 1.x `R` with the corrected
  `c0` contain the truth in all 20,000 models.
* 1.1.0 is correct on the explicit nesting (linear, `c0` equal to the correct α; upper bound
  MIN{p00_0 + p01_0 − p01_1 + p10_0 + p10_1, 1 − p00_1 − p01_1, 2 − 2p00_1 − p01_1 − p10_0 − p10_1}).

2.0 follows Rule P, so co-bounds returns for the implicit query exactly the 1.1.0 bounds of the explicit nesting. The
E5 corpus harness compares the case with that reference (`crates/co-bounds/tests/data/interventional_direct_explicit.*`,
written by `corpus/tools/extract_fixtures.R`), as it compares the §5.6 cases with their explicit nestings.

Inventory strings affected (the only ones with nested arguments whose meaning changes):

* `p{Y(M(X = 1, X = 1))=1} - p{Y(M(X = 0, X = 0))=1}` (`test-server.R:388`, a `querycheck`-only test on the mediation
  DAG with X on the left). This is D1: 1.x read it as the total effect `Y(M(X = x), X = x)`. Under Rule P X stays
  natural on `X -> Y`. With X on the left the event fails `OnlyR`, so the engine must either enlarge the right side to
  include X (a valid relaxation, proposal §3.3, labelled `valid_not_guaranteed_sharp`) or report Q120. Either way the
  result differs from 1.x's total-effect reading, and the diagnostic suggests the explicit form
  `p{Y(M(X = 1), X = 1) = 1}`.
* `p{X(Z2(Z1 = 1, Z1 = 1))=1} - …` (`test-server.R:429`). This is D1, and 1.x rejects the query anyway.

Every other inventory string has the same `A` under both rules, except possibly through D4, which depends on the graph
(a single-level term whose base variable has an observed parent). On the golden corpus (the 1.x test-suite models) D4
occurs in the two §5.6 cases, where 1.1.0 rejects the query (strictly, only `iv_med_implicit` has a non-root base
variable; `med_xleft_implicit` fails through `check_parents` alone), and silently in `interventional_direct` (above),
which co-lp's corpus run does not cover because the case has no corpus `.cobound`. On every other corpus case co-lp's
`α` equals the 1.x `c0` exactly ([`reports/co-lp-corpus.md`](reports/co-lp-corpus.md)). The remaining nested strings
are already complete.
Card E6 (differential testing) treats D1–D4 as documented deviations, not bugs.

**Old analyses re-run unchanged.** Any path-indexed `A` can be written explicitly in nested form: write every
unforced node on a path as a nested term and every forced node as a set argument. So `from_causaloptim()` converts each
1.x query into the explicit nested string whose Rule-P meaning equals 1.1.0's completion (`matrix_1x` in
`tools/complete.py` is the reference). It reports every query whose text changed. D1–D3 therefore never change the
result of a converted 1.x analysis. D4 is different: when 1.1.0 accepts a D4 query, its `c0` comes from an event that
depends on the left side (in `iv_chain`, the factual `Y`, which depends on Z), taken over every left-side type, so no
query string reproduces it. `from_causaloptim()` must report such a query as not convertible instead of converting it.

## 6. Constraints

### 6.1 Response-type restrictions (`rt_constraint`)

`L REL R`, where `L` is an `rt_term` and `R` is an `rt_term` or a level. Each side is a potential outcome, and Rule P
applies to it unchanged (1.x only accepted a single level of set arguments, which are always complete). The constraint
**removes every response-function profile for which the relation fails**. This is 1.x `create_q_matrix` semantics,
generalized to any terms. Relations compare level indices as integers. `=` and `==` are equality, and `>`, `<` are
allowed here (they are meaningful on integers).

Examples: `X(Z = 1) >= X(Z = 0)` (no defiers), `Y(X = 1, Z = 0) >= Y(X = 0, Z = 0)`, `X(Z = 1) == 1` (Z = 1 forces
X = 1).

**Level quantifier (`forall_arg`).** `W = V`, where `V` is a variable name, makes `W` range over all its levels. Every
quantifier written with the same name `V` is bound to the same level (paired): `Y(X = 1, M = M) >= Y(X = 0, M = M)`
means "for every m: `Y(X = 1, M = m) >= Y(X = 0, M = m)`". This is undocumented in 1.x: `expand_cond` expanded each
side independently, binary only (difference D4). No inventory string uses it. `from_causaloptim()` translates such
constraints to the explicit list of instances that 1.x generated.

### 6.2 Monotone edges

`.cobound` `monotone_edges: [{from: X, to: Y}]` is shorthand for the response-type restrictions
`Y(X = a, P2 = p2, …) >= Y(X = b, P2 = p2, …)` for all levels `a > b` of X and every combination of levels of Y's other
parents. This is the 1.x `edge.monotone` meaning ("a > b implies V2(V1 = a) >= V2(V1 = b)").

### 6.3 Linear constraints on probabilities (`prob_constraint`, Tier A3, card X2)

`lin_expr REL lin_expr`, where `REL` is one of `>= <= == =`. Both sides may contain `p{…}` terms, shorthands,
constants and declared `parameters`. The constraint is the linear restriction `Σ_k c_k α_kᵀ q (REL) Σ_k d_k α_kᵀ q +
Σ_j e_j θ_j` on `q`. `OnlyR` is required for every `p{…}`, as for the query. Parameters enter only on the right-hand
side of the LP. Constant constraints are solved since card E5 (co-bounds: the dual of `opt_effect` generalised to the
rows `B q ≤ d` and `B q = d`; the observable constraints then describe `{P q : q feasible}`, and contradictory
constraints are rejected with `B305`). X2 supports declared parameters in these rows. Example:
`p{X(Z = 1) = 0; X(Z = 0) = 1} <= delta`. Strict probability inequalities are rejected even though `REL` also
admits them for response-type restrictions. Parameter products and parameter-dependent coefficients of probabilities
are not linear expressions and are rejected; parameters are not permitted in the objective.

For `B_le q <= d_le(θ)` and `B_eq q = d_eq(θ)`, together with `q >= 0`, `1ᵀq = 1` and `Pq = p`,
the feasible dual set is independent of `(p, θ)`. Its vertices map to affine functions of both; the lower bound is
their maximum and the upper bound their minimum. Evaluation requires every declared parameter, including unused ones,
and checks its closed range and the **joint** feasibility domain in `(p, θ)`, not merely the observable domain.
The domain includes the restrictions induced by dual rays and lines. An infeasible point has no bounds. A default is
metadata for callers, not an implicit value supplied by evaluation.

Fixed-parameter validity is a Lean theorem, stated pointwise.
`CausalOptim.Bound.dual_certificate_le_lowerBound` (`CausalOptim/Bounds.lean:328`) and
`CausalOptim.Bound.upperBound_le_dual_certificate` (`CausalOptim/Bounds.lean:340`) take arbitrary
`Bmat` and `d` (for any finite row index `κ`), so for any fixed `θ`, substituting `d(θ)` gives a Lean
weak-duality certificate for the LP with rows `B q ≥ d(θ)`. The engine's `B_le q ≤ d_le(θ)` rows enter
after negation, `(-B_le) q ≥ -d_le(θ)`, and an equality row `B_eq q = d_eq(θ)` enters as the pair of
opposite inequalities, exactly as `CausalOptim/Observation.lean`'s `addEqVec_le_iff` (`addEqRows` /
`addEqVec`) and its fused certificate forms encode it (the equality multiplier is then free). Provided
the feasible set at that `(p, θ)` is nonempty, each dual-feasible certificate therefore bounds
`lowerBound` / `upperBound` at that point — this covers the parameterized rows pointwise, with `θ`
entering only through `d(θ)`.

What these theorems do not cover — and are not claimed to cover — is the implementation around them:
that the engine's vertex enumeration is complete (that the enumerated vertices attain the pointwise
optima), the joint-domain projection in `(p, θ)` (including the restrictions induced by dual rays and
lines), and the Rust certificate serialization (co-cert rejects parameterized terms, and `solve` emits
no certificates for parameterized results). Sharpness of the printed symbolic bounds at a point
additionally rests on the unverified enumeration/completeness step, not on the certificate theorems
alone. See `corpus/sensitivity/` for 2.0-only examples.

## 7. Factual events and the left side

An `obs_event` on an R-side variable, or a counterfactual whose value depends on a left-side variable's natural value,
is admissible only if the conjunction still satisfies `OnlyR` for the chosen partition. This is decided exactly by
enumeration (A1). If it fails, the engine may enlarge the right side, which is a valid relaxation labelled
`valid_not_guaranteed_sharp` (proposal §3.3). Otherwise it reports Q120. Examples: `p{Y = 1}` (fine when the left side
is empty) and the ETT numerator `p{Y(X = 1) = 1; X = 1}`. The latter fails `OnlyR` with the IV partition, which 1.x
rejects.

## 8. Canonical printing (`print∘parse`)

The canonical form is produced from the parse tree without the graph (no shorthand expansion, no completion). It is
idempotent: `print(parse(print(s))) = print(s)`. It is used for the model hash (`bound-result.schema.json`,
`provenance.model_hash`), for corpus comparison, and as E1's round-trip target. `tools/ebnf.py` implements it. The
inventory's last column shows it for every 1.x string.

| Construct | Canonical printing |
|---|---|
| binary `+`/`-` between terms | `" + "` / `" - "` |
| leading sign | `-` attached, no space (`-p{…}`); leading `+` dropped |
| coefficient | reduced rational `a` or `a/b`, then `*` (`1/2*p{…}`); coefficient 1 omitted |
| constant | reduced rational |
| `p{…}` | `p{` + events joined by `"; "` + `}` |
| event / argument | `V = 1`, `V(args) = 1`; arguments joined by `", "`; argument order kept as written |
| level | decimal, no leading zeros |
| group | `(` … `)` |
| relation | `" >= "`, `" <= "`, `" == "` (for `=` and `==`), `" > "`, `" < "`; `≥`/`≤` printed as `>=`/`<=` |
| shorthand | `ATE(X -> Y; treat = 2)`, `CDE(X -> Y \| M = 0)`, `NDE(X -> Y via M1, M2; ref = 1)` |

The **expanded form** (shown to users and stored as `query_expanded`) is the canonical printing of the query after
shorthand expansion and PNF (§5.3), with arguments in ASCII order of names.
