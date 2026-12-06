"""Bounds exported by causaloptim2 VERSION from a bound result (schema 1.0.0).
Query: p{Y(X = 1) = 1} - p{Y(X = 0) = 1}
Sharpness: sharp (conditions_hold, only_r_holds)
Lower bound: max of 8 term(s). Upper bound: min of 8 term(s).
Provenance: model hash sha256:594cab0cda49b19c319ef1588ca32b7c52047d5f9c2ddc65b68177b4a244f193
Solved by: causaloptim2 0.1.0 (backend cddlib)

Observables (function arguments; identifier = meaning [display form]):
  p_X_0_Y_0__Z_0  P(X = 0, Y = 0 | Z = 0)   [p[X=0,Y=0|Z=0]]
  p_X_1_Y_0__Z_0  P(X = 1, Y = 0 | Z = 0)   [p[X=1,Y=0|Z=0]]
  p_X_0_Y_1__Z_0  P(X = 0, Y = 1 | Z = 0)   [p[X=0,Y=1|Z=0]]
  p_X_1_Y_1__Z_0  P(X = 1, Y = 1 | Z = 0)   [p[X=1,Y=1|Z=0]]
  p_X_0_Y_0__Z_1  P(X = 0, Y = 0 | Z = 1)   [p[X=0,Y=0|Z=1]]
  p_X_1_Y_0__Z_1  P(X = 1, Y = 0 | Z = 1)   [p[X=1,Y=0|Z=1]]
  p_X_0_Y_1__Z_1  P(X = 0, Y = 1 | Z = 1)   [p[X=0,Y=1|Z=1]]
  p_X_1_Y_1__Z_1  P(X = 1, Y = 1 | Z = 1)   [p[X=1,Y=1|Z=1]]

Testable implications (checked by the _check function):
  p_X_0_Y_0__Z_1 + p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1 >= 0
  p_X_0_Y_0__Z_0 + p_X_0_Y_1__Z_0 + p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1 >= 0
  1 - p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1 >= 0
  1 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 >= 0

Functions: bounds_lower, bounds_upper, bounds_check and bounds; NumPy, vectorised by broadcasting.
"""

import numpy as np

bounds_observables = (
    "p_X_0_Y_0__Z_0",
    "p_X_1_Y_0__Z_0",
    "p_X_0_Y_1__Z_0",
    "p_X_1_Y_1__Z_0",
    "p_X_0_Y_0__Z_1",
    "p_X_1_Y_0__Z_1",
    "p_X_0_Y_1__Z_1",
    "p_X_1_Y_1__Z_1",
)
bounds_model_hash = "sha256:594cab0cda49b19c319ef1588ca32b7c52047d5f9c2ddc65b68177b4a244f193"


def bounds_lower(
    p_X_0_Y_0__Z_0,
    p_X_1_Y_0__Z_0,
    p_X_0_Y_1__Z_0,
    p_X_1_Y_1__Z_0,
    p_X_0_Y_0__Z_1,
    p_X_1_Y_0__Z_1,
    p_X_0_Y_1__Z_1,
    p_X_1_Y_1__Z_1,
):
    """Lower bound: the maximum of 8 terms.

    The arguments are numbers or arrays (broadcast together); returns a float or an array.
    """
    p_X_0_Y_0__Z_0 = np.asarray(p_X_0_Y_0__Z_0, dtype=float)
    p_X_1_Y_0__Z_0 = np.asarray(p_X_1_Y_0__Z_0, dtype=float)
    p_X_0_Y_1__Z_0 = np.asarray(p_X_0_Y_1__Z_0, dtype=float)
    p_X_1_Y_1__Z_0 = np.asarray(p_X_1_Y_1__Z_0, dtype=float)
    p_X_0_Y_0__Z_1 = np.asarray(p_X_0_Y_0__Z_1, dtype=float)
    p_X_1_Y_0__Z_1 = np.asarray(p_X_1_Y_0__Z_1, dtype=float)
    p_X_0_Y_1__Z_1 = np.asarray(p_X_0_Y_1__Z_1, dtype=float)
    p_X_1_Y_1__Z_1 = np.asarray(p_X_1_Y_1__Z_1, dtype=float)
    shape = np.broadcast_shapes(
        p_X_0_Y_0__Z_0.shape,
        p_X_1_Y_0__Z_0.shape,
        p_X_0_Y_1__Z_0.shape,
        p_X_1_Y_1__Z_0.shape,
        p_X_0_Y_0__Z_1.shape,
        p_X_1_Y_0__Z_1.shape,
        p_X_0_Y_1__Z_1.shape,
        p_X_1_Y_1__Z_1.shape,
    )
    out = np.full(shape, -np.inf)
    out = np.maximum(out, -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - 2*p_X_0_Y_1__Z_0 - 2*p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1)
    out = np.maximum(out, -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0)
    out = np.maximum(out, -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1)
    out = np.maximum(out, p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1)
    out = np.maximum(out, p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - 2*p_X_0_Y_1__Z_1 + p_X_1_Y_0__Z_0 - 2*p_X_1_Y_0__Z_1)
    out = np.maximum(out, p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1)
    out = np.maximum(out, -p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0)
    out = np.maximum(out, -p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1)
    return out[()]


