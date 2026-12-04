#!/usr/bin/env python3
"""Append one measurement row to results/measurements.jsonl.

usage: record.py <out.jsonl> <option> <target> <case> <timing-json> <compare-json> [wasm-file]
timing-json is the line printed by the spike binary / run_*.mjs; compare-json the line
printed by compare.py. If a wasm file is given, its raw and gzip -9 sizes are recorded.
"""
import gzip
import json
import os
import sys

out, option, target, case, timing, compare = sys.argv[1:7]
wasm = sys.argv[7] if len(sys.argv) > 7 else None
t = json.loads(timing)
c = json.loads(compare)
row = {
    "option": option,
    "target": target,
    "case": case,
    "median_s": t["median_s"],
    "min_s": t["min_s"],
    "reps": t["reps"],
    "vertices": c["vertices"],
    "rays": c["rays"],
    "lines": c["lines"],
    "dup_rows": c["dup_rows"],
    "exact": c["exact"],
    "mod_lineality": c["mod_lineality"],
}
if wasm:
    data = open(wasm, "rb").read()
    row["wasm_bytes"] = len(data)
    row["wasm_gzip_bytes"] = len(gzip.compress(data, 9))
with open(out, "a") as f:
    f.write(json.dumps(row) + "\n")
print(json.dumps(row))
