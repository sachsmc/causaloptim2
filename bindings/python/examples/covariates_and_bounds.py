"""Covariates and bounds: the Python counterpart of the R vignette "Covariates and bounds".

Reproduces the simulation settings a-f of Jonzon, Gabriel, Sjolander & Sachs (2025,
arXiv:2502.03156) as far as causaloptim2 2.0 supports them (co is computed when the
S-augmented model is admissible; Figure 4 is reported as unavailable), then shows the
discrete-S and continuous-S averages with bootstrap intervals.

Run: `python covariates_and_bounds.py [audit_samples]` (default 100 audit draws per setting).
"""

from __future__ import annotations

import pathlib
import sys

import numpy as np
import pandas as pd

import causaloptim2 as co

HERE = pathlib.Path(__file__).resolve().parent
# In the monorepo the model fixtures live next to the Rust tests (the R package ships a copy
# in inst/extdata/jonzon).
FIXTURES = HERE.parents[2] / "crates" / "co-cov" / "tests" / "data"

SETTINGS = {
    "a": "S confounded parent of Z",
    "b": "S confounded child of Z",
    "c": "S confounded parent of Z, parent of X",
    "d": "S confounded child of Z, parent of X",
    "e": "S independent of Z, confounded parent of X and Y",
    "f": "Z -> S -> X (no Z -> X), S and Z confounded",
    "fig4": "S -> Y, S and X confounded (Figure 4)",
}


def _validity(r):
    v = r.audit["validity"]
    return ("no counterexample (%d strata)" % v["strata_checked"]
            if v["counterexample"] is None else "COUNTEREXAMPLE")


def _sharpness(r):
    s = r.audit.get("sharpness")
    if s is None:
        return "not auditable"
    used = r.audit["used"]
    if s["gap_draws"] == 0 and s["ca_narrower"] == 0:
        return f"ca = co at all {used} draws"
    if s["ca_narrower"] > 0:
        return f"ca narrower than co at {s['ca_narrower']} of {used} draws"
    return f"ca wider than co at {s['gap_draws']} of {used} draws"


def settings_table(samples=100, seed=1):
    """One row per setting: cm, ca, co (or 'unavailable') and the audits (the R vignette's table)."""
    base = co.read_cobound(str(FIXTURES / "jonzon_base.cobound"))
    rows = []
    for key, desc in SETTINGS.items():
        m = co.read_cobound(str(FIXTURES / f"jonzon_{key}.cobound"))
        r = co.covariate_bounds(m, "S", base=base, samples=samples, seed=seed)
        co_txt = (f"{len(r.co.lower_terms())} terms ({r.co_label})" if r.co is not None
                  else "unavailable in 2.0")
        wr = (r.audit.get("containment") or {}).get("mean_width_ratio") or {}
        rows.append({
            "setting": key, "S": desc,
            "cm": f"{len(r.cm.lower_terms())} terms",
            "ca": f"{len(r.ca.result['lower']['strata'])} strata",
            "co": co_txt,
            "w(co)/w(cm)": wr.get("co_cm"), "w(ca)/w(cm)": wr.get("ca_cm"),
            "validity audit": _validity(r), "ca sharp?": _sharpness(r),
        })
    return pd.DataFrame(rows)


def discrete_demo(seed=1, n=2000, n_boot=100):
    """Discrete S: the symbolic average, its estimate at data and a bootstrap, in one call."""
    rng = np.random.default_rng(seed)
    base = co.solve(co.model("Z -> X -> Y; X <-> Y", query="ATE(X -> Y)"))
    s = rng.integers(0, 2, n)
    z = rng.binomial(1, 0.3 + 0.4 * s)
    x = rng.binomial(1, 0.2 + 0.5 * z)
    y = rng.binomial(1, 0.2 + 0.4 * x)
    data = pd.DataFrame({"S": s, "Z": z, "X": x, "Y": y})
    return co.average_bounds_discrete(base, "S", data, n_boot=n_boot, seed=seed)


def continuous_demo(seed=1, n=500, n_boot=100):
    """Continuous S: user-fitted p(x, y | S_i), averaged, with a bootstrap that refits."""
    sys.path.insert(0, str(HERE))
    import covariate_coverage as cc

    rng = np.random.default_rng(seed)
    b = cc.base_bound()
    d = cc.simulate(n, rng)
    est = co.average_bounds(b, cc.fit(d))  # n^-1 sum_i L(p_hat(. | S_i))
    boot = co.bootstrap_averaged(b, d, cc.fit, n_boot=n_boot, seed=seed)
    return est, boot


if __name__ == "__main__":
    samples = int(sys.argv[1]) if len(sys.argv) > 1 else 100
    pd.set_option("display.width", 250, "display.max_colwidth", 60)
    print("Settings a-f (and Figure 4): cm, ca, co and the audits\n")
    print(settings_table(samples).drop(columns="S").to_string(index=False, float_format="%.2f"))
    res = discrete_demo()
    print("\nDiscrete S:", res)
    print(res.bootstrap.ci)
    est, boot = continuous_demo()
    print("\nContinuous S:", est)
    print(boot.ci)
