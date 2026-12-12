"""The Python column of spec/api.md: one test per section (mirrors R test-api.R)."""

import warnings
from fractions import Fraction

import numpy as np
import pandas as pd
import pytest

import causaloptim2 as co
from conftest import IV_PROBS


@pytest.fixture(autouse=True)
def _quiet():
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        yield


# §1 graph and model construction
def test_model_construction_and_graph_editing(iv_model):
    m = iv_model
    assert isinstance(m, co.Model)
    assert len(m.variables) == 3
    assert {"name", "levels"} <= set(m.variables[0])
    assert len(m.edges) == 2
    assert m.latent_sets == [["X", "Y"]]
    assert m.monotone_edges == []
    assert len(m.add_edge("Z", "Y").edges) == 3
    assert len(m.remove_edge("Z", "Y").add_edge("Z", "Y").remove_edge("Z", "Y").edges) == 2
    assert len(m.add_latent(["Z", "Y"]).latent_sets) == 2
    assert m.remove_latent(["X", "Y"]).latent_sets == []
    m3 = m.set_levels({"X": 3})
    assert [v["levels"] for v in m3.variables if v["name"] == "X"] == [3]
    assert len(m.set_monotone(["X -> Y"]).monotone_edges) == 1
    import networkx as nx

    g = m.to_networkx()
    assert isinstance(g, nx.DiGraph)
    assert co.from_networkx(g, query="ATE(X -> Y)").variables == m.variables


def test_networkx_monotone_roundtrip(iv_model):
    # R's to_igraph writes "edge.monotone"; the Python round trip must keep
    # monotone edges (previously to_networkx wrote "monotone" and from_networkx
    # read only "edge.monotone", so monotone edges were lost).
    m = iv_model.set_monotone(["Z -> X"])
    g = m.to_networkx()
    assert g.edges[("Z", "X")]["edge.monotone"] == 1
    m2 = co.from_networkx(g, query=m.query)
    assert m2.monotone_edges == ["Z -> X"]
    assert m2.model_hash() == m.model_hash()
    # also accept the legacy "monotone" spelling on read
    import networkx as nx

    g2 = nx.DiGraph()
    for v in ["Z", "X", "Y"]:
        g2.add_node(v, levels=2, latent=0)
    g2.add_edge("Z", "X", monotone=1)
    g2.add_edge("X", "Y", monotone=0)
    assert co.from_networkx(g2, query="ATE(X -> Y)").monotone_edges == ["Z -> X"]


def test_observation_regimes_sides_metadata_checks(iv_model):
    m = iv_model
    for mm in [
        m.set_observation(regime="joint"),
        m.set_observation(regime="selection", condition={"Z": 1}),
        m.set_observation(regime="marginal", tables=[{"variables": ["X", "Z"]},
                                                     {"variables": ["Y", "Z"]}]),
        m.set_observation(regime="joint", arms=[{"do": {"X": 1}, "observe": "Y"}]),
    ]:
        assert isinstance(mm, co.Model)
    assert isinstance(m.set_sides(["Z"], ["X", "Y"]), co.Model)
    assert isinstance(m.set_sides(None, None), co.Model)
    assert m.set_metadata(title="t", description="d", citation="c").document["metadata"]["title"] == "t"
    chk = co.check_model(m)
    assert chk["ok"]
    assert isinstance(chk["diagnostics"], pd.DataFrame)
    s = co.sides(m)
    assert s["left"] == ["Z"]
    assert s["right"] == ["X", "Y"]
    assert isinstance(co.sides(m, alternatives=True)["alternatives"], pd.DataFrame)
    assert isinstance(co.model_used(m), dict)
    assert co.model_size(m)["n_response_types"] > 0


# §2 query and constraints
def test_query_constraints_and_parsing(iv_model):
    m = iv_model
    assert m.set_query("ATE(X -> Y)").query
    assert len(m.add_constraint("Y(X = 1) >= Y(X = 0)").constraints) == 1
    assert len(m.set_constraints(["Y(X = 1) >= Y(X = 0)", "p{X = 1} <= 1/2"]).constraints) == 2
    assert len(m.add_parameter("theta", "0", "1", default="1/2").document["parameters"]) == 1
    assert isinstance(co.parse_query("ATE(X -> Y)")["ast"], dict)
    assert isinstance(co.parse_constraint("Y(X = 1) >= Y(X = 0)")["ast"], dict)
    assert isinstance(co.canonical_query("ATE(X -> Y)"), str)
    assert isinstance(co.expand_query(m), str)
    assert len(co.intervention_paths(m)) == 2
    assert len(co.check_query(m)) >= 1
    assert len(co.shorthands()) > 0


