"""Observable naming (spec/observable-naming.md): display form <-> identifier
form <-> structured {event, given, do}. Standard library only.

`do` (bound-result schema 1.1, observation regimes of card X1) is the intervention of an
experimental-arm observable: p[Y=1|do(X=1)] <-> p_Y_1__do_X_1. With an empty `do` the forms
are exactly those of schema 1.0.

    python spec/tools/naming.py        # runs the round-trip self-test
"""

from __future__ import annotations

import re
import sys

NAME = r"[A-Za-z][A-Za-z0-9]*"
LEVEL = r"(?:0|[1-9][0-9]*)"
ITEM_D = rf"{NAME}={LEVEL}"
ITEM_I = rf"{NAME}_{LEVEL}"
LIST_D = rf"{ITEM_D}(?:,{ITEM_D})*"
LIST_I = rf"{ITEM_I}(?:_{ITEM_I})*"
DISPLAY_RE = re.compile(
    rf"^p\[({LIST_D})(?:\|(?:({LIST_D})(?:,do\(({LIST_D})\))?|do\(({LIST_D})\)))?\]$"
)
# `__do_` is unambiguous: in a given part a variable named `do` is followed by `_<digit>`,
# while the intervention marker `__do_` is followed by a name (a letter).
IDENT_RE = re.compile(rf"^p_({LIST_I})(?:__(?!do_[A-Za-z])({LIST_I}))?(?:__do_({LIST_I}))?$")
NAME_RE = re.compile(rf"^{NAME}$")


def _order(d: dict) -> list:
    # ASCII (byte) order of names; names are ASCII alphanumerics.
    return sorted(d.items(), key=lambda kv: kv[0].encode("ascii"))


def _check(event: dict, given: dict, do: dict):
    if not event:
        raise ValueError("an observable needs a non-empty event")
    for d in (event, given, do):
        for k, v in d.items():
            if not NAME_RE.match(k):
                raise ValueError(f"invalid variable name {k!r}")
            if not isinstance(v, int) or isinstance(v, bool) or v < 0:
                raise ValueError(f"invalid level {v!r} for {k}")
    for a, b, what in ((event, given, "event and given"), (event, do, "event and do"),
                       (given, do, "given and do")):
        both = set(a) & set(b)
        if both:
            raise ValueError(f"variables in both {what}: {sorted(both)}")


def display(event: dict, given: dict | None = None, do: dict | None = None) -> str:
    given = given or {}
    do = do or {}
    _check(event, given, do)
    s = "p[" + ",".join(f"{k}={v}" for k, v in _order(event))
    parts = []
    if given:
        parts.append(",".join(f"{k}={v}" for k, v in _order(given)))
    if do:
        parts.append("do(" + ",".join(f"{k}={v}" for k, v in _order(do)) + ")")
    if parts:
        s += "|" + ",".join(parts)
    return s + "]"


def identifier(event: dict, given: dict | None = None, do: dict | None = None) -> str:
    given = given or {}
    do = do or {}
    _check(event, given, do)
    s = "p_" + "_".join(f"{k}_{v}" for k, v in _order(event))
    if given:
        s += "__" + "_".join(f"{k}_{v}" for k, v in _order(given))
    if do:
        s += "__do_" + "_".join(f"{k}_{v}" for k, v in _order(do))
    return s


def parse_display(s: str):
    """Returns (event, given, do)."""
    m = DISPLAY_RE.match(s)
    if not m:
        raise ValueError(f"not a display-form observable: {s!r}")

    def items(part):
        out = {}
        if not part:
            return out
        for it in part.split(","):
            k, v = it.split("=")
            if k in out:
                raise ValueError(f"duplicate variable {k} in {s!r}")
            out[k] = int(v)
        return out

    ev = items(m.group(1))
    gv = items(m.group(2))
    dv = items(m.group(3) or m.group(4))
    if display(ev, gv, dv) != s:
        raise ValueError(f"not canonical (variable order): {s!r}")
    return ev, gv, dv


