"""Reference implementation of the 2.0 path-completion rule
(spec/query-language.md section 5) for small examples.

Provides
  * term_from_tree / parse_term: counterfactual terms from query-grammar.ebnf;
  * evaluate(term, graph, r): the rule's semantics (do()-semantics of nested
    counterfactuals) for a response-function profile r;
  * pnf(term, graph): the parent-normal (expanded) form;
  * interventional_matrix(term, graph): the path-indexed matrix A of
    Sachs et al. (2023) section 4 / Lean `Query.Intervention`, evaluated by
    `hEval` (paths are lists of nodes from the variable's child down to the
    outcome, as in Lean);
  * heval(A, r, node, path): a transcription of Lean `Query.hEval`;
  * self-test (`python complete.py`): brute force over all binary response
    functions that evaluate == hEval(A) == evaluate(pnf) on the worked
    examples, and prints the expansions quoted in the spec.

Standard library only. Specification tool; the engine implementation is card E4.
"""

from __future__ import annotations

import itertools
import sys
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ebnf  # noqa: E402


# --------------------------------------------------------------------------
# Terms
# --------------------------------------------------------------------------

@dataclass
class Term:
    outcome: str
    # list of (var, kind, payload): kind "set" -> int level, "nested" -> Term
    args: list = field(default_factory=list)

    def vars(self):
        return [a[0] for a in self.args]

    def arg(self, v):
        for a in self.args:
            if a[0] == v:
                return a
        return None


def _kids(n, rule=None):
    return [c for c in n.children if isinstance(c, ebnf.Node) and (rule is None or c.rule == rule)]


def term_from_tree(node, src) -> Term:
    """node: a cf_term / rt_term Node."""
    ks = _kids(node)
    t = Term(src[ks[0].start:ks[0].end].strip())
    for a in ks[1:]:
        inner = _kids(a)[0]
        if inner.rule == "set_arg":
            v, lv = _kids(inner)
            t.args.append((src[v.start:v.end].strip(), "set", int(src[lv.start:lv.end])))
        elif inner.rule in ("nested_arg", "rt_nested"):
            sub = term_from_tree(_kids(inner)[0], src)
            t.args.append((sub.outcome, "nested", sub))
        else:
            raise ValueError("forall arguments are not handled by this tool")
    return t


def parse_term(text: str) -> Term:
    """Parse `V(args)` (a cf_term) via the grammar."""
    tree = ebnf.parse("query", f"p{{{text} = 0}}")
    if tree is None:
        raise ValueError(f"not a counterfactual term: {text!r}")
    cf = next(_find(tree, "cf_term"))
    return term_from_tree(cf, f"p{{{text} = 0}}")


def _find(n, rule):
    if isinstance(n, ebnf.Node):
        if n.rule == rule:
            yield n
        for c in n.children:
            yield from _find(c, rule)


def show(t: Term) -> str:
    parts = []
    for v, kind, pay in t.args:
        parts.append(f"{v} = {pay}" if kind == "set" else show(pay))
    return f"{t.outcome}({', '.join(parts)})" if parts else t.outcome


# --------------------------------------------------------------------------
# Semantics (rule P)
# --------------------------------------------------------------------------

def evaluate(t: Term, pa: dict, r: dict):
    """Value of counterfactual term t under response functions r.
    r[V] maps a tuple of parent values (in pa[V] order) to V's value."""
    return r[t.outcome](tuple(_h(P, t, pa, r) for P in pa[t.outcome]))


def _h(u, ctx: Term, pa, r):
    a = ctx.arg(u)
    if a is not None:
        if a[1] == "set":
            return a[2]
        return evaluate(a[2], pa, r)
    return r[u](tuple(_h(P, ctx, pa, r) for P in pa[u]))


# --------------------------------------------------------------------------
# Parent-normal form (expanded form)
# --------------------------------------------------------------------------

def _children(pa):
    ch = {v: [] for v in pa}
    for v, ps in pa.items():
        for p in ps:
            ch[p].append(v)
    return ch


def relevant(ctx: Term, target: str, pa) -> list:
    """Arguments of ctx whose variable has a directed path to target whose
    interior avoids every argument variable of ctx."""
    ch = _children(pa)
    blocked = set(ctx.vars())
    out = []
    for a in ctx.args:
        start = a[0]
        stack = [start]
        seen = {start}
        hit = False
        while stack and not hit:
            u = stack.pop()
            for w in ch[u]:
                if w == target:
                    hit = True
                    break
                if w in blocked or w in seen:
                    continue
                seen.add(w)
                stack.append(w)
        if hit:
            out.append(a)
    return out


def pnf(t: Term, pa) -> Term:
    """Parent-normal form: every argument is a parent of its term's outcome."""
    out = Term(t.outcome)
    for P in sorted(pa[t.outcome]):
        a = t.arg(P)
        if a is not None:
            out.args.append((P, "set", a[2]) if a[1] == "set" else (P, "nested", pnf(a[2], pa)))
            continue
        rel = relevant(t, P, pa)
        if rel:
            out.args.append((P, "nested", pnf(Term(P, list(rel)), pa)))
    return out


# --------------------------------------------------------------------------
# Interventional matrix A and Lean hEval
# --------------------------------------------------------------------------