# §3 solve
def test_solve_accessors_print_and_format(iv_model, iv_bounds):
    b = iv_bounds
    assert isinstance(b, co.Bounds)
    assert isinstance(co.solve(iv_model, backend="cddlib"), co.Bounds)
    assert isinstance(co.solve(iv_model, prune=False), co.Bounds)
    assert isinstance(co.solve(iv_model, timeout=60), co.Bounds)
    assert len(co.solve_many([iv_model, iv_model])) == 2
    assert len(b.observables) == 8
    assert all("[" in d for d in b.observables_display())
    lt = b.lower_terms()
    assert all(k in lt[0] for k in ("term", "constant", "coefficients"))
    assert len(b.upper_terms()) == len(b.result["upper"]["terms"])
    assert len(b.observable_constraints) > 0
    assert len(b.observable_constraints_exact()) > 0
    assert isinstance(b.sharpness, dict)
    assert isinstance(b.provenance, dict)
    assert co.same_bounds(b, co.solve(iv_model))
    assert "MAX" in str(b)
    assert isinstance(b.format(), str)
    assert isinstance(b.format(notation="display"), str)
    assert isinstance(str(iv_model), str)


# §4 evaluate
def test_evaluate_on_probabilities_counts_and_data(iv_bounds):
    b = iv_bounds
    p = {nm: "1/4" for nm in b.observables}
    ev = co.evaluate(b, probs=p)
    assert len(ev) == 1
    assert ev.valid == [True]
    assert ev.to_pandas().shape == (1, 6)
    evx = co.evaluate(b, probs=p, exact=True)
    assert isinstance(evx.lower[0], Fraction)
    cnt = pd.DataFrame({"X": [0] * 4 + [1] * 4, "Y": [0, 0, 1, 1] * 2,
                        "Z": [0, 1] * 4, "count": [10, 12, 14, 16, 11, 13, 15, 17]})
    assert len(co.evaluate(b, counts=cnt)) == 1
    rng = np.random.default_rng(1)
    d = pd.DataFrame({"X": rng.integers(0, 2, 200), "Y": rng.integers(0, 2, 200),
                      "Z": rng.integers(0, 2, 200)})
    assert len(co.evaluate(b, data=d)) == 1
    df = pd.DataFrame([[Fraction(1, 4)] * 8] * 2, columns=b.observables)
    assert co.evaluate(b, probs=df).valid == [True, True]
    with pytest.raises(co.EngineError, match="exactly one"):
        co.evaluate(b, probs=p, data=d)
    op = co.observable_probs(b, counts=cnt)
    assert len(op) == 8
    assert list(co.check_observable_constraints(b, probs=p)) == [False]
    f = co.as_function(b)
    v = f(p)
    assert set(v) == {"lower", "upper"}
    assert v["lower"] == ev.lower[0]
    # joint-probability table form of probs
    jt = pd.DataFrame({"X": [0] * 4 + [1] * 4, "Y": [0, 0, 1, 1] * 2, "Z": [0, 1] * 4,
                       "prob": [1 / 8] * 8})
    assert co.evaluate(b, probs=jt).valid == [True]


# Exact validity uses the shared evaluator, not just model implications.
@pytest.mark.parametrize("mass,valid", [("2", False), ("1/2", False), ("1", True)])
def test_exact_observable_simplex_and_diagnostics(mass, valid):
    m = co.model("X -> Y; X <-> Y", query="ATE(X -> Y)")
    b = co.solve(m)
    p = {nm: "0" for nm in b.observables}
    p["p_X_0_Y_0"] = mass
    result = co.evaluate(b, probs=p, exact=True)
    assert result.valid == [valid]
    assert bool(result.probability_violations[0]) is not valid
    assert result.violations == [[]]
    if valid:
        assert (result.lower[0], result.upper[0]) == (Fraction(0), Fraction(1))
        assert Fraction(co.solve_at(m, p, exact=True)["lower"]) == 0
    else:
        with pytest.raises(co.EngineError):
            co.solve_at(m, p, exact=True)


