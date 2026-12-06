# causaloptim2 specification, v1.1.0

`proposal.md` is the planning document (decisions D1–D14 are binding). The files below are the **contracts** that
every engine, app and binding card implements (card F2).

| File | Contract |
|---|---|
| [`cobound.schema.json`](cobound.schema.json) | `.cobound` project file (JSON Schema 2020-12) |
| [`bound-result.schema.json`](bound-result.schema.json) | bound result (JSON Schema 2020-12) |
| [`query-grammar.ebnf`](query-grammar.ebnf) | query and constraint grammar (superset of 1.x) |
| [`query-language.md`](query-language.md) | semantics: names, shorthand expansions, **the path-completion rule** (§5), constraints, canonical printing, diagnostic codes |
| [`observable-naming.md`](observable-naming.md) | observable display form `p[X=1,Y=0\|Z=1]` ⇔ identifier `p_X_1_Y_0__Z_1` (and `p[Y=1\|do(X=1)]` ⇔ `p_Y_1__do_X_1`, schema 1.1) |
| [`observation-regimes.md`](observation-regimes.md) | observation regimes (Tier A2, card X1, schema 1.1): joint, selection, marginal tables, missing cells, experimental arms; Lean L1 theorems |
| [`api.md`](api.md) | R/Python API names and the JSON engine API (WASM/Tauri) |
| [`syntax-inventory.md`](syntax-inventory.md) | every effect/constraint string of causaloptim 1.1.0 and the RJ paper, with the covering production (generated) |
| [`examples/`](examples/) | example `.cobound` files and the Balke–Pearl bound result |
| [`tools/`](tools/) | reference tools (Python standard library + `jsonschema`; one R script) |

## 1. Running the tools

```sh
python3 -m venv .venv            # or: uv venv .venv   (.venv/ is gitignored)
.venv/bin/pip install jsonschema # or: uv pip install --python .venv/bin/python jsonschema
.venv/bin/python spec/tools/validate.py          # validate every file in spec/examples/ (exit 0 = all valid)
.venv/bin/python spec/tools/extract_syntax.py    # regenerate spec/syntax-inventory.md (exit 0 = no uncovered rows)
.venv/bin/python spec/tools/selftest.py          # all tool self-tests, incl. validator mutation tests
.venv/bin/python spec/tools/complete.py          # path-completion worked examples + brute-force check
.venv/bin/python spec/tools/check_balke_pearl.py # example bound result vs a fresh causaloptim 1.1.0 run (needs R)
Rscript spec/tools/causaloptim1x_result.R iv_med_implicit   # 1.1.0 evidence for query-language.md §5.6
```

| Tool | Purpose |
|---|---|
| `tools/ebnf.py` | recogniser that reads `query-grammar.ebnf` itself; canonical printer (`query-language.md` §8) |
| `tools/extract_syntax.py` + `tools/inventory-annotations.json` | extraction of 1.x strings; hand-checked expectations |
| `tools/complete.py` | path completion (Rule P), PNF, interventional matrix, Lean `hEval` transcription, 1.x completion emulation |
| `tools/naming.py` | observable naming, both directions |
| `tools/validate.py` | schema validation + the normative checks of §5 + model hash (`--hash FILE`) |
| `tools/check_balke_pearl.py`, `tools/causaloptim1x_result.R` | comparison with causaloptim 1.1.0 |

## 2. File names

* `*.cobound`: project files (`cobound.schema.json`).
* `*.bound.json`: bound results (`bound-result.schema.json`). A result `name.bound.json` next to `name.cobound` must
  carry that model's hash.

## 3. Versioning

Both formats carry `schema_version` (semver, currently `1.2.0` for `.cobound` and `1.3.0` for bound results). Version 1.1 added the observation regimes of card
X1 to `.cobound`, the optional `do` of an observable to the bound result, and covariate-averaged bound kind
`average` (card V1). Version 1.2 adds symbolic sensitivity parameter solving and parameterized bound results
(card X2). Bound-result version 1.3 adds the relaxation report `relaxation` (card X3). Writers use the oldest
applicable version: `1.0.0` bound results when neither `do` observables, averaged bounds, parameter fields nor a
relaxation report are present.
Parameter declarations and parameterized constraint syntax were already accepted as reserved features in 1.0;
older engines could reject solving such constraints with Q121.

* **Minor** versions only add optional fields, new `observation` regimes or new bound `kind`s. A reader implementing
  `1.m` accepts files `1.m'.x` with `m' ≤ m`, and rejects newer minor versions with an "upgrade" diagnostic.
* **Major** versions may break compatibility.
* Unknown fields are rejected, except inside `metadata`, `layout` and `extensions` (namespaced `x-…` keys, preserved by
  writers).

Planned extensions: per-term `active` regions (P3);
bound kind `support_function` (future project, proposal §10.5). `certificates` is final (card C1,
`crates/co-cert/README.md`). The observation regimes `selection`, `marginal`, `missing_cells` and `experimental` (with
experimental `arms`) are in schema 1.1 (card X1, [`observation-regimes.md`](observation-regimes.md)).

