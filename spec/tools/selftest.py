"""Self-tests for the spec tools. Run in the spec venv (needs `jsonschema`):

    python spec/tools/selftest.py

1. naming.py round trips; complete.py brute-force identities;
2. grammar spot checks (additions: coefficients, shorthands, A3 constraints;
   rejections);
3. canonical printing is idempotent on every inventory string;
4. validate.py rejects mutated examples (each mutation must be caught);
5. syntax-inventory.md is up to date (`extract_syntax.py --check`).
"""

from __future__ import annotations

import copy
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import complete  # noqa: E402
import ebnf  # noqa: E402
import naming  # noqa: E402
import validate  # noqa: E402
from extract_syntax import normalize_typeset  # noqa: E402
SPEC = HERE.parent
failures = []


def check(cond, what):
    if not cond:
        failures.append(what)
        print("FAIL", what)


# 1 ------------------------------------------------------------------------
check(naming._selftest() == 0, "naming self-test")
check(complete.main() == 0, "path-completion self-test")

# 2 ------------------------------------------------------------------------
ACCEPT = [
    ("query", "0.5*p{Y(X = 1) = 1} - 1/2 p{Y(X = 0) = 1}"),
    ("query", "2p{Y(X=1)=1} + .25*p{Y = 1} - 1"),
    ("query", "-p{Y(X = 1) = 1}"),
    ("query", "1/2*(p{Y(X = 1) = 1} - p{Y(X = 0) = 1})"),
    ("query", "ATE(X -> Y)"),
    ("query", "ATE(X -> Y; treat = 2, control = 0, level = 1)"),
    ("query", "CDE(X -> Y | M = 0)"),
    ("query", "CDE(X -> Y | M1 = 0, M2 = 1; treat = 1)"),
    ("query", "NDE(X -> Y via M)"),
    ("query", "NDE(X -> Y via M1, M2; ref = 1)"),
    ("query", "NIE(X -> Y via M)"),
    ("query", "PNS(X -> Y; level = 1, level0 = 0)"),
    ("query", "ATE(X -> Y) - 2*NDE(X -> Y via M)"),
    ("query", "p{Y(X = 10) = 12}"),
    ("constraint", "X(Z = 1) >= X(Z = 0)"),
    ("constraint", "X(Z = 1) == 1"),
    ("constraint", "X(Z = 1) > X(Z = 0)"),
    ("constraint", "Y(X = 1, M = M) >= Y(X = 0, M = M)"),
    ("constraint", "Y(M(X = 1), X = 1) >= Y(M(X = 0), X = 0)"),
    ("constraint", "X(Z = 1) ≥ X(Z = 0)"),
    ("constraint", "p{X(Z = 1) = 0; X(Z = 0) = 1} <= delta"),
    ("constraint", "p{X(Z = 1) = 1; X(Z = 0) = 0} >= 2*delta + 1/10"),
    ("constraint", "p{X(Z = 0) = 1} == delta"),
    ("constraint", "p{X(Z = 0) = 1} + delta <= 1/2"),
]
REJECT = [
    ("query", "p{Y(X = 1) = 1} p{Y(X = 0) = 1}"),  # missing operator
    ("query", "p{Y(X = -1) = 1}"),
    ("query", "p{Y(X_1 = 1) = 1}"),                 # '_' not allowed in names
    ("query", "p{Y(X = 1) = 1.5}"),
    ("query", "ATE(X, Y)"),
    ("query", "NDE(X -> Y)"),                       # needs `via`
    ("query", "ATE(X -> Y; strength = 2)"),          # unknown option
    ("query", "delta * p{Y(X = 1) = 1}"),            # parameter * term is not linear
    ("query", "p{Y(X = 1) = 1} * p{Y(X = 0) = 1}"),
    ("constraint", "X(Z = 1) != X(Z = 0)"),
    ("constraint", "X(Z = 1) >="),
    ("constraint", "delta * p{X(Z = 0) = 1} <= 1"),
    ("constraint", "delta * epsilon <= 1"),
]
for start, s in ACCEPT:
    check(ebnf.parse(start, s) is not None, f"grammar should accept [{start}] {s!r}")
for start, s in REJECT:
    check(ebnf.parse(start, s) is None, f"grammar should reject [{start}] {s!r}")
check(ebnf.canonicalize("query", "0.50*p{Y(X=1)=1}-1/2 p{Y(X=0)=1}+2/4")
      == "1/2*p{Y(X = 1) = 1} - 1/2*p{Y(X = 0) = 1} + 1/2", "canonical coefficients")

