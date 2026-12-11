"""Pruning budgets survive the Python facade and the Rust dispatch."""

import numpy as np
import pytest

import causaloptim2 as co


def test_pruning_budget_is_atomic_and_warns(iv_model):
    with pytest.warns(UserWarning, match="W302"):
        bounded = co.solve(iv_model, prune_budget=np.int64(0))
    plain = co.solve(iv_model, prune=False)
    assert bounded.result["lower"] == plain.result["lower"]
    assert bounded.result["upper"] == plain.result["upper"]
    options = bounded.result["provenance"]["options"]
    assert options["prune"] is False
    assert options["prune_skipped_reason"] == "budget_exceeded"
    assert options["prune_budget"] == 0
    with pytest.warns(UserWarning, match="W302"):
        via_method = iv_model.solve(prune_budget=0, timeout=60)
    assert via_method.result["lower"] == plain.result["lower"]
    assert via_method.result["upper"] == plain.result["upper"]


@pytest.mark.parametrize("invalid", [-1, 1.5, float("inf"), True, "0", 2**64])
def test_pruning_budget_rejects_invalid_values(iv_model, invalid):
    with pytest.raises(co.EngineError, match="prune_budget"):
        co.solve(iv_model, prune_budget=invalid)
