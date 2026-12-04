"""Check spec/examples/balke-pearl.bound.json against a fresh causaloptim 1.1.0 run.

Usage: python spec/tools/check_balke_pearl.py
Needs R with causaloptim 1.1.0, igraph and jsonlite (runs
`Rscript spec/tools/causaloptim1x_result.R balke_pearl`). Standard library only.

Compares, as sets after canonical normalization (term order and printing
ignored, proposal §4.1): the lower terms, the upper terms, the observable
dictionary, and the testable observable constraints.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from fractions import Fraction
from pathlib import Path

SPEC = Path(__file__).resolve().parent.parent


def norm_form(f: dict, relation: str | None = None):
    coefs = tuple(sorted((k, Fraction(v)) for k, v in f["coefficients"].items() if Fraction(v) != 0))
    return (relation, Fraction(f["constant"]), coefs)


def parse_1x_constraint(text: str, lookup: dict):
    """'-1 * p00_0 + 1 * p10_1 <= 0'  ->  normalized `const + sum >= 0` form."""
    m = re.fullmatch(r"\s*(.*?)\s*<=\s*(-?\d+)\s*", text)
    if not m:
        raise ValueError(f"unexpected 1.x observable constraint: {text!r}")
    lhs, b = m.group(1), Fraction(m.group(2))
    coefs = {}
    for a, name in re.findall(r"(-?\d+)\s*\*\s*(p[0-9_]+)", lhs):
        coefs[lookup[name]] = coefs.get(lookup[name], 0) - Fraction(a)   # b - a.p >= 0
    return (">=", b, tuple(sorted((k, v) for k, v in coefs.items() if v != 0)))


def main() -> int:
    out = subprocess.run(["Rscript", str(SPEC / "tools" / "causaloptim1x_result.R"), "balke_pearl"],
                         capture_output=True, text=True, check=True).stdout
    r = json.loads(out)
    mine = json.loads((SPEC / "examples" / "balke-pearl.bound.json").read_text(encoding="utf-8"))
    ok = True

    for side in ("lower", "upper"):
        a = {norm_form(t) for t in r[side]["terms"]}
        b = {norm_form(t) for t in mine[side]["terms"]}
        same = a == b and r[side]["kind"] == mine[side]["kind"] and len(mine[side]["terms"]) == len(b)
        print(f"{side}: 1.1.0 {len(a)} terms, example {len(b)} terms, equal sets: {same}")
        ok &= same

    lookup = {o["name1x"]: sym for sym, o in r["observables"].items()}
    obs_r = {sym: (tuple(sorted(o["event"].items())), tuple(sorted((o["given"] or {}).items())))
             for sym, o in r["observables"].items()}
    obs_m = {sym: (tuple(sorted(o["event"].items())), tuple(sorted(o["given"].items())))
             for sym, o in mine["observables"].items()}
    same = obs_r == obs_m
    print(f"observables: {len(obs_r)} vs {len(obs_m)}, equal: {same}")
    ok &= same

    a = {parse_1x_constraint(t, lookup) for t in r["observable_constraints_1x"]}
    b = {norm_form(c, c["relation"]) for c in mine["observable_constraints"]}
    same = a == b
    print(f"observable constraints: 1.1.0 {len(a)}, example {len(b)}, equal sets: {same}")
    ok &= same

    print(f"causaloptim {r['causaloptim_version']}: example", "MATCHES" if ok else "DIFFERS")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
