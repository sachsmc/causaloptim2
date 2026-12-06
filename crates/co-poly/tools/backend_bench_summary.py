#!/usr/bin/env python3
"""Summarise backend_bench JSONL files (card P2): per instance the minimum over runs."""
import json
import sys
from collections import defaultdict

recs = defaultdict(list)
for path in sys.argv[1:]:
    with open(path) as f:
        for line in f:
            line = line.strip()
            if line:
                r = json.loads(line)
                recs[r["instance"]].append(r)


def mn(rs, k):
    v = [r[k] for r in rs if r.get(k) is not None]
    return min(v) if v else None


def fmt(x):
    if x is None:
        return "-"
    if x < 0.01:
        return f"{x*1000:.2f}ms"
    return f"{x:.3f}s"


print(f"{'instance':38} {'m':>4} {'d':>3} {'dup':>4} {'mred':>4} {'unit':>4} {'V':>6} {'R':>5} {'L':>2} "
      f"{'cdd':>9} {'lrs':>9} {'l/c':>6} {'canon':>9} {'cddR':>9} {'lrsR':>9} arith")
for name, rs in recs.items():
    r = rs[0]
    f = r["features"]
    c, l = mn(rs, "cdd_s"), mn(rs, "lrs_s")
    ratio = f"{l/c:.2f}" if (c and l) else "-"
    rows = r.get("rows", f.get("rows"))
    dup = rows - r["rows_after_duplicates"] if "rows_after_duplicates" in r else f["duplicate_rows"]
    print(f"{name:38} {rows:4} {f['dim']:3} {dup:4} {r['rows_after_redundancy_removal']:4} "
          f"{'y' if f['unit_coefficients'] else 'n':>4} {r['vertices']:6} {r['rays']:5} {r['lines']:2} "
          f"{fmt(c):>9} {fmt(l):>9} {ratio:>6} {fmt(mn(rs,'canonicalize_s')):>9} {fmt(mn(rs,'cdd_reduced_s')):>9} "
          f"{fmt(mn(rs,'lrs_reduced_s')):>9} {r.get('lrs_arithmetic')}")
