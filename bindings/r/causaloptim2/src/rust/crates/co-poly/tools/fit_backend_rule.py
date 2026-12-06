#!/usr/bin/env python3
"""Fit the cddlib/lrslib selection rule of co_poly::choose (card P2) to benchmark data.

Usage: fit_backend_rule.py [--rule T,RHO,LIN] [--markdown] RUN.jsonl [RUN.jsonl ...]

Input: JSON lines from `cargo run --release -p co-poly --features lrs --example backend_bench`
(stored 1.x corpus duals, the IV-ternary stretch case, synthetic families) and from
`cargo run --release -p co-bench --features lrs --example solve_duals` (the duals that
`co_bounds::solve` enumerates).

Times. Per instance and backend, the minimum CPU time over the runs, on the matrix the
production path `h_to_v_with(.., Redundancy::Duplicates)` hands to the backend, i.e. after
duplicate-row removal (`cdd_dedup_s`, `lrs_dedup_s`). Records without those fields (older runs)
contribute their stored-matrix times (`cdd_s`, `lrs_s`) only when the stored matrix has no
duplicate rows (then the two matrices are the same).

Features. Those of the matrix after duplicate-row removal (`features_after_duplicates`), from
the last file that lists the instance (a `FEATURES_ONLY=1` file given last overrides the
features recorded with older timings).

Rule family (`co_poly::choose`): lrslib, except cddlib when

    eff > T  and  unit  and  ( (LIN and lineality > 0)  or  rows > RHO * eff )

with eff = effective dimension, rows = inequalities + equations, unit = all coefficients in
{-1, 0, 1}, lineality = dimension of the lineality space. LIN = 0 is the pure "rows per
dimension" degeneracy rule, LIN = 1 adds the lineality test. Every (T, RHO, LIN) on a grid is
scored by its slowdown against the per-instance oracle (the faster backend): worst ratio
first, then geometric mean. The script prints the optimal region of each family and scores
the shipped rule (`--rule`, default 12,4,1: `LRS_MAX_EFFECTIVE_DIM`, `CDD_MIN_ROWS_PER_DIM`).
"""
import json
import math
import sys
from collections import defaultdict


def has_duplicates(r):
    if "rows_after_duplicates" in r:
        return r["rows_after_duplicates"] < r["rows"]
    return r["features"].get("duplicate_rows", 1) > 0


def dedup_time(r, backend):
    v = r.get(f"{backend}_dedup_s")
    if v is not None:
        return v
    if f"{backend}_dedup_s" not in r and not has_duplicates(r):
        return r.get(f"{backend}_s")
    return None


def load(paths):
    recs = defaultdict(list)
    for p in paths:
        with open(p) as f:
            for line in f:
                line = line.strip()
                if line:
                    r = json.loads(line)
                    recs[r["instance"]].append(r)
    out = []
    for name, rs in recs.items():
        # Historical pre-fix release runs overflowed i64 powers in this one instance.
        # Fresh runs made by the current BigInt generator are valid; they are distinguished
        # by the cyclic_exact field set by the benchmark.
        if name == "cyclic_polar/d16_m20":
            rs = [r for r in rs if r.get("cyclic_exact") is True]
            if not rs:
                continue
        timed = [r for r in rs if "cdd_s" in r]
        c = [t for t in (dedup_time(r, "cdd") for r in timed) if t is not None]
        l = [t for t in (dedup_time(r, "lrs") for r in timed) if t is not None]
        if not c or not l:
            continue
        f = rs[-1]["features_after_duplicates"]
        rows = f["inequalities"] + f["equations"]
        out.append(
            dict(
                name=name,
                family=rs[0]["family"],
                cdd=min(c),
                lrs=min(l),
                runs=min(len(c), len(l)),
                eff=f["effective_dim"],
                lin=f["lineality"],
                rows=rows,
                ratio=rows / max(f["effective_dim"], 1),
                unit=f["unit_coefficients"],
            )
        )
    return out


def picks_lrs(x, rule):
    T, rho, use_lin = rule
    if x["eff"] <= T or not x["unit"]:
        return True
    return not ((use_lin and x["lin"] > 0) or x["rows"] > rho * x["eff"])


def score(data, rule):
    worst, logs, total, wrong = 1.0, 0.0, 0.0, []
    for x in data:
        t = x["lrs"] if picks_lrs(x, rule) else x["cdd"]
        s = t / min(x["lrs"], x["cdd"])
        worst = max(worst, s)
        logs += math.log(s)
        total += t
        if s > 1.0 + 1e-12:
            wrong.append((x["name"], s))
    return worst, math.exp(logs / len(data)), total, wrong


