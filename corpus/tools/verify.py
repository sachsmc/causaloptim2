#!/usr/bin/env python3
"""Exact verification of the golden corpus from the JSON files alone (no R).

Usage:  python corpus/tools/verify.py [corpus/cases/<id>.expected.json ...]

For every `ok` case it checks, with fractions.Fraction:

  1. the stored bound terms equal the terms re-derived from the stored dual
     vertices and the parameter symbols;
  2. every stored vertex is feasible for the dual problem (R^T y <= c0 for the
     lower bound, >= c0 for the upper bound) and satisfies the stored
     H-representation;
  3. at every stored sample point and extra point, max(lower terms) and
     min(upper terms) reproduce the stored `lower` / `upper` exactly, and the
     stored active-term indices are exactly the terms attaining them;
  4. every sample point satisfies the observable constraints exactly (the
     stored flag agrees);
  5. the number of lower/upper terms is consistent.

For `expected_error` cases it checks the note and that no bounds are stored.
Exit status 0 = everything holds.
"""
import json
import re
import sys
from fractions import Fraction
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
F = Fraction


def q(s):
    return F(s)


def term_value(term, p):
    v = q(term["constant"])
    for sym, c in term["coefficients"].items():
        v += q(c) * p[sym]
    return v


def term_key(t):
    return (q(t["constant"]), tuple(sorted((s, q(c)) for s, c in t["coefficients"].items())))


def parse_1x(expr, name_to_symbol):
    """Parse a 1.x printed affine term such as '-1 + p00_0 - 2p10_1' (verification only)."""
    s = expr.replace(" ", "")
    const = F(0)
    coefs = {}
    for tok in re.findall(r"[+-]?[^+-]+", s):
        sign = -1 if tok.startswith("-") else 1
        tok = tok.lstrip("+-")
        m = re.fullmatch(r"(\d*)(p[0-9_]+)?", tok)
        if not m:
            raise ValueError(f"cannot parse {expr!r}")
        num = int(m.group(1)) if m.group(1) else 1
        if m.group(2):
            sym = name_to_symbol[m.group(2)]
            coefs[sym] = coefs.get(sym, F(0)) + sign * num
        else:
            const += sign * num
    return const, {k: v for k, v in coefs.items() if v != 0}


