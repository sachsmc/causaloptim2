"""Pruning budgets survive the Python facade and the Rust dispatch."""

import json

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


@pytest.mark.parametrize("invalid", [None, -1, 1.5, 1e15, True, "3", 2**64])
@pytest.mark.parametrize("op", ["solve", "matrices", "certificates"])
def test_native_dispatch_rejects_present_non_u64_budget(iv_model, invalid, op):
    request = {"op": op, "model": iv_model.json, "options": {"prune_budget": invalid}}
    out = json.loads(co._core.co_api(json.dumps(request)))
    assert out["ok"] is False
    assert "prune_budget" in out["diagnostics"][0]["message"]


@pytest.mark.parametrize("budget", [10**15, 2**53 - 1, 2**64 - 1])
def test_native_dispatch_preserves_valid_large_budget(iv_model, budget):
    request = {"op": "solve", "model": iv_model.json, "options": {"prune_budget": budget}}
    out = json.loads(co._core.co_api(json.dumps(request)))
    assert out["ok"] is True
    assert out["result"]["provenance"]["options"]["prune_budget"] == budget