def parse_identifier(s: str):
    """Returns (event, given, do)."""
    m = IDENT_RE.match(s)
    if not m:
        raise ValueError(f"not an identifier-form observable: {s!r}")

    def items(part):
        out = {}
        if not part:
            return out
        toks = part.split("_")
        for k, v in zip(toks[0::2], toks[1::2]):
            if k in out:
                raise ValueError(f"duplicate variable {k} in {s!r}")
            out[k] = int(v)
        return out

    ev = items(m.group(1))
    gv = items(m.group(2))
    dv = items(m.group(3))
    if identifier(ev, gv, dv) != s:
        raise ValueError(f"not canonical (variable order): {s!r}")
    return ev, gv, dv


def display_to_identifier(s: str) -> str:
    return identifier(*parse_display(s))


def identifier_to_display(s: str) -> str:
    return display(*parse_identifier(s))


def _selftest() -> int:
    import itertools
    import random

    rng = random.Random(20261204)
    names = ["X", "X1", "X10", "Y", "Z", "Z1", "a", "M2b", "S", "do", "doX"]
    n = 0
    for _ in range(5000):
        k = rng.randint(1, 6)
        vs = rng.sample(names, k)
        cut = rng.randint(1, k)
        cut2 = rng.randint(cut, k)
        ev = {v: rng.randint(0, 12) for v in vs[:cut]}
        gv = {v: rng.randint(0, 12) for v in vs[cut:cut2]}
        dv = {v: rng.randint(0, 12) for v in vs[cut2:]} if rng.random() < 0.5 else {}
        d, i = display(ev, gv, dv), identifier(ev, gv, dv)
        assert parse_display(d) == (ev, gv, dv), d
        assert parse_identifier(i) == (ev, gv, dv), i
        assert display_to_identifier(d) == i and identifier_to_display(i) == d
        n += 1
    # schema 1.0 forms are unchanged without `do`
    assert identifier({"X": 1, "Y": 0}, {"Z": 1}) == "p_X_1_Y_0__Z_1"
    assert display({"X": 1, "Y": 0}, {"Z": 1}) == "p[X=1,Y=0|Z=1]"
    assert identifier({"Y": 1}, {}, {"X": 1}) == "p_Y_1__do_X_1"
    assert display({"Y": 1}, {}, {"X": 1}) == "p[Y=1|do(X=1)]"
    # a variable named `do` in the given part is not an intervention
    assert parse_identifier("p_Y_1__do_1") == ({"Y": 1}, {"do": 1}, {})
    # the 1.x ambiguity: X1 at level 0 vs X at level 10
    a = identifier({"X1": 0}, {})
    b = identifier({"X": 10}, {})
    assert a != b, (a, b)
    # injectivity over a small exhaustive universe
    seen = {}
    for ev_items in itertools.product(range(3), repeat=2):
        for g in range(12):
            for dlev in (None, 0, 1):
                ev = {"X": ev_items[0], "X1": ev_items[1]}
                gv = {"Z": g}
                dv = {} if dlev is None else {"W": dlev}
                i = identifier(ev, gv, dv)
                assert i not in seen, (i, seen.get(i), ev)
                seen[i] = (ev, gv, dv)
    for bad in ["p[Y=1,X=0]", "p[X=01]", "p[X=1|X=0]", "p_X_1__", "p_Y_1_X_0", "p_X1_Y0__Z1",
                "p[Y=1|do(X=1),Z=0]", "p[Y=1|do()]", "p_Y_1__do_", "p_Y_1__do_X_1__Z_0",
                "p[Y=1|do(Y=1)]"]:
        try:
            parse_display(bad) if bad.startswith("p[") else parse_identifier(bad)
        except ValueError:
            continue
        raise AssertionError(f"accepted non-canonical {bad!r}")
    print(f"naming self-test passed ({n} random round trips, X1=0 -> {a}, X=10 -> {b})")
    return 0


if __name__ == "__main__":
    sys.exit(_selftest())
