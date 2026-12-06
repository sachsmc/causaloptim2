# Observable naming (spec v1.1.0)

Every bound term is an affine function of **observables**. An observable is a probability of observed variables
`p(event | given)`: `event` is a non-empty assignment of levels to variables, `given` is a (possibly empty) disjoint
assignment. In the joint regime the observables are the cells `p(W_R = w_R | W_L = w_L)` (Sachs et al. Prop. 2). Other
observation regimes ([`observation-regimes.md`](observation-regimes.md), card X1) produce other events and givens (for
example `p[S=1,X=0,Y=1]` under selection, `p[X=1|Z=0]` for a marginal table), named by the same rules. An
experimental arm (schema 1.1) adds a third, disjoint assignment, the intervention `do`: `p(event | do(intervention))`,
for example `p[Y=1|do(X=1)]` = P(Y(X = 1) = 1) (§7).

There are two exact, interconvertible spellings and one structured form. Reference implementation and self-test:
[`tools/naming.py`](tools/naming.py).

## 1. Forms

| Form | Example (IV: X, Y given Z) | Used for |
|---|---|---|
| structured | `{"event": {"X": 1, "Y": 0}, "given": {"Z": 1}}` | `bound-result` `observables` values; APIs |
| **display** | `p[X=1,Y=0\|Z=1]` | UI, plain text, error messages, Markdown |
| **identifier** | `p_X_1_Y_0__Z_1` | `bound-result` symbol keys, generated code (R, Python, JS, Stan, Julia), CSV column names |

LaTeX/MathML renderings (`P(X = 1, Y = 0 \mid Z = 1)`, with a choice of `P`/`Pr`) are derived from the structured form
by the exporters (card B1). They are not identifiers.

## 2. Canonical rules

1. **Variable names** match `[A-Za-z][A-Za-z0-9]*` (the grammar's `IDENT`; [`query-language.md`](query-language.md)
   §2). Names never contain `_`, `=`, `,`, `|`, `[` or `]`.
2. **Levels** are written in decimal with no leading zeros (`0`, `7`, `12`).
3. **Variable order.** Within the event part and within the given part, items are sorted by the **ASCII byte order of
   the names**. Upper case sorts before lower case, and `X` < `X1` < `X10` < `Y`. The order depends only on the names,
   not on the order of `variables` in the `.cobound` file or on the side assignment. So the same observable has the
   same symbol in every model and every engine version.
4. A variable appears at most once, in either the event or the given part.
5. The given part is omitted when it is empty (`p[X=1,Y=0]`, `p_X_1_Y_0`).

## 3. Display form

```
display    ::= "p[" items ( "|" items )? "]"
items      ::= item ( "," item )*
item       ::= NAME "=" LEVEL
NAME       ::= [A-Za-z] [A-Za-z0-9]*
LEVEL      ::= "0" | [1-9] [0-9]*
```

No spaces. The form is unambiguous for any number of levels, because `=` and `,` delimit every level (`p[X=10]` vs
`p[X1=0]`).

## 4. Identifier form

```
identifier ::= "p_" iitems ( "__" iitems )?
iitems     ::= iitem ( "_" iitem )*
iitem      ::= NAME "_" LEVEL
```

Example: `p[X=1,Y=0|Z=1]` ⇔ `p_X_1_Y_0__Z_1`; `p[M=0,Y=0|X=1]` ⇔ `p_M_0_Y_0__X_1`.

The identifier is a valid identifier in R, Python, JavaScript, Julia and Stan (letters, digits, underscore; it starts
with a letter; it never ends in `__`, which Stan reserves). The `p_` prefix keeps it clear of every reserved word.

## 5. Exact inverse mapping

**Identifier → structured.** Strip `p_`. Split on the first `__` into the event part and an optional given part. `__`
can only be the separator, because names and levels contain no `_` and items are joined by single underscores, so no
empty token arises elsewhere. Split each part on `_`. The tokens alternate `NAME`, `LEVEL`: a name starts with a letter,
a level is all digits, and the count is even. Read them in pairs. Reject the identifier if the result, re-printed, is
not identical (non-canonical order, leading zeros, duplicates).

**Display → structured** is the same with `|` and `,`/`=` as separators.

The maps structured → display and structured → identifier are injective, because of the canonical order. The parse maps
are their exact inverses on canonical strings, and reject everything else. `tools/naming.py` checks 5000 random round
trips with names `X`, `X1`, `X10`, … and levels up to 12, plus an exhaustive injectivity check.

**Why not `p_X1_Y0__Z1`?** Concatenating name and level is ambiguous as soon as names contain digits or variables have
≥ 10 levels: `X1` at level 0 and `X` at level 10 would both be `X10`. causaloptim 1.x had the same defect in `p00_1`
(proposal §1.3, finding 3). The extra `_` between name and level removes it.

## 6. Relation to 1.x parameter names

causaloptim 1.x names a parameter `p<right levels>_<left levels>`. The digits are listed in the order of
`attr(parameters, "rightvars")` and `attr(parameters, "condvars")`, so `p10_1` in the IV model with rightvars `(X, Y)`
means `p[X=1,Y=0|Z=1]`. The mapping needs those two attributes, and it is only defined when every level is a single
digit. `from_causaloptim()` and the corpus extractor (card F3) use it. [`tools/causaloptim1x_result.R`](tools/causaloptim1x_result.R)
implements it for the Balke–Pearl example.

| 1.x | display | identifier |
|---|---|---|
| `p00_0` | `p[X=0,Y=0\|Z=0]` | `p_X_0_Y_0__Z_0` |
| `p10_1` | `p[X=1,Y=0\|Z=1]` | `p_X_1_Y_0__Z_1` |
| `p01_` (confounded X→Y, no left side) | `p[X=0,Y=1]` | `p_X_0_Y_1` |
| `p001_` (ODS, rightvars X, Y, S) | `p[S=1,X=0,Y=0]` | `p_S_1_X_0_Y_0` |

## 7. Interventional observables (schema 1.1)

An experimental arm `do(V = v)` observing `O` (observation regimes, [`observation-regimes.md`](observation-regimes.md))
gives the observables P(O(V = v) = o). Their structured form adds `do`:
`{"event": {"Y": 1}, "given": {}, "do": {"X": 1}}`. Spellings:

```
display    ::= "p[" items ( "|" ( items ( ",do(" items ")" )? | "do(" items ")" ) )? "]"
identifier ::= "p_" iitems ( "__" iitems )? ( "__do_" iitems )?
```

| structured | display | identifier |
|---|---|---|
| `{"event": {"Y": 1}, "given": {}, "do": {"X": 1}}` | `p[Y=1\|do(X=1)]` | `p_Y_1__do_X_1` |
| `{"event": {"M": 0, "Y": 1}, "given": {}, "do": {"X": 0}}` | `p[M=0,Y=1\|do(X=0)]` | `p_M_0_Y_1__do_X_0` |

Rules 1–5 apply to the `do` part too (ASCII order, each variable at most once across event, given and `do`). The
identifier stays unambiguous even for a variable named `do`: after the separator `__`, the intervention marker `do_`
is followed by a name (a letter), whereas a given item `do_<level>` is followed by a digit. Without a `do` part both
forms are exactly those of schema 1.0, and engines write bound-result schema `1.1.0` only when some observable has a
`do` part. `tools/naming.py` round-trips random observables with `do` parts, including variables named `do` and `doX`.
causaloptim 1.x has no experimental arms, so no 1.x parameter name maps to these observables.
