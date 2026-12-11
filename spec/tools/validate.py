"""Validate every file in spec/examples/ against the causaloptim2 schemas.

Usage (in a venv with `jsonschema`):
    python spec/tools/validate.py                 # validate spec/examples/*, exit 0 iff all pass
    python spec/tools/validate.py FILE...         # validate the given files
    python spec/tools/validate.py --hash FILE     # print the model hash of a .cobound

Dispatch by file name: `*.cobound` -> cobound.schema.json;
`*.bound.json` -> bound-result.schema.json.

Besides JSON Schema (draft 2020-12, with format checking), the normative checks
that JSON Schema cannot express are applied (spec/README.md §5):

.cobound
  * unique variable names; labels length == levels;
  * edges and monotone edges between declared variables, no self-loops, acyclic;
    monotone edges are edges;
  * latent-set members declared; sides partition the variables;
  * observation regime (schema 1.1): every variable named in a selection
    condition, table, missing cell or experimental arm is declared and every
    level is in range; a table's missing cells use only its variables; an arm
    does not observe a variable it sets;
  * `query` parses as `query` and every constraint as `constraint`
    (spec/query-grammar.ebnf via tools/ebnf.py); every variable named in them
    is declared and every level is in range; parameters used are declared and
    parameters are not used in the query;
  * parameters: unique, no clash with variables, reduced rationals,
    lower <= default <= upper.
.bound.json
  * every rational is reduced;
  * every observable key equals the identifier form of its event/given, and
    `display` (if present) equals the display form;
  * every symbol used in lower/upper/observable_constraints is in `observables`;
  * if `model` is present (schema 1.4): it validates as a full .cobound against
    cobound.schema.json plus the .cobound normative checks above, the result's
    schema_version is >= 1.4.0, and provenance.model_hash equals the canonical
    hash of the embedded model (spec/README.md §4; presentation fields such as
    metadata/layout/extensions are ignored by that hash);
  * if spec/examples/<stem>.cobound exists: provenance.model_hash equals its
    canonical model hash, and observables use declared variables/levels.
"""

from __future__ import annotations

import hashlib
import json
import sys
from fractions import Fraction
from math import gcd
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ebnf  # noqa: E402
import naming  # noqa: E402

try:
    import jsonschema
    from jsonschema import Draft202012Validator
except ImportError:  # pragma: no cover
    sys.exit("validate.py needs the `jsonschema` package (use a venv: pip install jsonschema)")

SPEC = Path(__file__).resolve().parent.parent
EXAMPLES = SPEC / "examples"
SCHEMAS = {
    "cobound": SPEC / "cobound.schema.json",
    "bound": SPEC / "bound-result.schema.json",
}


def _schema_registry():
    """Offline registry for the cross-file `$ref` from the bound-result schema
    to the .cobound schema (`urn:causaloptim2:spec:cobound:1`, also the file
    name `cobound.schema.json`), so embedded `model` documents validate against
    the .cobound schema without fetching anything."""
    from referencing import Registry, Resource
    from referencing.jsonschema import DRAFT202012

    registry = Registry()
    for path in SCHEMAS.values():
        schema = json.loads(path.read_text(encoding="utf-8"))
        resource = Resource.from_contents(schema, default_specification=DRAFT202012)
        registry = registry.with_resource(path.name, resource)
        if isinstance(schema.get("$id"), str):
            registry = registry.with_resource(schema["$id"], resource)
    return registry


def load_validator(kind: str) -> Draft202012Validator:
    schema = json.loads(SCHEMAS[kind].read_text(encoding="utf-8"))
    Draft202012Validator.check_schema(schema)
    return Draft202012Validator(schema, format_checker=Draft202012Validator.FORMAT_CHECKER,
                                  registry=_schema_registry())


def kind_of(path: Path) -> str | None:
    if path.name.endswith(".cobound"):
        return "cobound"
    if path.name.endswith(".bound.json"):
        return "bound"
    return None


# --------------------------------------------------------------------------
# rationals
# --------------------------------------------------------------------------

def rational_ok(s: str) -> bool:
    if "/" not in s:
        return True
    a, b = s.split("/")
    return gcd(abs(int(a)), int(b)) == 1


def to_fraction(s: str) -> Fraction:
    return Fraction(s)


# --------------------------------------------------------------------------
# canonical model JSON and hash (spec/README.md §4)
# --------------------------------------------------------------------------

