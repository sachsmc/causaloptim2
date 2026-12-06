#!/usr/bin/env python3
"""Per instance: the production path `h_to_v_with(Auto, Duplicates)` (`auto_s`) next to cddlib
on the stored matrix (`cdd_s`, the P1 measurement), minimum over the given backend_bench runs.

Usage: auto_vs_cdd.py RUN.jsonl [RUN.jsonl ...]
"""
import json
import sys
from collections import defaultdict

recs = defaultdict(list)
for p in sys.argv[1:]:
    with open(p) as f:
        for line in f:
            if line.strip():
                r = json.loads(line)
                if r.get("auto_s") is not None:
                    recs[r["instance"]].append(r)

print(f"{'instance':34} {'auto':>6} {'auto_s':>9} {'cdd_s':>9} {'ratio':>6}")
for name, rs in recs.items():
    a = min(r["auto_s"] for r in rs)
    c = min(r["cdd_s"] for r in rs)
    print(f"{name:34} {rs[-1]['auto_backend']:>6} {a:9.5f} {c:9.5f} {a / c:6.3f}")
