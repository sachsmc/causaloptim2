"""Observable naming (spec/observable-naming.md): display form <-> identifier
form <-> structured {event, given}. Standard library only.

    python spec/tools/naming.py        # runs the round-trip self-test
"""

from __future__ import annotations

import re
import sys

NAME = r"[A-Za-z][A-Za-z0-9]*"
LEVEL = r"(?:0|[1-9][0-9]*)"
ITEM_D = rf"{NAME}={LEVEL}"
ITEM_I = rf"{NAME}_{LEVEL}"
DISPLAY_RE = re.compile(rf"^p\[({ITEM_D}(?:,{ITEM_D})*)(?:\|({ITEM_D}(?:,{ITEM_D})*))?\]$")
IDENT_RE = re.compile(rf"^p_({ITEM_I}(?:_{ITEM_I})*)(?:__({ITEM_I}(?:_{ITEM_I})*))?$")
NAME_RE = re.compile(rf"^{NAME}$")


def _order(d: dict) -> list:
    # ASCII (byte) order of names; names are ASCII alphanumerics.
    return sorted(d.items(), key=lambda kv: kv[0].encode("ascii"))


def _check(event: dict, given: dict):
    if not event:
        raise ValueError("an observable needs a non-empty event")
    for d in (event, given):
        for k, v in d.items():
            if not NAME_RE.match(k):
                raise ValueError(f"invalid variable name {k!r}")
            if not isinstance(v, int) or isinstance(v, bool) or v < 0:
                raise ValueError(f"invalid level {v!r} for {k}")
    both = set(event) & set(given)
    if both:
        raise ValueError(f"variables in both event and given: {sorted(both)}")


def display(event: dict, given: dict | None = None) -> str:
    given = given or {}
    _check(event, given)
    s = "p[" + ",".join(f"{k}={v}" for k, v in _order(event))
    if given:
        s += "|" + ",".join(f"{k}={v}" for k, v in _order(given))
    return s + "]"


def identifier(event: dict, given: dict | None = None) -> str:
    given = given or {}
    _check(event, given)
    s = "p_" + "_".join(f"{k}_{v}" for k, v in _order(event))
    if given:
        s += "__" + "_".join(f"{k}_{v}" for k, v in _order(given))
    return s


def parse_display(s: str):
    m = DISPLAY_RE.match(s)
    if not m:
        raise ValueError(f"not a display-form observable: {s!r}")

    def items(part):
        out = {}
        for it in part.split(","):
            k, v = it.split("=")
            if k in out:
                raise ValueError(f"duplicate variable {k} in {s!r}")
            out[k] = int(v)
        return out

    ev = items(m.group(1))
    gv = items(m.group(2)) if m.group(2) else {}
    if display(ev, gv) != s:
        raise ValueError(f"not canonical (variable order): {s!r}")
    return ev, gv


def parse_identifier(s: str):
    m = IDENT_RE.match(s)
    if not m:
        raise ValueError(f"not an identifier-form observable: {s!r}")

    def items(part):
        toks = part.split("_")
        out = {}
        for k, v in zip(toks[0::2], toks[1::2]):
            if k in out:
                raise ValueError(f"duplicate variable {k} in {s!r}")
            out[k] = int(v)
        return out

    ev = items(m.group(1))
    gv = items(m.group(2)) if m.group(2) else {}
    if identifier(ev, gv) != s:
        raise ValueError(f"not canonical (variable order): {s!r}")
    return ev, gv


def display_to_identifier(s: str) -> str:
    return identifier(*parse_display(s))


def identifier_to_display(s: str) -> str:
    return display(*parse_identifier(s))


def _selftest() -> int:
    import itertools
    import random

    rng = random.Random(20261204)
    names = ["X", "X1", "X10", "Y", "Z", "Z1", "a", "M2b", "S"]
    n = 0
    for _ in range(5000):
        k = rng.randint(1, 5)
        vs = rng.sample(names, k)
        cut = rng.randint(1, k)
        ev = {v: rng.randint(0, 12) for v in vs[:cut]}
        gv = {v: rng.randint(0, 12) for v in vs[cut:]}
        d, i = display(ev, gv), identifier(ev, gv)
        assert parse_display(d) == (ev, gv), d
        assert parse_identifier(i) == (ev, gv), i
        assert display_to_identifier(d) == i and identifier_to_display(i) == d
        n += 1
    # the 1.x ambiguity: X1 at level 0 vs X at level 10
    a = identifier({"X1": 0}, {})
    b = identifier({"X": 10}, {})
    assert a != b, (a, b)
    # injectivity over a small exhaustive universe
    seen = {}
    for ev_items in itertools.product(range(3), repeat=2):
        for g in range(12):
            ev = {"X": ev_items[0], "X1": ev_items[1]}
            gv = {"Z": g}
            i = identifier(ev, gv)
            assert i not in seen, (i, seen.get(i), ev)
            seen[i] = (ev, gv)
    for bad in ["p[Y=1,X=0]", "p[X=01]", "p[X=1|X=0]", "p_X_1__", "p_Y_1_X_0", "p_X1_Y0__Z1"]:
        try:
            parse_display(bad) if bad.startswith("p[") else parse_identifier(bad)
        except ValueError:
            continue
        raise AssertionError(f"accepted non-canonical {bad!r}")
    print(f"naming self-test passed ({n} random round trips, X1=0 -> {a}, X=10 -> {b})")
    return 0


if __name__ == "__main__":
    sys.exit(_selftest())
