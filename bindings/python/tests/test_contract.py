"""Contract extras not in R's test-api.R but in spec/api.md: networkx round trip,
labels, generated code, covariates, 1.x conversion, bootstrap strata."""

import warnings
from fractions import Fraction

import pandas as pd
import pytest

import causaloptim2 as co


@pytest.fixture(autouse=True)
def _quiet():
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        yield


def test_networkx_roundtrip():
    m = co.model("Z -> X -> Y; X <-> Y", query="ATE(X -> Y)")
    g = m.to_networkx()
    assert g.nodes["U1"]["latent"] == 1
    assert g.nodes["X"]["levels"] == 2
    m2 = co.from_networkx(g, query="ATE(X -> Y)")
    assert m2.latent_sets == [["X", "Y"]]
    assert co.same_bounds(co.solve(m), co.solve(m2))


def test_level_labels_roundtrip_into_evaluate():
    m = (co.model("Z -> X -> Y; X <-> Y", query="ATE(X -> Y)")
         .set_levels({"X": 2, "Y": 2, "Z": 2},
                     labels={"X": ["ctrl", "treat"], "Y": ["no", "yes"], "Z": ["a", "b"]}))
    b = co.solve(m)
    d = pd.DataFrame({"X": ["ctrl", "treat"] * 20, "Y": ["no", "yes"] * 20,
                      "Z": ["a", "b"] * 20})
    ev = co.evaluate(b, data=d)
    assert len(ev) == 1
    with pytest.raises(co.EngineError, match="level"):
        co.evaluate(b, data=pd.DataFrame({"X": [5], "Y": [0], "Z": [0]}))


def test_generated_python_code_runs():
    m = co.model("Z -> X -> Y; X <-> Y", query="ATE(X -> Y)")
    b = co.solve(m)
    code = co.export(b, "python", name="iv")
    ns = {}
    exec(code, ns)
    p = {nm: 1 / 4 for nm in b.observables}
    out = ns["iv"](**{nm: p[nm] for nm in b.observables})
    lo, hi = float(out["lower"]), float(out["upper"])
    ev = co.evaluate(b, probs=p)
    assert ev.valid == [True]
    assert abs(lo - ev.lower[0]) < 1e-12 and abs(hi - ev.upper[0]) < 1e-12
    with pytest.raises(co.EngineError):
        co.export(b, "python", name="c")  # builtin name rejected by the engine


def test_covariate_hooks(iv_bounds):
    b = iv_bounds
    cond = co.condition_bounds(b, "S", level=0)
    assert isinstance(cond, co.Bounds)
    assert all("S" in o for o in cond.observables)
    avg = co.average_bounds(b, "S", levels=2)
    assert avg.result["schema_version"] == "1.1.0"
    # the averaged bound evaluates on joint data over the augmented variables
    cnt = pd.DataFrame({"X": [0] * 8 + [1] * 8, "Y": [0, 0, 1, 1] * 4, "Z": [0, 1] * 8,
                        "S": [0] * 8 + [1] * 8, "count": [5] * 16})
    ev = co.evaluate(avg, counts=cnt)
    assert len(ev) == 1 and ev.valid == [True]
    with pytest.raises(NotImplementedError):
        co.average_bounds_predicted(b, None)
    with pytest.raises(NotImplementedError):
        co.bootstrap_averaged(b, None, None)


@pytest.mark.parametrize("w0,w1,valid", [
    ("1/2", "1/2", True), ("1/2", "0", False), ("1/4", "1/4", False),
    ("1", "0", True),
])
def test_covariate_weight_simplex(w0, w1, valid):
    b = co.solve(co.model("X -> Y; X <-> Y", query="ATE(X -> Y)"))
    avg = co.average_bounds(b, "S", levels=2)
    p = {name: "1/4" for name in avg.observables if name not in ("p_S_0", "p_S_1")}
    p.update({"p_S_0": w0, "p_S_1": w1})
    result = co.evaluate(avg, probs=p, exact=True)
    assert result.valid == [valid]
    assert bool(result.probability_violations[0]) is not valid
    assert result.violations == [[]]
    if w0 == w1 == "1/2":
        assert (result.lower[0], result.upper[0]) == (Fraction(-1, 2), Fraction(1, 2))


def test_from_causaloptim_edge_list():
    m = co.from_causaloptim("Z -+ X, X -+ Y, Ur -+ X, Ur -+ Y",
                            effectt="p{Y(X = 1) = 1} - p{Y(X = 0) = 1}")
    assert isinstance(m, co.Model)
    assert m.latent_sets == [["X", "Y"]]
    assert m.names_1x  # 1.x parameter names computed
    b = co.solve(m)
    assert len(b.lower_terms()) == 8
    assert b.parameter_names_1x() == m.names_1x
    # dict form (R to_json(from_causaloptim(...)))
    m2 = co.from_causaloptim(m.to_json() and __import__("json").loads(m.to_json()),
                             effectt="ATE(X -> Y)")
    assert isinstance(m2, co.Model)


def test_bootstrap_strata_and_missing(iv_bounds):
    b = iv_bounds
    cnt = pd.DataFrame({"X": [0] * 4 + [1] * 4, "Y": [0, 0, 1, 1] * 2, "Z": [0, 1] * 4,
                        "count": [10, 12, 14, 16, 11, 13, 15, 17]})
    bo = co.bootstrap(b, counts=cnt, n_boot=5, strata=["Z"], seed=3)
    assert len(bo.replicates) == 5
    assert bool(bo.replicates["defined"].all())


def test_exact_bootstrap_point(iv_bounds):
    cnt = pd.DataFrame({"X": [0] * 4 + [1] * 4, "Y": [0, 0, 1, 1] * 2, "Z": [0, 1] * 4,
                        "count": [10, 12, 14, 16, 11, 13, 15, 17]})
    bo = co.bootstrap(iv_bounds, counts=cnt, n_boot=3, seed=3, exact=True)
    assert isinstance(bo.point["lower"], Fraction)