def key(w, g):
    return (round(w, 6), round(g, 6))


def fmt_t(s):
    return f"{s * 1000:.3g}" if s < 1 else f"{s * 1000:.0f}"


def main():
    args = sys.argv[1:]
    rule = (12, 4.0, True)
    markdown = False
    while args and args[0].startswith("--"):
        a = args.pop(0)
        if a == "--rule":
            t, r, lin = args.pop(0).split(",")
            rule = (int(t), float(r), lin == "1")
        elif a == "--markdown":
            markdown = True
        else:
            sys.exit(f"unknown option {a}")
    data = load(args)
    fams = defaultdict(int)
    for x in data:
        fams[x["family"]] += 1
    print(f"{len(data)} instances with both backends timed: {dict(fams)}\n")
    oracle = sum(min(x["lrs"], x["cdd"]) for x in data)
    for label, field in [("always cddlib", "cdd"), ("always lrslib", "lrs")]:
        slow = [x[field] / min(x["lrs"], x["cdd"]) for x in data]
        print(f"{label:28} worst {max(slow):8.2f}x  geomean {math.exp(sum(map(math.log, slow)) / len(slow)):6.4f}x  total {sum(x[field] for x in data):9.2f}s")
    w, g, tot, _ = score(data, rule)
    print(f"{f'shipped {rule}':28} worst {w:8.2f}x  geomean {g:6.4f}x  total {tot:9.2f}s")
    print(f"{'oracle':28} worst {1:8.2f}x  geomean {1:6.4f}x  total {oracle:9.2f}s\n")

    Ts = list(range(0, 41))
    rhos = [x / 20 for x in range(20, 301)] + [math.inf]
    overall = None
    for use_lin in (False, True):
        scores = {(T, rho): score(data, (T, rho, use_lin))[:2] for T in Ts for rho in rhos}
        best = min(key(w, g) for w, g in scores.values())
        overall = best if overall is None else min(overall, best)
        print(f"family LIN={int(use_lin)}: best worst {best[0]:.3f}x, geomean {best[1]:.4f}x; region:")
        for T in Ts:
            ok = [r for r in rhos if key(*scores[(T, r)]) == best]
            if ok:
                print(f"  T = {T:2}: RHO in [{min(ok):g}, {max(ok):g}]")
    w, g, tot, wrong = score(data, rule)
    opt = key(w, g) == overall
    print(f"\nshipped rule {rule}: {'optimal' if opt else 'NOT optimal'}; worst {w:.3f}x, geomean {g:.4f}x")
    for n, s in wrong:
        print(f"  slower than oracle: {n} {s:.2f}x")

    print("\ninstances:")
    if markdown:
        print("| instance | eff | lin | rows | rows/eff | 0/1 | cddlib (ms) | lrslib (ms) | lrs/cdd | pick |")
        print("|---|---:|---:|---:|---:|:-:|---:|---:|---:|---|")
    else:
        print(f"  {'instance':34} {'eff':>3} {'lin':>3} {'rows':>4} {'r/eff':>5} {'unit':>4} {'cdd':>9} {'lrs':>9} {'l/c':>6} pick")
    order = {"corpus-solve": 0, "corpus": 1, "stretch": 2, "degenerate01": 3, "simple": 4}
    for x in sorted(data, key=lambda x: (order.get(x["family"], 9), x["eff"], x["name"])):
        pick = "lrs" if picks_lrs(x, rule) else "cdd"
        faster = "lrs" if x["lrs"] < x["cdd"] else "cdd"
        mark = "" if pick == faster else " (miss)"
        if markdown:
            print(f"| `{x['name']}` | {x['eff']} | {x['lin']} | {x['rows']} | {x['ratio']:.2f} | "
                  f"{'y' if x['unit'] else 'n'} | {fmt_t(x['cdd'])} | {fmt_t(x['lrs'])} | "
                  f"{x['lrs'] / x['cdd']:.2f} | {pick}{mark} |")
        else:
            print(f"  {x['name']:34} {x['eff']:3} {x['lin']:3} {x['rows']:4} {x['ratio']:5.2f} "
                  f"{'y' if x['unit'] else 'n':>4} {x['cdd']:9.5f} {x['lrs']:9.5f} "
                  f"{x['lrs'] / x['cdd']:6.2f} {pick}{mark}")


if __name__ == "__main__":
    main()
