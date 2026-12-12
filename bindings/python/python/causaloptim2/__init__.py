"""causaloptim2: exact causal bounds via a Rust engine (Python API).

The Python package mirrors the R package `causaloptim2` (decision D3, spec/api.md):
same object model, same function names, same engine. All computation happens in the
Rust core (`causaloptim2._core`, a PyO3 module); this package is the API layer
(graph strings, data ingestion, evaluation/bootstrap in numpy/pandas).

Values are immutable: builder methods return a new `Model`. Exact numbers:
`exact=False` (the default) returns floats, `exact=True` returns
`fractions.Fraction`. Rationals are accepted as input as `Fraction`, `int`,
`float` or strings like `"1/3"` (spec/api.md §0).

Every failure raises `EngineError` carrying the engine diagnostics
(`.diagnostics`, a list of dicts with `code`, `severity`, `message`, ...).
"""

from __future__ import annotations

import json
import numbers
import re
import subprocess
import sys
import warnings
from fractions import Fraction
from typing import Any

from . import _core

__version__ = "0.1.0"

__all__ = [
    "EngineError",
    "Model",
    "Bounds",
    "Problem",
    "Evaluation",
    "Certificates",
    "BootstrapResult",
    "GridPointResult",
    "model",
    "from_networkx",
    "from_causaloptim",
    "parse_query",
    "parse_constraint",
    "canonical_query",
    "shorthands",
    "solve",
    "solve_many",
    "solve_at",
    "solve_cobound",
    "same_bounds",
    "evaluate",
    "observable_probs",
    "check_observable_constraints",
    "as_function",
    "evaluate_with_parameters",
    "evaluate_parameter_grid",
    "bootstrap",
    "compile_model",
    "check_model",
    "sides",
    "model_used",
    "model_size",
    "expand_query",
    "check_query",
    "intervention_paths",
    "certificates",
    "certify_at",
    "verify_certificate",
    "export",
    "latex",
    "export_lp",
    "sample_distribution",
    "sample_distribution_rational",
    "simulate_bounds",
    "random_model",
    "condition_bounds",
    "average_bounds",
    "average_bounds_predicted",
    "average_bounds_discrete",
    "stratified_predictions",
    "bootstrap_averaged",
    "AveragedBounds",
    "CovariateBounds",
    "DiscreteAverage",
    "covariate_bounds",
    "audit_covariate",
    "read_cobound",
    "write_cobound",
    "read_bounds",
    "write_bounds",
    "to_json",
    "from_json",
    "model_hash",
    "parameter_names_1x",
    "variables",
    "edges",
    "latent_sets",
    "monotone_edges",
    "constraints",
]


# --------------------------------------------------------------------- errors


class EngineError(Exception):
    """An engine failure, carrying the engine diagnostics (spec/api.md §0)."""

    def __init__(self, diagnostics):
        if isinstance(diagnostics, dict):
            diagnostics = [diagnostics]
        self.diagnostics = list(diagnostics or [])
        super().__init__(self._format())

    def _format(self):
        if not self.diagnostics:
            return "causaloptim2: unknown error"
        lines = []
        for d in self.diagnostics:
            line = f"{d.get('severity', 'error')}[{d.get('code', '?')}]"
            if d.get("path"):
                line += f" {d['path']}"
            line += f": {d.get('message', '')}"
            if d.get("fix"):
                line += f"\n  fix: {d['fix']}"
            lines.append(line)
        return "\n".join(lines)

    @property
    def code(self):
        return self.diagnostics[0].get("code") if self.diagnostics else None


def _diag(code, message, severity="error"):
    return {"code": code, "severity": severity, "message": message,
            "span": None, "path": None, "fix": None}


# ------------------------------------------------------------------ engine calls


def _warn_diags(diags):
    for d in diags or []:
        if d.get("severity") != "error":
            warnings.warn(f"{d.get('severity')}[{d.get('code', '?')}]: {d.get('message', '')}",
                          UserWarning, stacklevel=3)


def _call(op, **fields):
    req = {"op": op}
    req.update({k: v for k, v in fields.items() if v is not None})
    raw = _core.co_api(json.dumps(req))
    out = json.loads(raw)
    if not out.get("ok"):
        raise EngineError(out.get("diagnostics") or [])
    _warn_diags(out.get("diagnostics"))
    return out.get("result")


def _call_raw(op, **fields):
    req = {"op": op}
    req.update({k: v for k, v in fields.items() if v is not None})
    out = json.loads(_core.co_api(json.dumps(req)))
    return out