def check_case(path):
    d = json.loads(path.read_text())
    cid = d["case"]
    errs = []
    params = d["parameters"]
    syms = [x["symbol"] for x in params]
    if d["status"] == "expected_error":
        if "bounds" in d or "dual" in d:
            errs.append("expected_error case stores bounds")
        if not d.get("expected_error", {}).get("note") and d["expected_error"]["stage"] != "create_linearcausalproblem":
            errs.append("missing note")
        points = d["sample_points"]
        for pt in points:
            p = dict(zip(syms, map(q, pt["p"])))
            if not pt["satisfies_observable_constraints"]:
                errs.append("sample point flagged infeasible")
            if sum(1 for _ in p) != len(syms):
                errs.append("bad point length")
        return cid, errs, {"points": len(points), "terms": 0}

    # 1. terms from vertices
    for side, opt, kind in (("lower", "min", "max"), ("upper", "max", "min")):
        verts = d["dual"][opt]["vertices"]
        if d["bounds"][side]["kind"] != kind:
            errs.append(f"{side}: kind != {kind}")
        terms = d["bounds"][side]["terms"]
        if len(verts) != len(terms) or d["dual"][opt]["n_vertices"] != len(verts):
            errs.append(f"{side}: vertex/term count mismatch")
        for y, t in zip(verts, terms):
            exp_const = q(y[0])
            coefs = {s: q(c) for s, c in zip(syms, y[1:]) if q(c) != 0}
            got = {s: q(c) for s, c in t["coefficients"].items()}
            if q(t["constant"]) != exp_const or got != coefs:
                errs.append(f"{side}: term does not match vertex {y}")
                break
        if d["bounds"]["n_terms"][side] != len(terms):
            errs.append(f"{side}: n_terms wrong")

    # 1b. cross-check against the strings 1.x prints (verification only; the stored terms
    #     are derived from the exact vertices)
    n2s = {x["name_1x"]: x["symbol"] for x in params}
    for side in ("lower", "upper"):
        exprs = d["bounds"]["expressions_1x"][side]
        terms = d["bounds"][side]["terms"]
        for e, t in zip(exprs, terms):
            const, coefs = parse_1x(e, n2s)
            got = {s: q(c) for s, c in t["coefficients"].items()}
            if const != q(t["constant"]) or coefs != got:
                errs.append(f"{side}: 1.x string '{e.strip()}' differs from the stored term")
                break

    # 1c. the F2 hand-checked example for the Balke-Pearl case
    if cid == "iv_ate" and (ROOT / "spec" / "examples" / "balke-pearl.bound.json").exists():
        ex = json.loads((ROOT / "spec" / "examples" / "balke-pearl.bound.json").read_text())
        for side in ("lower", "upper"):
            a = {term_key(t) for t in ex[side]["terms"]}
            b = {term_key(t) for t in d["bounds"][side]["terms"]}
            if a != b:
                errs.append(f"{side}: differs from spec/examples/balke-pearl.bound.json")

    # 2. dual feasibility from R, c0 and from the stored H-representation
    R = [[q(x) for x in row] for row in d["R"]]
    c0 = [q(x) for x in d["c0"]]
    nrow, ncol = len(R), len(c0)
    for opt in ("min", "max"):
        for y in d["dual"][opt]["vertices"]:
            yv = [q(x) for x in y]
            if len(yv) != nrow:
                errs.append(f"{opt}: vertex length")
                break
            for j in range(ncol):
                s = sum(R[i][j] * yv[i] for i in range(nrow))
                if (opt == "min" and s > c0[j]) or (opt == "max" and s < c0[j]):
                    errs.append(f"{opt}: vertex infeasible for R^T y vs c0 at column {j}")
                    break
        for row in d["dual"][opt]["hrep"]["rows"]:
            lin, b, a = q(row[0]), q(row[1]), [q(x) for x in row[2:]]
            for y in d["dual"][opt]["vertices"]:
                v = b + sum(ai * q(yi) for ai, yi in zip(a, y))
                if (lin == 1 and v != 0) or v < 0:
                    errs.append(f"{opt}: vertex violates the stored H-representation")
                    break
            else:
                continue
            break

    # 3 + 4. sample points, extra points, observable constraints
    oc_rows = d["observable_constraints"]["rows"]
    pts = list(d["sample_points"]) + list(d.get("extra_points", []))
    for k, pt in enumerate(pts):
        p = dict(zip(syms, map(q, pt["p"])))
        lo_vals = [term_value(t, p) for t in d["bounds"]["lower"]["terms"]]
        up_vals = [term_value(t, p) for t in d["bounds"]["upper"]["terms"]]
        lo, up = max(lo_vals), min(up_vals)
        if lo != q(pt["lower"]) or up != q(pt["upper"]):
            errs.append(f"point {k}: lower/upper differ: {lo}/{up} vs {pt['lower']}/{pt['upper']}")
        if [i for i, v in enumerate(lo_vals) if v == lo] != pt["lower_active_terms"]:
            errs.append(f"point {k}: lower_active_terms wrong")
        if [i for i, v in enumerate(up_vals) if v == up] != pt["upper_active_terms"]:
            errs.append(f"point {k}: upper_active_terms wrong")
        ok = True
        for r in oc_rows:
            s = sum(q(c) * p[sym] for sym, c in r["coefficients"].items())
            if (r["relation"] == "eq" and s != q(r["bound"])) or (r["relation"] == "le" and s > q(r["bound"])):
                ok = False
                break
        if ok != pt["satisfies_observable_constraints"]:
            errs.append(f"point {k}: satisfies_observable_constraints flag wrong (exact result {ok})")
        if sum(q(x) for x in pt["p"]) <= 0:
            errs.append(f"point {k}: empty distribution")
    n_sample = len(d["sample_points"])
    if n_sample != 20:
        errs.append(f"expected 20 sample points, found {n_sample}")
    if any(not pt["satisfies_observable_constraints"] for pt in d["sample_points"]):
        errs.append("a seeded sample point violates the observable constraints")
    return cid, errs, {"points": len(pts), "terms": len(d["bounds"]["lower"]["terms"]) + len(d["bounds"]["upper"]["terms"])}


def main(argv):
    files = [Path(a) for a in argv] or sorted((ROOT / "corpus" / "cases").glob("*.expected.json"))
    bad = 0
    n_points = n_terms = 0
    for f in files:
        cid, errs, stat = check_case(f)
        n_points += stat["points"]
        n_terms += stat["terms"]
        if errs:
            bad += 1
            print(f"FAIL  {cid}")
            for e in errs[:8]:
                print("      ", e)
        else:
            print(f"ok    {cid:26s} points={stat['points']:3d} terms={stat['terms']:4d}")
    print(f"{len(files) - bad}/{len(files)} cases verified exactly ({n_points} points, {n_terms} terms)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