def interventional_matrix(t: Term, pa) -> dict:
    """{(node, path_tuple): level} for every reachable forced entry.
    path_tuple lists nodes from node's child down to the outcome (Lean)."""
    A = {}

    def walk(u, path, ctx):
        # u is reached along `path` in context ctx (u != outcome of the top term
        # unless path == ()).
        for P in pa[u]:
            p2 = (u,) + path
            a = ctx.arg(P)
            if a is not None and a[1] == "set":
                A[(P, p2)] = a[2]
            elif a is not None:
                walk(P, p2, a[2])
            else:
                walk(P, p2, ctx)

    walk(t.outcome, (), t)
    return A


def heval(A: dict, r: dict, pa, node, path=()):
    """Transcription of Lean `CausalOptim.Query.hEval`."""
    if (node, path) in A:
        return A[(node, path)]
    return r[node](tuple(heval(A, r, pa, j, (node,) + path) for j in pa[node]))


# --------------------------------------------------------------------------
# 1.x completion (create_effect_vector), for documenting differences
# --------------------------------------------------------------------------

def matrix_1x(t: Term, pa) -> dict:
    """A as built by causaloptim 1.1.0 create_effect_vector: explicit paths
    from list_to_path, plus first-occurrence completion of all unlisted paths
    from each base variable to the outcome, triggered only when the outcome
    has a parent not named at the top level.

    1.1.0's find_all_paths() extends every path from the outcome up to a root
    and only then keeps the paths that start at `from`, so it finds paths only
    from base variables that are roots (no observed parents). A base variable
    with a parent gets no completion at all (spec/reports/path-completion.md,
    checked against 1.1.0 by spec/tools/path_completion_1x.R)."""
    explicit = []  # ordered (node, path, value)

    def lp(term, path):
        for v, kind, pay in term.args:
            p2 = (term.outcome,) + path
            if kind == "set":
                explicit.append((v, p2, pay))
            else:
                lp(pay, p2)

    lp(t, ())
    A = {}
    for v, p, val in explicit:
        A.setdefault((v, p), val)
    if set(pa[t.outcome]) - set(t.vars()):
        for base in dict.fromkeys(v for v, _, _ in explicit):
            if pa[base]:
                continue  # find_all_paths() returns nothing for a non-root base
            first = next(val for v, _, val in explicit if v == base)
            for path in _all_paths(base, t.outcome, pa):
                key = (base, tuple(path[1:]))
                if key not in A:
                    A[key] = first
    return A


def _all_paths(src, dst, pa):
    ch = _children(pa)
    out = []

    def dfs(u, acc):
        if u == dst:
            out.append(acc)
            return
        for w in ch[u]:
            dfs(w, acc + [w])

    dfs(src, [src])
    return out


# --------------------------------------------------------------------------
# Self-test
# --------------------------------------------------------------------------

def all_profiles(pa, levels=2):
    """All binary response-function profiles (small graphs only)."""
    names = list(pa)
    per_var = []
    for v in names:
        k = len(pa[v])
        inputs = list(itertools.product(range(levels), repeat=k))
        funcs = []
        for outs in itertools.product(range(levels), repeat=len(inputs)):
            table = dict(zip(inputs, outs))
            funcs.append(table)
        per_var.append(funcs)
    for combo in itertools.product(*per_var):
        yield {v: (lambda tab: (lambda args: tab[args]))(tab) for v, tab in zip(names, combo)}


GRAPHS = {
    "iv_mediator": {"Z": [], "X": ["Z"], "M": ["X"], "Y": ["M", "X"]},
    "mediator": {"X": [], "M": ["X"], "Y": ["M", "X"]},
    "iv": {"Z": [], "X": ["Z"], "Y": ["X"]},
    "chain_mediators": {"X": [], "M1": ["X"], "M2": ["M1", "X"], "Y": ["M2", "X"]},
    "paper_fig2": {"W1": [], "W2": ["W1"], "W3": ["W1", "W2"]},
}

EXAMPLES = [
    ("iv_mediator", "Y(X = 1)"),
    ("iv_mediator", "Y(M(X = 1), X = 1)"),
    ("mediator", "Y(X = 1)"),
    ("mediator", "Y(M(X = 0), X = 1)"),
    ("mediator", "Y(M(X = 0))"),
    ("mediator", "Y(M(X = 1, X = 1))"),
    ("iv", "Y(Z = 1)"),
    ("chain_mediators", "Y(M2(X = 0), X = 1)"),
    ("chain_mediators", "Y(X = 1)"),
    ("paper_fig2", "W3(W2(W1 = 0), W1 = 1)"),
    ("paper_fig2", "W3(W2 = 0, W1 = 1)"),
]


def main():
    ok = True
    for gname, text in EXAMPLES:
        pa = GRAPHS[gname]
        t = parse_term(text)
        e = pnf(t, pa)
        A = interventional_matrix(t, pa)
        A1 = matrix_1x(t, pa)
        agree_eval = agree_1x = True
        for r in all_profiles(pa):
            v = evaluate(t, pa, r)
            if v != heval(A, r, pa, t.outcome) or v != evaluate(e, pa, r):
                agree_eval = False
            if v != heval(A1, r, pa, t.outcome):
                agree_1x = False
        ok &= agree_eval
        a_txt = ", ".join(f"{n}@{'->'.join((n,) + p)}={val}" for (n, p), val in sorted(A.items()))
        print(f"[{gname}] {text}")
        print(f"    expanded (PNF): {show(e)}")
        print(f"    A (forced entries, node@path to outcome): {a_txt}")
        print(f"    evaluate == hEval(A) == evaluate(PNF) for all binary profiles: {agree_eval}")
        print(f"    same event as causaloptim 1.1.0 create_effect_vector completion: {agree_1x}")
    print("SELF-TEST", "PASSED" if ok else "FAILED")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