# 3 ------------------------------------------------------------------------
annot = json.loads((HERE / "inventory-annotations.json").read_text(encoding="utf-8"))
n_idem = 0
for text, exp in annot["strings"].items():
    kind = exp["expect"]
    if kind == "schematic":
        s = exp["instance"]
    elif kind == "typeset":
        s = exp.get("ascii") or normalize_typeset(text)
    else:
        s = text
    want = exp.get("as", kind)
    if want == "reject":
        continue
    once = ebnf.canonicalize(want, s)
    check(ebnf.canonicalize(want, once) == once, f"print∘parse idempotent on {s!r}")
    n_idem += 1
print(f"canonical printing idempotent on {n_idem} inventory strings")

# 4 ------------------------------------------------------------------------
validators = {k: validate.load_validator(k) for k in validate.SCHEMAS}


def must_fail(path: Path, mutate, what):
    import shutil
    import tempfile
    doc = json.loads(path.read_text(encoding="utf-8"))
    mutate(doc)
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td) / path.name
        tmp.write_text(json.dumps(doc), encoding="utf-8")
        if path.name.endswith(".bound.json"):  # keep the companion .cobound next to it
            comp = path.with_name(path.name[: -len(".bound.json")] + ".cobound")
            shutil.copy(comp, Path(td) / comp.name)
        errs = validate.validate_file(tmp, validators)
    check(bool(errs), f"validator should reject: {what}")


def must_pass(path: Path, mutate, what):
    """Like must_fail, but the validator must accept the mutated document:
    used to show old results survive and that presentation-only changes to an
    embedded model keep its canonical hash (spec/README.md §4)."""
    import shutil
    import tempfile
    doc = json.loads(path.read_text(encoding="utf-8"))
    mutate(doc)
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td) / path.name
        tmp.write_text(json.dumps(doc), encoding="utf-8")
        if path.name.endswith(".bound.json"):  # keep the companion .cobound next to it
            comp = path.with_name(path.name[: -len(".bound.json")] + ".cobound")
            shutil.copy(comp, Path(td) / comp.name)
        errs = validate.validate_file(tmp, validators)
    check(not errs, f"validator should accept: {what}" + (f" (got {errs})" if errs else ""))


