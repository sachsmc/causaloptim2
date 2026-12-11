"""Shared fixtures: the IV model/bounds used through most of the suite (R test-api.R)."""

import pathlib
import warnings
from fractions import Fraction

import pytest

import causaloptim2 as co

REPO = pathlib.Path(__file__).resolve().parents[3]
CORPUS = REPO / "corpus" / "cases"

IV_PROBS = {
    "p_X_0_Y_0__Z_0": "171/991", "p_X_0_Y_0__Z_1": "134/991",
    "p_X_1_Y_0__Z_0": "311/991", "p_X_1_Y_0__Z_1": "103/991",
    "p_X_0_Y_1__Z_0": "302/991", "p_X_0_Y_1__Z_1": "357/991",
    "p_X_1_Y_1__Z_0": "207/991", "p_X_1_Y_1__Z_1": "397/991",
}


@pytest.fixture(scope="module")
def iv_model():
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        return co.model("Z -> X -> Y; X <-> Y", query="ATE(X -> Y)")


@pytest.fixture(scope="module")
def iv_bounds(iv_model):
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        return co.solve(iv_model)


def rat(s):
    return Fraction(str(s))
