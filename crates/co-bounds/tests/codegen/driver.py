"""Driver for the generated Python code (crates/co-bounds/tests/export.rs).

Usage: python driver.py DIR CASE...

For each CASE: import DIR/CASE.py, read DIR/CASE.csv (one column per observable), call the
mapping wrapper CASE(data) with NumPy columns and write DIR/CASE.py.out (lower,upper,valid per
row). The scalar keyword entry points are checked against the wrapper on the first row.
"""

import csv
import importlib.util
import sys

import numpy as np

d = sys.argv[1]
for case in sys.argv[2:]:
    spec = importlib.util.spec_from_file_location(case, f"{d}/{case}.py")
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    with open(f"{d}/{case}.csv", newline="") as f:
        rows = list(csv.reader(f))
    header, body = rows[0], rows[1:]
    data = {h: np.array([float(r[i]) for r in body]) for i, h in enumerate(header)}
    res = getattr(mod, case)(data)
    first = {h: float(data[h][0]) for h in header}
    lo0 = getattr(mod, case + "_lower")(**first)
    up0 = getattr(mod, case + "_upper")(**first)
    assert np.ndim(lo0) == 0 and lo0 == res["lower"][0], (lo0, res["lower"][0])
    assert up0 == res["upper"][0]
    # keyword arguments override the mapping
    kw = getattr(mod, case)(data, **{header[0]: data[header[0]]})
    assert np.array_equal(kw["lower"], res["lower"])
    with open(f"{d}/{case}.py.out", "w") as f:
        for lo, up, ok in zip(res["lower"], res["upper"], res["valid"]):
            f.write(f"{float(lo)!r},{float(up)!r},{int(bool(ok))}\n")