ex = SPEC / "examples"
bp, bpr = ex / "balke-pearl.cobound", ex / "balke-pearl.bound.json"
must_fail(bp, lambda d: d["variables"].append({"name": "X", "levels": 2}), "duplicate variable")
must_fail(bp, lambda d: d["variables"][0].update(levels=1), "levels < 2")
must_fail(bp, lambda d: d["variables"][1].update(labels=["a"]), "label count")
must_fail(bp, lambda d: d["edges"].append({"from": "Y", "to": "Z"}), "cycle")
must_fail(bp, lambda d: d["edges"].append({"from": "X", "to": "W"}), "undeclared edge endpoint")
must_fail(bp, lambda d: d["latent_sets"].append({"members": ["X"]}), "latent set of size 1")
must_fail(bp, lambda d: d.update(sides={"left": ["Z"], "right": ["X"]}), "sides not a partition")
must_fail(bp, lambda d: d.update(query="p{Y(W = 1) = 1}"), "unknown variable in query")
must_fail(bp, lambda d: d.update(query="p{Y(X = 2) = 1}"), "level out of range in query")
must_fail(bp, lambda d: d.update(query="p{Y(X = 1) = 1"), "query does not parse")
must_fail(bp, lambda d: d.update(constraints=["X(Z = 1) >= X(Z = 0) + 1"]), "constraint does not parse")
must_fail(bp, lambda d: d.update(observation={"regime": "joint", "condition": {"Z": 1}}), "joint regime with extra field")
must_fail(bp, lambda d: d.update(observation={"regime": "selection"}), "selection without condition")
must_fail(bp, lambda d: d.update(monotone_edges=[{"from": "Z", "to": "Y"}]), "monotone edge not an edge")
must_fail(bp, lambda d: d.update(unknown_field=1), "unknown top-level field")
must_fail(bp, lambda d: d.update(schema_version="2.0.0"), "major version 2")
must_fail(bp, lambda d: d.update(parameters=[{"name": "d", "lower": "1/2", "upper": "1/4"}]), "parameter lower > upper")
must_fail(bp, lambda d: d.update(parameters=[{"name": "d", "lower": "2/4", "upper": "1"}]), "unreduced rational")
must_fail(bp, lambda d: d.update(constraints=["p{X(Z = 1) = 0; X(Z = 0) = 1} <= eps"]), "undeclared parameter")
must_fail(bp, lambda d: d["variables"].append({"name": "p", "levels": 2}), "reserved variable name")
# observation regimes (schema 1.1, card X1)
v11 = {"schema_version": "1.1.0"}
must_fail(bp, lambda d: d.update(observation={"regime": "marginal", "tables": [{"variables": ["X", "Z"]}]}), "1.1 regime in a 1.0 file")
must_fail(bp, lambda d: d.update(observation={"regime": "joint", "arms": [{"do": {"X": 1}, "observe": ["Y"]}]}), "arms in a 1.0 file")
must_fail(bp, lambda d: d.update(v11, observation={"regime": "marginal"}), "marginal without tables")
must_fail(bp, lambda d: d.update(v11, observation={"regime": "marginal", "tables": []}), "marginal with no table")
must_fail(bp, lambda d: d.update(v11, observation={"regime": "marginal", "tables": [{"variables": ["X", "W"]}]}), "table with an undeclared variable")
must_fail(bp, lambda d: d.update(v11, observation={"regime": "marginal", "tables": [{"variables": ["X", "Z"], "missing_cells": [{"Y": 1}]}]}), "missing cell outside its table")
must_fail(bp, lambda d: d.update(v11, observation={"regime": "missing_cells", "cells": [{"X": 2}]}), "missing cell level out of range")
must_fail(bp, lambda d: d.update(v11, observation={"regime": "missing_cells", "cells": []}), "empty missing-cell list")
must_fail(bp, lambda d: d.update(v11, observation={"regime": "experimental"}), "experimental without arms")
must_fail(bp, lambda d: d.update(v11, observation={"regime": "experimental", "arms": [{"do": {"X": 1}, "observe": ["X"]}]}), "arm observes what it sets")
must_fail(bp, lambda d: d.update(v11, observation={"regime": "joint", "arms": [{"do": {"X": 1}, "observe": ["Y"], "extra": 1}]}), "arm with an unknown field")
must_fail(bp, lambda d: d.update(v11, observation={"regime": "selection", "condition": {"Y": 1}, "cells": [{"X": 1}]}), "selection with a missing_cells field")
must_fail(bpr, lambda d: d["lower"]["terms"][0]["coefficients"].update(p_X_0_Y_0__Z_0="2/4"), "unreduced coefficient")
must_fail(bpr, lambda d: d["lower"]["terms"][0]["coefficients"].update(p_X_0_Y_0__Z_0="0"), "zero coefficient")
must_fail(bpr, lambda d: d["lower"]["terms"][0]["coefficients"].update(p_W_0="1"), "symbol not in observables")
must_fail(bpr, lambda d: d["observables"].update(p_Y_0_X_0__Z_0={"event": {"X": 0, "Y": 0}, "given": {"Z": 0}}), "non-canonical symbol")
must_fail(bpr, lambda d: d["observables"]["p_X_0_Y_0__Z_0"].update(display="p[Y=0,X=0|Z=0]"), "wrong display form")
must_fail(bpr, lambda d: d["observables"].update(p_Y_1__do_X_1={"event": {"Y": 1}, "given": {}, "do": {"X": 1}}), "do observable in a 1.0 result")
must_fail(bpr, lambda d: d.update(schema_version="1.1.0") or d["observables"].update(p_Y_1__do_Z_1={"event": {"Y": 1}, "given": {}, "do": {"X": 1}}), "do observable with a wrong symbol")
must_fail(bpr, lambda d: d["upper"].update(kind="max"), "upper bound of kind max")
must_fail(bpr, lambda d: d["lower"].update(kind="support_function"), "unknown bound kind")
must_fail(bpr, lambda d: d["provenance"].update(model_hash="sha256:" + "0" * 64), "model hash mismatch")
must_fail(bpr, lambda d: d["sharpness"].update(label="probably"), "unknown sharpness label")
must_fail(bpr, lambda d: d["observable_constraints"][0].update(relation="<="), "observable constraint relation <=")
# relaxation report (schema 1.3, card X3): Bellot's pair chain, valid_not_guaranteed_sharp
relax = SPEC.parent / "corpus" / "relaxation" / "bellot_pair_chain_pns.bound.json"
check(not validate.validate_file(relax, validators), "relaxation fixture validates")
check(not validate.validate_file(relax.with_name("bellot_mediated_chain.bound.json"), validators), "enlarged relaxation fixture validates")
must_fail(relax, lambda d: d.update(schema_version="1.2.0"), "relaxation in a 1.2 result")
must_fail(relax, lambda d: d["relaxation"].update(label="sharp"), "relaxation label differs from sharpness")
must_fail(relax, lambda d: d["relaxation"].update(summary="sharp (Prop. 4)"), "relaxation summary of the other label")
must_fail(relax, lambda d: (d["relaxation"].update(label="sharp", summary="sharp (Prop. 4)"), d["sharpness"].update(label="sharp")), "sharp label with right-side confounding added")
must_fail(relax, lambda d: d["relaxation"].update(added_confounding=[]), "relaxation that relaxes nothing")
must_fail(relax, lambda d: d["relaxation"]["dropped_assumptions"][0]["variables"].append("W"), "no_common_cause with three variables")
must_fail(relax, lambda d: d["relaxation"]["dropped_assumptions"][1].update(latent_sets=[["W", "X"]]), "independent_latents with one latent set")
must_fail(relax, lambda d: d["relaxation"].update(side_origin="drawn"), "unknown side origin")
must_fail(relax, lambda d: d["model_used"]["latent_sets_added"].clear(), "added confounding differs from model_used")
# embedded model (schema 1.4): old results without `model` still validate
check(not validate.validate_file(bpr, validators), "old bound result without embedded model validates")


