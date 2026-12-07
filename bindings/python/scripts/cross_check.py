#!/usr/bin/env python3
"""Cross-check: Python and R produce identical bound-result JSON for every corpus case.

Solves every `corpus/cases/*.cobound` case with the R package (cddlib, no pruning)
via scripts/cross_check.R and with this package (same options), then compares the
parsed bound-result dicts exactly -- volatile provenance fields
(`created`, `timings`) excluded. Exit status 1 on any mismatch.

Usage (from bindings/python, with the package installed):
    .venv/bin/python scripts/cross_check.py [--include-slow]
"""

import argparse
import json
import pathlib
import subprocess
import sys
import tempfile
import warnings

import causaloptim2 as co

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parents[2]
CASES = REPO / "corpus" / "cases"

VOLATILE = {"created", "timings"}


def strip_volatile(result):
    result = json.loads(json.dumps(result))
    prov = result.get("provenance") or {}
    for k in VOLATILE:
        prov.pop(k, None)
    return result


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--include-slow", action="store_true",
                    help="also compare the slow corpus cases (default: all cases)")
    args = ap.parse_args()

    cases = sorted(CASES.glob("*.cobound"))
    with tempfile.TemporaryDirectory() as td:
        out = pathlib.Path(td) / "r_results.json"
        subprocess.run(
            ["Rscript", str(HERE / "cross_check.R"), str(CASES), str(out)],
            check=True, capture_output=True, text=True,
        )
        r_results = json.loads(out.read_text())

    warnings.simplefilter("ignore")
    n_ok = n_err_ok = 0
    failures = []
    for case_path in cases:
        case_id = case_path.stem
        r = r_results.get(case_id)
        try:
            b = co.solve(co.read_cobound(str(case_path)), backend="cddlib", prune=False)
        except co.EngineError as e:
            code = e.diagnostics[0].get("code") if e.diagnostics else "?"
            if r is not None and "error" in r:
                n_err_ok += 1
                print(f"{case_id}: both error (py {code})")
            else:
                failures.append((case_id, f"python error {code}, R solved"))
            continue
        if r is None or "error" in r:
            failures.append((case_id, f"R error, python solved"))
            continue
        py = strip_volatile(b.result)
        rr = strip_volatile(r)
        if py == rr:
            n_ok += 1
            print(f"{case_id}: identical")
        else:
            # first differing top-level key, for diagnosis
            keys = sorted(set(py) | set(rr))
            diff = [k for k in keys if py.get(k) != rr.get(k)]
            failures.append((case_id, f"differs in {diff}"))
            print(f"{case_id}: DIFFERS in {diff}")
    print(f"\n{n_ok} identical, {n_err_ok} both-error, {len(failures)} failures "
          f"of {len(cases)} cases")
    for case_id, why in failures:
        print(f"  FAIL {case_id}: {why}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