## 4. Canonical model JSON and model hash

`provenance.model_hash` identifies the model a result was computed from. It ignores presentation: metadata, layout,
labels, descriptions, declaration order and whitespace in strings.

1. Build the canonical model object from the `.cobound` document:

   | Key | Value |
   |---|---|
   | `model_format` | `1` |
   | `variables` | `[{"name", "levels"}]` sorted by ASCII name (labels, descriptions and roles dropped) |
   | `edges` | `[[from, to]]`, deduplicated, sorted |
   | `latent_sets` | each set's members sorted, then the sets deduplicated and sorted (names dropped) |
   | `monotone_edges` | `[[from, to]]`, deduplicated, sorted |
   | `observation` | the object with its default `{"regime": "joint"}` applied and every `description` dropped (top level, tables, arms); the name lists `variables` and `observe` sorted; the lists `tables`, `cells`, `missing_cells` and `arms` sorted by the JCS form of their elements and deduplicated (no change for joint and selection objects) |
   | `constraints` | canonical printing (`query-language.md` §8) of each constraint, deduplicated, sorted |
   | `query` | canonical printing of the query (not expanded), or `null` |
   | `parameters` | `[{"name", "lower", "upper"}]` sorted by name (defaults and descriptions dropped) |
   | `sides` | only if present: `{"left": sorted, "right": sorted}` |

   Sorting is by Unicode code point (ASCII for names).
2. Serialize with RFC 8785 (JCS): sorted keys, no insignificant whitespace, UTF-8. For the value types allowed here
   (objects, arrays, strings, integers, `null`; no floats) this equals Python
   `json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False)`.
3. `model_hash = "sha256:" + lowercase hex SHA-256 of those bytes`.

Reference: `tools/validate.py` (`canonical_model`, `model_hash`). Example: `examples/balke-pearl.cobound` hashes to
`sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8`. Shorthands are hashed unexpanded, so
`ATE(X -> Y)` and its expansion give different hashes: the hash identifies the model as written, after normalization.

## 5. Normative checks beyond JSON Schema

JSON Schema cannot express all the constraints. These are also part of the contract; `tools/validate.py` implements
them and the engine (E2) must enforce them.

* **`.cobound`:**
  * variable names are unique;
  * `labels` has length `levels`;
  * edge and monotone-edge endpoints are declared, there are no self-loops, and the directed graph is acyclic;
  * monotone edges are edges;
  * latent-set members are declared;
  * `sides` partitions the variables;
  * observation regime: every variable named in a selection condition, table, missing cell or experimental arm is
    declared and every level is in range; a table's missing cells use only the table's variables; an arm does not
    observe a variable it sets; 1.1 regimes and `arms` need `schema_version` ≥ 1.1.0;
  * `query` and each constraint parse from their start symbols, every named variable is declared and every level is in
    range;
  * parameters are declared, used only in constraints, unique, not clashing with variable names, written as reduced
    rationals, and satisfy `lower ≤ default ≤ upper`.
* **bound result:**
  * rationals are reduced;
  * each observable key equals the identifier form of its `event`/`given`/`do`, and `display` (if present) equals the
    display form; `do` needs bound-result `schema_version` ≥ 1.1.0;
  * every symbol used is in `observables`;
  * `average` bounds (schema 1.1, card V1): levels distinct, each stratum's weight is `p(S = level | enclosing strata)`,
    every observable in a stratum's nested bound is conditioned on the enclosing strata, the affine leaves of `lower`
    are `max` and those of `upper` are `min`, and `average` needs bound-result `schema_version` ≥ 1.1.0;
  * parameterized results (schema 1.2, card X2): `parameters` carry reduced rationals with `lower ≤ upper`, every
    `parameter_coefficients` entry in affine terms and `joint_domain` names a declared parameter with a reduced
    rational, parameter fields need bound-result `schema_version` ≥ 1.2.0, and a parameterized result carries
    `joint_domain`. Parameter fields cannot be combined with `average` bounds: the joint feasibility domain under
    covariate conditioning has not been implemented; covariate conditioning/averaging of parameterized bounds errors;
  * relaxation report (schema 1.3, card X3): `relaxation.label` equals `sharpness.label`, `summary` is the display text
    of the label, the label is `valid_not_guaranteed_sharp` exactly when `added_confounding` has a right-side entry
    (Corollary 2: only Condition 4 decides), something is relaxed (`added_confounding` or `enlarged_by` non-empty),
    `added_confounding` equals `model_used.latent_sets_added` when both are present, and `relaxation` needs
    bound-result `schema_version` ≥ 1.3.0;
  * the model hash and the observables match the companion `.cobound`, if one exists.

## 6. Acceptance status (card F2)

* `tools/validate.py` validates every file in `examples/` (9 `.cobound` and 1 `.bound.json`) and exits 0.
* `syntax-inventory.md`: 172 rows (65 distinct strings), all covered, none unchecked (`extract_syntax.py --check`).
* `examples/balke-pearl.bound.json` equals causaloptim 1.1.0's output as term sets, observables and observable
  constraints (`tools/check_balke_pearl.py`).
