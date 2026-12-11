"""Sensitivity parameters (mirrors R test-parameters.R and corpus/sensitivity)."""

import json
import warnings
from fractions import Fraction
from pathlib import Path

import pytest

import causaloptim2 as co

MODEL = """{"schema_version":"1.0.0",
  "variables":[{"name":"Z","levels":2},{"name":"X","levels":2},{"name":"Y","levels":2}],
  "edges":[{"from":"Z","to":"X"},{"from":"X","to":"Y"}],
  "latent_sets":[{"members":["X","Y"]}],"query":"ATE(X -> Y)",
  "constraints":["p{X(Z = 0) = 1} == delta"],
  "parameters":[{"name":"delta","lower":"0","upper":"1"},
                {"name":"unused","lower":"1/4","upper":"1/2"}]}"""


@pytest.fixture(scope="module")
def sens_bounds():
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        return co.solve_cobound(MODEL)


def test_parameter_evaluation(sens_bounds):
    b = sens_bounds
    assert b.result["schema_version"] == "1.2.0"
    assert b.provenance["options"]["prune"] is False
    with pytest.raises(co.EngineError) as e:
        co.solve(b.model, hyperarc=True)
    assert e.value.diagnostics[0]["code"] == "B307"
    p = {nm: "1/4" for nm in b.observables}
    theta = {"delta": "1/2", "unused": "1/4"}
    ev = co.evaluate_with_parameters(b, p, theta, exact=True)
    assert ev["valid"]
    assert Fraction(ev["lower"]) == Fraction(-1, 2)
    assert Fraction(ev["upper"]) == Fraction(1, 2)
    assert ev["lower_term"] == 1 and ev["upper_term"] == 4
    assert ev["lower_active"] == [1, 5, 6, 7]
    assert ev["upper_active"] == [4, 5, 6, 7]
    # missing/unknown parameters, missing observables, infeasible points raise
    for bad_theta in ({"delta": "1/2"}, {"delta": "1/2", "unused": "1/4", "extra": 0}):
        with pytest.raises(co.EngineError, match="parameter"):
            co.evaluate_with_parameters(b, p, bad_theta)
    with pytest.raises(co.EngineError, match="observable"):
        co.evaluate_with_parameters(b, {k: v for k, v in list(p.items())[1:]}, theta)
    with pytest.raises(co.EngineError, match="infeasible"):
        co.evaluate_with_parameters(b, p, {"delta": "0", "unused": "1/4"})
    with pytest.raises(co.EngineError, match="infeasible"):
        co.evaluate_with_parameters(b, p, {"delta": "1/2", "unused": "1"})


def test_parameter_grid(sens_bounds):
    b = sens_bounds
    p = {nm: "1/4" for nm in b.observables}
    theta = {"delta": "1/2", "unused": "1/4"}
    ev = co.evaluate_with_parameters(b, p, theta, exact=True)
    grid = co.evaluate_parameter_grid(b, p, [
        theta, {"delta": "0", "unused": "1/4"},
        {"delta": "1/2", "unused": "1/2"}, {"delta": "bad", "unused": "1/4"},
    ], exact=True)
    assert len(grid) == 4
    assert [g.index for g in grid] == [0, 1, 2, 3]
    assert grid[0].result == ev and grid[0].error is None
    assert grid[1].result is None and isinstance(grid[1].error, co.EngineError)
    assert grid[1].error.code == "infeasible"
    assert "infeasible" in str(grid[1].error)
    assert grid[2].error is None and grid[2].result == ev
    assert isinstance(grid[3].error, co.EngineError)
    assert grid[3].error.code == "invalid"
    assert co.evaluate_parameter_grid(b, p, []) == []
    # malformed points are per-point errors, not aborts
    bad = co.evaluate_parameter_grid(b, p, [1, None, {"delta": None}, theta], exact=True)
    assert all(g.result is None and isinstance(g.error, co.EngineError) for g in bad[:3])
    assert all(g.error.code == "invalid" for g in bad[:3])
    assert bad[3].result == ev
    # exact=False gives floats
    evf = co.evaluate_with_parameters(b, p, theta)
    assert evf["lower"] == -0.5 and evf["upper"] == 0.5


def test_sensitivity_corpus_case():
    sens = Path(__file__).resolve().parents[3] / "corpus" / "sensitivity"
    points = json.loads((sens / "iv_defiers.points.json").read_text())
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        b = co.solve_cobound((sens / "iv_defiers.cobound").read_text())
    grid = co.evaluate_parameter_grid(b, points["probabilities"],
                                      [pt["parameters"] for pt in points["points"]], exact=True)
    for g, want in zip(grid, points["points"]):
        if want["status"] == "ok":
            assert Fraction(g.result["lower"]) == Fraction(want["lower"])
            assert Fraction(g.result["upper"]) == Fraction(want["upper"])
        else:
            assert g.result is None and isinstance(g.error, co.EngineError)
            assert g.error.code == "infeasible"
