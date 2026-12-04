#!/usr/bin/env python3
"""Compare a backend's V-representation (.ext, cdd or lrs format) with rcdd's.

usage: compare.py <reference.ext> <candidate.ext>
Prints one JSON line:
  vertices/rays/lines   counts in the candidate (after de-duplication)
  exact                 identical generator sets: vertices equal as exact rational
                        vectors, rays equal after scaling to first |nonzero| = 1,
                        and the lines span the same space
  mod_lineality         identical after reducing every vertex/ray modulo the lineality
                        space (needed when a backend picks a different lineality basis
                        and hence a different, equally valid, vertex representative)
Stdlib only (fractions.Fraction), so it runs on any python3.
"""
import json
import sys
from fractions import Fraction


def read_ext(path):
    raw = [l.strip() for l in open(path) if l.strip()]
    # '*' starts a comment, except lrs's size line "***** d rational"
    lines = [l for l in raw if not l.startswith("*") or l.endswith("rational")]
    lin = set()
    i = 0
    while lines[i] != "begin":
        if lines[i].startswith("linearity"):
            t = lines[i].split()
            lin = {int(x) - 1 for x in t[2:]}
        i += 1
    m_tok = lines[i + 1].split()  # lrs writes "***** d rational" (m unknown up front)
    d = int(m_tok[1])
    rows = []
    for l in lines[i + 2:]:
        if l == "end" or l.startswith("end"):
            break
        t = l.split()
        if len(t) != d:  # lrs may emit trailing comments; ignore malformed lines
            continue
        rows.append([Fraction(x) for x in t])
    verts, rays, lns = [], [], []
    for k, r in enumerate(rows):
        if k in lin:
            lns.append(r[1:])
        elif r[0] != 0:
            verts.append(tuple(x / r[0] for x in r[1:]))
        else:
            rays.append(r[1:])
    return verts, rays, lns


def norm_ray(r):
    nz = next(x for x in r if x != 0)
    return tuple(x / abs(nz) for x in r)


def rref(vecs):
    """Reduced row echelon basis of span(vecs) and its pivot columns."""
    rows = [list(v) for v in vecs]
    piv = []
    r = 0
    ncol = len(rows[0]) if rows else 0
    for c in range(ncol):
        p = next((i for i in range(r, len(rows)) if rows[i][c] != 0), None)
        if p is None:
            continue
        rows[r], rows[p] = rows[p], rows[r]
        pv = rows[r][c]
        rows[r] = [x / pv for x in rows[r]]
        for i in range(len(rows)):
            if i != r and rows[i][c] != 0:
                f = rows[i][c]
                rows[i] = [a - f * b for a, b in zip(rows[i], rows[r])]
        piv.append(c)
        r += 1
    return rows[:r], piv


def reduce_mod(v, basis, piv):
    v = list(v)
    for b, c in zip(basis, piv):
        if v[c] != 0:
            f = v[c]
            v = [a - f * x for a, x in zip(v, b)]
    return tuple(v)


def main():
    ref, cand = sys.argv[1], sys.argv[2]
    rv, rr, rl = read_ext(ref)
    cv, cr, cl = read_ext(cand)
    rb, rp = rref(rl)
    cb, cp = rref(cl)
    same_lines = rb == cb and rp == cp
    exact = same_lines and set(rv) == set(cv) and {norm_ray(x) for x in rr} == {norm_ray(x) for x in cr}

    def modset(vs, rays):
        V = {reduce_mod(v, rb, rp) for v in vs}
        R = set()
        for r in rays:
            x = reduce_mod(r, rb, rp)
            if any(x):
                R.add(norm_ray(x))
        return V, R

    mod = same_lines and modset(rv, rr) == modset(cv, cr)
    out = {
        "candidate": cand,
        "vertices": len(set(cv)),
        "rays": len({norm_ray(x) for x in cr}),
        "lines": len(cb),
        "dup_rows": (len(cv) - len(set(cv))) + (len(cr) - len({norm_ray(x) for x in cr})),
        "ref_vertices": len(set(rv)),
        "ref_rays": len({norm_ray(x) for x in rr}),
        "exact": exact,
        "mod_lineality": mod,
    }
    print(json.dumps(out))
    sys.exit(0 if mod else 1)


if __name__ == "__main__":
    main()
