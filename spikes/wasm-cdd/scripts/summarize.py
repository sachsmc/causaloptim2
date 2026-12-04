#!/usr/bin/env python3
"""Render results/measurements.jsonl (+ rcdd baseline) as results/table.md."""
import json
import sys

jsonl, rcdd_timing, out = sys.argv[1:4]
rows = [json.loads(l) for l in open(jsonl) if l.strip()]
rcdd = {}
for l in open(rcdd_timing):
    if not l.startswith("#") and l.strip():
        k, v = l.split()
        rcdd[k] = float(v)

OPT = {
    "cdd-gmp": "cddlib + full GMP (native: system; wasm: 6.3.0 generic C)",
    "cdd-mini": "cddlib + mini-gmp 6.3.0",
    "lrs-gmp": "lrslib 7.3a hybrid (64/128-bit, GMP fallback)",
    "lrs-mini": "lrslib 7.3a hybrid (64/128-bit, mini-gmp fallback)",
}
TGT = {
    "native": "native x86_64",
    "wasip1": "wasm32-wasip1, Node 24 WASI",
    "bindgen": "wasm32-unknown-unknown + wasm-bindgen, Node 24",
}
by = {}
for r in rows:
    by.setdefault((r["option"], r["target"]), {})[r["case"]] = r


def kb(n):
    return f"{n / 1024:.0f} KiB"


lines = [
    "| option | build | min-case s | max-case s | wasm size (gzip) | vertices / rays / lines | = rcdd exactly |",
    "|---|---|---:|---:|---:|---|---|",
    f"| rcdd 1.6 (R, cddlib + GMP) | native x86_64 | {rcdd['min']:.3f} | {rcdd['max']:.3f} | | 165 / 108 / 3 | reference |",
]
for opt in OPT:
    for tgt in TGT:
        d = by.get((opt, tgt))
        if not d or "min" not in d or "max" not in d:
            continue
        a, b = d["min"], d["max"]
        size = f"{kb(a['wasm_bytes'])} ({kb(a['wasm_gzip_bytes'])})" if "wasm_bytes" in a else ""
        ok = all(x["exact"] for x in (a, b))
        dup = max(a["dup_rows"], b["dup_rows"])
        note = "yes" if ok else ("mod lineality" if all(x["mod_lineality"] for x in (a, b)) else "**NO**")
        if dup:
            note += f" (after dropping {dup} duplicate rays)"
        lines.append(
            f"| {OPT[opt]} | {TGT[tgt]} | {a['median_s']:.3f} | {b['median_s']:.3f} | {size} | "
            f"{a['vertices']} / {a['rays']} / {a['lines']} | {note} |"
        )
open(out, "w").write("\n".join(lines) + "\n")
print("\n".join(lines))