def fresh_bp():
    return json.loads(bp.read_text(encoding="utf-8"))


def with_model(d):
    d.update(schema_version="1.4.0", model=fresh_bp())


def with_model_presentation_only(d):
    m = fresh_bp()
    m["metadata"]["title"] = "presentation only"
    m["layout"]["nodes"]["Z"] = {"x": 999, "y": 999}
    m["extensions"] = {"x-demo": [1, 2, 3]}
    d.update(schema_version="1.4.0", model=m)


def with_model_reordered(d):
    m = fresh_bp()
    m["edges"] = list(reversed(m["edges"]))
    d.update(schema_version="1.4.0", model=m)


def with_model_old_version(d):
    d["model"] = fresh_bp()


def with_model_13(d):
    d.update(schema_version="1.3.0", model=fresh_bp())


def tampered_model(d):
    m = fresh_bp()
    m["edges"].append({"from": "Z", "to": "Y"})
    d.update(schema_version="1.4.0", model=m)


def invalid_model_normative(d):
    m = fresh_bp()
    m["variables"].append({"name": "X", "levels": 2})
    d.update(schema_version="1.4.0", model=m)
    d["provenance"]["model_hash"] = validate.model_hash(m)


def invalid_model_schema(d):
    m = fresh_bp()
    m["unknown_field"] = 1
    d.update(schema_version="1.4.0", model=m)


must_pass(bpr, with_model, "embedded model with the correct hash")
must_pass(bpr, with_model_presentation_only, "embedded model presentation is ignored by the hash")
must_pass(bpr, with_model_reordered, "embedded model declaration order is ignored by the hash")
must_fail(bpr, with_model_old_version, "embedded model in a 1.0 result")
must_fail(bpr, with_model_13, "embedded model in a 1.3 result")
must_fail(bpr, tampered_model, "tampered embedded model changes its hash")
must_fail(bpr, invalid_model_normative, "embedded model with duplicate variable")
must_fail(bpr, invalid_model_schema, "embedded model with an unknown field")
_doc = json.loads(bpr.read_text(encoding="utf-8"))
_doc["model"] = fresh_bp()
_issues = validate.check_bound(_doc, ex / "no-companion.bound.json")
check(any("model needs bound-result schema 1.4" in issue for issue in _issues), "check_bound rejects model below 1.4")
# A valid average cannot be combined with sensitivity fields until joint-domain
# conditioning and evaluation are implemented. Keep Python and Rust in sync.
average = json.loads((ex / "balke-pearl-covariate-average.bound.json").read_text(encoding="utf-8"))
average.update(schema_version="1.2.0", parameters={"delta": {"lower": "0", "upper": "1"}}, joint_domain=[])
issues = validate.check_bound(average, ex / "no-companion.bound.json")
check(any("not supported together" in issue for issue in issues), "reject parameterized averages")
print("validator mutation tests done")

# 5 ------------------------------------------------------------------------
r = subprocess.run([sys.executable, str(HERE / "extract_syntax.py"), "--check"], capture_output=True, text=True)
print(r.stdout.strip())
check(r.returncode == 0, "syntax-inventory.md up to date and fully covered")

print("ALL SELF-TESTS PASSED" if not failures else f"{len(failures)} FAILURE(S)")
sys.exit(1 if failures else 0)
