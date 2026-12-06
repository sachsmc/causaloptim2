"""Generate crates/co-query/tests/data/strings.json, the fixture of the co-query
integration tests.

For every input string it records the start symbol the reference recogniser
(spec/tools/ebnf.py, which reads spec/query-grammar.ebnf directly) derives it
from, or "reject", and the reference canonical printing. The Rust tests check
that co-query accepts/rejects exactly the same strings and prints them byte for
byte identically, and that every inventory and corpus string resolves.

Sources:
  * spec/tools/inventory-annotations.json: every distinct string of
    spec/syntax-inventory.md (schematic rows use their instance, typeset rows
    their ASCII form, exactly as extract_syntax.py does);
  * corpus/cases/*.cobound (query, constraints, variables), and the
    expected.json `query` of the cases without a .cobound (their latent nodes
    are added to the vocabulary with 2 levels, as in 1.x);
  * EXTRA below: hand-written strings covering the productions the 1.x strings
    do not use (shorthands, rationals, parameters, groups, typeset relations).

Standard library only. Run from anywhere:
    python3 crates/co-query/tools/gen_fixtures.py
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "spec" / "tools"))
import ebnf  # noqa: E402
from extract_syntax import normalize_typeset  # noqa: E402

OUT = ROOT / "crates" / "co-query" / "tests" / "data" / "strings.json"

EXTRA = [
    # rationals, signs, constants, groups
    "-p{Y = 1}",
    "+p{Y = 1}",
    "2 p{Y = 1}",
    "2*p{Y = 1}",
    "1/2 p{Y = 1} + 0.25*p{Y = 0}",
    "0.50*p{Y = 1}",
    ".5*p{Y = 1} - 3/6",
    "0.5/2*p{Y=1}",
    "1*p{Y=1}",
    "007*p{Y=1}",
    "1 - p{Y = 1}",
    "1/2*(p{Y(X = 1) = 1} - p{Y(X = 0) = 1})",
    "-(p{Y = 1} + 2*(p{X = 1} - 1))",
    "p{Y = 01}",
    "p{Y(X=1)=1}-p{Y(X=0)=1}+p{Y(X=1)=1}",
    # shorthands
    "ATE(X -> Y)",
    "ATE(X->Y;treat=2,control=1,level=0)",
    "2*ATE(X -> Y)",
    "CDE(X -> Y | M = 0)",
    "CDE(X->Y|M1=0,M2=1;level=1)",
    "NDE(X -> Y via M)",
    "NDE(X -> Y via M1, M2; ref = 1)",
    "NIE(X -> Y via M; treat = 2, ref = 0)",
    "PNS(X -> Y)",
    "PNS(X -> Y; level = 0, level0 = 1)",
    "ATE(X -> Y) - NDE(X -> Y via M)",
    "NDE(X->Yvia M)",
    "NIE(X -> Yviavia M, N)",
    "NDE(X -> Y via via, M)",
    # nesting and factual events
    "p{W3(W2(W1 = 0), W1 = 1) = 1; W2(W1 = 1) = 1}",
    "p{Y(X = 1) = 1; X = 1}",
    "p{Y(M(X(Z = 1)), X = 0) = 1}",
    "p{pX(Z=1)=1}",
    # parameters (syntactically valid in a query; Q108 is semantic)
    "p{Y = 1} - delta",
    # constraints
    "X(Z = 1) >= X(Z = 0)",
    "X(Z = 1) > X(Z = 0)",
    "X(Z = 1) < X(Z = 0)",
    "X(Z=1)=X(Z=0)",
    "X(Z=1)==1",
    "X(Z = 1) ≥ X(Z = 0)",
    "X(Z = 1) ≤ X(Z = 0)",
    "Y(X = 1, M = M) >= Y(X = 0, M = M)",
    "Y(M(X = 1), X = 1) >= Y(M(X = 0), X = 0)",
    "p{X(Z = 1) = 0; X(Z = 0) = 1} <= delta",
    "p{X(Z=1)=0;X(Z=0)=1}≤1/10",
    "ATE(X -> Y) >= 0",
    "-ATE(X -> Y) <= 1/2*delta + eps - 0.1",
    "2*p{Y = 1} = p{Y = 0}",
    "p{Y = 1} > delta",
    # rejected by the grammar
    "",
    "   ",
    "p{}",
    "p{Y(X = 1)}",
    "p{Y(X = 1) = 1",
    "p{Y(X = 1) = 1}}",
    "p{Y(X = 1) = 1} -",
    "p{Y(X = 1) = 1} p{Y = 1}",
    "p{Y(X = -1) = 1}",
    "p{Y(X = 1.5) = 1}",
    "p{Y(X = M) = 1}",
    "p{Y() = 1}",
    "p{Y(X == 1) = 1}",
    "p{Y = 1, X = 1}",
    "p{Y_1 = 1}",
    "2*3",
    "p{Y=1} * p{X=1}",
    "1 / 2 p{Y=1}",
    "1. p{Y=1}",
    "Y(X=1)",
    "ATE(X - > Y)",
    "ATE(X -> Y; foo = 1)",
    "CDE(X -> Y via M)",
    "NDE(X -> Y | M = 0)",
    "NDE(X -> via M)",
    "NDE(X -> Y via)",
    "NDE(X -> YviaM)",
    "X(Z=1) != X(Z=0)",
    "X(Z=1) >= ",
    "X(Z=1) >= Y",
    "X(Z=1) >= X(Z=0) >= 1",
    "X(Z=1) - X(Z=0) >= 0",
    "p{Y = 1} >= 0 + ",
    "p{Y(X = 1) = 1} − p{Y(X = 0) = 1}",
]


def classify(text: str):
    for start in ("query", "constraint"):
        tree = ebnf.parse(start, text)
        if tree is not None:
            return start, ebnf.print_canonical(tree, text)
    return "reject", None


def entry(source: str, text: str, vocab=None, expect=None):
    start, canon = classify(text)
    e = {"source": source, "text": text, "start": start, "canonical": canon}
    if expect is not None:
        e["expect"] = expect
    if vocab is not None:
        e["vocab"] = vocab
    return e


def main() -> int:
    out = []
    annot = json.loads((ROOT / "spec" / "tools" / "inventory-annotations.json").read_text(encoding="utf-8"))
    for raw, exp in annot["strings"].items():
        kind = exp["expect"]
        text = raw
        if kind == "schematic":
            text = exp["instance"]
        elif kind == "typeset":
            text = exp.get("ascii") or normalize_typeset(raw)
        want = exp["as"] if kind in ("typeset", "schematic") else kind
        out.append(entry("inventory", text, expect=want))

    cases = ROOT / "corpus" / "cases"
    for exp_path in sorted(cases.glob("*.expected.json")):
        case = exp_path.name.removesuffix(".expected.json")
        cob = cases / f"{case}.cobound"
        if cob.exists():
            doc = json.loads(cob.read_text(encoding="utf-8"))
            vocab = [[v["name"], v["levels"]] for v in doc["variables"]]
            query, constraints = doc["query"], doc.get("constraints", [])
        else:
            doc = json.loads(exp_path.read_text(encoding="utf-8"))
            vocab = [[v["name"], v["levels"]] for v in doc["model"]["variables"]]
            names = {v[0] for v in vocab}
            extra = doc["model"].get("latent_nodes", []) + doc.get("response_variables", [])
            for r in extra:
                if r not in names:
                    vocab.append([r, 2])
                    names.add(r)
            query, constraints = doc["query"]["effect"], doc["query"].get("constraints", [])
        out.append(entry(f"corpus/{case}/query", query, vocab, expect="query"))
        for i, c in enumerate(constraints):
            out.append(entry(f"corpus/{case}/constraints/{i}", c, vocab, expect="constraint"))

    for s in EXTRA:
        out.append(entry("extra", s))

    bad = [e for e in out if "expect" in e and e["expect"] != e["start"]]
    for e in bad:
        print("MISMATCH:", e, file=sys.stderr)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(out, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    n = {k: sum(1 for e in out if e["source"].startswith(k)) for k in ("inventory", "corpus", "extra")}
    print(f"wrote {OUT.relative_to(ROOT)}: {len(out)} strings {n}; mismatches: {len(bad)}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