def _jcs(x) -> str:
    return json.dumps(x, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def _sorted_unique(items: list) -> list:
    out = {}
    for x in items:
        out.setdefault(_jcs(x), x)
    return [out[k] for k in sorted(out, key=lambda s: s.encode("utf-8"))]


def canonical_observation(obs: dict) -> dict:
    """spec/README.md §4: descriptions dropped (top level, tables, arms); `variables` and
    `observe` sorted; `tables`, `cells`, `missing_cells`, `arms` sorted by JCS and deduplicated.
    Joint and selection objects (schema 1.0) are unchanged by this."""
    obs = json.loads(json.dumps(obs))
    obs.pop("description", None)
    for key in ("tables", "arms"):
        for it in obs.get(key, []) if isinstance(obs.get(key), list) else []:
            if isinstance(it, dict):
                it.pop("description", None)
                for names in ("variables", "observe"):
                    if isinstance(it.get(names), list) and all(isinstance(n, str) for n in it[names]):
                        it[names] = sorted(set(it[names]), key=str.encode)
                if isinstance(it.get("missing_cells"), list):
                    it["missing_cells"] = _sorted_unique(it["missing_cells"])
    for key in ("tables", "cells", "arms"):
        if isinstance(obs.get(key), list):
            obs[key] = _sorted_unique(obs[key])
    return obs


def canonical_model(doc: dict) -> dict:
    variables = sorted(({"name": v["name"], "levels": v["levels"]} for v in doc["variables"]),
                       key=lambda v: v["name"].encode("ascii"))
    edges = sorted({(e["from"], e["to"]) for e in doc.get("edges", [])})
    latent = sorted({tuple(sorted(ls["members"], key=str.encode)) for ls in doc.get("latent_sets", [])})
    mono = sorted({(e["from"], e["to"]) for e in doc.get("monotone_edges", [])})
    obs = canonical_observation(doc.get("observation", {"regime": "joint"}))
    constraints = sorted({ebnf.canonicalize("constraint", c) for c in doc.get("constraints", [])})
    params = sorted(({"name": p["name"], "lower": p["lower"], "upper": p["upper"]}
                     for p in doc.get("parameters", [])), key=lambda p: p["name"].encode("ascii"))
    model = {
        "model_format": 1,
        "variables": variables,
        "edges": [list(e) for e in edges],
        "latent_sets": [list(s) for s in latent],
        "monotone_edges": [list(e) for e in mono],
        "observation": obs,
        "constraints": constraints,
        "query": ebnf.canonicalize("query", doc["query"]) if "query" in doc else None,
        "parameters": params,
    }
    if "sides" in doc:
        model["sides"] = {
            "left": sorted(doc["sides"]["left"], key=str.encode),
            "right": sorted(doc["sides"]["right"], key=str.encode),
        }
    return model


def canonical_bytes(model: dict) -> bytes:
    # RFC 8785 (JCS) coincides with this for the value types allowed here
    # (objects, arrays, strings, integers, null; no floats).
    return json.dumps(model, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


def model_hash(doc: dict) -> str:
    return "sha256:" + hashlib.sha256(canonical_bytes(canonical_model(doc))).hexdigest()


# --------------------------------------------------------------------------
# .cobound checks
# --------------------------------------------------------------------------

def _nodes(tree, rules):
    if isinstance(tree, ebnf.Node):
        if tree.rule in rules:
            yield tree
        for c in tree.children:
            yield from _nodes(c, rules)


def _k(n):
    return [c for c in n.children if isinstance(c, ebnf.Node)]


def string_refs(tree, src):
    """(variable, level-or-None) pairs and parameter names referenced."""
    txt = lambda n: src[n.start:n.end].strip()  # noqa: E731
    pairs, params = [], []
    for n in _nodes(tree, {"set_arg", "obs_event", "cf_event", "cf_term", "rt_term",
                           "forall_arg", "rt_constraint", "parameter", "effect_spec",
                           "nde", "nie", "cde"}):
        ks = _k(n)
        if n.rule in ("set_arg", "obs_event"):
            pairs.append((txt(ks[0]), int(txt(ks[1]))))
        elif n.rule == "cf_event":
            pairs.append((txt(_k(ks[0])[0]), int(txt(ks[1]))))
        elif n.rule in ("cf_term", "rt_term"):
            pairs.append((txt(ks[0]), None))
        elif n.rule == "forall_arg":
            pairs.append((txt(ks[0]), None))
            pairs.append((txt(ks[1]), None))
        elif n.rule == "rt_constraint":
            lhs, _, rhs = ks
            inner = _k(rhs)[0]
            if inner.rule == "rt_level":
                pairs.append((txt(_k(lhs)[0]), int(txt(inner))))
        elif n.rule == "parameter":
            params.append(txt(n))
        elif n.rule == "effect_spec":
            pairs += [(txt(ks[0]), None), (txt(ks[1]), None)]
        elif n.rule in ("nde", "nie"):
            pairs += [(txt(m), None) for m in ks[1:] if m.rule == "IDENT"]
    return pairs, params


def check_assignment(a: dict, levels: dict, where: str, within=None) -> list[str]:
    errs = []
    for var, lv in a.items():
        if var not in levels:
            errs.append(f"{where}: variable {var} undeclared")
        elif lv >= levels[var]:
            errs.append(f"{where}: {var} = {lv} out of range")
        elif within is not None and var not in within:
            errs.append(f"{where}: {var} is not a variable of the table")
    return errs


def check_observation(obs: dict, levels: dict) -> list[str]:
    """Normative checks of the observation regime (schema 1.1; engine diagnostics M060-M063)."""
    errs = []
    if "condition" in obs:
        errs += check_assignment(obs["condition"], levels, "observation condition")
    for i, c in enumerate(obs.get("cells", [])):
        errs += check_assignment(c, levels, f"observation cells[{i}]")
    for i, t in enumerate(obs.get("tables", [])):
        where = f"observation tables[{i}]"
        for v in t["variables"]:
            if v not in levels:
                errs.append(f"{where}: variable {v} undeclared")
        errs += check_assignment(t.get("condition", {}), levels, f"{where} condition")
        tvars = set(t["variables"]) | set(t.get("condition", {}))
        for j, c in enumerate(t.get("missing_cells", [])):
            errs += check_assignment(c, levels, f"{where} missing_cells[{j}]", within=tvars)
    for i, a in enumerate(obs.get("arms", [])):
        where = f"observation arms[{i}]"
        errs += check_assignment(a["do"], levels, f"{where} do")
        for v in a["observe"]:
            if v not in levels:
                errs.append(f"{where}: observed variable {v} undeclared")
            elif v in a["do"]:
                errs.append(f"{where}: {v} is both set and observed")
    return errs


def check_cobound(doc: dict) -> list[str]:
    errs = []
    names = [v["name"] for v in doc["variables"]]
    levels = {v["name"]: v["levels"] for v in doc["variables"]}
    if len(set(names)) != len(names):
        errs.append("duplicate variable names")
    for v in doc["variables"]:
        if "labels" in v and len(v["labels"]) != v["levels"]:
            errs.append(f"variable {v['name']}: {len(v['labels'])} labels for {v['levels']} levels")
    pa = {n: [] for n in names}
    for e in doc.get("edges", []):
        a, b = e["from"], e["to"]
        if a not in levels or b not in levels:
            errs.append(f"edge {a} -> {b}: undeclared variable")
            continue
        if a == b:
            errs.append(f"self-loop on {a}")
        pa[b].append(a)
    # acyclicity (Kahn)
    indeg = {n: len(set(pa[n])) for n in names}
    ch = {n: [] for n in names}
    for b, ps in pa.items():
        for a in set(ps):
            ch[a].append(b)
    queue = [n for n in names if indeg[n] == 0]
    seen = 0
    while queue:
        u = queue.pop()
        seen += 1
        for w in ch[u]:
            indeg[w] -= 1
            if indeg[w] == 0:
                queue.append(w)
    if seen != len(names):
        errs.append("the directed graph has a cycle")
    edge_set = {(e["from"], e["to"]) for e in doc.get("edges", [])}
    for e in doc.get("monotone_edges", []):
        if (e["from"], e["to"]) not in edge_set:
            errs.append(f"monotone edge {e['from']} -> {e['to']} is not an edge")
    for ls in doc.get("latent_sets", []):
        for m in ls["members"]:
            if m not in levels:
                errs.append(f"latent set member {m} undeclared")
    if "sides" in doc:
        left, right = set(doc["sides"]["left"]), set(doc["sides"]["right"])
        if left & right or (left | right) != set(names):
            errs.append("sides.left and sides.right must partition the variables")
    obs = doc.get("observation", {"regime": "joint"})
    errs.extend(check_observation(obs, levels))
    pnames = [p["name"] for p in doc.get("parameters", [])]
    if len(set(pnames)) != len(pnames):
        errs.append("duplicate parameter names")
    for p in doc.get("parameters", []):
        if p["name"] in levels:
            errs.append(f"parameter {p['name']} clashes with a variable")
        vals = [p["lower"], p.get("default", p["lower"]), p["upper"]]
        if not all(rational_ok(x) for x in vals):
            errs.append(f"parameter {p['name']}: rational not reduced")
        elif not (to_fraction(vals[0]) <= to_fraction(vals[1]) <= to_fraction(vals[2])):
            errs.append(f"parameter {p['name']}: need lower <= default <= upper")
    strings = ([("query", doc["query"])] if "query" in doc else []) + \
        [("constraint", c) for c in doc.get("constraints", [])]
    for start, s in strings:
        tree = ebnf.parse(start, s)
        if tree is None:
            errs.append(f"{start} does not parse: {s!r}")
            continue
        pairs, params = string_refs(tree, s)
        for var, lv in pairs:
            if var not in levels:
                errs.append(f"{start} {s!r}: unknown variable {var}")
            elif lv is not None and lv >= levels[var]:
                errs.append(f"{start} {s!r}: level {lv} out of range for {var}")
        for prm in params:
            if start == "query":
                errs.append(f"query uses parameter {prm} (only allowed in constraints)")
            elif prm not in pnames:
                errs.append(f"constraint {s!r}: undeclared parameter {prm}")
    return errs


# --------------------------------------------------------------------------
# bound-result checks
# --------------------------------------------------------------------------

LABEL_TEXT = {"sharp": "sharp (Prop. 4)", "valid_not_guaranteed_sharp": "valid; sharpness not guaranteed (Corollary 2)"}


def check_relaxation(doc: dict, minor: int) -> list[str]:
    """Normative checks of the schema 1.3 relaxation report (card X3; JCGS Corollary 2)."""
    r = doc.get("relaxation")
    if r is None:
        return []
    errs = []
    if minor < 3:
        errs.append("relaxation needs bound-result schema 1.3")
    if r["label"] != doc["sharpness"]["label"]:
        errs.append("relaxation.label differs from sharpness.label")
    if r["summary"] != LABEL_TEXT[r["label"]]:
        errs.append(f"relaxation.summary should be {LABEL_TEXT[r['label']]!r}")
    if not r["added_confounding"] and not r.get("enlarged_by"):
        errs.append("relaxation is present but relaxes nothing")
    r_added = any(a["side"] == "right" for a in r["added_confounding"])
    if (r["label"] == "valid_not_guaranteed_sharp") != r_added:
        errs.append("relaxation.label must be valid_not_guaranteed_sharp exactly when right-side confounding is added")
    for i, d in enumerate(r["dropped_assumptions"]):
        if d["kind"] == "no_common_cause" and (len(d["variables"]) != 2 or d.get("latent_sets")):
            errs.append(f"relaxation.dropped_assumptions[{i}]: no_common_cause needs exactly two variables and no latent_sets")
        if d["kind"] == "independent_latents" and len(d.get("latent_sets", [])) < 2:
            errs.append(f"relaxation.dropped_assumptions[{i}]: independent_latents needs at least two latent_sets")
    mu = doc.get("model_used", {})
    if "latent_sets_added" in mu:
        key = lambda a: (a["side"], a["members"])
        if sorted(map(key, mu["latent_sets_added"])) != sorted(map(key, r["added_confounding"])):
            errs.append("relaxation.added_confounding differs from model_used.latent_sets_added")
    return errs


def _check_embedded_model(model) -> list[str]:
    """Validate an embedded `model` (schema 1.4) as a full .cobound: schema
    (cobound.schema.json, resolved offline) plus the .cobound normative checks.
    Returns [] when the model is not a well-formed document, because the schema
    error already identifies the problem."""
    if not isinstance(model, dict):
        return ["model: should be an object (.cobound document)"]
    cobound_validator = load_validator("cobound")
    schema_errs = [f"model: {'/'.join(map(str, e.absolute_path)) or '<root>'}: {e.message}"
                   for e in sorted(cobound_validator.iter_errors(model), key=lambda e: list(e.absolute_path))]
    if schema_errs:
        return schema_errs
    return [f"model: {e}" for e in check_cobound(model)]


def check_bound(doc: dict, path: Path) -> list[str]:
    errs = []
    obs = doc["observables"]
    minor = int(doc["schema_version"].split(".")[1])
    for sym, o in obs.items():
        do = o.get("do", {})
        if do and minor < 1:
            errs.append(f"observable {sym}: `do` needs bound-result schema 1.1")
        try:
            want = naming.identifier(o["event"], o["given"], do)
        except ValueError as e:
            errs.append(f"observable {sym}: {e}")
            continue
        if sym != want:
            errs.append(f"observable key {sym} should be {want}")
        if "display" in o and o["display"] != naming.display(o["event"], o["given"], do):
            errs.append(f"observable {sym}: display {o['display']} should be {naming.display(o['event'], o['given'], do)}")

    covariate_levels: dict[str, int] = {}

    def leaves(node, where, leaf_kind, context, out):
        """Affine leaves of a bound (recursing into 'average', schema 1.1) and their checks."""
        if node.get("kind") == "average":
            cov = node["covariate"]
            if cov in context:
                errs.append(f"{where}: nested average over {cov} inside a stratum of {cov}")
            levels = [s["level"] for s in node["strata"]]
            if len(set(levels)) != len(levels):
                errs.append(f"{where}: average over {cov} lists a level twice")
            covariate_levels[cov] = max(covariate_levels.get(cov, 0), max(levels) + 1)
            for s in node["strata"]:
                here = f"{where}[{cov}={s['level']}]"
                w = obs.get(s["weight"])
                if w is None:
                    errs.append(f"{here}: weight {s['weight']} not in observables")
                elif w["event"] != {cov: s["level"]} or w["given"] != context:
                    errs.append(f"{here}: weight {s['weight']} is not p({cov} = {s['level']} | enclosing strata)")
                leaves(s["bound"], here, leaf_kind, {**context, cov: s["level"]}, out)
            return
        if node.get("kind") != leaf_kind:
            errs.append(f"{where}: kind {node.get('kind')} should be {leaf_kind}")
        for i, t in enumerate(node.get("terms", [])):
            for sym in t["coefficients"]:
                o = obs.get(sym)
                if o is not None and any(o["given"].get(v) != l for v, l in context.items()):
                    errs.append(f"{where}[{i}]: observable {sym} is not conditioned on {context}")
            out.append((f"{where}[{i}]", t))

    def forms():
        for side, leaf_kind in (("lower", "max"), ("upper", "min")):
            out = []
            leaves(doc[side], side, leaf_kind, {}, out)
            yield from out
        for i, c in enumerate(doc.get("observable_constraints", [])):
            yield f"observable_constraints[{i}]", c
        for i, c in enumerate(doc.get("joint_domain", [])):
            yield f"joint_domain[{i}]", c

    # forms() recurses into 'average' and has side effects (it populates
    # covariate_levels and appends nested-average errors), so materialize it
    # exactly once and reuse the list for every check below; iterating it
    # again would duplicate those errors.
    all_forms = list(forms())
    params = doc.get("parameters", {})
    has_parameter_fields = bool(params) or "joint_domain" in doc or any(f.get("parameter_coefficients") for _, f in all_forms)
    if covariate_levels and has_parameter_fields:
        errs.append("parameter fields are not supported together with covariate-averaged bounds (average)")
    if minor < 2 and has_parameter_fields:
        errs.append("parameter fields need bound-result schema 1.2")
    if params and "joint_domain" not in doc:
        errs.append("parameterized result needs joint_domain")
    for name, bounds in params.items():
        for side in ("lower", "upper"):
            if not rational_ok(bounds[side]):
                errs.append(f"parameter {name}: {side} not reduced")
        if rational_ok(bounds["lower"]) and rational_ok(bounds["upper"]) and Fraction(bounds["lower"]) > Fraction(bounds["upper"]):
            errs.append(f"parameter {name}: lower exceeds upper")
    for where, f in all_forms:
        if not rational_ok(f["constant"]):
            errs.append(f"{where}: constant {f['constant']} not reduced")
        for sym, c in f["coefficients"].items():
            if sym not in obs:
                errs.append(f"{where}: symbol {sym} not in observables")
            if not rational_ok(c):
                errs.append(f"{where}: coefficient {c} not reduced")
        # Parameter coefficients occur on affine terms (including terms
        # nested recursively inside 'average' strata, via all_forms) and
        # on joint_domain entries; validate both paths here.
        for name, c in f.get("parameter_coefficients", {}).items():
            if name not in params:
                errs.append(f"{where}: undefined parameter {name}")
            if not rational_ok(c):
                errs.append(f"{where}: parameter coefficient {c} not reduced")
            if "joint_domain" not in doc:
                errs.append(f"{where}: parameter coefficient requires joint_domain")
    if covariate_levels:
        major_v, minor_v = (int(x) for x in doc["schema_version"].split(".")[:2])
        if (major_v, minor_v) < (1, 1):
            errs.append(f"schema_version {doc['schema_version']}: bound kind 'average' needs 1.1 or later")
    errs.extend(check_relaxation(doc, minor))
    if "model" in doc:
        major_v, minor_v = (int(x) for x in doc["schema_version"].split(".")[:2])
        if (major_v, minor_v) < (1, 4):
            errs.append("model needs bound-result schema 1.4")
        errs.extend(_check_embedded_model(doc["model"]))
        model = doc["model"]
        h = None
        if isinstance(model, dict):
            try:
                h = model_hash(model)
            except (KeyError, TypeError):
                pass
        if h is not None and doc["provenance"]["model_hash"] != h:
            errs.append(f"provenance.model_hash {doc['provenance']['model_hash']} != hash of embedded model ({h})")
        if h is not None and isinstance(model, dict) and isinstance(model.get("variables"), list):
            # the embedded model, like the companion file below, bounds the
            # declared variables/levels the observables may use
            levels = {**covariate_levels, **{v["name"]: v["levels"] for v in model["variables"] if isinstance(v, dict) and "name" in v and "levels" in v}}
            for sym, o in obs.items():
                for var, lv in list(o["event"].items()) + list(o["given"].items()) + list(o.get("do", {}).items()):
                    if var not in levels or lv >= levels[var]:
                        errs.append(f"observable {sym}: {var} = {lv} not in the embedded model")
    companion = path.with_name(path.name[: -len(".bound.json")] + ".cobound")
    if companion.exists():
        model = json.loads(companion.read_text(encoding="utf-8"))
        h = model_hash(model)
        if doc["provenance"]["model_hash"] != h:
            errs.append(f"provenance.model_hash {doc['provenance']['model_hash']} != hash of {companion.name} ({h})")
        # an averaged result is over the base model plus its covariate(s)
        levels = {**covariate_levels, **{v["name"]: v["levels"] for v in model["variables"]}}
        for sym, o in obs.items():
            for var, lv in list(o["event"].items()) + list(o["given"].items()) + list(o.get("do", {}).items()):
                if var not in levels or lv >= levels[var]:
                    errs.append(f"observable {sym}: {var} = {lv} not in the model")
    return errs


# --------------------------------------------------------------------------

def validate_file(path: Path, validators: dict) -> list[str]:
    kind = kind_of(path)
    if kind is None:
        return [f"unknown file type (expected *.cobound or *.bound.json)"]
    try:
        doc = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        return [f"invalid JSON: {e}"]
    errs = [f"schema: {'/'.join(map(str, e.absolute_path)) or '<root>'}: {e.message}"
            for e in sorted(validators[kind].iter_errors(doc), key=lambda e: list(e.absolute_path))]
    if errs:
        return errs
    return check_cobound(doc) if kind == "cobound" else check_bound(doc, path)


def main(argv: list[str]) -> int:
    if argv[:1] == ["--hash"]:
        doc = json.loads(Path(argv[1]).read_text(encoding="utf-8"))
        print(model_hash(doc))
        return 0
    validators = {k: load_validator(k) for k in SCHEMAS}
    files = [Path(a) for a in argv] if argv else sorted(p for p in EXAMPLES.iterdir() if p.is_file())
    n_bad = 0
    for f in files:
        errs = validate_file(f, validators)
        status = "ok" if not errs else "FAIL"
        print(f"{status:4}  {f.relative_to(SPEC.parent) if f.is_absolute() and f.is_relative_to(SPEC.parent) else f}")
        for e in errs:
            print(f"      {e}")
        n_bad += bool(errs)
    from importlib.metadata import version as _v
    print(f"{len(files) - n_bad}/{len(files)} files valid (jsonschema {_v('jsonschema')})")
    return 1 if n_bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
