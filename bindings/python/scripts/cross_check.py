#!/usr/bin/env python3
"""Cross-check: Python and R produce identical bound-result JSON for every corpus case.

Solves every `corpus/cases/*.cobound` case with the R package (cddlib, no pruning)
via scripts/cross_check.R and with this package (same options), then compares the
parsed bound-result dicts exactly -- volatile provenance fields
(`created`, `timings`) excluded. Cases where both sides fail must agree on the
engine diagnostic codes. Exit status 1 on any mismatch.

The R build used is printed (packageVersion + install path); set `R_LIBS` to
point at a fresh `R CMD INSTALL` build, because the user library's causaloptim2
may be stale. The R helper writes {"meta": ..., "results": {...}}.

Usage (from bindings/python, with the package installed):
    .venv/bin/python scripts/cross_check.py
"""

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


def r_codes(entry):
    codes = entry.get("codes") or []
    if isinstance(codes, str):  # older R helper: auto_unbox collapsed ["Q120"]
        return [codes]
    return [str(c) for c in codes]


def main():
    cases = sorted(CASES.glob("*.cobound"))
    with tempfile.TemporaryDirectory() as td:
        out = pathlib.Path(td) / "r_results.json"
        subprocess.run(
            ["Rscript", str(HERE / "cross_check.R"), str(CASES), str(out)],
            check=True, capture_output=True, text=True,
        )
        payload = json.loads(out.read_text())
    if isinstance(payload, dict) and "results" in payload:
        meta = payload.get("meta") or {}
        print(f"R causaloptim2 {meta.get('package_version')} at {meta.get('package_path')}")
        print(f"R {meta.get('r_version')}")
        r_results = payload["results"]
    else:  # older helper without the meta wrapper
        r_results = payload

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
                rcodes = r_codes(r)
                py_codes = [str(d.get("code")) for d in e.diagnostics]
                if py_codes == rcodes:
                    n_err_ok += 1
                    print(f"{case_id}: both error codes {py_codes}")
                else:
                    failures.append((case_id, f"error codes differ: py {py_codes} vs R {rcodes}"))
                    print(f"{case_id}: ERROR CODES differ py {py_codes} vs R {rcodes}")
            else:
                failures.append((case_id, f"python error {code}, R solved"))
            continue
        if r is None or "error" in r:
            failures.append((case_id, f"R error {r_codes(r) if r else '?'}, python solved"))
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