def _call_timeout(op, timeout, **fields):
    """Run one engine call in a subprocess so a finite timeout can kill it.

    Mirrors the R package, which isolates finite-timeout solves in a worker (R's
    time limits do not interrupt a native call). The worker is this package's
    `_worker` module: one JSON request on stdin, one envelope on stdout.
    """
    req = {"op": op}
    req.update({k: v for k, v in fields.items() if v is not None})
    try:
        proc = subprocess.run(
            [sys.executable, "-m", "causaloptim2._worker"],
            input=json.dumps(req), capture_output=True, text=True, timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        raise EngineError([_diag("X103",
                                 f"solve exceeded its {timeout:g}-second timeout")]) from None
    if proc.returncode != 0:
        raise EngineError([_diag("X001", f"engine worker failed: {proc.stderr.strip()}")])
    out = json.loads(proc.stdout)
    if not out.get("ok"):
        raise EngineError(out.get("diagnostics") or [])
    _warn_diags(out.get("diagnostics"))
    return out.get("result")


# ------------------------------------------------------------------ rationals


def _rat(x):
    """One value -> canonical rational string (R `.co_rat`).

    Numpy scalars are handled like Python scalars: `np.float64` is a `float`
    subclass whose `repr` is `np.float64(...)`, so always go through
    `repr(float(x))` / `str(int(x))` rather than `repr(x)`.
    """
    if isinstance(x, str):
        return x
    if isinstance(x, Fraction):
        return str(x)
    if isinstance(x, bool):
        raise EngineError([_diag("X001", "a boolean is not a rational")])
    if isinstance(x, numbers.Integral):
        return str(int(x))
    if isinstance(x, numbers.Real):
        fx = float(x)
        if fx == int(fx) and abs(fx) < 1e15:
            return str(int(fx))
        return repr(fx)
    # 0-d numpy arrays / other numbers with __float__: unwrap scalars.
    if hasattr(x, "item") and not isinstance(x, (list, tuple, dict)):
        try:
            inner = x.item()  # type: ignore[union-attr]
        except (ValueError, AttributeError):
            inner = None
        if inner is not None and inner is not x:
            return _rat(inner)
    if hasattr(x, "__float__"):
        try:
            fx = float(x)  # type: ignore[arg-type]
        except (TypeError, ValueError):
            raise EngineError([_diag("X001", f"cannot read {x!r} as a rational")]) from None
        if fx == int(fx) and abs(fx) < 1e15:
            return str(int(fx))
        return repr(fx)
    raise EngineError([_diag("X001", f"cannot read {x!r} as a rational")])


def _rat_to_float(s):
    if isinstance(s, (int, float)):
        return float(s)
    parts = str(s).split("/")
    if len(parts) == 1:
        return float(parts[0])
    return float(parts[0]) / float(parts[1])


def _num(x, exact=False):
    """Engine rational(s) -> float or Fraction (R `.co_num`)."""
    if x is None:
        return None
    if isinstance(x, list):
        return [_num(v, exact) for v in x]
    if exact:
        return Fraction(str(x)) if isinstance(x, str) else Fraction(x)
    return _rat_to_float(x)


def _num_map(m, exact=False):
    if not m:
        return {}
    return {k: _num(v, exact) for k, v in m.items()}


def _is_zero(s):
    return str(s) in ("0", "0/1")


# ------------------------------------------------------------------ diagnostics frame


def _diagnostics_df(diags):
    import pandas as pd

    rows = []
    for d in diags or []:
        span = d.get("span") or {}
        rows.append({
            "code": d.get("code"),
            "severity": d.get("severity", "error"),
            "message": d.get("message"),
            "path": d.get("path"),
            "span_start": span.get("start") if isinstance(span, dict) else None,
            "span_end": span.get("end") if isinstance(span, dict) else None,
            "fix": d.get("fix"),
        })
    return pd.DataFrame(rows, columns=["code", "severity", "message", "path",
                                       "span_start", "span_end", "fix"])


# ------------------------------------------------------------------ graph strings

_NODE_RE = re.compile(r"^([A-Za-z][A-Za-z0-9]*)(?:\[([0-9]+)\])?$")


def _graph_error(message, code="G001"):
    raise EngineError([_diag(code, message)])


def _graph_node(token):
    token = token.strip()
    m = _NODE_RE.match(token)
    if not m:
        _graph_error(f"cannot read the variable {token!r} in the graph string "
                     "(expected NAME or NAME[levels])")
    return m.group(1), (int(m.group(2)) if m.group(2) else None)


def _parse_graph_string(text):
    """Parse a graph string into variables, edges and latent sets (R `.co_parse_graph_string`)."""
    if not isinstance(text, str):
        _graph_error("`graph` must be a single string")
    statements = [s.strip() for s in re.split(r"[;\n]", text)]
    statements = [s for s in statements if s]
    if not statements:
        _graph_error("the graph string is empty")
    order = []
    var_levels = {}
    edges = []
    latent = []

    def add_var(node):
        name, levels = node
        if name not in order:
            order.append(name)
            var_levels[name] = levels
            return
        if levels is not None:
            if var_levels[name] is None:
                var_levels[name] = levels
            elif var_levels[name] != levels:
                _graph_error(f"the variable {name!r} is declared with "
                             f"{var_levels[name]} and with {levels} levels")

    for st in statements:
        if st.startswith("{"):
            inner = st[1:-1] if st.endswith("}") else st[1:]
            members = [mb.strip() for mb in inner.split(",")]
            members = [mb for mb in members if mb]
            if len(members) < 2:
                _graph_error(f"the latent set {st!r} needs at least two members")
            parsed = [_graph_node(mb) for mb in members]
            for nd in parsed:
                add_var(nd)
            latent.append([nd[0] for nd in parsed])
            continue
        ops = re.findall(r"<->|->", st)
        # Python re.split keeps the captured operators; R's strsplit does not.
        nodes = [nd for nd in re.split(r"\s*(<->|->)\s*", st) if nd not in ("->", "<->")]
        if len(nodes) < 2:
            if ops:
                _graph_error(f"cannot read the statement {st!r}")
            add_var(_graph_node(st))
            continue
        if len(ops) != len(nodes) - 1:
            _graph_error(f"cannot read the statement {st!r} (a node is missing)")
        parsed = [_graph_node(nd) for nd in nodes]
        for nd in parsed:
            add_var(nd)
        for i, op in enumerate(ops):
            a, b = parsed[i][0], parsed[i + 1][0]
            if op == "->":
                edges.append({"from": a, "to": b})
            else:
                latent.append([a, b])
    variables = [{"name": nm, "levels": var_levels[nm] if var_levels[nm] is not None else 2}
                 for nm in order]
    return {"variables": variables, "edges": edges, "latent_sets": latent}


# ------------------------------------------------------------------ model document


def _doc(variables=None, edges=None, latent_sets=None, monotone_edges=None, sides=None,
         observation=None, constraints=None, query=None, parameters=None, metadata=None,
         layout=None, extensions=None, schema_version="1.1.0"):
    doc = {"schema_version": schema_version, "variables": variables or [], "edges": edges or []}
    if latent_sets:
        doc["latent_sets"] = latent_sets
    if monotone_edges:
        doc["monotone_edges"] = monotone_edges
    if sides is not None:
        doc["sides"] = sides
    if observation is not None:
        doc["observation"] = observation
    if constraints:
        doc["constraints"] = list(constraints)
    if query is not None:
        doc["query"] = query
    if parameters:
        doc["parameters"] = parameters
    if metadata is not None:
        doc["metadata"] = metadata
    if layout is not None:
        doc["layout"] = layout
    if extensions is not None:
        doc["extensions"] = extensions
    return doc


def _doc_normalize(doc):
    """Normalise a document read from JSON into the package representation (R `.co_doc_normalize`)."""
    if doc is None:
        return _doc()
    doc = dict(doc)
    variables = []
    for v in doc.get("variables") or []:
        out = {"name": str(v["name"]), "levels": int(v["levels"])}
        if v.get("labels") is not None:
            out["labels"] = [str(x) for x in v["labels"]]
        if v.get("role") is not None:
            out["role"] = str(v["role"])
        if v.get("description") is not None:
            out["description"] = str(v["description"])
        variables.append(out)
    doc["variables"] = variables
    doc["edges"] = [{"from": str(e["from"]), "to": str(e["to"])}
                    for e in doc.get("edges") or []]
    if doc.get("latent_sets") is not None:
        sets = []
        for s in doc["latent_sets"]:
            if not isinstance(s, dict):
                sets.append({"members": [str(x) for x in s]})
            else:
                out = {"members": [str(x) for x in s["members"]]}
                if s.get("name") is not None:
                    out["name"] = str(s["name"])
                if s.get("description") is not None:
                    out["description"] = str(s["description"])
                sets.append(out)
        doc["latent_sets"] = sets
    if doc.get("monotone_edges") is not None:
        out_mono = []
        for e in doc["monotone_edges"]:
            out = {"from": str(e["from"]), "to": str(e["to"])}
            if e.get("direction") is not None:
                out["direction"] = str(e["direction"])
            out_mono.append(out)
        doc["monotone_edges"] = out_mono
    if doc.get("sides") is not None:
        doc["sides"] = {"left": [str(x) for x in doc["sides"]["left"]],
                        "right": [str(x) for x in doc["sides"]["right"]]}
    if doc.get("constraints") is not None:
        doc["constraints"] = [str(x) for x in doc["constraints"]]
    if doc.get("parameters") is not None:
        doc["parameters"] = [{
            "name": str(p["name"]),
            "lower": str(p.get("lower") or "0/1"),
            "upper": str(p.get("upper") or "1/1"),
            "default": str(p.get("default") or p.get("lower") or "0/1"),
        } for p in doc["parameters"]]
    if doc.get("query") is not None:
        doc["query"] = str(doc["query"])
    # R's jsonlite keeps length-1 character vectors as JSON arrays (I()); the
    # engine wants arrays for these fields, so wrap scalars explicitly.
    obs = doc.get("observation")
    if isinstance(obs, dict):
        for key in ("variables", "observe"):
            if isinstance(obs.get(key), str):
                obs[key] = [obs[key]]
        for t in obs.get("tables") or []:
            if isinstance(t.get("variables"), str):
                t["variables"] = [t["variables"]]
        for a in obs.get("arms") or []:
            if isinstance(a.get("observe"), str):
                a["observe"] = [a["observe"]]
        doc["observation"] = obs
    return doc


def _new_model(doc, **attrs):
    doc = _doc_normalize(doc)
    text = json.dumps(doc)
    res = _call("model", model=text)
    m = Model(doc, res["document_json"], res["model_hash"], res)
    for k, v in attrs.items():
        setattr(m, k, v)
    return m


def _check_model(m):
    if not isinstance(m, Model):
        raise EngineError([_diag("X001", "`m` must be a Model (see model())")])
    return m


# ------------------------------------------------------------------ Model


class Model:
    """A causal model: graph + constraints + query + regime + parameters (spec §1).

    Immutable: builder methods return a new `Model`. Serialized as `.cobound`.
    """

    def __init__(self, document, json_text, hash_, info=None):
        self.document = document
        self.json = json_text
        self.hash = hash_
        self.info = info or {}
        self.renames = {}
        self.rewrites = {}
        self.names_1x = None
        self.query_1x = None

    # -- inspection (spec §1) --
    @property
    def variables(self):
        doc = self.document
        ls = {}
        for i, s in enumerate(doc.get("latent_sets") or [], start=1):
            for mb in s["members"]:
                ls[mb] = i
        return [
            {"name": v["name"], "levels": v["levels"],
             "labels": v.get("labels"),
             "latent_set": ls.get(v["name"])}
            for v in doc["variables"]
        ]

    @property
    def edges(self):
        mono = {f"{e['from']} -> {e['to']}" for e in self.document.get("monotone_edges") or []}
        return [
            {"from": e["from"], "to": e["to"],
             "monotone": f"{e['from']} -> {e['to']}" in mono}
            for e in self.document["edges"]
        ]

    @property
    def latent_sets(self):
        return [list(s["members"]) for s in self.document.get("latent_sets") or []]

    @property
    def monotone_edges(self):
        return [f"{e['from']} -> {e['to']}" for e in self.document.get("monotone_edges") or []]

    @property
    def constraints(self):
        return list(self.document.get("constraints") or [])

    @property
    def query(self):
        return self.document.get("query")

    def _rebuild(self, doc):
        m = _new_model(doc)
        m.renames, m.rewrites = self.renames, self.rewrites
        m.names_1x, m.query_1x = self.names_1x, self.query_1x
        return m

    def _with_doc(self, **changes):
        import copy

        doc = copy.deepcopy(self.document)
        for k, v in changes.items():
            if v is None:
                doc.pop(k, None)
            else:
                doc[k] = v
        return self._rebuild(doc)

    # -- builders (spec §§1-2) --
    def set_query(self, query):
        return self._with_doc(query=query)

    def add_constraint(self, constraint):
        doc = dict(self.document)
        doc["constraints"] = list(self.constraints) + [str(constraint)]
        return self._rebuild(_doc_normalize(doc))

    def set_constraints(self, constraints):
        cs = list(constraints) if constraints else None
        return self._with_doc(constraints=cs)

    def add_edge(self, from_, to):
        doc_edges = list(self.document["edges"]) + [{"from": str(from_), "to": str(to)}]
        return self._with_doc(edges=doc_edges)

    def remove_edge(self, from_, to):
        edges = [e for e in self.document["edges"] if not (e["from"] == from_ and e["to"] == to)]
        mono = [e for e in (self.document.get("monotone_edges") or [])
                if not (e["from"] == from_ and e["to"] == to)]
        return self._with_doc(edges=edges, monotone_edges=mono or None)

    def add_latent(self, members):
        members = [str(x) for x in members]
        if len(members) < 2:
            raise EngineError([_diag("X001", "a latent set needs at least two members")])
        sets = list(self.document.get("latent_sets") or []) + [{"members": members}]
        return self._with_doc(latent_sets=sets)

    def remove_latent(self, members):
        key = sorted(str(x) for x in members)
        sets = [s for s in (self.document.get("latent_sets") or [])
                if sorted(s["members"]) != key]
        return self._with_doc(latent_sets=sets or None)

    def set_levels(self, levels, labels=None):
        import copy

        doc = copy.deepcopy(self.document)
        for v in doc["variables"]:
            if v["name"] in levels:
                v["levels"] = int(levels[v["name"]])
            if labels and v["name"] in labels:
                v["labels"] = [str(x) for x in labels[v["name"]]]
        return self._rebuild(doc)

    def set_monotone(self, edges):
        if not edges:
            return self._with_doc(monotone_edges=None)
        parsed = []
        for s in edges:
            parts = [p.strip() for p in str(s).split("->")]
            if len(parts) != 2:
                raise EngineError([_diag("X001", f'monotone edge {s!r} must be written "from -> to"')])
            parsed.append({"from": parts[0], "to": parts[1]})
        return self._with_doc(monotone_edges=parsed)

    def set_observation(self, regime="joint", **fields):
        if regime == "joint" and not fields:
            return self._with_doc(observation=None)
        return self._with_doc(observation={"regime": regime, **fields})

    def set_sides(self, left, right):
        sides = None if left is None else {"left": [str(x) for x in left],
                                           "right": [str(x) for x in right]}
        return self._with_doc(sides=sides)

    def set_metadata(self, title=None, description=None, citation=None):
        md = dict(self.document.get("metadata") or {})
        for k, v in (("title", title), ("description", description), ("citation", citation)):
            if v is not None:
                md[k] = str(v)
        return self._with_doc(metadata=md or None)

    def add_parameter(self, name, lower, upper, default=None):
        params = list(self.document.get("parameters") or []) + [{
            "name": str(name), "lower": _rat(lower), "upper": _rat(upper),
            "default": _rat(lower if default is None else default),
        }]
        return self._with_doc(parameters=params)

    # -- checks and intermediates (spec §§1, 6) --
    def check(self):
        return check_model(self)

    def sides(self, alternatives=False):
        return sides(self, alternatives=alternatives)

    def model_used(self):
        return model_used(self)

    def size(self):
        return model_size(self)

    def expand_query(self):
        return expand_query(self)

    def check_query(self):
        return check_query(self)

    def intervention_paths(self):
        return intervention_paths(self)

    def solve(self, backend="auto", prune=True, hyperarc=False, certificates=False,
              timeout=None, prune_budget=None):
        return solve(self, backend=backend, prune=prune, hyperarc=hyperarc,
                     certificates=certificates, timeout=timeout, prune_budget=prune_budget)

    def compile(self, hyperarc=False, merge_columns=True):
        return compile_model(self, hyperarc=hyperarc, merge_columns=merge_columns)

    def to_networkx(self):
        return to_networkx(self)

    def model_hash(self):
        return self.hash

    def to_json(self, pretty=True):
        return to_json(self, pretty=pretty)

    def __repr__(self):
        names = ", ".join(v["name"] for v in self.document["variables"])
        return f"<Model {names or '(no variables)'}>"


def model(graph, levels=None, query=None, constraints=None):
    """Build a model from a graph string (spec §1).

    `levels` is a dict of level counts overriding the `[k]` annotations;
    `query` and `constraints` are query-language strings.
    """
    parsed = _parse_graph_string(graph)
    if levels is not None:
        if not isinstance(levels, dict) or any(not k for k in levels):
            raise EngineError([_diag("X001", "`levels` must be a named dict")])
        have = {v["name"] for v in parsed["variables"]}
        for nm, k in levels.items():
            if nm in have:
                for v in parsed["variables"]:
                    if v["name"] == nm:
                        v["levels"] = int(k)
            else:
                parsed["variables"].append({"name": nm, "levels": int(k)})
                have.add(nm)
    doc = _doc(variables=parsed["variables"], edges=parsed["edges"],
               latent_sets=[{"members": s} for s in parsed["latent_sets"]],
               query=query, constraints=constraints)
    return _new_model(doc)


# ------------------------------------------------------------------ networkx


def to_networkx(m):
    """`Model` -> `networkx.DiGraph` (latent sets become `U1, U2, ...`). Spec §1."""
    import networkx as nx

    _check_model(m)
    doc = m.document
    names = [v["name"] for v in doc["variables"]]
    levels = [v["levels"] for v in doc["variables"]]
    latents = doc.get("latent_sets") or []
    lat_names = []
    for i in range(1, len(latents) + len(names) + 1):
        if f"U{i}" not in names:
            lat_names.append(f"U{i}")
        if len(lat_names) == len(latents):
            break
    g = nx.DiGraph()
    for nm, k in zip(names, levels):
        g.add_node(nm, levels=k, nvals=k, latent=0)
    for ln in lat_names:
        g.add_node(ln, levels=None, nvals=None, latent=1)
    mono = set(m.monotone_edges)
    for e in doc["edges"]:
        is_mono = int(f"{e['from']} -> {e['to']}" in mono)
        # R's to_igraph writes "edge.monotone"; write both spellings so the round
        # trip through from_networkx (which reads either) preserves monotone edges.
        g.add_edge(e["from"], e["to"], monotone=is_mono,
                   **{"edge.monotone": is_mono, "rlconnect": is_mono})
    for ln, s in zip(lat_names, latents):
        for mb in s["members"]:
            g.add_edge(ln, mb, monotone=0, **{"edge.monotone": 0, "rlconnect": 0})
    return g


def from_networkx(G, levels="levels", latent="latent", query=None, constraints=None):
    """`networkx.DiGraph` -> `Model` (spec §1).

    Vertex attributes `levels` (or 1.x `nvals`) and `latent` (or names starting
    with `U`) follow the R `from_igraph()` conventions; latent vertices become
    latent sets over their observed children (single-child latents are dropped).
    """
    import networkx as nx

    if not isinstance(G, nx.DiGraph):
        raise EngineError([_diag("X001", "`G` must be a networkx DiGraph")])
    names = [str(n) for n in G.nodes]
    # networkx node attributes live on the graph; names may be non-strings.
    attrs = {str(n): dict(G.nodes[n]) for n in G.nodes}

    def lv_of(nm):
        a = attrs.get(nm, {})
        v = a.get(levels, a.get("nvals"))
        return 2 if v is None else int(v)

    def is_lat(nm):
        a = attrs.get(nm, {})
        v = a.get(latent)
        if v is None:
            return nm.startswith("U")
        return int(v) == 1

    obs = [nm for nm in names if not is_lat(nm)]
    variables = [{"name": nm, "levels": lv_of(nm)} for nm in obs]
    edges = []
    latent_sets = {}
    for a, b, _ in G.edges(data=True):
        a, b = str(a), str(b)
        if is_lat(a):
            latent_sets.setdefault(a, [])
            if b not in latent_sets[a]:
                latent_sets[a].append(b)
            continue
        if is_lat(b):
            continue
        edges.append({"from": a, "to": b})
    mono = []
    for a, b, d in G.edges(data=True):
        a, b = str(a), str(b)
        flag = d.get("edge.monotone", d.get("monotone"))
        if flag in (1, True, "1") and not is_lat(a) and not is_lat(b):
            mono.append({"from": a, "to": b})
    leftside = [nm for nm in obs if attrs.get(nm, {}).get("leftside") in (1, True, "1")]
    doc = _doc(
        variables=variables, edges=edges,
        latent_sets=[{"members": kids} for kids in latent_sets.values() if len(kids) >= 2],
        monotone_edges=mono or None,
        sides={"left": leftside, "right": [nm for nm in obs if nm not in leftside]}
        if leftside else None,
        query=query, constraints=constraints,
    )
    return _new_model(doc)


# ------------------------------------------------------------------ Bounds


def _term_key(term):
    def key(co):
        items = []
        for nm in sorted(co or {}):
            v = str(co[nm])
            if not _is_zero(v):
                items.append(f"{nm}={v}")
        return ";".join(items)

    return f"{term.get('constant', '0')}|{key(term.get('coefficients'))}|{key(term.get('parameter_coefficients'))}"


def _check_bounds(b):
    if not isinstance(b, Bounds):
        raise EngineError([_diag("X001", "`b` must be a Bounds object (see solve())")])
    return b


class Bounds:
    """A bound result: symbolic lower/upper bounds as max/min of affine terms (spec §3).

    Serialized as bound-result JSON. `result` is the parsed JSON dict.
    """

    def __init__(self, result, json_text, model=None):
        self.result = result
        self.json = json_text
        self.model = model
        self.problem = None
        self.names_1x = getattr(model, "names_1x", None) if model else None
        self.query_1x = getattr(model, "query_1x", None) if model else None

    # -- accessors (spec §3) --
    def _terms(self, side, exact=False):
        terms = (self.result.get(side) or {}).get("terms") or []
        out = []
        for i, t in enumerate(terms, start=1):
            row = {"term": i, "constant": _num(t.get("constant", "0"), exact),
                   "coefficients": _num_map(t.get("coefficients") or {}, exact)}
            if self.result.get("parameters"):
                row["parameter_coefficients"] = _num_map(t.get("parameter_coefficients") or {}, exact)
            out.append(row)
        return out

    def lower_terms(self, exact=False):
        return self._terms("lower", exact)

    def upper_terms(self, exact=False):
        return self._terms("upper", exact)

    @property
    def lower(self):
        return self.lower_terms()

    @property
    def upper(self):
        return self.upper_terms()

    @property
    def observables(self):
        return list((self.result.get("observables") or {}).keys())

    def observables_display(self):
        obs = self.result.get("observables") or {}
        return [o.get("display") or o.get("symbol") for o in obs.values()]

    @property
    def observable_constraints(self):
        return self.observable_constraints_exact(False)

    def observable_constraints_exact(self, exact=True):
        cons = self.result.get("observable_constraints") or []
        return [{"relation": c.get("relation"),
                 "constant": _num(c.get("constant", "0"), exact),
                 "coefficients": _num_map(c.get("coefficients") or {}, exact)} for c in cons]

    @property
    def sharpness(self):
        s = self.result.get("sharpness") or {}
        reasons = s.get("reasons") or []
        return {"label": s.get("label"),
                "reasons": [{"code": r.get("code"), "message": r.get("message"),
                             "theorem": r.get("theorem")} for r in reasons]}

    @property
    def provenance(self):
        return self.result.get("provenance") or {}

    def parameter_names_1x(self):
        if self.names_1x is not None:
            return self.names_1x
        if self.model is not None:
            return _names_1x_for(self.model)
        return None

    # -- evaluation (spec §4) --
    def evaluate(self, probs=None, counts=None, data=None, exact=False, prob_tol=1e-9):
        return evaluate(self, probs=probs, counts=counts, data=data, exact=exact, prob_tol=prob_tol)

    def evaluate_with_parameters(self, probs, parameters, exact=False):
        return evaluate_with_parameters(self, probs, parameters, exact=exact)

    def evaluate_parameter_grid(self, probs, points, exact=False):
        return evaluate_parameter_grid(self, probs, points, exact=exact)

    def as_function(self, exact=False):
        def f(probs):
            ev = evaluate(self, probs=probs, exact=exact)
            return {"lower": ev.lower[0], "upper": ev.upper[0]}

        return f

    def format(self, notation="display"):
        if notation == "display":
            return _core.co_bounds_text(self.json)
        if notation != "symbol":
            raise EngineError([_diag("X001", f"unknown notation {notation!r}")])
        blocks = []
        for side in ("lower", "upper"):
            bd = self.result.get(side) or {}
            kw = "MAX" if bd.get("kind") == "max" else "MIN"
            lines = []
            for t in bd.get("terms") or []:
                co = dict(t.get("coefficients") or {})
                co.update(t.get("parameter_coefficients") or {})
                parts = []
                if not _is_zero(t.get("constant", "0")):
                    parts.append(str(t["constant"]))
                for nm, v in co.items():
                    v = str(v)
                    if _is_zero(v):
                        continue
                    parts.append(nm if v == "1" else f"-{nm}" if v == "-1" else f"{v}*{nm}")
                lines.append(" + ".join(parts) if parts else "0")
            blocks.append(f"{kw} {{\n  " + ",\n  ".join(lines) + "\n}")
        return "\n\n".join(blocks)

    def to_json(self, pretty=True):
        return to_json(self, pretty=pretty)

    def __str__(self):
        return _core.co_bounds_text(self.json)

    def __repr__(self):
        return f"<Bounds {self.result.get('query', '?')}>"


def _new_bounds(result, model=None):
    b = Bounds(result, json.dumps(result), model)
    return b


def solve(m, backend="auto", prune=True, hyperarc=False, certificates=False, timeout=None,
          prune_budget=None):
    """Solve a model (spec §3); prune_budget limits estimated dominance LP cells."""
    _check_model(m)
    if backend not in ("auto", "cddlib", "lrslib", "native"):
        raise EngineError([_diag("X001", f"unsupported backend {backend!r}")])
    if backend == "native":
        raise EngineError([_diag("B301",
                                 "the native Rust backend is not available; use cddlib, lrslib or auto")])
    if timeout is not None and not (isinstance(timeout, (int, float)) and timeout > 0):
        raise EngineError([_diag("X001", "`timeout` must be a positive number of seconds or None")])
    if prune_budget is not None and (
        isinstance(prune_budget, bool) or not isinstance(prune_budget, numbers.Integral)
        or not 0 <= prune_budget <= 2**64 - 1
    ):
        raise EngineError([_diag("X001", "`prune_budget` must be an integer between 0 and 2^64 - 1, or None")])
    options = {"backend": backend, "merge_columns": True, "prune": bool(prune),
               "hyperarc": bool(hyperarc), "certificates": bool(certificates),
               "observable_constraints": True}
    if prune_budget is not None:
        options["prune_budget"] = int(prune_budget)
    if timeout is None:
        res = _call("solve", model=m.json, options=options)
    else:
        res = _call_timeout("solve", float(timeout), model=m.json, options=options)
    return _new_bounds(res, m)


def solve_many(models, parallel=True, **kwargs):
    """Solve many models; failures are returned as `EngineError`, not raised (spec §3)."""
    out = []
    for m in models:
        try:
            out.append(solve(m, **kwargs))
        except EngineError as e:
            out.append(e)
    return out


def _exact_p_hint(probs):
    if isinstance(probs, (str, Fraction)):
        return None
    return ("the probability point may be incompatible with the exact model; check its cells, "
            "the tolerance used, and any model-specific constraints. Exact rationals can be "
            "obtained from `observable_probs(b, counts=d, exact=True)` or "
            "`sample_distribution_rational()`.")


def _call_at(op, m, probs, extra=None, names_from=None):
    try:
        return _call(op, model=m.json, at=_probs_json(probs, names_from or m), **(extra or {}))
    except EngineError as e:
        if any(d.get("code") in ("C401", "B305") for d in e.diagnostics):
            hint = _exact_p_hint(probs)
            if hint:
                for d in e.diagnostics:
                    if d.get("code") in ("C401", "B305"):
                        d["fix"] = hint
        raise


def solve_at(m, probs, exact=False, prob_tol=1e-9):
    """Exact bounds at a distribution, without vertex enumeration (spec §3)."""
    _check_model(m)
    extra = {"prob_tol": _prob_tol(prob_tol)} if _has_float(probs) else None
    res = _call_at("solve_at", m, probs, extra=extra)
    return {
        "lower": _num(res["lower"]["value"], exact),
        "upper": _num(res["upper"]["value"], exact),
        "q": {"lower": _num_map(res["lower"]["q"], exact),
              "upper": _num_map(res["upper"]["q"], exact)},
    }


def solve_cobound(path_or_json):
    """Solve a `.cobound` model from a path or JSON text (R `solve_cobound`)."""
    import os

    if not isinstance(path_or_json, str):
        raise EngineError([_diag("X001", "`path_or_json` must be a .cobound file path or JSON string")])
    m = (read_cobound_text(path_or_json)
         if re.match(r"^\s*[{[]", path_or_json) and not os.path.exists(path_or_json)
         else read_cobound(path_or_json))
    return solve(m, backend="cddlib", prune=False)


def same_bounds(b1, b2, tol=0):
    """Do two bound results have the same terms? (spec §3)"""
    _check_bounds(b1)
    _check_bounds(b2)
    if tol:
        raise EngineError([_diag("X001", "same_bounds with tol != 0 is not implemented; "
                                         "use exact comparison (tol=0)")])

    def key(b, side):
        return sorted(_term_key(t) for t in (b.result.get(side) or {}).get("terms") or [])

    return key(b1, "lower") == key(b2, "lower") and key(b1, "upper") == key(b2, "upper")


# ------------------------------------------------------------------ Evaluation


class Evaluation:
    """Evaluation result: one row per scenario (spec §4).

    Columns: `lower`, `upper`, `lower_term`, `upper_term` (1-based indices, as in
    R), `valid`, `violations` (1-based indices). The probability vector actually
    used is in `.p` (one dict per row). Standard probability failures, separate
    from testable implications, are in `.probability_violations`. Convert with
    `.to_pandas()`.
    """

    def __init__(self, rows, p=None, exact=False):
        self._rows = rows
        self.p = p or []
        self.exact = exact

    def _col(self, name):
        return [r[name] for r in self._rows]

    @property
    def lower(self):
        return self._col("lower")

    @property
    def upper(self):
        return self._col("upper")

    @property
    def lower_term(self):
        return self._col("lower_term")

    @property
    def upper_term(self):
        return self._col("upper_term")

    @property
    def valid(self):
        return self._col("valid")

    @property
    def violations(self):
        return self._col("violations")

    @property
    def probability_violations(self):
        return self._col("probability_violations")

    def __len__(self):
        return len(self._rows)

    def __iter__(self):
        return iter(self._rows)

    def __getitem__(self, i):
        return self._rows[i]

    def to_pandas(self):
        import pandas as pd

        return pd.DataFrame({
            "lower": self.lower, "upper": self.upper,
            "lower_term": self.lower_term, "upper_term": self.upper_term,
            "valid": self.valid, "violations": self.violations,
        })

    def __repr__(self):
        return f"<Evaluation {len(self)} rows>"


class GridPointResult:
    """One grid point: exactly one of `result` / `error` is set (spec §4)."""

    def __init__(self, index, result=None, error=None):
        self.index = index
        self.result = result
        self.error = error

    def __repr__(self):
        return f"<GridPointResult {self.index}: {'ok' if self.result is not None else self.error}>"


# ------------------------------------------------------------------ data ingestion
#
# Ports of R evaluate.R: `.co_probs_json`, `.co_data_json`, `.co_table_json`,
# `.co_counts_frame`, `.co_encode_levels`. The engine (`distributions_from_json`)
# turns counts/rows into the observable probabilities; this layer only encodes
# levels and shapes the JSON request.


def _translate_names(b, nms):
    m = getattr(b, "names_1x", None) if b is not None else None
    if not m:
        return list(nms)
    return [m.get(nm, nm) for nm in nms]


def _probs_json(probs, x=None):
    """A named probs map -> {observable: rational string} (R `.co_probs_json`)."""
    if isinstance(probs, dict):
        items = list(probs.items())
    elif hasattr(probs, "items"):  # pandas Series
        items = list(probs.items())
    else:
        raise EngineError([_diag("X001", "`probs` must be a dict over the observables")])
    nms = [str(k) for k, _ in items]
    nms = _translate_names(x, nms)
    if isinstance(x, Bounds):
        disp = x.observables_display()
        ids = x.observables
        nms = [ids[disp.index(nm)] if nm in disp else nm for nm in nms]
    if any(not nm for nm in nms) or len(set(nms)) != len(nms):
        raise EngineError([_diag("X001", "`probs` must have unique observable names")])
    return {nm: _rat(v) for nm, (_, v) in zip(nms, items)}


def _point_map(x, label, b=None):
    """A named vector/list of scalars -> {name: value} (R `.co_point_map`)."""
    if isinstance(x, dict):
        items = list(x.items())
    elif hasattr(x, "items"):
        items = list(x.items())
    else:
        raise EngineError([_diag("X001", f"`{label}` must be a named dict")])
    nms = [str(k) for k, _ in items]
    if b is not None:
        nms = _translate_names(b, nms)
        if isinstance(b, Bounds):
            disp = b.observables_display()
            ids = b.observables
            nms = [ids[disp.index(nm)] if nm in disp else nm for nm in nms]
    if len(nms) != len(items) or any(not nm for nm in nms) or len(set(nms)) != len(nms):
        raise EngineError([_diag("X001", f"`{label}` must be fully named with no duplicate names")])
    out = {}
    for nm, (_, v) in zip(nms, items):
        if isinstance(v, bool) or v is None:
            raise EngineError([_diag("X001", f"`{label}` entry {nm} must be a scalar number or rational string")])
        if hasattr(v, "__len__") and not isinstance(v, str):
            raise EngineError([_diag("X001", f"`{label}` entry {nm} must be a scalar")])
        out[nm] = _rat(v)
    return out


def _observed_vars(b):
    seen = []
    for o in (b.result.get("observables") or {}).values():
        for k in list(o.get("event") or {}) + list(o.get("given") or {}):
            if k not in seen:
                seen.append(k)
    return seen


def _weight_column(df, b, aliases, message):
    nms = [str(c) for c in df.columns]
    if len(set(nms)) != len(nms):
        raise EngineError([_diag("X001", "data column names must be unique")])
    obs = set(_observed_vars(b)) if b is not None else set()
    matches = [nm for nm in nms if nm.lower() in aliases and nm not in obs]
    if len(matches) != 1:
        raise EngineError([_diag("X001", message)])
    return matches[0]


def _variable_encoding(b):
    if b is None:
        return {}
    if getattr(b, "model", None) is not None and b.model.document.get("variables"):
        return {v["name"]: {"levels": v["levels"], "labels": v.get("labels")}
                for v in b.model.document["variables"]}
    ext = (b.result.get("extensions") or {}).get("x-causaloptim2-r-encoding") or {}
    return ext.get("variables") or {}


def _encode_levels(values, variable, encoding):
    import math

    labels = encoding.get("labels") if encoding else None
    if labels and len(set(labels)) != len(labels):
        raise EngineError([_diag("X001", f"ambiguous level labels for {variable!r}; use zero-based level indices")])
    encoded = []
    for v in values:
        if v is None or (isinstance(v, float) and math.isnan(v)):
            encoded.append(None)
        elif labels and isinstance(v, str) and v in labels:
            encoded.append(labels.index(v))
        elif isinstance(v, str):
            if not re.fullmatch(r"[0-9]+", v):
                raise EngineError([_diag("X001",
                                         f"no declared level labels for {variable!r}; use zero-based level indices")])
            encoded.append(int(v))
        elif isinstance(v, bool):
            raise EngineError([_diag("X001", f"invalid or unknown level for {variable!r}")])
        else:
            encoded.append(v)
    levels = encoding.get("levels") if encoding else None
    for v in encoded:
        if v is None:
            continue
        if not isinstance(v, (int, float)) or isinstance(v, bool) or v < 0 or int(v) != v:
            raise EngineError([_diag("X001", f"invalid or unknown level for {variable!r}")])
        if levels and v >= levels:
            raise EngineError([_diag("X001",
                                     f"level out of range for {variable!r} (expected 0 to {levels - 1})")])
    return [None if v is None else int(v) for v in encoded]


def _table_json(df, weight=None, b=None):
    """A data frame -> {"variables": [...], "rows": [[levels..., weight?], ...]} (R `.co_table_json`)."""
    import pandas as pd

    if not isinstance(df, pd.DataFrame):
        raise EngineError([_diag("X001", "`counts` and `data` must be a pandas DataFrame")])
    nms = [str(c) for c in df.columns]
    if len(set(nms)) != len(nms):
        raise EngineError([_diag("X001", "data column names must be unique")])
    work = df.copy()
    work.columns = nms
    wcol = weight if (weight is not None and weight in nms) else None
    var_cols = [nm for nm in nms if nm != wcol]
    if b is not None:
        obs = set(_observed_vars(b))
        var_cols = [nm for nm in var_cols if nm in obs]
    encoding = _variable_encoding(b)
    indices = {nm: _encode_levels(work[nm].tolist(), nm, encoding.get(nm) or {})
               for nm in var_cols}
    rows: list[Any] = []
    for i in range(len(work)):
        levels: list[Any] = [indices[nm][i] for nm in var_cols]
        if any(v is None for v in levels):
            raise EngineError([_diag("X001", "data contain missing levels")])
        if wcol is not None:
            w = work[wcol].iloc[i]
            # Unwrap numpy/pandas scalars; Fraction is not JSON-serializable
            # directly, so send the weight as a rational string.
            if hasattr(w, "item") and not isinstance(w, Fraction):
                try:
                    w = w.item()  # type: ignore[union-attr]
                except (ValueError, AttributeError):
                    pass
            levels.append(_rat(w))
        rows.append(levels)
    return {"variables": var_cols, "rows": rows}


def _counts_frame(counts, b=None):
    """Counts input -> (DataFrame, weight column) (R `.co_counts_frame`)."""
    import pandas as pd

    if isinstance(counts, dict):
        # named vector over the observables (identifier or display form)
        items = list(counts.items())
        nms = _translate_names(b, [str(k) for k, _ in items]) if b is not None else [str(k) for k, _ in items]
        if b is not None:
            disp = b.observables_display()
            ids = b.observables
            nms = [ids[disp.index(nm)] if nm in disp else nm for nm in nms]
        obs = (b.result.get("observables") or {}) if b is not None else {}
        if not nms or any(nm not in obs for nm in nms) or len(set(nms)) != len(nms):
            raise EngineError([_diag("X001", "named counts must have unique observable cell names")])
        assignments = []
        var_names = None
        for nm in nms:
            o = obs[nm]
            a = dict(o.get("event") or {})
            a.update(o.get("given") or {})
            if var_names is None:
                var_names = list(a.keys())
            elif set(a.keys()) != set(var_names) or len(a) != len(var_names):
                raise EngineError([_diag("X001", "named counts must describe cells over the same variables")])
            assignments.append(a)
        rows = {vn: [a[vn] for a in assignments] for vn in var_names}
        rows["..count"] = [v for _, v in items]
        return pd.DataFrame(rows), "..count"
    if not isinstance(counts, pd.DataFrame):
        raise EngineError([_diag("X001", "`counts` must be a DataFrame or a named dict")])
    weight = _weight_column(
        counts, b, ["count", "n", "freq", "prob", "p", "probability", "..count"],
        "`counts` needs exactly one count, n, Freq, prob or ..count weight column "
        "apart from observed variables")
    return counts, weight


def _data_json(b, probs=None, counts=None, data=None):
    if probs is not None:
        import pandas as pd

        if isinstance(probs, pd.DataFrame):
            obs = b.observables
            disp = b.observables_display()
            nms = _translate_names(b, [str(c) for c in probs.columns])
            is_obs = [nm in obs or nm in disp for nm in nms]
            if all(is_obs):
                scen = []
                for i in range(len(probs)):
                    row = {nm: probs.iloc[i, j] for j, nm in enumerate(nms)}
                    scen.append(_probs_json(row, b))
                return {"probabilities": scen}
            weight = _weight_column(
                probs, b, ["prob", "p", "probability", "..count"],
                "a probability table needs exactly one `prob`, `p`, `probability` or "
                "`..count` weight column apart from observed variables")
            return {"counts": _table_json(probs, weight, b)}
        if isinstance(probs, list):
            scen = [_probs_json(p, b) for p in probs]
            return {"probabilities": scen}
        return {"probabilities": _probs_json(probs, b)}
    if counts is not None:
        frame, weight = _counts_frame(counts, b)
        return {"counts": _table_json(frame, weight, b)}
    return {"rows": _table_json(data, None, b)}


# ------------------------------------------------------------------ evaluation


def _has_float(value):
    if isinstance(value, (str, Fraction, numbers.Integral)) or value is None:
        return False
    if isinstance(value, dict):
        return any(_has_float(v) for v in value.values())
    if isinstance(value, (list, tuple)):
        return any(_has_float(v) for v in value)
    if hasattr(value, "to_numpy"):
        return _has_float(value.to_numpy().tolist())
    if isinstance(value, numbers.Real):
        return True
    if hasattr(value, "item"):
        inner = value.item()
        if inner is not value:
            return _has_float(inner)
    return hasattr(value, "__float__")


def _prob_tol(value):
    import math
    if not isinstance(value, numbers.Real) or not math.isfinite(value) or value < 0:
        raise EngineError([_diag("X001", "`prob_tol` must be a finite nonnegative number")])
    return _rat(value)


def _evaluate_request(b, req, exact, prob_tol=None):
    res = _call("evaluate", bounds=b.json, data=req, exact=bool(exact), prob_tol=prob_tol)
    rows = res.get("rows") or []
    out = []
    ps = []
    for r in rows:
        lt = r.get("lower_term")
        ut = r.get("upper_term")
        out.append({
            "lower": _num(r["lower"], exact), "upper": _num(r["upper"], exact),
            "lower_term": lt + 1 if lt is not None else None,
            "upper_term": ut + 1 if ut is not None else None,
            "valid": bool(r["valid"]),
            "violations": [int(v) + 1 for v in (r.get("violations") or [])],
            "probability_violations": list(r.get("probability_violations") or []),
        })
        ps.append(_num_map(r.get("p") or {}, exact))
    return Evaluation(out, ps, exact)


def evaluate(b, probs=None, counts=None, data=None, exact=False, prob_tol=1e-9):
    """Evaluate bounds on data (spec §4). Exactly one of probs/counts/data."""
    _check_bounds(b)
    if sum(x is not None for x in (probs, counts, data)) != 1:
        raise EngineError([_diag("X001", "give exactly one of `probs`, `counts` and `data`")])
    req = _data_json(b, probs=probs, counts=counts, data=data)
    tol = _prob_tol(prob_tol) if "probabilities" in req and _has_float(probs) else None
    return _evaluate_request(b, req, exact, tol)


def observable_probs(x, counts=None, data=None, exact=False):
    """The observable probability vector a bound uses (spec §4)."""
    b = solve(x) if isinstance(x, Model) else _check_bounds(x)
    if sum(v is not None for v in (counts, data)) != 1:
        raise EngineError([_diag("X001", "give exactly one of `counts` and `data`")])
    req = _data_json(b, counts=counts, data=data)
    res = _call("evaluate", bounds=b.json, data=req, exact=True)
    rows = res.get("rows") or []
    if not rows:
        return {}
    return _num_map(rows[0].get("p") or {}, exact)


def check_observable_constraints(b, probs=None, counts=None, data=None, tol=0):
    """Check the testable implications at data (spec §4).

    Returns a list of bools (one per scenario, True where a constraint is
    violated); the violated indices (1-based) and exact residuals are in the
    returned `ConstraintCheck` object's attributes -- as a list subclass they
    also compare equal to a plain list of bools.
    """
    _check_bounds(b)
    if sum(v is not None for v in (probs, counts, data)) != 1:
        raise EngineError([_diag("X001", "give exactly one of `probs`, `counts` and `data`")])
    req = _data_json(b, probs=probs, counts=counts, data=data)
    res = _call("check_constraints", bounds=b.json, data=req, tol=float(tol))
    rows = res.get("rows") or []
    return ConstraintCheck(
        [len(r.get("violations") or []) > 0 for r in rows],
        violations=[[int(v) + 1 for v in (r.get("violations") or [])] for r in rows],
        residual=[[str(x) for x in (r.get("residual") or [])] for r in rows],
    )


class ConstraintCheck(list):
    """A list of bools with `violations` and `residual` attributes (R attributes)."""

    def __init__(self, bools, violations, residual):
        super().__init__(bools)
        self.violations = violations
        self.residual = residual


def as_function(b, exact=False):
    """Bounds as a callable `f(probs) -> {"lower": ..., "upper": ...}` (spec §4)."""
    _check_bounds(b)

    def f(probs):
        ev = evaluate(b, probs=probs, exact=exact)
        return {"lower": ev.lower[0], "upper": ev.upper[0]}

    return f


def evaluate_with_parameters(bounds, probs, parameters, exact=False):
    """Evaluate a sensitivity bound at one parameter point (spec §4).

    Term indices are zero-based (the engine's `EvalRow`). An infeasible point
    raises `EngineError` -- it never returns null bounds.
    """
    _check_bounds(bounds)
    p = _point_map(probs, "probs", bounds)
    theta = _point_map(parameters, "parameters")
    row = _call("evaluate_bounds", bounds=bounds.json, probabilities=p, parameters=theta)
    return {
        "lower": _num(row["lower"], exact), "upper": _num(row["upper"], exact),
        "lower_term": row["lower_term"], "upper_term": row["upper_term"],
        "lower_active": row.get("lower_active") or [],
        "upper_active": row.get("upper_active") or [],
        "valid": bool(row["valid"]), "violations": row.get("violations") or [],
    }


def _grid_error(msg):
    """A grid per-point error string -> `EngineError` carrying the diagnostic code.

    The engine reports infeasible points as `"infeasible joint point"`; every other
    point failure (missing/unknown parameters, malformed values) is `"invalid"`
    (spec/api.md §4/§12). The Python `error` must keep that code, not just the message.
    """
    if isinstance(msg, dict):
        code = str(msg.get("code") or "invalid")
        message = str(msg.get("message") or "invalid parameter point")
    else:
        message = str(msg)
        code = "infeasible" if "infeasible" in message.lower() else "invalid"
    return EngineError([_diag(code, message, severity="error")])


def evaluate_parameter_grid(bounds, probs, points, exact=False):
    """Evaluate a sensitivity parameter grid (spec §4). Returns `GridPointResult`s."""
    _check_bounds(bounds)
    if not isinstance(points, (list, tuple)):
        raise EngineError([_diag("X001", "`points` must be a list of named parameter dicts")])
    p = _point_map(probs, "probs", bounds)
    grid = []
    for point in points:
        try:
            grid.append(_point_map(point, "parameters"))
        except EngineError as e:
            grid.append(e.diagnostics[0].get("message", "invalid parameter point") if e.diagnostics else "invalid")
    raw = _call("evaluate_parameter_grid", bounds=bounds.json, probabilities=p, points=grid)
    out = []
    for i, entry in enumerate(raw):
        if entry.get("error") is not None:
            out.append(GridPointResult(i, None, _grid_error(entry["error"])))
        else:
            r = entry["result"]
            out.append(GridPointResult(i, {
                "lower": _num(r["lower"], exact), "upper": _num(r["upper"], exact),
                "lower_term": r["lower_term"], "upper_term": r["upper_term"],
                "lower_active": r.get("lower_active") or [],
                "upper_active": r.get("upper_active") or [],
                "valid": bool(r["valid"]), "violations": r.get("violations") or [],
            }, None))
    return out


# ------------------------------------------------------------------ bootstrap


class BootstrapResult:
    """Bootstrap result (spec §5): point bounds, CIs, replicates."""

    def __init__(self, point, ci, level, method, n_boot, strata, missing_strata, replicates):
        self.point = point
        self.ci = ci
        self.level = level
        self.method = method
        self.n_boot = n_boot
        self.strata = strata
        self.missing_strata = missing_strata
        self.replicates = replicates

    def __repr__(self):
        return (f"<BootstrapResult {self.method} {self.level:.0%} "
                f"({self.n_boot} replicates)>")


def _boot_table(b, data=None, counts=None, strata=None):
    """Data/counts -> (cells JSON, groups, weights) (R `.co_boot_table`)."""
    import pandas as pd

    is_counts = counts is not None
    if is_counts:
        tab, wcol = _counts_frame(counts, b)
    else:
        tab, wcol = data, None
    if not isinstance(tab, pd.DataFrame):
        raise EngineError([_diag("X001", "`data` must be a DataFrame")])
    tab = tab.copy()
    tab.columns = [str(c) for c in tab.columns]
    if wcol is None:
        w = [1] * len(tab)
    else:
        w = [int(x) for x in tab[wcol].tolist()]
        if any(not float(x).is_integer() or float(x) < 0 for x in tab[wcol].tolist()) or sum(w) <= 0:
            raise EngineError([_diag("X001", "bootstrap counts must be non-negative integers with positive total")])
    if strata:
        if (len(set(strata)) != len(strata) or any(s not in tab.columns or s == wcol for s in strata)
                or any(tab[s].isna().any() for s in strata)):
            raise EngineError([_diag("X001",
                                     "`strata` must name distinct, non-missing columns in the input "
                                     "other than the count column")])
        keys = {}
        groups = {}
        for i in range(len(tab)):
            key = tuple(tab[s].iloc[i] for s in strata)
            groups.setdefault(key, []).append(i)
        group_list = list(groups.values())
    else:
        group_list = [list(range(len(tab)))]
    group_list = [[i for i in g if w[i] > 0] for g in group_list]
    group_list = [g for g in group_list if g]
    cells = _table_json(tab, wcol, b)
    if not is_counts:
        # Aggregating equal rows inside each stratum is exactly the row bootstrap.
        new_groups = []
        by_cell = {}
        rows = []
        weights = []
        for g in group_list:
            local = {}
            for i in g:
                key = tuple(cells["rows"][i])
                local.setdefault(key, []).append(i)
            new_g = []
            for key, idxs in local.items():
                new_g.append(len(rows))
                rows.append(cells["rows"][idxs[0]])
                weights.append(len(idxs))
            new_groups.append(new_g)
        cells = {"variables": cells["variables"],
                 "rows": [list(row) + [w] for row, w in zip(rows, weights)]}
        group_list = new_groups
        w = weights
    return cells, group_list, w


def _boot_draws(b, cells, groups, weights, n_boot, missing_strata, rng):
    given_idx = []
    for o in (b.result.get("observables") or {}).values():
        given = o.get("given") or {}
        cols = [cells["variables"].index(nm) for nm in given]
        vals = [int(given[nm]) for nm in given]
        given_idx.append([i for i, r in enumerate(cells["rows"])
                          if all(int(r[c]) == v for c, v in zip(cols, vals))])
    reps = []
    for r in range(n_boot):
        import numpy as np

        draw = [0] * len(weights)
        for idx in groups:
            w = np.array([weights[i] for i in idx], dtype=float)
            sampled = rng.multinomial(int(w.sum()), w / w.sum())
            for j, i in enumerate(idx):
                draw[i] = int(sampled[j])
        if any(not any(draw[i] > 0 for i in idx) for idx in given_idx):
            if missing_strata == "error":
                raise EngineError([_diag("X001",
                                         f"bootstrap replicate {r + 1} has an empty conditioning stratum; "
                                         "set `strata` for a conditional bootstrap or "
                                         "`missing_strata='na'` to retain undefined replicates")])
            reps.append({"lower": float("nan"), "upper": float("nan"), "lower_term": None,
                         "upper_term": None, "valid": None, "violations": [], "defined": False})
            continue
        new_rows = [list(row[:-1]) + [draw[i]] if row else [draw[i]]
                    for i, row in enumerate(cells["rows"])]
        ev = _evaluate_request(b, {"counts": {"variables": cells["variables"], "rows": new_rows}}, False)
        row = ev._rows[0]
        reps.append({**row, "defined": True})
    return reps


def bootstrap(b, data=None, n_boot=1000, level=0.95, method="percentile", strata=None,
              seed=None, counts=None, exact=False, missing_strata="error"):
    """Bootstrap CIs for the bounds (spec §5)."""
    import numpy as np
    import pandas as pd

    _check_bounds(b)
    if method not in ("percentile", "basic"):
        raise EngineError([_diag("X001", f"unknown method {method!r}")])
    if missing_strata not in ("error", "na"):
        raise EngineError([_diag("X001", f"unknown missing_strata {missing_strata!r}")])
    if sum(v is not None for v in (data, counts)) != 1:
        raise EngineError([_diag("X001", "give exactly one of `data` or `counts`")])
    if not isinstance(n_boot, int) or n_boot < 1:
        raise EngineError([_diag("X001", "`n_boot` must be a positive integer")])
    if not (0 < level < 1):
        raise EngineError([_diag("X001", "`level` must be between 0 and 1")])
    rng = np.random.default_rng(seed)
    cells, groups, weights = _boot_table(b, data=data, counts=counts, strata=list(strata) if strata else None)
    ev = _evaluate_request(b, {"counts": cells}, exact)
    point = {"lower": ev.lower[0], "upper": ev.upper[0]}
    reps = _boot_draws(b, cells, groups, weights, n_boot, missing_strata, rng)
    lo = np.array([r["lower"] for r in reps], dtype=float)
    up = np.array([r["upper"] for r in reps], dtype=float)
    a = (1 - level) / 2
    if all(r["defined"] for r in reps):
        qs = np.quantile(lo, [a, 1 - a])
        qu = np.quantile(up, [a, 1 - a])
    else:
        qs = qu = np.array([np.nan, np.nan])
    if method == "basic":
        qs = 2 * float(point["lower"]) - qs[::-1]
        qu = 2 * float(point["upper"]) - qu[::-1]
    ci = {"lower": {"lo": float(qs[0]), "hi": float(qs[1])},
          "upper": {"lo": float(qu[0]), "hi": float(qu[1])}}
    replicates = pd.DataFrame([{
        "lower": r["lower"], "upper": r["upper"], "lower_term": r["lower_term"],
        "upper_term": r["upper_term"], "valid": r["valid"], "violations": r["violations"],
        "defined": r["defined"],
    } for r in reps])
    return BootstrapResult(point, ci, level, method, n_boot,
                           list(strata) if strata else None, missing_strata, replicates)


# ------------------------------------------------------------------ Problem (intermediates)


def _check_problem(p):
    if not isinstance(p, Problem):
        raise EngineError([_diag("X001", "`problem` must be a Problem (see compile_model())")])
    return p


class Problem:
    """A compiled problem: response types, P, alpha, LP (spec §6)."""

    def __init__(self, model, compile_result, options):
        self.model = model
        self.compile = compile_result
        self.options = options

    def response_types(self, full=False):
        """One row per LP column (or per unmerged type with `full=True`). Spec §6."""
        import pandas as pd

        rt = self.compile["response_types"]
        types = rt.get("types") or []
        variables = [v["variable"] for v in rt.get("variables") or []]
        rows = []
        for i, t in enumerate(types):
            row = {"name": t["name"], "label": t["name"], "name_1x": t.get("name_1x"),
                   "merged_column": (t.get("merged_column") if t.get("merged_column") is not None else i) + 1}
            for j, v in enumerate(variables):
                row[v] = t["functions"][j] + 1
            rows.append(row)
        df = pd.DataFrame(rows)
        # R make.unique over c(name, label, name_1x, merged_column, "members", vars):
        # first occurrences keep their name, later duplicates get ".1", ".2", ...
        seen = {"members"}
        new_cols = []
        for c in df.columns:
            base, k = c, 0
            while c in seen:
                k += 1
                c = f"{base}.{k}"
            new_cols.append(c)
            seen.add(c)
        df.columns = new_cols
        if not full:
            cols_all = list(self.compile["column_names"])
            if len(rows):
                groups = {}
                for i, r in enumerate(rows):
                    groups.setdefault(r["merged_column"], []).append(i)
                members = []
                new_rows = []
                for mc in sorted(groups):
                    idxs = groups[mc]
                    members.append(df.iloc[idxs].copy())
                    nr = {}
                    for c in df.columns:
                        vals = [rows[i][c] for i in idxs]
                        nr[c] = vals[0] if len(set(vals)) == 1 else None
                    nr["name"] = cols_all[mc - 1]
                    new_rows.append(nr)
                df = pd.DataFrame(new_rows)
                df["members"] = members
        df.attrs["functions"] = rt.get("variables")
        return df

    def p_matrix(self, type="P", exact=False):
        """The P matrix (rows: observables, cols: response types). Spec §6."""
        import numpy as np

        if type not in ("P", "Pstar", "Lambda"):
            raise EngineError([_diag("X001", f"unknown type {type!r}")])
        c = self.compile
        p = c["P"]
        rows, cols = list(p["rows"]), list(p["columns"])
        nr, nc = len(rows), len(cols)
        m = np.zeros((nr, nc), dtype=float)
        for e in p.get("entries") or []:
            m[e[0], e[1]] = 1.0
        if type == "P":
            if exact:
                out = np.zeros((nr, nc), dtype=object)
                out[m != 0] = Fraction(1)
                out[m == 0] = Fraction(0)
                return out
            return m
        lam = c["Lambda"]
        blocks = lam["row_block"]
        marg = list(lam["left_marginals"])
        weights = [("1" if blk is None else marg[blk]) for blk in blocks]
        if type == "Lambda":
            out = np.zeros((nr, nr), dtype=object)
            for i, w in enumerate(weights):
                out[i, i] = w
            return out
        out = np.zeros((nr, nc), dtype=object)
        for j in range(nc):
            for i in np.nonzero(m[:, j])[0]:
                out[i, j] = weights[i]
        return out

    def objective(self, exact=False, full=False):
        """The query as a linear form in q: constant, alpha, total, terms. Spec §6."""
        o = self.compile["objective_full"] if full else self.compile["objective"]
        if o is None:
            return None
        cols = list(self.compile["P_full"]["columns"] if full else self.compile["column_names"])
        total = _num_map(dict(zip(cols, o["alpha"])), exact)
        constant = _num(o["constant"], exact)
        alpha = {k: (v - constant if not exact else v - constant) for k, v in total.items()}
        terms = [{"coefficient": _num(t["coefficient"], exact),
                  "probability": t["probability"],
                  "indicator": list(t["indicator"])} for t in o.get("terms") or []]
        return {"constant": constant, "alpha": alpha, "total": total, "terms": terms}

    def lp(self, exact=False, side="lower"):
        """The primal bounds LP in exact rationals. Spec §6."""
        import numpy as np

        if side not in ("lower", "upper"):
            raise EngineError([_diag("X001", f"unknown side {side!r}")])
        out = _call("lp", model=self.model.json, side=side,
                    options={"merge_columns": bool(self.options.get("merge_columns", True))})
        var_names = list(out["variable_names"])
        row_names = list(out["row_names"])

        def mat(rows, nrows_expected):
            if not rows:
                return np.zeros((0, len(var_names)), dtype=object)
            a = np.array(rows, dtype=object)
            return a

        a_eq = mat(out["A_eq"], len(row_names))
        a_ineq = mat(out["A_ineq"], 0)
        if exact:
            from fractions import Fraction as F

            conv = lambda a: np.vectorize(lambda x: F(str(x)))(a) if a.size else a
            a_eq, a_ineq = conv(a_eq), conv(a_ineq)
        else:
            conv = lambda a: np.vectorize(_rat_to_float)(a) if a.size else a.astype(float)
            a_eq, a_ineq = conv(a_eq), conv(a_ineq)
        out["A_eq"], out["A_ineq"] = a_eq, a_ineq
        out["objective"] = _num_map(dict(zip(var_names, out["objective"])), exact)
        out["b_eq_parameters"] = [_num_map(x, exact) for x in out["b_eq_parameters"]]
        out["b_ineq_parameters"] = [_num_map(x, exact) for x in out["b_ineq_parameters"]]
        out["row_names"] = row_names
        out["variable_names"] = var_names
        out["observables"] = list(out["observables"])
        return out

    def dual_vertices(self, side="lower", exact=True):
        """Dual vertices of one side, with the bound term each maps to. Spec §6."""
        import numpy as np

        if side not in ("lower", "upper"):
            raise EngineError([_diag("X001", f"unknown side {side!r}")])
        m = _call("matrices", model=self.model.json, options=self.options)
        d = m["dual"][side]
        coords = list(d["coordinates"])
        v = d.get("vertices") or []
        arr = np.array(v, dtype=object).reshape(len(v), len(coords)) if v else np.zeros((0, len(coords)), dtype=object)
        if not exact:
            arr = np.vectorize(_rat_to_float)(arr) if arr.size else arr.astype(float)
        return {
            "coordinates": coords, "vertices": arr,
            "term_of_vertex": [None if i is None else i + 1 for i in d["term_of_vertex"]],
            "hrep": d.get("hrep"), "rays": d.get("rays"), "lines": d.get("lines"),
        }

    def observable_constraints(self):
        m = _call("matrices", model=self.model.json, options=self.options)
        oc = m.get("observable_constraints") or {}
        return {"constraints": m.get("bounds", {}).get("observable_constraints"),
                "hrep": oc.get("hrep"), "facets": oc.get("facets"),
                "equations": oc.get("equations")}

    def explain(self):
        """Every intermediate in one dict (spec §6)."""
        return _call("matrices", model=self.model.json, options=self.options)

    def __repr__(self):
        c = self.compile
        return (f"<Problem {c.get('model_hash', '?')} "
                f"({c.get('sizes', {}).get('n_response_types', '?')} response types)>")


def compile_model(m, hyperarc=False, merge_columns=True):
    """Compile a model into the LP problem (spec §6)."""
    _check_model(m)
    options = {"hyperarc": bool(hyperarc), "merge_columns": bool(merge_columns)}
    res = _call("compile", model=m.json, options=options)
    return Problem(m, res, options)


# ------------------------------------------------------------------ checks (spec §§1-2)


def check_model(m, merge_columns=True):
    """Graph and Condition checks, without solving. Returns ok/diagnostics/sides/size/only_r."""
    _check_model(m)
    out = _call_raw("check", model=m.json, exact=True)
    if out.get("ok"):
        result, diags = out["result"], out.get("diagnostics") or []
    else:
        result, diags = {}, out.get("diagnostics") or []
    df = _diagnostics_df(diags)
    return {
        "ok": not any(df["severity"] == "error") if len(df) else True,
        "diagnostics": df,
        "sides": {"left": list((result.get("sides") or {}).get("left") or []),
                  "right": list((result.get("sides") or {}).get("right") or [])},
        "size": result.get("size"),
        "only_r": result.get("only_r"),
    }


def sides(m, alternatives=False):
    """Side partition of a model (spec §1)."""
    _check_model(m)
    c = _call("check", model=m.json, exact=True, alternatives=bool(alternatives))
    out = {"left": list(c["sides"]["left"]), "right": list(c["sides"]["right"]),
           "origin": c.get("side_origin")}
    if alternatives:
        import pandas as pd

        alts = c.get("alternatives") or []
        out["alternatives"] = pd.DataFrame([{
            "left": ",".join(a["left"]), "right": ",".join(a["right"]),
            "n_right": len(a["right"]),
            "n_response_types": (a.get("size") or {}).get("n_response_types"),
            "log10_response_types": (a.get("size") or {}).get("log10_response_types"),
            "n_observables": (a.get("size") or {}).get("n_observables"),
        } for a in alts])
    out["diagnostics"] = _diagnostics_df(c.get("diagnostics"))
    return out


def model_used(m):
    """The model actually used (merged latents, added confounding). Spec §1."""
    _check_model(m)
    return _call("compile", model=m.json, options={"merge_columns": True})["model_used"]


def model_size(m):
    """Estimated |q| and |p| before compiling. Spec §1."""
    _check_model(m)
    return _call("check", model=m.json)["size"]


def parse_query(text, model=None):
    """Parse a query (spec §2). Returns canonical/ast/resolved/diagnostics."""
    req = {"text": str(text), "start": "query"}
    if model is not None:
        _check_model(model)
        req["model"] = model.json
    out = _call_raw("parse", **req)
    if not out.get("ok"):
        raise EngineError(out.get("diagnostics") or [])
    result = out["result"]
    result["diagnostics"] = _diagnostics_df(result.get("diagnostics"))
    return result


def parse_constraint(text, model=None):
    """Parse a constraint (spec §2)."""
    req = {"text": str(text), "start": "constraint"}
    if model is not None:
        _check_model(model)
        req["model"] = model.json
    out = _call_raw("parse", **req)
    if not out.get("ok"):
        raise EngineError(out.get("diagnostics") or [])
    result = out["result"]
    result["diagnostics"] = _diagnostics_df(result.get("diagnostics"))
    return result


def canonical_query(text):
    """`print(parse(text))`: the canonical spelling of a query (spec §2)."""
    out = parse_query(text)
    if out.get("canonical") is None:
        raise EngineError(out["diagnostics"].to_dict("records") or
                          [_diag("X001", "cannot parse the query")])
    return out["canonical"]


def expand_query(m):
    """Shorthand expansion + path completion of the model's query (spec §2)."""
    _check_model(m)
    return _call("query_paths", model=m.json)["expanded"]


def check_query(m):
    """Admissibility (OnlyR) of the query: a DataFrame, diagnostics in `.attrs`. Spec §2."""
    import pandas as pd

    _check_model(m)
    c = check_model(m)
    rows = []
    for t in c["only_r"] or []:
        if str(t.get("path", "")).startswith("/observation/"):
            continue
        rows.append({"path": t.get("path"), "term": t.get("term", 0) + 1,
                     "text": t.get("text"), "expanded": t.get("expanded"),
                     "holds": t.get("holds"), "syntactic": bool(t.get("syntactic"))})
    df = pd.DataFrame(rows, columns=["path", "term", "text", "expanded", "holds", "syntactic"])
    df.attrs["diagnostics"] = c["diagnostics"]
    return df


def intervention_paths(m):
    """Interventional matrices of the query: term/event/variable/path/level. Spec §2."""
    import pandas as pd

    _check_model(m)
    rows = _call("query_paths", model=m.json, paths=True)["paths"]
    return pd.DataFrame(rows, columns=["term", "event", "variable", "path", "level"])


def shorthands():
    """The shorthand expansions (spec §2)."""
    import pandas as pd

    return pd.DataFrame({
        "name": ["ATE", "CDE", "NDE", "NIE", "PNS"],
        "arguments": ["X -> Y", "X -> Y | M1 = m1, ..., Mk = mk", "X -> Y via M1, ..., Mk",
                      "X -> Y via M1, ..., Mk", "X -> Y"],
        "expansion": [
            "(p{Y(X = t) = y} - p{Y(X = c) = y})",
            "(p{Y(X = t, M1 = m1, ..., Mk = mk) = y} - p{Y(X = c, M1 = m1, ..., Mk = mk) = y})",
            "(p{Y(X = t, M1(X = r), ..., Mk(X = r)) = y} - p{Y(X = c, M1(X = r), ..., Mk(X = r)) = y})",
            "(p{Y(X = r, M1(X = t), ..., Mk(X = t)) = y} - p{Y(X = r, M1(X = c), ..., Mk(X = c)) = y})",
            "(p{Y(X = t) = y; Y(X = c) = y0})",
        ],
        "options": ["treat = 1, control = 0, level = 1",
                    "treat = 1, control = 0, level = 1",
                    "treat = 1, control = 0, level = 1, ref = control",
                    "treat = 1, control = 0, level = 1, ref = treat",
                    "treat = 1, control = 0, level = 1, level0 = 0"],
    })


# ------------------------------------------------------------------ certificates


class Certificates:
    """Exact certificates of every bound term (spec §7): validity + sharpness."""

    def __init__(self, validity, sharpness, unattained, bounds=None, witnesses=None):
        self.validity = validity
        self.sharpness = sharpness
        self.unattained = unattained
        self.bounds = bounds
        self.witnesses = witnesses

    def __repr__(self):
        if self.witnesses is not None:
            return f"<Certificates {len(self.witnesses)} witnesses at the given distribution>"
        return (f"<Certificates {len(self.validity)} validity, "
                f"{len(self.sharpness)} sharpness>")


def _model_of(x):
    if isinstance(x, Bounds):
        if x.model is None:
            raise EngineError([_diag("X001",
                                     "this bound result does not carry its model (it was read from JSON): "
                                     "re-solve it, or pass a Problem")])
        return x.model
    if isinstance(x, Problem):
        return x.model
    if isinstance(x, Model):
        return x
    raise EngineError([_diag("X001", "expected a Model, Problem or Bounds")])


def _side_list(side):
    if isinstance(side, str):
        side = [side]
    side = list(side)
    if any(s not in ("lower", "upper") for s in side) or not side:
        raise EngineError([_diag("X001", '`side` must be "lower", "upper" or both')])
    return side


def certificates(x, side=("lower", "upper"), witnesses=True, exact=True):
    """Exact certificates of every bound term (spec §7)."""
    import pandas as pd

    side = _side_list(side)
    m = _model_of(x)
    res = _call("certificates", model=m.json,
                bounds=x.result if isinstance(x, Bounds) else None,
                side=side, witnesses=bool(witnesses),
                options=x.options if isinstance(x, Problem) else None)
    validity = pd.DataFrame([{
        "bound": v["bound"], "term": v["term"] + 1,
        "dual": _num_map(v["dual"], exact),
    } for v in res.get("validity") or []], columns=["bound", "term", "dual"])
    sharpness = pd.DataFrame([{
        "bound": v["bound"], "term": v["term"] + 1, "method": v.get("method"),
        "at": _num_map(v["at"], exact), "primal": _num_map(v["primal"], exact),
    } for v in res.get("sharpness") or []], columns=["bound", "term", "method", "at", "primal"])
    una = res.get("unattained") or []
    unattained = pd.DataFrame([{"bound": v["bound"], "term": v["term"] + 1} for v in una],
                              columns=["bound", "term"])
    return Certificates(validity, sharpness, unattained, _new_bounds(res["bounds"], m))


def certify_at(x, probs, side=("lower", "upper"), exact=True):
    """Certificates at the user's data: witnesses for the active terms (spec §7)."""
    import pandas as pd

    side = _side_list(side)
    m = _model_of(x)
    b = x if isinstance(x, Bounds) else None
    res = _call_at("certificates", m, probs, names_from=b or m, extra={
        "side": side, "bounds": b.result if b else None,
        "options": x.options if isinstance(x, Problem) else None,
    })
    w = res.get("witnesses") or []
    witnesses = pd.DataFrame([{
        "side": v["side"], "term": v["term"] + 1,
        "at": _num_map(v["at"], exact), "q": _num_map(v["q"], exact),
    } for v in w], columns=["side", "term", "at", "q"])
    return Certificates(pd.DataFrame(columns=["bound", "term", "dual"]),
                        pd.DataFrame(columns=["bound", "term", "method", "at", "primal"]),
                        pd.DataFrame(columns=["bound", "term"]),
                        _new_bounds(res["bounds"], m), witnesses=witnesses)


def verify_certificate(cert, probs=None):
    """Re-check certificates exactly. Returns True, or a DataFrame of problems (spec §7)."""
    import pandas as pd

    if isinstance(cert, Bounds):
        if cert.model is None:
            raise EngineError([_diag("X001",
                                     "the bound result does not carry its model: re-solve it, "
                                     "or verify a Problem")])
        if cert.result.get("certificates") is None:
            raise EngineError([_diag("X001",
                                     "the bound result has no certificates: "
                                     "solve(..., certificates=True)")])
        out = _call_raw("verify", bounds=cert.result, model=cert.model.json)
        if out["result"].get("ok"):
            return True
        return _diagnostics_df(out["result"].get("problems"))
    if isinstance(cert, Certificates):
        b = cert.bounds
        if b is None or b.model is None:
            raise EngineError([_diag("X001", "certificate has no model")])

        def rat_map(m):
            return {k: _rat(v) for k, v in (m or {}).items()}

        point = cert.witnesses is not None
        sh = cert.witnesses if point else cert.sharpness
        val = cert.validity
        witnesses = []
        for i in range(len(sh)):
            row = sh.iloc[i]
            witnesses.append({
                "bound": row["side"] if point else row["bound"], "term": int(row["term"]) - 1,
                "method": "restricted_lp",
                "at": rat_map(_probs_json(probs, b) if (point and probs is not None) else row["at"]),
                "primal": rat_map(row["q"] if point else row["primal"]),
            })
        validity = [{"bound": val.iloc[i]["bound"], "term": int(val.iloc[i]["term"]) - 1,
                     "dual": rat_map(val.iloc[i]["dual"])} for i in range(len(val))]
        if not witnesses and not validity:
            return pd.DataFrame([{"code": "C401", "message": "no certificate rows"}])
        res = _call("verify", model=b.model.json, bounds=b.result, point=point,
                    selected={"validity": validity, "sharpness": witnesses})
        return True if res.get("ok") else _diagnostics_df(res.get("problems"))
    raise EngineError([_diag("X001", "`cert` must be a Bounds or Certificates object")])


# ------------------------------------------------------------------ export


_EXPORT_FORMATS = ("latex", "mathml", "markdown", "text", "json",
                   "r", "python", "js", "stan", "julia")
_EXPORT_OPTS = ("name", "prob", "notation", "env", "standalone", "uppercase",
                "style", "order", "math")


def export(b, format, file=None, **opts):
    """Bounds as text or code (spec §8). Returns the text, or `file` when given."""
    _check_bounds(b)
    if format not in _EXPORT_FORMATS:
        raise EngineError([_diag("X001", f"unknown format {format!r} "
                                         f"(expected one of {_EXPORT_FORMATS})")])
    unknown = set(opts) - set(_EXPORT_OPTS)
    if unknown:
        raise EngineError([_diag("X001", f"unknown export options: {', '.join(sorted(unknown))}")])
    if opts.get("order") is not None:
        opts["order"] = [str(x) for x in opts["order"]]
    bounds_json = to_json(b, pretty=False) if format == "json" else b.json
    res = _call("export", bounds=bounds_json, format=format, options=opts)
    text = res["text"]
    if file is not None:
        with open(file, "wb") as fh:
            fh.write(text.encode("utf-8"))
        return file
    return text


def latex(b, prob="P", **opts):
    """LaTeX for the bounds (spec §8)."""
    return export(b, "latex", prob=prob, **opts)


def export_lp(problem, format, file=None, side="lower", at=None, exact=True):
    """Export the LP: cdd_ine, lrs, mps, lp or json (spec §8)."""
    _check_problem(problem)
    if format not in ("cdd_ine", "lrs", "mps", "lp", "json"):
        raise EngineError([_diag("X001", f"unknown LP format {format!r}")])
    if side not in ("lower", "upper"):
        raise EngineError([_diag("X001", f"unknown side {side!r}")])
    if format == "json" and not exact and file is None:
        return problem.lp(side=side)
    req = {"op": "export_lp", "model": problem.model.json, "format": format, "side": side,
           "options": {"merge_columns": bool(problem.options.get("merge_columns", True))}}
    if at is not None:
        req["at"] = _probs_json(at, problem.model)
    out = _call(**req)
    text = out["text"]
    if file is not None:
        with open(file, "wb") as fh:
            fh.write(text.encode("utf-8"))
        return file
    return text


# ------------------------------------------------------------------ simulation


def _check_sample_size(n, name):
    if not isinstance(n, int) or isinstance(n, bool) or n < 1:
        raise EngineError([_diag("X001", f"`{name}` must be a positive integer")])


def _sampling_problem(m):
    problem = compile_model(m)
    if problem.compile.get("constraint_rows"):
        raise EngineError([_diag("X105",
                                 "simulation does not support additional linear probability constraints")])
    return problem


def _full_p(problem):
    import numpy as np

    p = problem.compile["P_full"]
    rows, cols = list(p["rows"]), list(p["columns"])
    m = np.zeros((len(rows), len(cols)))
    for e in p.get("entries") or []:
        m[e[0], e[1]] = 1.0
    return rows, m


def _simplex_draw(k, sampler, rng):
    import numpy as np

    if sampler is None:
        u = rng.standard_exponential(k)  # 1.x: rdirichlet(k, 1) = normalised Exp(1)
    else:
        u = np.asarray(sampler(k), dtype=float)
    if u.shape != (k,):
        raise EngineError([_diag("X001", f"the sampler returned {u.size} values, expected {k}")])
    if not np.all(np.isfinite(u)) or np.any(u < 0) or not np.isfinite(u.sum()) or u.sum() == 0:
        raise EngineError([_diag("X001",
                                 "the sampler must return non-negative finite weights with positive finite sum")])
    return u / u.sum()


def sample_distribution(m, n=1, sampler=None, seed=None):
    """Random observable distribution from a model (spec §9). Returns a DataFrame."""
    import numpy as np
    import pandas as pd

    _check_model(m)
    _check_sample_size(n, "n")
    problem = _sampling_problem(m)
    rows, P = _full_p(problem)
    rng = np.random.default_rng(seed)
    q = np.array([_simplex_draw(P.shape[1], sampler, rng) for _ in range(n)])
    return pd.DataFrame(q @ P.T, columns=rows)


def sample_distribution_rational(m, n=1, denominator=1000, sampler=None, seed=None):
    """Exact rational version of `sample_distribution` (spec §9)."""
    import math

    import numpy as np
    import pandas as pd

    _check_model(m)
    _check_sample_size(n, "n")
    _check_sample_size(denominator, "denominator")
    problem = _sampling_problem(m)
    rows, P = _full_p(problem)
    k = P.shape[1]
    rng = np.random.default_rng(seed)
    out = np.zeros((n, len(rows)), dtype=object)
    for r in range(n):
        u = _simplex_draw(k, sampler, rng)
        q = np.floor(denominator * u)
        if q.sum() == 0:
            q[int(np.argmax(u))] = 1
        tot = int(q.sum())
        for j in range(len(rows)):
            num = int(q[P[j] != 0].sum())
            if num == 0:
                out[r, j] = "0"
            else:
                g = math.gcd(num, tot)
                out[r, j] = f"{num // g}/{tot // g}"
    return pd.DataFrame(out, columns=rows)


def simulate_bounds(m, b=None, n_sim=1000, sampler=None, seed=None):
    """Simulate the bounds: truth, bounds, width, coverage (spec §9)."""
    import numpy as np
    import pandas as pd

    _check_model(m)
    _check_sample_size(n_sim, "n_sim")
    problem = _sampling_problem(m)
    if b is None:
        b = solve(m)
    _check_bounds(b)
    if b.provenance.get("model_hash") != m.model_hash():
        raise EngineError([_diag("X001", "`b` was not solved for `m`")])
    if problem.compile.get("objective_full") is None:
        raise EngineError([_diag("X001", "the model has no query, so there is nothing to simulate")])
    rng = np.random.default_rng(seed)
    k = problem.compile["P_full"]["n_cols"]
    q = np.array([_simplex_draw(k, sampler, rng) for _ in range(n_sim)])
    rows = _call("simulate", model=m.json, bounds=b.json,
                 draws=[list(map(float, r)) for r in q])["rows"]
    return pd.DataFrame([{"truth": r["truth"], "lower": r["lower"], "upper": r["upper"],
                          "width": r["width"], "covered": bool(r["covered"])} for r in rows])


def random_model(n_vars=4, max_levels=2, seed=None, edge_prob=0.4, latent_prob=0.3):
    """A random model: the differential-testing generator (spec §9)."""
    import random as _random

    rng = _random.Random(seed)
    n_vars = int(n_vars)
    if n_vars < 2:
        raise EngineError([_diag("X001", "`n_vars` must be at least 2")])
    nm = [f"V{i + 1}" for i in range(n_vars)]
    lv = [rng.randint(2, max_levels) for _ in range(n_vars)]
    stmts = []
    for i in range(n_vars - 1):
        for j in range(i + 1, n_vars):
            if rng.random() < edge_prob:
                stmts.append(f"{nm[i]} -> {nm[j]}")
    if not any(s.endswith(f"-> {nm[-1]}") for s in stmts):
        stmts.append(f"{nm[-2]} -> {nm[-1]}")
    if n_vars >= 3 and rng.random() < latent_prob:
        a, b = sorted(rng.sample(range(n_vars), 2))
        stmts.append("{" + nm[a] + ", " + nm[b] + "}")
    stmts += [nm[i] if lv[i] == 2 else f"{nm[i]}[{lv[i]}]" for i in range(n_vars)]
    return model("; ".join(stmts), query=f"ATE({nm[0]} -> {nm[-1]})")


# ------------------------------------------------------------------ covariates (spec §10)


def condition_bounds(b, covariate, level=0):
    """The base bound with every observable conditioned on `covariate = level` (§10)."""
    _check_bounds(b)
    res = _call("condition_bounds", bounds=b.json, covariate=_cov_name(covariate), level=int(level))
    return _new_bounds(res, b.model)


def _cov_name(covariate):
    if not isinstance(covariate, str) or not covariate:
        raise EngineError([_diag("X001", "`covariate` must be a single variable name")])
    return covariate


def average_bounds(b, covariate=None, levels=None, *, predictions=None, weights=None):
    """Covariate-averaged bounds (§10). Two forms share the name.

    * Discrete S, `average_bounds(b, covariate, levels)`: the symbolic bound
      `Lbar = sum_s p(S=s) L_s`, a bound of kind `average` (bound-result schema 1.1) that
      `evaluate`, `bootstrap` and `export` accept like any other bound.
    * Predictions, `average_bounds(b, predictions)` (a DataFrame as the second argument, or
      `predictions=`): the numeric average `n^-1 sum_i L(p_hat(. | S_i))`, i.e.
      `average_bounds_predicted`.
    """
    _check_bounds(b)
    if covariate is not None and not isinstance(covariate, str):
        predictions, covariate = covariate, None
    if predictions is not None:
        if covariate is not None or levels is not None:
            raise EngineError([_diag("X001", "give either `predictions` or (`covariate`, `levels`), not both")])
        return average_bounds_predicted(b, predictions, weights=weights)
    if covariate is None or levels is None:
        raise EngineError([_diag("X001", "give `covariate` and `levels` (discrete S) or "
                                         "`predictions` (fitted p(. | S_i))")])
    if weights is not None:
        raise EngineError([_diag("X001", "`weights` apply to predictions only")])
    if isinstance(levels, bool) or not isinstance(levels, numbers.Integral) or levels < 1:
        raise EngineError([_diag("X001", "`levels` must be a positive integer")])
    res = _call("average_bounds", bounds=b.json, covariate=_cov_name(covariate), levels=int(levels))
    return _new_bounds(res, b.model)


class DiscreteAverage:
    """Result of `average_bounds_discrete`: the symbolic average, its estimate and the bootstrap."""

    def __init__(self, bounds, estimate, bootstrap):
        self.bounds = bounds
        self.estimate = estimate
        self.bootstrap = bootstrap

    def __repr__(self):
        e = self.estimate
        return (f"<DiscreteAverage lower={e.lower[0]:.6g} upper={e.upper[0]:.6g}"
                f"{' bootstrap' if self.bootstrap is not None else ''}>")


def _cov_codes(s, covariate):
    import numpy as np
    import pandas as pd

    if isinstance(s.dtype, pd.CategoricalDtype):
        s = s.cat.codes
    vals = np.asarray(s)
    if vals.dtype.kind not in "iuf" or np.isnan(vals.astype(float)).any() or (vals < 0).any() \
            or (vals != np.floor(vals)).any():
        raise EngineError([_diag("X001", f"covariate {covariate!r} must hold zero-based integer "
                                         "levels (or be categorical)")])
    return vals.astype(int)


def average_bounds_discrete(b, covariate, data, levels=None, n_boot=0, level=0.95,
                            method="percentile", seed=None, strata=None):
    """Discrete covariate: symbolic average, estimate and bootstrap in one call (§10).

    A wrapper over the symbolic average of `average_bounds`: builds `Lbar = sum_s p(S=s) L_s`,
    evaluates it at `data` (one row per unit, the base variables plus the covariate column) and
    optionally bootstraps over rows. The estimate equals
    `average_bounds_predicted(b, stratified_predictions(b, data, covariate))`.
    """
    import pandas as pd

    _check_bounds(b)
    covariate = _cov_name(covariate)
    if not isinstance(data, pd.DataFrame) or covariate not in data.columns:
        raise EngineError([_diag("X001", "`data` must be a DataFrame with a column named by `covariate`")])
    data = data.copy()
    data[covariate] = _cov_codes(data[covariate], covariate)
    if levels is None:
        levels = int(data[covariate].max()) + 1
    avg = average_bounds(b, covariate, levels)
    try:
        est = evaluate(avg, data=data)
    except EngineError as e:
        import re

        miss = re.search(r"no value for observable (\w+)", str(e))
        if miss:
            raise EngineError([_diag("E001", f"no observations in the conditioning stratum needed for "
                                             f"{miss.group(1)}: every level of `{covariate}` with data "
                                             "needs observations at each value of the base bound's "
                                             "conditioning variables")]) from None
        raise
    boot = None
    if n_boot > 0:
        boot = bootstrap(avg, data=data, n_boot=n_boot, level=level, method=method, seed=seed,
                         strata=strata)
    return DiscreteAverage(avg, est, boot)


def stratified_predictions(b, data, covariate):
    """Per-unit observable probabilities estimated within each unit's own stratum S = S_i (§10).

    Use as the `fit` of `bootstrap_averaged` when S is discrete; its `average_bounds_predicted`
    equals the symbolic average of `average_bounds` at the data. Returns a DataFrame with one
    row per unit and one column per observable of `b`.
    """
    import numpy as np
    import pandas as pd

    _check_bounds(b)
    covariate = _cov_name(covariate)
    if not isinstance(data, pd.DataFrame) or covariate not in data.columns:
        raise EngineError([_diag("X001", "`data` must be a DataFrame with a column named by `covariate`")])
    ids = b.observables
    s = data[covariate].to_numpy()
    out = np.full((len(data), len(ids)), np.nan)
    rest = data.drop(columns=[covariate])
    for lv in pd.unique(s):
        rows = np.flatnonzero(s == lv)
        p = observable_probs(b, data=rest.iloc[rows])
        out[rows, :] = [float(p[nm]) for nm in ids]
    return pd.DataFrame(out, columns=ids, index=data.index)


class _AvgPrep:
    """What a numeric evaluation needs from a plain affine bound, extracted once."""

    def __init__(self, b):
        import numpy as np

        r = b.result
        lo, up = r.get("lower") or {}, r.get("upper") or {}
        if lo.get("kind") == "average" or up.get("kind") == "average":
            raise EngineError([_diag("X001", "`b` is already covariate-averaged; give the base bound "
                                             "(without S)")])
        if r.get("parameters"):
            raise EngineError([_diag("X001", "bounds with free parameters are not supported here; "
                                             "fix the parameters first")])
        obs = r.get("observables") or {}
        self.ids = list(obs)
        self.display = [str(o.get("display") or "") for o in obs.values()]
        pos = {nm: i for i, nm in enumerate(self.ids)}

        def affine(items):
            const = np.array([float(Fraction(str(t.get("constant", "0")))) for t in items])
            coef = np.zeros((len(self.ids), len(items)))
            for j, t in enumerate(items):
                for nm, v in (t.get("coefficients") or {}).items():
                    coef[pos[nm], j] = float(Fraction(str(v)))
            return const, coef

        self.lower = affine(lo.get("terms") or [])
        self.upper = affine(up.get("terms") or [])
        self.lower_kind = lo.get("kind")
        self.upper_kind = up.get("kind")
        cons = r.get("observable_constraints") or []
        self.con_const, self.con_coef = affine(cons)
        self.con_eq = np.array([c.get("relation") == "==" for c in cons], dtype=bool)
        # Same strata as the engine's probability check: (event variable set, conditioning set,
        # intervention). Groups recorded as normalized must sum to one; every stratum to at most one.
        def tag(d):
            return ",".join(f"{k}={d[k]}" for k in sorted(d or {}))

        strata = {}
        for i, o in enumerate(obs.values()):
            key = (",".join(sorted(o.get("event") or {})), tag(o.get("given")), tag(o.get("do")))
            strata.setdefault(key, []).append(i)
        self.strata = list(strata.values())
        ext = r.get("extensions") or {}
        self.normalized = [[pos[nm] for nm in g] for g in ext.get("x-normalized-observable-groups") or []]


def _avg_matrix(b, prep, predictions, check, tol):
    import numpy as np
    import pandas as pd

    if isinstance(predictions, dict):
        predictions = pd.DataFrame(predictions)
    if isinstance(predictions, np.ndarray) or not isinstance(predictions, pd.DataFrame) \
            or predictions.shape[1] == 0:
        raise EngineError([_diag("X001", "`predictions` must be a DataFrame (or a dict of columns) "
                                         "with one column per observable")])
    nm = _translate_names(b, [str(c) for c in predictions.columns])
    nm = [prep.ids[prep.display.index(x)] if x in prep.display else x for x in nm]
    if len(set(nm)) != len(nm):
        raise EngineError([_diag("X001", "`predictions` has duplicate observable columns")])
    unknown = [x for x in nm if x not in prep.ids]
    if unknown:
        raise EngineError([_diag("X001", "`predictions` has columns that are not observables of the "
                                         f"bound: {', '.join(unknown[:5])}")])
    missing = [x for x in prep.ids if x not in nm]
    if missing:
        raise EngineError([_diag("X001", f"`predictions` lacks observable columns: {', '.join(missing[:5])}")])
    try:
        P = predictions.to_numpy(dtype=float)
    except (TypeError, ValueError):
        raise EngineError([_diag("X001", "`predictions` columns must be numeric")]) from None
    P = P[:, [nm.index(x) for x in prep.ids]]
    if P.shape[0] == 0:
        raise EngineError([_diag("X001", "`predictions` has no rows")])
    if not np.isfinite(P).all():
        raise EngineError([_diag("X001", "`predictions` must be finite (no NaN)")])
    if check:
        if (P < -tol).any() or (P > 1 + tol).any():
            raise EngineError([_diag("X001", "`predictions` must be probabilities in [0, 1]")])
        for g in prep.normalized:
            s = P[:, g].sum(axis=1)
            bad = np.flatnonzero(np.abs(s - 1) > tol)
            if bad.size:
                raise EngineError([_diag("X001", "predicted probabilities of "
                                                 f"{', '.join(prep.ids[i] for i in g)} must sum to 1; "
                                                 f"row {int(bad[0]) + 1} sums to {s[bad[0]]:.8g} "
                                                 f"(tolerance {tol:g}). Pass `check=False` to skip "
                                                 "this check.")])
        for g in prep.strata:
            s = P[:, g].sum(axis=1)
            bad = np.flatnonzero(s > 1 + tol)
            if bad.size:
                raise EngineError([_diag("X001", "predicted probabilities of "
                                                 f"{', '.join(prep.ids[i] for i in g)} sum to more "
                                                 f"than 1; row {int(bad[0]) + 1} sums to "
                                                 f"{s[bad[0]]:.8g} (tolerance {tol:g}). Pass "
                                                 "`check=False` to skip this check.")])
    return P


def _eval_side(P, affine, kind):
    const, coef = affine
    M = P @ coef + const
    return M.max(axis=1) if kind == "max" else M.min(axis=1)


def _unit_bounds(prep, P, tol):
    import numpy as np

    valid = np.ones(P.shape[0], dtype=bool)
    if prep.con_coef.shape[1]:
        V = P @ prep.con_coef + prep.con_const
        ok = np.where(prep.con_eq, np.abs(V) <= tol, V >= -tol)
        valid = ok.all(axis=1)
    return (_eval_side(P, prep.lower, prep.lower_kind), _eval_side(P, prep.upper, prep.upper_kind),
            valid)


def _check_weights(weights, n):
    import numpy as np

    if weights is None:
        return np.ones(n)
    w = np.asarray(weights, dtype=float)
    if w.ndim != 1 or w.shape[0] != n or not np.isfinite(w).all() or (w < 0).any() or w.sum() <= 0:
        raise EngineError([_diag("X001", "`weights` must be one non-negative finite number per unit "
                                         "with a positive sum")])
    return w


class AveragedBounds:
    """Covariate-averaged bounds from fitted conditional probabilities (§10).

    `lower` and `upper` are `n^-1 sum_i L(p_hat(. | S_i))` (weighted if weights were given);
    `unit` is a DataFrame of the per-unit `lower`, `upper` and `valid` (the unit's predicted
    distribution satisfies the model's testable implications); `n_invalid` counts the units
    where it does not.
    """

    def __init__(self, lower, upper, n, weights, unit):
        self.lower = lower
        self.upper = upper
        self.n = n
        self.weights = weights
        self.unit = unit

    @property
    def n_invalid(self):
        return int((~self.unit["valid"]).sum())

    def __repr__(self):
        s = (f"<AveragedBounds n={self.n} lower={self.lower:.6g} upper={self.upper:.6g}"
             f"{f' ({self.n_invalid} invalid units)' if self.n_invalid else ''}>")
        return s


def average_bounds_predicted(b, predictions, weights=None, check=True, tol=1e-6):
    """Covariate-averaged bounds from fitted conditional probabilities (spec §10).

    `predictions` has one row per unit and one column per observable of `b`, named by the
    identifier form (`p_X_1_Y_0__Z_1`; the display form is accepted too): the fitted
    probability of that observable event at the unit's `S_i` (and, for observables with a
    conditioning set such as Z, conditional on it). With `check`, each unit's predictions must
    follow the engine's rules (as in `evaluate`): cells between 0 and 1; the groups recorded in the
    bound's `x-normalized-observable-groups` sum to one; and the cells of any one stratum (same
    event variables, conditioning set and `do()` intervention) sum to at most one, so cells of
    different marginal tables or experimental arms need not share a total. Returns an `AveragedBounds` holding
    `n^-1 sum_i L(p_hat(. | S_i))` and its upper counterpart, in double precision. With constant
    predictions the result equals the base bound at that distribution (`evaluate`).
    `weights` are optional non-negative unit weights (the average is weighted and normalized).
    """
    import pandas as pd

    _check_bounds(b)
    prep = _AvgPrep(b)
    P = _avg_matrix(b, prep, predictions, check, tol)
    w = _check_weights(weights, P.shape[0])
    lo, up, valid = _unit_bounds(prep, P, tol)
    wn = w / w.sum()
    unit = pd.DataFrame({"lower": lo, "upper": up, "valid": valid})
    return AveragedBounds(float(wn @ lo), float(wn @ up), P.shape[0], w, unit)


def bootstrap_averaged(b, data, fit, n_boot=1000, level=0.95, method="percentile", strata=None,
                       weights=None, seed=None, on_error="error", check=True, tol=1e-6, **fit_kwargs):
    """Bootstrap for covariate-averaged bounds (spec §10).

    Nonparametric bootstrap over the rows of `data` (a DataFrame) with the user's `fit` refit in
    every replicate: each replicate resamples units with replacement, calls
    `fit(data_star, **fit_kwargs)` and averages the bound over the returned predictions. The
    percentile (or `basic`) interval of the replicate lower bounds is the confidence interval for
    the lower bound, likewise for the upper bound (the convention of `bootstrap`).

    `fit(data)` must return the predictions for the rows of the DataFrame it is given, same rows
    and order: a DataFrame with one column per observable (see `average_bounds_predicted`).
    `strata` (column names) resamples within strata; `weights` is a column name or one weight per
    row, resampled with the rows. `on_error="skip"` drops failing replicates (counted in
    `n_failed`, with a warning) instead of stopping. Returns a `BootstrapResult` with `estimate`
    (the `AveragedBounds` at the original data) and `n_failed` added. The interval reflects
    sampling variability of the fitted model and of the S distribution, not misspecification.
    """
    import numpy as np
    import pandas as pd

    _check_bounds(b)
    prep = _AvgPrep(b)
    if method not in ("percentile", "basic"):
        raise EngineError([_diag("X001", f"unknown method {method!r}")])
    if on_error not in ("error", "skip"):
        raise EngineError([_diag("X001", f"unknown on_error {on_error!r}")])
    if not isinstance(data, pd.DataFrame) or len(data) == 0:
        raise EngineError([_diag("X001", "`data` must be a DataFrame with at least one row")])
    if not callable(fit):
        raise EngineError([_diag("X001", "`fit` must be callable: fit(data) -> predictions")])
    if isinstance(n_boot, bool) or not isinstance(n_boot, numbers.Integral) or n_boot < 1:
        raise EngineError([_diag("X001", "`n_boot` must be a positive integer")])
    if not (0 < level < 1):
        raise EngineError([_diag("X001", "`level` must be between 0 and 1")])
    strata = list(strata) if strata else None
    if strata and (any(s not in data.columns for s in strata) or data[strata].isna().any().any()):
        raise EngineError([_diag("X001", "`strata` must name non-missing columns of `data`")])
    if isinstance(weights, str) and weights in data.columns:
        weights = data[weights].to_numpy()
    n = len(data)
    w = _check_weights(weights, n)
    rng = np.random.default_rng(seed)

    def run(d, wd):
        preds = fit(d, **fit_kwargs)
        if isinstance(preds, dict):
            preds = pd.DataFrame(preds)
        if not isinstance(preds, pd.DataFrame) or len(preds) != len(d):
            got = len(preds) if hasattr(preds, "__len__") else type(preds).__name__
            raise EngineError([_diag("X001", "`fit` must return one row of predictions per row of "
                                             f"its data ({len(d)}), got {got}")])
        P = _avg_matrix(b, prep, preds.reset_index(drop=True), check, tol)
        lo, up, valid = _unit_bounds(prep, P, tol)
        wn = wd / wd.sum()
        return float(wn @ lo), float(wn @ up), lo, up, valid

    lo0, up0, ulo, uup, uvalid = run(data.reset_index(drop=True), w)
    estimate = AveragedBounds(lo0, up0, n, w, pd.DataFrame({"lower": ulo, "upper": uup, "valid": uvalid}))
    if strata:
        groups = [np.asarray(ix) for ix in data.groupby(strata, sort=False).indices.values()]
    else:
        groups = [np.arange(n)]
    lo = np.full(n_boot, np.nan)
    up = np.full(n_boot, np.nan)
    errors = []
    for r in range(n_boot):
        idx = np.concatenate([g[rng.integers(0, len(g), len(g))] for g in groups])
        d = data.iloc[idx].reset_index(drop=True)
        try:
            lo[r], up[r], *_ = run(d, w[idx])
        except Exception as e:  # the user's fit may raise anything
            if on_error == "error":
                raise EngineError([_diag("X001", f"bootstrap replicate {r + 1} failed: {e}")]) from e
            errors.append(str(e))
    defined = ~np.isnan(lo)
    n_failed = int((~defined).sum())
    if n_failed:
        warnings.warn(f"{n_failed} of {n_boot} bootstrap replicates failed and were dropped "
                      f"(first error: {errors[0]})", stacklevel=2)
    if not defined.any():
        raise EngineError([_diag("X001", "every bootstrap replicate failed")])
    a = (1 - level) / 2
    qs = np.quantile(lo[defined], [a, 1 - a])
    qu = np.quantile(up[defined], [a, 1 - a])
    if method == "basic":
        qs = 2 * lo0 - qs[::-1]
        qu = 2 * up0 - qu[::-1]
    ci = {"lower": {"lo": float(qs[0]), "hi": float(qs[1])},
          "upper": {"lo": float(qu[0]), "hi": float(qu[1])}}
    res = BootstrapResult({"lower": lo0, "upper": up0}, ci, level, method, n_boot, strata, None,
                          pd.DataFrame({"lower": lo, "upper": up, "defined": defined}))
    res.estimate = estimate
    res.n_failed = n_failed
    return res


class CovariateBounds:
    """cm (marginal), ca (averaged) and co (optimal) side by side, with audits (§10).

    Attributes: `covariate`, `role`, `levels`, `cm`, `ca` (`Bounds`), `co` (`Bounds` or `None`),
    `co_status` (`"available"`, `"unavailable"` or `"not_applicable"` for an ancillary covariate), `co_label`, `co_diagnostics`, `co_reason`, `hint`,
    `at_data`, `audit`, `verdicts`, `notes` and `raw`, the engine result. `result["audit"]`
    also works (the raw dict).
    """

    def __init__(self, raw):
        co = raw.get("co") or {}
        self.raw = raw
        self.covariate = raw.get("covariate")
        self.role = raw.get("role")
        self.levels = raw.get("levels")
        self.cm = _new_bounds(raw["cm"])
        self.ca = _new_bounds(raw["ca"])
        self.co_status = co.get("status", "unavailable")
        self.co = _new_bounds(co["result"]) if self.co_status == "available" else None
        self.co_label = co.get("label")
        self.co_diagnostics = co.get("diagnostics")
        self.co_reason = co.get("reason")
        self.hint = raw.get("hint")
        self.at_data = raw.get("at_data")
        self.audit = raw.get("audit")
        self.verdicts = raw.get("verdicts")
        self.notes = raw.get("notes")

    def __getitem__(self, key):
        return self.raw[key]

    def get(self, key, default=None):
        return self.raw.get(key, default)

    def __contains__(self, key):
        return key in self.raw

    def __repr__(self):
        def size(b):
            def side(s):
                r = b.result.get(s) or {}
                return (f"{len(r.get('strata') or [])} strata" if r.get("kind") == "average"
                        else f"{len(r.get('terms') or [])} terms")
            return f"lower {side('lower')}, upper {side('upper')}"

        lines = [f"Covariate {self.covariate} ({self.role} role, {self.levels} levels)",
                 f"  cm (marginal): {size(self.cm)}", f"  ca (averaged): {size(self.ca)}",
                 "  co (optimal):  " + (f"{self.co_label}, {size(self.co)}" if self.co is not None
                                        else "not applicable (ancillary role: no S-augmented model)"
                                        if self.co_status == "not_applicable"
                                        else f"unavailable ({self.co_reason or 'see co_diagnostics'})")]
        lines += [f"  - {v}" for v in (self.verdicts or {}).values()]
        return "\n".join(lines)


def _cov_data(data, counts):
    """Data/counts -> the engine's table (`{"rows": ...}` / `{"counts": ...}`) over the observed variables."""
    import pandas as pd

    if data is not None and counts is not None:
        raise EngineError([_diag("X001", "give at most one of `data` and `counts`")])
    if isinstance(data, dict):
        return data
    if data is not None:
        return {"rows": _table_json(data, None, None)}
    if counts is not None:
        frame, weight = _counts_frame(counts, None) if isinstance(counts, pd.DataFrame) else (counts, None)
        return {"counts": _table_json(frame, weight, None)}
    return None


def covariate_bounds(m, covariate, role=None, data=None, levels=None, samples=200, seed=1,
                     base=None, counts=None):
    """cm (marginal), ca (averaged), co (optimal) side by side, with audits (§10).

    Implemented through the engine's `covariates` call (`co_cov::api::covariates`).
    Two ways to specify the model: *placed* (`m` is the S-augmented model containing `covariate`;
    give the base model without S as `base`, or it is derived by deleting S) and *ancillary* (`m`
    is the base model without S and `levels` gives the number of levels of S; only cm and ca). The
    role follows from whether `m` contains the covariate; `role` is checked against it if given.
    `data` (a DataFrame of units over the observed variables including S, or an engine table) or
    `counts` compare the bounds at data. co is computed only when the S-augmented model is
    admissible in 2.0; otherwise `co_status == "unavailable"` with the engine's diagnostics.
    Returns a `CovariateBounds`.
    """
    _check_model(m)
    covariate = _cov_name(covariate)
    in_model = covariate in [v["name"] for v in m.document.get("variables", [])]
    if role is not None:
        if role not in ("placed", "ancillary"):
            raise EngineError([_diag("X001", "`role` must be 'placed' or 'ancillary'")])
        if (role == "placed") != in_model:
            raise EngineError([_diag("X001", f"role {role!r} does not match the model: it "
                                             f"{'contains' if in_model else 'does not contain'} "
                                             f"the covariate {covariate!r}")])
    if not in_model and levels is None:
        raise EngineError([_diag("X001", "`levels` (the number of levels of the covariate) is "
                                         "required when the model does not contain it")])
    req = {"api_version": "1", "op": "covariates",
           "model": json.loads(m.json), "covariate": covariate,
           "samples": int(samples), "seed": int(seed)}
    if base is not None:
        _check_model(base)
        req["base"] = json.loads(base.json)
    if levels is not None:
        req["levels"] = int(levels)
    table = _cov_data(data, counts)
    if table is not None:
        req["data"] = table
    out = _call_raw(**req)
    if not out.get("ok"):
        raise EngineError(out.get("diagnostics") or [])
    return CovariateBounds(out["result"])


def audit_covariate(m, covariate, probs=None, n_sample=100, seed=1, **kwargs):
    """Prop. 2 sharpness audit and validity audit (§10): the `audit` of `covariate_bounds`.

    `probs` is an optional joint distribution over the observed variables including S (a
    DataFrame with one column per variable and a `prob` column); the engine then also compares cm,
    ca and co at it. Other keyword arguments go to `covariate_bounds` (`base`, `levels`).
    """
    return covariate_bounds(m, covariate, counts=probs, samples=n_sample, seed=seed,
                            **kwargs).audit


# ------------------------------------------------------------------ IO (spec §11)


def _read_text(path):
    import os

    if not os.path.exists(path):
        raise EngineError([_diag("X001", f"no such file: {path}")])
    with open(path, encoding="utf-8") as fh:
        return fh.read()


def read_cobound(path):
    """Read a `.cobound` project file. (§11)"""
    res = _call("model", model=_read_text(path))
    doc = _doc_normalize(json.loads(res["document_json"]))
    return Model(doc, res["document_json"], res["model_hash"], res)


def read_cobound_text(text):
    res = _call("model", model=text)
    doc = _doc_normalize(json.loads(res["document_json"]))
    return Model(doc, res["document_json"], res["model_hash"], res)


def write_cobound(m, path):
    """Write a `.cobound` project file (canonical 2-space JSON). (§11)"""
    _check_model(m)
    with open(path, "wb") as fh:
        fh.write((m.json + "\n").encode("utf-8"))
    return path


def _read_bound_result(parsed, text):
    b = Bounds(parsed, text, None)
    ext = (parsed.get("extensions") or {}).get("x-causaloptim2-r-encoding") or {}
    if ext.get("names_1x"):
        b.names_1x = dict(ext["names_1x"])
    return b


def read_bounds(path):
    """Read a bound-result JSON file. (§11)"""
    txt = _read_text(path)
    parsed = json.loads(txt)
    if parsed.get("schema_version") is None or "lower" not in parsed or "upper" not in parsed:
        raise EngineError([_diag("X001", f"{path} is not a bound-result JSON file")])
    return _read_bound_result(parsed, txt)


def write_bounds(b, path):
    """Write a bound-result JSON file. (§11)"""
    _check_bounds(b)
    with open(path, "wb") as fh:
        fh.write((to_json(b) + "\n").encode("utf-8"))
    return path


def to_json(x, pretty=True):
    """Model or bounds as JSON text. (§11)"""
    if isinstance(x, Model):
        return x.json if pretty else json.dumps(x.document, indent=2)
    if isinstance(x, Bounds):
        result = json.loads(json.dumps(x.result))
        enc = _variable_encoding(x)
        if enc:
            ext = {"variables": enc}
            if x.names_1x:
                ext["names_1x"] = dict(x.names_1x)
            result.setdefault("extensions", {})["x-causaloptim2-r-encoding"] = ext
        return json.dumps(result, indent=2 if pretty else None)
    raise EngineError([_diag("X001", "`x` must be a Model or Bounds")])


def from_json(text):
    """Model or bounds from JSON text, dispatched on content. (§11)"""
    parsed = json.loads(text)
    if "variables" in parsed and "schema_version" in parsed:
        return read_cobound_text(text)
    if "lower" in parsed and "upper" in parsed:
        return _read_bound_result(parsed, text)
    raise EngineError([_diag("X001", "the JSON is neither a .cobound model nor a bound result")])


def model_hash(m):
    """The SHA-256 hash of the canonical model JSON. (§11)"""
    _check_model(m)
    return m.hash


def parameter_names_1x(b):
    """1.x parameter names mapped to 2.0 observables (§11)."""
    _check_bounds(b)
    return b.parameter_names_1x()


# ------------------------------------------------------------------ 1.x conversion


def _names_1x_for(m):
    """1.x parameter names of a model's observables (R `.co_names_1x_for`)."""
    c = _call("compile", model=m.json, options={"merge_columns": True})
    left = list(c["sides"]["left"])
    right = list(c["sides"]["right"])
    order = [v["name"] for v in m.document["variables"]]
    levels = {v["name"]: v["levels"] for v in m.document["variables"]}
    if any(k > 10 for k in levels.values()):
        return None
    out = {}
    for obs_id in c["observables"]:
        parts = obs_id.split("__")

        def parse_part(txt):
            if not txt:
                return {}
            bits = txt.split("_")
            if bits and bits[0] == "p":
                bits = bits[1:]
            if len(bits) % 2:
                return None
            return {bits[i]: int(bits[i + 1]) for i in range(0, len(bits), 2)}

        ev = parse_part(parts[0])
        gi = parse_part(parts[1]) if len(parts) > 1 else {}
        if ev is None or gi is None or any(k.startswith("do_") for k in list(ev) + list(gi)):
            return None
        out["p" + "".join(str(ev[v]) for v in right if v in ev)
            + "_" + "".join(str(gi[v]) for v in left if v in gi)] = obs_id
    if len(set(out)) != len(out):
        return None
    return out


def _1x_renames(observed):
    reserved = {"p", "ATE", "CDE", "NDE", "NIE", "PNS", "via"}
    out = {}
    used = []
    for nm in observed:
        new = nm
        if not re.fullmatch(r"[A-Za-z][A-Za-z0-9]*", new) or len(new) > 64 or new in reserved:
            new = re.sub(r"[^A-Za-z0-9]", "", new)
            if not re.match(r"[A-Za-z]", new):
                new = "V" + new
            stem = new[:64]
            new = stem
            i = 1
            while new in reserved or new in used or new in observed:
                suffix = f"V{i}"
                new = stem[:64 - len(suffix)] + suffix
                i += 1
        used.append(new)
        if new != nm:
            out[nm] = new
    return out


def _1x_rename(text, renames):
    if not renames or text is None:
        return text
    for old, new in renames.items():
        text = re.sub(rf"(?<![A-Za-z0-9_]){re.escape(old)}(?![A-Za-z0-9_])", new, text)
    return text


def from_causaloptim(graph, effectt=None, constraints=None):
    """Convert a causaloptim 1.x analysis (spec §11).

    `graph` is a 1.x-style edge list (`"Z -+ X, X -+ Y, Ur -+ X, Ur -+ Y"`, with
    `Ul`/`Ur` vertices becoming latent sets), a graph string, or a dict exported
    by R `to_json(from_causaloptim(...))` (a `.cobound` document). `effectt` is
    the 1.x effect string; the Python form does not do R's legacy query
    rewriting (that lives in R's `from_causaloptim` on 1.x objects) -- the
    effect is used as given, and `renames`/`rewrites`/`names_1x` are attached.
    """
    if isinstance(graph, dict):
        doc = graph.get("document", graph)
        m = _new_model(_doc_normalize(doc))
        m.renames = dict(graph.get("renames") or {})
        m.rewrites = dict(graph.get("rewrites") or {})
        m.query_1x = effectt
        m.names_1x = _names_1x_for(m)
        return m
    if not isinstance(graph, str):
        raise EngineError([_diag("X001",
                                 "`graph` must be a 1.x-style edge list string or a dict "
                                 "from R to_json(from_causaloptim(...))")])
    if effectt is None:
        raise EngineError([_diag("X001", "no effect: pass `effectt`")])
    # 1.x edge list: "Z -+ X, X -+ Y, Ur -+ X, Ur -+ Y"
    txt = graph.strip()
    if "-+" in txt:
        pairs = [p.strip() for p in txt.split(",") if p.strip()]
        edges, latent_children = [], {}
        order, seen = [], set()
        for pair in pairs:
            bits = [b.strip() for b in pair.split("-+")]
            if len(bits) != 2:
                raise EngineError([_diag("X001", f"cannot read the 1.x edge {pair!r}")])
            a, b = bits
            for nm in (a, b):
                if nm not in seen:
                    seen.add(nm)
                    order.append(nm)
            if a.startswith("U"):
                latent_children.setdefault(a, []).append(b)
            else:
                edges.append({"from": a, "to": b})
        observed = [nm for nm in order if not nm.startswith("U")]
        renames = _1x_renames(observed)
        rename = lambda nm: renames.get(nm, nm)
        doc = _doc(
            variables=[{"name": rename(nm), "levels": 2} for nm in observed],
            edges=[{"from": rename(e["from"]), "to": rename(e["to"])} for e in edges],
            latent_sets=[{"members": [rename(x) for x in kids]}
                         for kids in latent_children.values() if len(kids) >= 2],
            query=_1x_rename(effectt, renames),
            constraints=[_1x_rename(s, renames) for s in constraints] if constraints else None,
            metadata={"citation": "Converted from causaloptim 1.x by causaloptim2::from_causaloptim()"},
        )
        m = _new_model(doc)
        m.renames = renames
        m.rewrites = {"query_1x": effectt, "query_2x": doc.get("query"), "changed": False}
        m.query_1x = effectt
        m.names_1x = _names_1x_for(m)
        return m
    # otherwise treat as a 2.0 graph string
    m = model(graph, query=effectt, constraints=constraints)
    m.query_1x = effectt
    m.names_1x = _names_1x_for(m)
    return m


# ------------------------------------------------------------------ module-level inspection


def variables(m):
    _check_model(m)
    return m.variables


def edges(m):
    _check_model(m)
    return m.edges


def latent_sets(m):
    _check_model(m)
    return m.latent_sets


def monotone_edges(m):
    _check_model(m)
    return m.monotone_edges


def constraints(m):
    _check_model(m)
    return m.constraints