# §5 bootstrap
def test_bootstrap(iv_bounds):
    b = iv_bounds
    rng = np.random.default_rng(2)
    d = pd.DataFrame({"X": rng.integers(0, 2, 80), "Y": rng.integers(0, 2, 80),
                      "Z": rng.integers(0, 2, 80)})
    bo = co.bootstrap(b, data=d, n_boot=20, seed=1)
    assert isinstance(bo, co.BootstrapResult)
    assert set(bo.ci) == {"lower", "upper"}
    assert bo.ci["lower"]["lo"] <= bo.ci["lower"]["hi"]
    assert bo.ci["upper"]["lo"] <= bo.ci["upper"]["hi"]
    assert len(bo.replicates) == 20
    cnt = pd.DataFrame({"X": [0] * 4 + [1] * 4, "Y": [0, 0, 1, 1] * 2, "Z": [0, 1] * 4,
                        "count": [10, 12, 14, 16, 11, 13, 15, 17]})
    assert isinstance(co.bootstrap(b, counts=cnt, n_boot=10, seed=1), co.BootstrapResult)
    assert isinstance(co.bootstrap(b, data=d, n_boot=10, method="basic", strata=["Z"], seed=1),
                      co.BootstrapResult)


# §6 intermediates
def test_intermediate_objects(iv_model):
    pr = co.compile_model(iv_model)
    rt = pr.response_types()
    assert all(c in rt.columns for c in ("name", "label", "name_1x", "merged_column"))
    P = pr.p_matrix()
    assert P.shape[0] == 8
    assert set(np.unique(P)) <= {0.0, 1.0}
    assert pr.p_matrix(type="Pstar").shape == P.shape
    L = pr.p_matrix(type="Lambda")
    assert L.shape == (8, 8)
    assert sum(1 for i in range(8) if L[i, i] != "0") == 8
    assert isinstance(pr.p_matrix(exact=True)[0, 0], Fraction)
    ob = pr.objective()
    assert all(k in ob for k in ("constant", "alpha", "total", "terms"))
    assert len(ob["total"]) == P.shape[1]
    assert pr.objective(full=True) is not None
    lp = pr.lp()
    assert all(k in lp for k in ("A_eq", "b_eq", "A_ineq", "b_ineq", "objective", "sense",
                                 "variable_names", "row_names", "constraint_rows"))
    assert lp["row_names"][0] == "normalisation"
    assert pr.lp(side="upper")["sense"] == "maximize"
    assert len(pr.dual_vertices()) > 0
    assert len(pr.dual_vertices(side="upper")) > 0
    oc = pr.observable_constraints()
    assert "constraints" in oc and "hrep" in oc
    assert isinstance(pr.explain(), dict)


# §7 certificates
def test_certificates(iv_model, iv_bounds):
    ce = co.certificates(iv_bounds)
    assert len(ce.validity) > 0
    assert len(ce.sharpness) > 0
    ca = co.certify_at(iv_model, IV_PROBS)
    assert len(ca.witnesses) == 2
    assert co.verify_certificate(ca) is True
    assert co.verify_certificate(ca, probs=IV_PROBS) is True
    bc = co.solve(iv_model, certificates=True)
    assert co.verify_certificate(bc) is True


# §8 export
@pytest.mark.parametrize("fmt", ["latex", "mathml", "markdown", "text", "json",
                                 "r", "python", "js", "stan", "julia"])
def test_export(iv_bounds, fmt, tmp_path):
    x = co.export(iv_bounds, fmt)
    assert isinstance(x, str) and len(x) > 0
    f = tmp_path / f"out.{fmt}"
    assert co.export(iv_bounds, fmt, file=str(f)) == str(f)
    assert f.exists()


def test_lp_export(iv_model):
    pr = co.compile_model(iv_model)
    for fmt in ("cdd_ine", "lrs", "json"):
        assert isinstance(co.export_lp(pr, fmt), str)
    for fmt in ("mps", "lp"):
        assert isinstance(co.export_lp(pr, fmt, at=IV_PROBS), str)
    with pytest.raises(co.EngineError):
        co.export_lp(pr, "mps")  # numeric formats need `at`


