"""Corpus parity (mirrors R test-corpus.R): every corpus case solves and its
sample points evaluate exactly as the 1.1.0 reference data say.

Cases with a large response-type count are slow under the vendored mini-gmp
arithmetic; they are skipped unless CO_PY_SLOW=1 (the cross-check script runs
all of them). `expected_error` cases: 2.0 must either solve (the two implicit
path-completion cases) or refuse with a diagnostic (the two genuinely
non-linear ones).
"""

import json
import os
import warnings
from fractions import Fraction
from pathlib import Path

import pytest

import causaloptim2 as co

CASES = sorted(Path(__file__).resolve().parents[3].joinpath("corpus", "cases").glob("*.cobound"))
SLOW = {"iv_med_explicit", "two_ivs", "iv_z4", "med_total", "med_total_alt",
        "med_cde", "med_nde", "rj_med_cde0", "rj_med_cde1", "rj_med_nde0", "rj_med_nde1",
        "iv_med_implicit", "ods_iv", "iv_y3_true", "iv_y3_eff1", "iv_y3_eff2",
        "interventional_direct"}
GOOD_REASON_ERRORS = {"iv_treated_nonlinear", "iv_contaminated"}


def _case_ids():
    return [p.stem for p in CASES]


@pytest.mark.parametrize("case_path", CASES, ids=_case_ids())
def test_corpus_case(case_path):
    case_id = case_path.stem
    if case_id in SLOW and os.environ.get("CO_PY_SLOW") != "1":
        pytest.skip("slow case (CO_PY_SLOW=1 to run)")
    expected = json.loads((case_path.with_suffix("").with_suffix(".expected.json")).read_text())
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        m = co.read_cobound(str(case_path))
        try:
            b = co.solve(m, backend="cddlib", prune=False)
        except co.EngineError:
            assert case_id in GOOD_REASON_ERRORS, f"{case_id}: unexpected engine error"
            return
    assert case_id not in GOOD_REASON_ERRORS
    if "bounds" not in expected:
        # A 1.x failure that 2.0 must solve (implicit path completion): no
        # reference terms were recorded, so only the solve itself is checked.
        return
    # term sets agree with the reference bounds (order may differ)
    for side in ("lower", "upper"):
        got = {(t["constant"], tuple(sorted(
            (k, Fraction(v)) for k, v in t["coefficients"].items() if Fraction(v) != 0)))
            for t in b.result[side]["terms"]}
        want = {(t["constant"], tuple(sorted(
            (k, Fraction(v)) for k, v in t["coefficients"].items() if Fraction(v) != 0)))
            for t in expected["bounds"][side]["terms"]}
        assert got == want, f"{case_id} {side}: term sets differ"
    # every sampled point evaluates exactly
    symbols = [p["symbol"] for p in expected["parameters"]]
    for point in expected["sample_points"]:
        probs = dict(zip(symbols, point["p"]))
        ev = co.evaluate(b, probs=probs, exact=True)
        assert Fraction(ev.lower[0]) == Fraction(point["lower"]), case_id
        assert Fraction(ev.upper[0]) == Fraction(point["upper"]), case_id
        assert ev.valid[0] == point["satisfies_observable_constraints"], case_id
