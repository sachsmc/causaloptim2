"""Float-origin simplex snapping; exact-origin inputs remain strict."""
import json
import warnings
from fractions import Fraction

import numpy as np
import pytest
import causaloptim2 as co


def test_snap_and_strict_inputs():
    m = co.model('X -> Y; X <-> Y', query='ATE(X -> Y)')
    b = co.solve(m)
    p = dict(zip(b.observables, [np.float64(1/3)] * 3 + [0.0]))
    with pytest.warns(UserWarning, match='W402.*max change'):
        ev = co.evaluate(b, probs=p, exact=True)
    with pytest.warns(UserWarning, match='W402.*max change'):
        lp = co.solve_at(m, p, exact=True)
    assert ev.valid == [True]
    assert (ev.lower[0], ev.upper[0]) == (lp['lower'], lp['upper'])
    assert sum(ev.p[0].values()) == 1
    assert not co.evaluate(b, probs=p, prob_tol=0).valid[0]
    with pytest.raises(co.EngineError, match='C401'):
        co.solve_at(m, p, prob_tol=0)
    for values in [['1.000000000001', '0', '0', '0'], [1.001, 0., 0., 0.]]:
        bad = dict(zip(b.observables, values))
        assert not co.evaluate(b, probs=bad).valid[0]
        with pytest.raises(co.EngineError, match='C401'):
            co.solve_at(m, bad)
    p = dict(zip(b.observables, [-1e-10, .5, .5, 0.]))
    with pytest.warns(UserWarning, match='W402'):
        assert co.evaluate(b, probs=p).valid == [True]
    with pytest.warns(UserWarning, match='W402'):
        co.solve_at(m, p)
    p = dict(zip(b.observables, [.25, .25, .15, .35]))
    with warnings.catch_warnings(record=True) as found:
        warnings.simplefilter('always')
        assert co.evaluate(b, probs=p).valid == [True]
        co.solve_at(m, p)
        assert not found
    p = dict(zip(b.observables, [Fraction(1, 3)] * 3 + [Fraction(0)]))
    with warnings.catch_warnings(record=True) as found:
        assert co.evaluate(b, probs=p).valid == [True]
        co.solve_at(m, p)
        assert not found


def test_legacy_partial_stratum_snap():
    b = co.solve(co.model('X -> Y; X <-> Y', query='ATE(X -> Y)'))
    result = json.loads(b.json)
    del result['extensions']['x-normalized-observable-groups']
    legacy = co.Bounds(result, json.dumps(result), b.model)
    p = dict(zip(b.observables, [.5000000001, .5, 0., 0.]))
    with pytest.warns(UserWarning, match='W402'):
        ev = co.evaluate(legacy, probs=p, exact=True)
    assert ev.valid == [True] and sum(ev.p[0].values()) == 1
    p = dict(zip(b.observables, [.25, .25, 0., 0.]))
    with warnings.catch_warnings(record=True) as found:
        ev = co.evaluate(legacy, probs=p, exact=True)
        assert ev.valid == [True] and sum(ev.p[0].values()) == Fraction(1, 2)
        assert not found


@pytest.mark.parametrize('spec,observation', [
    ('X -> Y; X <-> Y', None),
    ('Z -> X -> Y; X <-> Y', None),
    ('X -> Y; X <-> Y', {'regime': 'marginal', 'tables': [{'variables': ['X']}, {'variables': ['Y']}]}),
    ('X -> Y; X <-> Y', {'regime': 'joint', 'arms': [{'do': {'X': 1}, 'observe': 'Y'}]}),
])
def test_sample_distributions_agree_with_lp(spec, observation):
    m = co.model(spec, query='ATE(X -> Y)')
    if observation:
        m = m.set_observation(**observation)
    b = co.solve(m)
    draws = co.sample_distribution(m, 50, seed=1)
    with warnings.catch_warnings():
        warnings.simplefilter('ignore', UserWarning)
        ev = co.evaluate(b, probs=draws, exact=True)
        assert all(ev.valid)
        for i in range(50):
            lp = co.solve_at(m, draws.iloc[i].to_dict(), exact=True)
            assert (ev.lower[i], ev.upper[i]) == (lp['lower'], lp['upper'])