# §9 simulation
def test_simulation_helpers(iv_model):
    s = co.sample_distribution(iv_model, n=5, seed=1)
    assert s.shape == (5, 8)
    assert set(s.columns) == set(co.solve(iv_model).observables)
    r = co.sample_distribution_rational(iv_model, n=3, denominator=1000, seed=1)
    assert r.shape == (3, 8)
    assert all(isinstance(v, str) for v in r.iloc[0])
    sim = co.simulate_bounds(iv_model, n_sim=5, seed=1)
    assert set(sim.columns) == {"truth", "lower", "upper", "width", "covered"}
    assert len(sim) == 5
    assert bool(((sim["truth"] >= sim["lower"] - 1e-9) &
                 (sim["truth"] <= sim["upper"] + 1e-9)).all())
    rm = co.random_model(n_vars=3, seed=1)
    assert isinstance(rm, co.Model) and rm.query


# §11 IO
def test_io_roundtrip(iv_model, iv_bounds, tmp_path):
    f = tmp_path / "m.cobound"
    co.write_cobound(iv_model, str(f))
    m2 = co.read_cobound(str(f))
    assert co.model_hash(m2) == co.model_hash(iv_model)
    g = tmp_path / "b.json"
    co.write_bounds(iv_bounds, str(g))
    b2 = co.read_bounds(str(g))
    p = {nm: "1/4" for nm in iv_bounds.observables}
    assert co.evaluate(b2, probs=p).lower == co.evaluate(iv_bounds, probs=p).lower
    m3 = co.from_json(co.to_json(iv_model))
    assert isinstance(m3, co.Model)
    b3 = co.from_json(co.to_json(iv_bounds))
    assert isinstance(b3, co.Bounds)
    assert co.same_bounds(iv_bounds, co.solve(m3))
    with pytest.raises(co.EngineError):
        co.to_json("nope")


def test_contract_errors(iv_model, iv_bounds):
    with pytest.raises(co.EngineError) as e:
        co.solve(iv_model, backend="native")
    assert e.value.diagnostics[0]["code"] == "B301"
    with pytest.raises(co.EngineError) as e:
        co.solve(iv_model, timeout=0.001)
    assert e.value.diagnostics[0]["code"] == "X103"
    with pytest.raises(co.EngineError):
        co.solve(iv_model, backend="bogus")
    # backends agree
    assert co.same_bounds(co.solve(iv_model, backend="cddlib"),
                          co.solve(iv_model, backend="lrslib"))
    # solve_at agrees with evaluate at a feasible exact point
    cnt = pd.DataFrame({"X": [0] * 4 + [1] * 4, "Y": [0, 0, 1, 1] * 2, "Z": [0, 1] * 4,
                        "count": [10, 12, 14, 16, 11, 13, 15, 17]})
    p = co.observable_probs(iv_bounds, counts=cnt, exact=True)
    sa = co.solve_at(iv_model, p, exact=True)
    ev = co.evaluate(iv_bounds, probs=p, exact=True)
    assert Fraction(sa["lower"]) == Fraction(str(ev.lower[0]))
    assert Fraction(sa["upper"]) == Fraction(str(ev.upper[0]))


def test_certificate_tampering_is_rejected(iv_model):
    ca = co.certify_at(iv_model, IV_PROBS)
    ca.witnesses = ca.witnesses.copy()
    ca.witnesses["q"] = list(ca.witnesses["q"])
    ca.witnesses.at[0, "q"] = {k: Fraction(1, 2) for k in ca.witnesses.at[0, "q"]}
    verdict = co.verify_certificate(ca)
    assert verdict is not True
    assert "C401" in verdict["code"].tolist()


def test_numpy_scalars_in_evaluation(iv_model, iv_bounds):
    # Numpy scalars must be read as rationals, not via repr() ("np.float64(...)").
    b = iv_bounds
    s = co.sample_distribution(iv_model, n=3, seed=1)
    assert len(co.evaluate(b, probs=s)) == 3  # DataFrame of scenarios
    assert len(co.evaluate(b, probs=s.iloc[0])) == 1  # Series row
    ev_np = co.evaluate(b, probs={k: np.float64(v) for k, v in s.iloc[0].items()})
    ev_py = co.evaluate(b, probs={k: float(v) for k, v in s.iloc[0].items()})
    assert ev_np.lower == ev_py.lower and ev_np.upper == ev_py.upper
    cnt = {k: np.int64(10) for k in b.observables}
    assert len(co.evaluate(b, counts=cnt)) == 1
