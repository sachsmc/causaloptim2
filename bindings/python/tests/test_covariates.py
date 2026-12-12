"""Covariate averaging for continuous S, bootstrap, the discrete wrapper and the settings a-f (card V2).

R counterpart: bindings/r/causaloptim2/tests/testthat/test-covariates.R.
"""

import importlib.util
from fractions import Fraction
import pathlib
import warnings

import numpy as np
import pandas as pd
import pytest

import causaloptim2 as co

from conftest import IV_PROBS, REPO

DATA = REPO / "crates" / "co-cov" / "tests" / "data"
EXAMPLES = pathlib.Path(__file__).resolve().parents[1] / "examples"


def _load_example(name):
    spec = importlib.util.spec_from_file_location(name, EXAMPLES / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


@pytest.fixture(scope="module")
def xy_bounds():
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        return co.solve(co.model("X -> Y; X <-> Y", query="ATE(X -> Y)"))


P_XY = {"p_X_0_Y_0": 0.3, "p_X_0_Y_1": 0.2, "p_X_1_Y_0": 0.1, "p_X_1_Y_1": 0.4}


def _const(p, n):
    return pd.DataFrame([p] * n)


def test_constant_predictions_reproduce_base_bound(xy_bounds, iv_bounds):
    # no instrument
    ev = co.evaluate(xy_bounds, probs=P_XY)
    avg = co.average_bounds_predicted(xy_bounds, _const(P_XY, 7))
    assert avg.lower == pytest.approx(ev.lower[0], abs=1e-12)
    assert avg.upper == pytest.approx(ev.upper[0], abs=1e-12)
    assert avg.n == 7 and avg.n_invalid == 0
    # with an instrument: 8 observables, two conditioning sets
    p = {k: float(Fraction(v)) for k, v in IV_PROBS.items()}
    ev = co.evaluate(iv_bounds, probs=p)
    avg = co.average_bounds_predicted(iv_bounds, _const(p, 5))
    assert avg.lower == pytest.approx(ev.lower[0], abs=1e-12)
    assert avg.upper == pytest.approx(ev.upper[0], abs=1e-12)


def test_average_bounds_prediction_form_and_column_order(xy_bounds):
    preds = _const(P_XY, 3)
    a = co.average_bounds(xy_bounds, preds)
    b = co.average_bounds(xy_bounds, predictions=preds[list(reversed(preds.columns))])
    assert (a.lower, a.upper) == pytest.approx((b.lower, b.upper))
    # discrete form still dispatches to the symbolic average
    sym = co.average_bounds(xy_bounds, "S", levels=2)
    assert isinstance(sym, co.Bounds) and sym.result["schema_version"] == "1.1.0"
    with pytest.raises(co.EngineError):
        co.average_bounds(xy_bounds, "S", levels=2, predictions=preds)
    with pytest.raises(co.EngineError):
        co.average_bounds(xy_bounds)
    # display names are accepted as column names
    disp = [xy_bounds.result["observables"][k]["display"] for k in xy_bounds.observables]
    renamed = preds.rename(columns=dict(zip(xy_bounds.observables, disp)))
    c = co.average_bounds_predicted(xy_bounds, renamed)
    assert c.lower == pytest.approx(a.lower)


def test_average_over_varying_predictions_is_mean_of_unit_bounds(xy_bounds):
    rng = np.random.default_rng(3)
    raw = rng.dirichlet(np.ones(4), size=40)
    preds = pd.DataFrame(raw, columns=xy_bounds.observables)
    avg = co.average_bounds_predicted(xy_bounds, preds)
    lo = [co.evaluate(xy_bounds, probs=r.to_dict()).lower[0] for _, r in preds.iterrows()]
    up = [co.evaluate(xy_bounds, probs=r.to_dict()).upper[0] for _, r in preds.iterrows()]
    assert avg.lower == pytest.approx(np.mean(lo), abs=1e-12)
    assert avg.upper == pytest.approx(np.mean(up), abs=1e-12)
    assert list(avg.unit.columns) == ["lower", "upper", "valid"]
    # weights
    w = rng.uniform(0.1, 2, 40)
    aw = co.average_bounds_predicted(xy_bounds, preds, weights=w)
    assert aw.lower == pytest.approx(np.average(lo, weights=w), abs=1e-12)


def test_constant_predictions_pass_check_for_marginal_and_arm_bounds():
    # Cells of different marginal tables share a conditioning set; a joint table and a do() arm
    # both have an empty conditioning set. Only the solver's normalized groups must sum to one.
    iv = co.model("Z -> X -> Y; X <-> Y", query="ATE(X -> Y)")
    marg_m = iv.set_observation("marginal", tables=[{"variables": ["X", "Z"]}, {"variables": ["Y", "Z"]}])
    arm_m = co.model("X -> Y; X <-> Y", query="ATE(X -> Y)").set_observation(
        "joint", arms=[{"do": {"X": 1}, "observe": "Y"}])
    for m in (marg_m, arm_m):
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            b = co.solve(m)
        p = co.sample_distribution(m, 1, seed=3)
        ev = co.evaluate(b, probs=p.iloc[0].to_dict())
        avg = co.average_bounds_predicted(b, pd.concat([p] * 6, ignore_index=True))
        assert avg.lower == pytest.approx(ev.lower[0], abs=1e-12)
        assert avg.upper == pytest.approx(ev.upper[0], abs=1e-12)
        assert avg.n_invalid == 0
    # The checks still bite: a normalized group off one, and a stratum above one.
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        b = co.solve(arm_m)
    p = pd.concat([co.sample_distribution(arm_m, 1, seed=3)] * 3, ignore_index=True)
    bad_arm = p.assign(p_Y_0__do_X_1=p["p_Y_0__do_X_1"] + 0.2)
    with pytest.raises(co.EngineError, match="p_Y_0__do_X_1.*must sum to 1"):
        co.average_bounds_predicted(b, bad_arm)
    co.average_bounds_predicted(b, bad_arm, check=False)
    bad_joint = p.assign(p_X_0_Y_0=p["p_X_0_Y_0"] + 0.2)
    with pytest.raises(co.EngineError, match="must sum to 1"):
        co.average_bounds_predicted(b, bad_joint)
    # A stratum can exceed one only if the solver recorded no normalization for it.
    import copy
    import json

    result = copy.deepcopy(b.result)
    result.pop("extensions", None)
    b_nogroup = co.Bounds(result, json.dumps(result), b.model)
    with pytest.raises(co.EngineError, match="sum to more than 1"):
        co.average_bounds_predicted(b_nogroup, bad_joint)
    short_arm = p.assign(p_Y_0__do_X_1=p["p_Y_0__do_X_1"] * 0.5)
    with pytest.raises(co.EngineError, match="must sum to 1"):
        co.average_bounds_predicted(b, short_arm)
    co.average_bounds_predicted(b_nogroup, short_arm)  # at most one is all that is then required
    with pytest.raises(co.EngineError, match="sum to more than 1"):
        co.average_bounds_predicted(b_nogroup, bad_arm)


def test_prediction_validation(xy_bounds):
    good = _const(P_XY, 4)
    with pytest.raises(co.EngineError, match="lacks observable"):
        co.average_bounds_predicted(xy_bounds, good.drop(columns=["p_X_0_Y_0"]))
    with pytest.raises(co.EngineError, match="not observables"):
        co.average_bounds_predicted(xy_bounds, good.assign(extra=0.1))
    with pytest.raises(co.EngineError, match="sum to 1"):
        co.average_bounds_predicted(xy_bounds, good.assign(p_X_0_Y_0=0.5))
    co.average_bounds_predicted(xy_bounds, good.assign(p_X_0_Y_0=0.5), check=False)
    with pytest.raises(co.EngineError, match="probabilities"):
        co.average_bounds_predicted(xy_bounds, good.assign(p_X_0_Y_0=-0.1, p_X_0_Y_1=0.6))
    with pytest.raises(co.EngineError, match="finite"):
        co.average_bounds_predicted(xy_bounds, good.assign(p_X_0_Y_0=np.nan))
    with pytest.raises(co.EngineError, match="weights"):
        co.average_bounds_predicted(xy_bounds, good, weights=[1, 2])
    with pytest.raises(co.EngineError, match="weights"):
        co.average_bounds_predicted(xy_bounds, good, weights=[-1, 1, 1, 1])
    with pytest.raises(co.EngineError):
        co.average_bounds_predicted(xy_bounds, good.to_numpy())


def test_instrument_violations_are_counted(iv_bounds):
    # Y is always 0 when (Z=0, X=0) and always 1 when (Z=1, X=0): violates the instrumental
    # inequality 1 - p(X=0,Y=0|Z=0) - p(X=0,Y=1|Z=1) >= 0
    bad = {k: 0.0 for k in iv_bounds.observables}
    bad.update(p_X_0_Y_0__Z_0=1.0, p_X_0_Y_1__Z_1=1.0)
    ok = {k: float(Fraction(v)) for k, v in IV_PROBS.items()}
    preds = pd.concat([_const(bad, 3), _const(ok, 2)], ignore_index=True)
    avg = co.average_bounds_predicted(iv_bounds, preds)  # reported, never raised
    assert avg.n_invalid == 3
    assert list(avg.unit["valid"]) == [False] * 3 + [True] * 2


def test_discrete_wrapper_matches_numeric_average(iv_bounds):
    rng = np.random.default_rng(11)
    n = 600
    s = rng.integers(0, 2, n)
    z = rng.binomial(1, 0.3 + 0.4 * s)
    x = rng.binomial(1, 0.2 + 0.5 * z)
    y = rng.binomial(1, 0.2 + 0.4 * x)
    data = pd.DataFrame({"S": s, "Z": z, "X": x, "Y": y})
    res = co.average_bounds_discrete(iv_bounds, "S", data, n_boot=30, seed=2)
    pred = co.stratified_predictions(iv_bounds, data, "S")
    num = co.average_bounds_predicted(iv_bounds, pred)
    assert res.estimate.lower[0] == pytest.approx(num.lower, abs=1e-12)
    assert res.estimate.upper[0] == pytest.approx(num.upper, abs=1e-12)
    assert res.bootstrap is not None and res.bootstrap.ci["lower"]["lo"] <= res.bootstrap.ci["lower"]["hi"]
    # the bootstrap with the stratified fit agrees with the symbolic bootstrap in distribution
    bs = co.bootstrap_averaged(iv_bounds, data, lambda d: co.stratified_predictions(iv_bounds, d, "S"),
                               n_boot=30, seed=2)
    assert bs.point["lower"] == pytest.approx(num.lower, abs=1e-12)
    assert 0 <= bs.ci["lower"]["hi"] - bs.ci["lower"]["lo"] < 0.5
    with pytest.raises(co.EngineError):
        co.average_bounds_discrete(iv_bounds, "S", data.drop(columns="S"))
    with pytest.raises(co.EngineError):
        co.average_bounds_discrete(iv_bounds, "S", data.assign(S=data.S - 1))
    gap = pd.DataFrame({"S": [0, 0, 0, 0, 1, 1, 1, 1], "Z": [0, 0, 1, 1, 0, 0, 0, 0],
                        "X": [0, 1, 0, 1, 0, 1, 0, 1], "Y": [0, 1, 1, 0, 1, 1, 0, 0]})
    with pytest.raises(co.EngineError, match="no observations in the conditioning stratum"):
        co.average_bounds_discrete(iv_bounds, "S", gap)


def test_bootstrap_averaged_contract(xy_bounds):
    cc = _load_example("covariate_coverage")
    rng = np.random.default_rng(5)
    d = cc.simulate(120, rng)
    bxy = cc.base_bound()
    seen = []

    def fit(dd):
        seen.append(len(dd))
        return cc.fit(dd)

    a = co.bootstrap_averaged(bxy, d, fit, n_boot=25, seed=9)
    b = co.bootstrap_averaged(bxy, d, cc.fit, n_boot=25, seed=9)
    assert a.ci == b.ci  # same seed, same intervals
    assert seen[0] == 120 and len(seen) == 26 and set(seen) == {120}
    est = a.estimate
    assert a.point["lower"] == pytest.approx(est.lower)
    assert a.ci["lower"]["lo"] <= a.point["lower"] + 0.2
    assert len(a.replicates) == 25 and a.n_failed == 0
    basic = co.bootstrap_averaged(bxy, d, cc.fit, n_boot=25, seed=9, method="basic")
    assert basic.method == "basic"
    # strata and weights
    st = co.bootstrap_averaged(bxy, d, cc.fit, n_boot=10, seed=1, strata=["Z"])
    assert st.strata == ["Z"]
    wt = co.bootstrap_averaged(bxy, d, cc.fit, n_boot=10, seed=1, weights=np.ones(len(d)))
    assert wt.estimate.lower == pytest.approx(est.lower)

    # errors in `fit`
    def bad_len(dd):
        return cc.fit(dd).iloc[:-1]

    with pytest.raises(co.EngineError, match="one row of predictions"):
        co.bootstrap_averaged(bxy, d, bad_len, n_boot=3)
    calls = {"n": 0}

    def flaky(dd):
        calls["n"] += 1
        if calls["n"] in (3, 4):
            raise RuntimeError("no convergence")
        return cc.fit(dd)

    with pytest.raises(co.EngineError, match="replicate"):
        co.bootstrap_averaged(bxy, d, flaky, n_boot=6, seed=1)
    calls["n"] = 0
    with pytest.warns(UserWarning, match="failed and were dropped"):
        sk = co.bootstrap_averaged(bxy, d, flaky, n_boot=6, seed=1, on_error="skip")
    assert sk.n_failed == 2
    with pytest.raises(co.EngineError):
        co.bootstrap_averaged(bxy, d, "not callable", n_boot=3)
    with pytest.raises(co.EngineError):
        co.bootstrap_averaged(bxy, d, cc.fit, n_boot=0)


def test_bootstrap_coverage_sanity():
    """A small, documented simulation (examples/covariate_coverage.py): the 95% percentile
    intervals cover the true averaged bounds at close to the nominal rate."""
    cc = _load_example("covariate_coverage")
    res = cc.covariate_coverage_sim(n=300, n_sims=50, n_boot=100, seed=7)
    cov = res["summary"].set_index("bound")["coverage"]
    # nominal 0.95 with Monte Carlo SE ~0.03; a loose floor keeps the test stable while still
    # failing for a broken bootstrap (a point-estimate-width interval covers ~0)
    assert cov["lower"] >= 0.8 and cov["upper"] >= 0.8, res["summary"]
    assert (res["summary"]["mean_ci_length"] > 0).all()
    # the estimator is close to the truth on average
    s = res["summary"]
    assert (abs(s["mean_estimate"] - s["truth"]) < 0.03).all()


@pytest.fixture(scope="module")
def jonzon_base():
    return co.read_cobound(str(DATA / "jonzon_base.cobound"))


def _run(key, base, samples=12):
    m = co.read_cobound(str(DATA / f"jonzon_{key}.cobound"))
    return co.covariate_bounds(m, "S", base=base, samples=samples, seed=1)


def test_settings_cm_ca_co_and_audit(jonzon_base):
    a = _run("a", jonzon_base)
    assert a.co_status == "available" and a.co is not None
    assert a.audit["validity"]["counterexample"] is None
    assert a.audit["sharpness"]["gap_draws"] == 0  # setting a: ca = co
    c = _run("c", jonzon_base)
    assert c.co_status == "available"
    assert c.audit["sharpness"]["gap_draws"] > 0  # ca strictly wider than co
    assert c.audit["validity"]["counterexample"] is None
    assert len(c.co.lower_terms()) > len(c.cm.lower_terms())
    f4 = _run("fig4", jonzon_base)
    assert f4.co_status == "unavailable" and f4.co is None
    assert f4.audit["sharpness"] is None and f4.co_reason
    assert "unavailable" in repr(f4)
    for k in "bdef":
        r = _run(k, jonzon_base, samples=6)
        assert r.co_status == "available"
        assert r.audit["validity"]["counterexample"] is None


def test_covariate_bounds_ancillary_and_role_checks(iv_model):
    r = co.covariate_bounds(iv_model, "S", levels=2, samples=5)
    assert r.role == "ancillary" and r.co_status == "not_applicable" and r.co is None
    assert "not applicable" in repr(r)
    with pytest.raises(co.EngineError):
        co.covariate_bounds(iv_model, "S")  # ancillary needs levels
    with pytest.raises(co.EngineError):
        co.covariate_bounds(iv_model, "S", role="placed", levels=2)


def test_examples_script_table(jonzon_base):
    ex = _load_example("covariates_and_bounds")
    tab = ex.settings_table(samples=6)
    assert list(tab["setting"]) == ["a", "b", "c", "d", "e", "f", "fig4"]
    assert tab.loc[tab.setting == "fig4", "co"].iloc[0].startswith("unavailable")
    assert not tab["co"].iloc[:6].str.startswith("unavailable").any()


def test_r_package_fixture_copies_match_rust_fixtures():
    """The R package ships copies of the settings a-f models (inst/extdata/jonzon)."""
    shipped = REPO / "bindings" / "r" / "causaloptim2" / "inst" / "extdata" / "jonzon"
    names = [f"jonzon_{k}.cobound" for k in ["base", "a", "b", "c", "d", "e", "f", "fig4"]]
    for name in names:
        assert (shipped / name).read_bytes() == (DATA / name).read_bytes(), name