def bounds_upper(
    p_X_0_Y_0__Z_0,
    p_X_1_Y_0__Z_0,
    p_X_0_Y_1__Z_0,
    p_X_1_Y_1__Z_0,
    p_X_0_Y_0__Z_1,
    p_X_1_Y_0__Z_1,
    p_X_0_Y_1__Z_1,
    p_X_1_Y_1__Z_1,
):
    """Upper bound: the minimum of 8 terms.

    The arguments are numbers or arrays (broadcast together); returns a float or an array.
    """
    p_X_0_Y_0__Z_0 = np.asarray(p_X_0_Y_0__Z_0, dtype=float)
    p_X_1_Y_0__Z_0 = np.asarray(p_X_1_Y_0__Z_0, dtype=float)
    p_X_0_Y_1__Z_0 = np.asarray(p_X_0_Y_1__Z_0, dtype=float)
    p_X_1_Y_1__Z_0 = np.asarray(p_X_1_Y_1__Z_0, dtype=float)
    p_X_0_Y_0__Z_1 = np.asarray(p_X_0_Y_0__Z_1, dtype=float)
    p_X_1_Y_0__Z_1 = np.asarray(p_X_1_Y_0__Z_1, dtype=float)
    p_X_0_Y_1__Z_1 = np.asarray(p_X_0_Y_1__Z_1, dtype=float)
    p_X_1_Y_1__Z_1 = np.asarray(p_X_1_Y_1__Z_1, dtype=float)
    shape = np.broadcast_shapes(
        p_X_0_Y_0__Z_0.shape,
        p_X_1_Y_0__Z_0.shape,
        p_X_0_Y_1__Z_0.shape,
        p_X_1_Y_1__Z_0.shape,
        p_X_0_Y_0__Z_1.shape,
        p_X_1_Y_0__Z_1.shape,
        p_X_0_Y_1__Z_1.shape,
        p_X_1_Y_1__Z_1.shape,
    )
    out = np.full(shape, np.inf)
    out = np.minimum(out, 2 - p_X_0_Y_0__Z_0 - 2*p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1)
    out = np.minimum(out, 1 + p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1 + p_X_1_Y_0__Z_0 - 2*p_X_1_Y_0__Z_1)
    out = np.minimum(out, 2 - p_X_0_Y_0__Z_1 - 2*p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1)
    out = np.minimum(out, 1 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - 2*p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1)
    out = np.minimum(out, 1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0)
    out = np.minimum(out, 1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_1)
    out = np.minimum(out, 1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0)
    out = np.minimum(out, 1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1)
    return out[()]


def bounds_check(
    p_X_0_Y_0__Z_0,
    p_X_1_Y_0__Z_0,
    p_X_0_Y_1__Z_0,
    p_X_1_Y_1__Z_0,
    p_X_0_Y_0__Z_1,
    p_X_1_Y_0__Z_1,
    p_X_0_Y_1__Z_1,
    p_X_1_Y_1__Z_1,
    tol=1e-10,
):
    """True where every testable implication (observable constraint) holds within tol.

    The standard probability constraints (nonnegativity, sums to one) are not checked.
    """
    p_X_0_Y_0__Z_0 = np.asarray(p_X_0_Y_0__Z_0, dtype=float)
    p_X_1_Y_0__Z_0 = np.asarray(p_X_1_Y_0__Z_0, dtype=float)
    p_X_0_Y_1__Z_0 = np.asarray(p_X_0_Y_1__Z_0, dtype=float)
    p_X_1_Y_1__Z_0 = np.asarray(p_X_1_Y_1__Z_0, dtype=float)
    p_X_0_Y_0__Z_1 = np.asarray(p_X_0_Y_0__Z_1, dtype=float)
    p_X_1_Y_0__Z_1 = np.asarray(p_X_1_Y_0__Z_1, dtype=float)
    p_X_0_Y_1__Z_1 = np.asarray(p_X_0_Y_1__Z_1, dtype=float)
    p_X_1_Y_1__Z_1 = np.asarray(p_X_1_Y_1__Z_1, dtype=float)
    shape = np.broadcast_shapes(
        p_X_0_Y_0__Z_0.shape,
        p_X_1_Y_0__Z_0.shape,
        p_X_0_Y_1__Z_0.shape,
        p_X_1_Y_1__Z_0.shape,
        p_X_0_Y_0__Z_1.shape,
        p_X_1_Y_0__Z_1.shape,
        p_X_0_Y_1__Z_1.shape,
        p_X_1_Y_1__Z_1.shape,
    )
    ok = np.full(shape, True)
    ok = ok & (p_X_0_Y_0__Z_1 + p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1 >= -tol)
    ok = ok & (p_X_0_Y_0__Z_0 + p_X_0_Y_1__Z_0 + p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1 >= -tol)
    ok = ok & (1 - p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1 >= -tol)
    ok = ok & (1 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 >= -tol)
    return ok[()]


def bounds(data=None, tol=1e-10, **observables):
    """Bounds on data: a mapping with one column per observable (identifier names) and/or
    keyword arguments (which take precedence).

    Returns a dict with keys "lower", "upper" and "valid" (testable implications hold).
    """

    def column(k):
        if k in observables:
            return observables[k]
        if data is None:
            raise KeyError("missing observable " + k)
        return data[k]

    args = [column(k) for k in bounds_observables]
    return {
        "lower": bounds_lower(*args),
        "upper": bounds_upper(*args),
        "valid": bounds_check(*args, tol=tol),
    }
