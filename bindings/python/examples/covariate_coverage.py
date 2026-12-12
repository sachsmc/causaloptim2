"""Coverage sanity check for `bootstrap_averaged` (card V2; mirrors the R script
`inst/scripts/covariate-coverage.R` of the R package).

Design. Instrumental-variable model Z -> X -> Y with X <-> Y, query ATE(X -> Y); eight
observables p(x, y | z). A continuous covariate S ~ N(0, 1) and a randomized instrument
Z ~ Bernoulli(1/2) are independent; S affects X and Y through logistic models

    P(X = 1 | Z, S) = expit(-0.3 + 1.2 Z + 0.6 S)
    P(Y = 1 | X, S) = expit(-0.5 + 1.0 X + 0.7 S)

(an unmeasured confounder of X and Y is allowed: the bounds only use the observed
distribution). The estimand is the covariate-averaged bound

    Lbar = E_S[ L(p(. | S)) ],   Ubar = E_S[ U(p(. | S)) ],

with L = max of 8 affine terms and U = min of 8 (kinked, so averaging is not a linear
functional of the cell probabilities), computed from the true p(. | S) on a fine quantile grid
of S (numerically exact). The user's `fit` is two logistic regressions (correctly specified)
predicting the eight cell probabilities p(x, y | z, S_i) at each unit's S. In each simulated
data set of size n the 95% percentile bootstrap interval for the lower bound and for the upper
bound (`bootstrap_averaged`, refit in every replicate) is checked for covering the true Lbar
and Ubar.

Run: `python covariate_coverage.py [n n_sims n_boot seed]`.
"""

from __future__ import annotations

import sys
from statistics import NormalDist

import numpy as np
import pandas as pd

import causaloptim2 as co


def expit(x):
    return 1.0 / (1.0 + np.exp(-x))


def cells(px0, px1, py1, py0):
    """Observable columns p_X_x_Y_y__Z_z from P(X=1|Z=z), P(Y=1|X=1), P(Y=1|X=0)."""
    out = {}
    for z, px in ((0, px0), (1, px1)):
        for x in (0, 1):
            pxx = px if x == 1 else 1 - px
            py = py1 if x == 1 else py0
            out[f"p_X_{x}_Y_0__Z_{z}"] = pxx * (1 - py)
            out[f"p_X_{x}_Y_1__Z_{z}"] = pxx * py
    return pd.DataFrame(out)


def true_cells(s):
    return cells(expit(-0.3 + 0.6 * s), expit(-0.3 + 1.2 + 0.6 * s),
                 expit(-0.5 + 1.0 + 0.7 * s), expit(-0.5 + 0.7 * s))


def simulate(n, rng):
    s = rng.standard_normal(n)
    z = rng.binomial(1, 0.5, n)
    x = rng.binomial(1, expit(-0.3 + 1.2 * z + 0.6 * s))
    y = rng.binomial(1, expit(-0.5 + 1.0 * x + 0.7 * s))
    return pd.DataFrame({"S": s, "Z": z, "X": x, "Y": y})


def logit_fit(X, y, iters=25):
    """Logistic regression by Newton's method (a tiny ridge keeps separated samples finite)."""
    beta = np.zeros(X.shape[1])
    for _ in range(iters):
        mu = expit(X @ beta)
        W = np.maximum(mu * (1 - mu), 1e-10)
        H = X.T @ (X * W[:, None]) + 1e-8 * np.eye(X.shape[1])
        step = np.linalg.solve(H, X.T @ (y - mu))
        beta += step
        if np.max(np.abs(step)) < 1e-9:
            break
    return beta


def fit(d):
    """The user-supplied model: p(x, y | z, S_i) from logistic regressions of X on (Z, S) and Y on (X, S)."""
    s = d["S"].to_numpy()
    z = d["Z"].to_numpy(float)
    one = np.ones(len(d))
    bx = logit_fit(np.column_stack([one, z, s]), d["X"].to_numpy(float))
    by = logit_fit(np.column_stack([one, d["X"].to_numpy(float), s]), d["Y"].to_numpy(float))
    return cells(expit(bx[0] + bx[2] * s), expit(bx[0] + bx[1] + bx[2] * s),
                 expit(by[0] + by[1] + by[2] * s), expit(by[0] + by[2] * s))


def base_bound():
    return co.solve(co.model("Z -> X -> Y; X <-> Y", query="ATE(X -> Y)"))


def true_bounds(b):
    """The estimand: the bounds averaged over the true p(. | S), S ~ N(0, 1)."""
    nd = NormalDist()
    grid = np.array([nd.inv_cdf((i + 0.5) / 20000) for i in range(20000)])
    tr = co.average_bounds_predicted(b, true_cells(grid))
    return {"lower": tr.lower, "upper": tr.upper}


def covariate_coverage_sim(n=500, n_sims=200, n_boot=200, level=0.95, seed=1):
    b = base_bound()
    truth = true_bounds(b)
    rng = np.random.default_rng(seed)
    rows = []
    for _ in range(n_sims):
        d = simulate(n, rng)
        bs = co.bootstrap_averaged(b, d, fit, n_boot=n_boot, level=level,
                                   seed=int(rng.integers(2**31 - 1)))
        rows.append({"est_lower": bs.point["lower"], "est_upper": bs.point["upper"],
                     "lo_lower": bs.ci["lower"]["lo"], "hi_lower": bs.ci["lower"]["hi"],
                     "lo_upper": bs.ci["upper"]["lo"], "hi_upper": bs.ci["upper"]["hi"]})
    runs = pd.DataFrame(rows)
    cover_l = (runs.lo_lower <= truth["lower"]) & (truth["lower"] <= runs.hi_lower)
    cover_u = (runs.lo_upper <= truth["upper"]) & (truth["upper"] <= runs.hi_upper)

    def mcse(p):
        return float(np.sqrt(p * (1 - p) / n_sims))

    summary = pd.DataFrame({
        "bound": ["lower", "upper"],
        "truth": [truth["lower"], truth["upper"]],
        "mean_estimate": [runs.est_lower.mean(), runs.est_upper.mean()],
        "coverage": [cover_l.mean(), cover_u.mean()],
        "mc_se": [mcse(cover_l.mean()), mcse(cover_u.mean())],
        "mean_ci_length": [(runs.hi_lower - runs.lo_lower).mean(),
                           (runs.hi_upper - runs.lo_upper).mean()],
    })
    return {"truth": truth, "summary": summary, "runs": runs, "n": n, "n_sims": n_sims,
            "n_boot": n_boot, "level": level}


if __name__ == "__main__":
    a = [float(x) for x in sys.argv[1:]]

    def get(i, default):
        return int(a[i]) if len(a) > i else default

    res = covariate_coverage_sim(n=get(0, 500), n_sims=get(1, 200), n_boot=get(2, 200),
                                 seed=get(3, 1))
    print(f"n = {res['n']}, {res['n_sims']} simulations, {res['n_boot']} bootstrap replicates, "
          f"nominal {100 * res['level']:g}%")
    print(res["summary"].to_string(index=False, float_format=lambda v: f"{v:.3f}"))
