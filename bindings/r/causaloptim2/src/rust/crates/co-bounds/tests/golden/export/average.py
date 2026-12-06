"""Bounds exported by causaloptim2 VERSION from a bound result (schema 1.1.0).
Query: p{Y(X = 1) = 1} - p{Y(X = 0) = 1}
Sharpness: valid, sharpness not guaranteed (covariate_average_valid, covariate_average_sharp_iff_uniform)
Bounds: weighted sums of stratum bounds.
Provenance: model hash sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8
Solved by: causaloptim2 0.1.0 (backend cddlib)

Observables (function arguments; identifier = meaning [display form]):
  p_S_0               P(S = 0)   [p[S=0]]
  p_X_0_Y_0__S_0_Z_0  P(X = 0, Y = 0 | S = 0, Z = 0)   [p[X=0,Y=0|S=0,Z=0]]
  p_X_1_Y_0__S_0_Z_0  P(X = 1, Y = 0 | S = 0, Z = 0)   [p[X=1,Y=0|S=0,Z=0]]
  p_X_0_Y_1__S_0_Z_0  P(X = 0, Y = 1 | S = 0, Z = 0)   [p[X=0,Y=1|S=0,Z=0]]
  p_X_1_Y_1__S_0_Z_0  P(X = 1, Y = 1 | S = 0, Z = 0)   [p[X=1,Y=1|S=0,Z=0]]
  p_X_0_Y_0__S_0_Z_1  P(X = 0, Y = 0 | S = 0, Z = 1)   [p[X=0,Y=0|S=0,Z=1]]
  p_X_1_Y_0__S_0_Z_1  P(X = 1, Y = 0 | S = 0, Z = 1)   [p[X=1,Y=0|S=0,Z=1]]
  p_X_0_Y_1__S_0_Z_1  P(X = 0, Y = 1 | S = 0, Z = 1)   [p[X=0,Y=1|S=0,Z=1]]
  p_X_1_Y_1__S_0_Z_1  P(X = 1, Y = 1 | S = 0, Z = 1)   [p[X=1,Y=1|S=0,Z=1]]
  p_S_1               P(S = 1)   [p[S=1]]
  p_X_0_Y_0__S_1_Z_0  P(X = 0, Y = 0 | S = 1, Z = 0)   [p[X=0,Y=0|S=1,Z=0]]
  p_X_1_Y_0__S_1_Z_0  P(X = 1, Y = 0 | S = 1, Z = 0)   [p[X=1,Y=0|S=1,Z=0]]
  p_X_0_Y_1__S_1_Z_0  P(X = 0, Y = 1 | S = 1, Z = 0)   [p[X=0,Y=1|S=1,Z=0]]
  p_X_1_Y_1__S_1_Z_0  P(X = 1, Y = 1 | S = 1, Z = 0)   [p[X=1,Y=1|S=1,Z=0]]
  p_X_0_Y_0__S_1_Z_1  P(X = 0, Y = 0 | S = 1, Z = 1)   [p[X=0,Y=0|S=1,Z=1]]
  p_X_1_Y_0__S_1_Z_1  P(X = 1, Y = 0 | S = 1, Z = 1)   [p[X=1,Y=0|S=1,Z=1]]
  p_X_0_Y_1__S_1_Z_1  P(X = 0, Y = 1 | S = 1, Z = 1)   [p[X=0,Y=1|S=1,Z=1]]
  p_X_1_Y_1__S_1_Z_1  P(X = 1, Y = 1 | S = 1, Z = 1)   [p[X=1,Y=1|S=1,Z=1]]

Testable implications (checked by the _check function):
  p_X_0_Y_0__S_0_Z_1 + p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1 >= 0
  p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_1__S_0_Z_0 + p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1 >= 0
  1 - p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 >= 0
  1 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 >= 0
  p_X_0_Y_0__S_1_Z_1 + p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1 >= 0
  p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_1__S_1_Z_0 + p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1 >= 0
  1 - p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 >= 0
  1 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 >= 0

Functions: bounds_lower, bounds_upper, bounds_check and bounds; NumPy, vectorised by broadcasting.
"""

import numpy as np

bounds_observables = (
    "p_S_0",
    "p_X_0_Y_0__S_0_Z_0",
    "p_X_1_Y_0__S_0_Z_0",
    "p_X_0_Y_1__S_0_Z_0",
    "p_X_1_Y_1__S_0_Z_0",
    "p_X_0_Y_0__S_0_Z_1",
    "p_X_1_Y_0__S_0_Z_1",
    "p_X_0_Y_1__S_0_Z_1",
    "p_X_1_Y_1__S_0_Z_1",
    "p_S_1",
    "p_X_0_Y_0__S_1_Z_0",
    "p_X_1_Y_0__S_1_Z_0",
    "p_X_0_Y_1__S_1_Z_0",
    "p_X_1_Y_1__S_1_Z_0",
    "p_X_0_Y_0__S_1_Z_1",
    "p_X_1_Y_0__S_1_Z_1",
    "p_X_0_Y_1__S_1_Z_1",
    "p_X_1_Y_1__S_1_Z_1",
)
bounds_model_hash = "sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8"


def bounds_lower(
    p_S_0,
    p_X_0_Y_0__S_0_Z_0,
    p_X_1_Y_0__S_0_Z_0,
    p_X_0_Y_1__S_0_Z_0,
    p_X_1_Y_1__S_0_Z_0,
    p_X_0_Y_0__S_0_Z_1,
    p_X_1_Y_0__S_0_Z_1,
    p_X_0_Y_1__S_0_Z_1,
    p_X_1_Y_1__S_0_Z_1,
    p_S_1,
    p_X_0_Y_0__S_1_Z_0,
    p_X_1_Y_0__S_1_Z_0,
    p_X_0_Y_1__S_1_Z_0,
    p_X_1_Y_1__S_1_Z_0,
    p_X_0_Y_0__S_1_Z_1,
    p_X_1_Y_0__S_1_Z_1,
    p_X_0_Y_1__S_1_Z_1,
    p_X_1_Y_1__S_1_Z_1,
):
    """Lower bound: a weighted sum of stratum bounds.

    The arguments are numbers or arrays (broadcast together); returns a float or an array.
    """
    p_S_0 = np.asarray(p_S_0, dtype=float)
    p_X_0_Y_0__S_0_Z_0 = np.asarray(p_X_0_Y_0__S_0_Z_0, dtype=float)
    p_X_1_Y_0__S_0_Z_0 = np.asarray(p_X_1_Y_0__S_0_Z_0, dtype=float)
    p_X_0_Y_1__S_0_Z_0 = np.asarray(p_X_0_Y_1__S_0_Z_0, dtype=float)
    p_X_1_Y_1__S_0_Z_0 = np.asarray(p_X_1_Y_1__S_0_Z_0, dtype=float)
    p_X_0_Y_0__S_0_Z_1 = np.asarray(p_X_0_Y_0__S_0_Z_1, dtype=float)
    p_X_1_Y_0__S_0_Z_1 = np.asarray(p_X_1_Y_0__S_0_Z_1, dtype=float)
    p_X_0_Y_1__S_0_Z_1 = np.asarray(p_X_0_Y_1__S_0_Z_1, dtype=float)
    p_X_1_Y_1__S_0_Z_1 = np.asarray(p_X_1_Y_1__S_0_Z_1, dtype=float)
    p_S_1 = np.asarray(p_S_1, dtype=float)
    p_X_0_Y_0__S_1_Z_0 = np.asarray(p_X_0_Y_0__S_1_Z_0, dtype=float)
    p_X_1_Y_0__S_1_Z_0 = np.asarray(p_X_1_Y_0__S_1_Z_0, dtype=float)
    p_X_0_Y_1__S_1_Z_0 = np.asarray(p_X_0_Y_1__S_1_Z_0, dtype=float)
    p_X_1_Y_1__S_1_Z_0 = np.asarray(p_X_1_Y_1__S_1_Z_0, dtype=float)
    p_X_0_Y_0__S_1_Z_1 = np.asarray(p_X_0_Y_0__S_1_Z_1, dtype=float)
    p_X_1_Y_0__S_1_Z_1 = np.asarray(p_X_1_Y_0__S_1_Z_1, dtype=float)
    p_X_0_Y_1__S_1_Z_1 = np.asarray(p_X_0_Y_1__S_1_Z_1, dtype=float)
    p_X_1_Y_1__S_1_Z_1 = np.asarray(p_X_1_Y_1__S_1_Z_1, dtype=float)
    shape = np.broadcast_shapes(
        p_S_0.shape,
        p_X_0_Y_0__S_0_Z_0.shape,
        p_X_1_Y_0__S_0_Z_0.shape,
        p_X_0_Y_1__S_0_Z_0.shape,
        p_X_1_Y_1__S_0_Z_0.shape,
        p_X_0_Y_0__S_0_Z_1.shape,
        p_X_1_Y_0__S_0_Z_1.shape,
        p_X_0_Y_1__S_0_Z_1.shape,
        p_X_1_Y_1__S_0_Z_1.shape,
        p_S_1.shape,
        p_X_0_Y_0__S_1_Z_0.shape,
        p_X_1_Y_0__S_1_Z_0.shape,
        p_X_0_Y_1__S_1_Z_0.shape,
        p_X_1_Y_1__S_1_Z_0.shape,
        p_X_0_Y_0__S_1_Z_1.shape,
        p_X_1_Y_0__S_1_Z_1.shape,
        p_X_0_Y_1__S_1_Z_1.shape,
        p_X_1_Y_1__S_1_Z_1.shape,
    )
    out = np.full(shape, -np.inf)
    out = np.maximum(out, np.where(p_S_0 == 0, 0, p_S_0 * (np.maximum(np.maximum(np.maximum(np.maximum(np.maximum(np.maximum(np.maximum(-p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - 2*p_X_0_Y_1__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1, -p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0), -p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1), p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1), p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - 2*p_X_0_Y_1__S_0_Z_1 + p_X_1_Y_0__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_1), p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1), -p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0), -p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1))) + np.where(p_S_1 == 0, 0, p_S_1 * (np.maximum(np.maximum(np.maximum(np.maximum(np.maximum(np.maximum(np.maximum(-p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - 2*p_X_0_Y_1__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1, -p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0), -p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1), p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1), p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - 2*p_X_0_Y_1__S_1_Z_1 + p_X_1_Y_0__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_1), p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1), -p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0), -p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1))))
    return out[()]


def bounds_upper(
    p_S_0,
    p_X_0_Y_0__S_0_Z_0,
    p_X_1_Y_0__S_0_Z_0,
    p_X_0_Y_1__S_0_Z_0,
    p_X_1_Y_1__S_0_Z_0,
    p_X_0_Y_0__S_0_Z_1,
    p_X_1_Y_0__S_0_Z_1,
    p_X_0_Y_1__S_0_Z_1,
    p_X_1_Y_1__S_0_Z_1,
    p_S_1,
    p_X_0_Y_0__S_1_Z_0,
    p_X_1_Y_0__S_1_Z_0,
    p_X_0_Y_1__S_1_Z_0,
    p_X_1_Y_1__S_1_Z_0,
    p_X_0_Y_0__S_1_Z_1,
    p_X_1_Y_0__S_1_Z_1,
    p_X_0_Y_1__S_1_Z_1,
    p_X_1_Y_1__S_1_Z_1,
):
    """Upper bound: a weighted sum of stratum bounds.

    The arguments are numbers or arrays (broadcast together); returns a float or an array.
    """
    p_S_0 = np.asarray(p_S_0, dtype=float)
    p_X_0_Y_0__S_0_Z_0 = np.asarray(p_X_0_Y_0__S_0_Z_0, dtype=float)
    p_X_1_Y_0__S_0_Z_0 = np.asarray(p_X_1_Y_0__S_0_Z_0, dtype=float)
    p_X_0_Y_1__S_0_Z_0 = np.asarray(p_X_0_Y_1__S_0_Z_0, dtype=float)
    p_X_1_Y_1__S_0_Z_0 = np.asarray(p_X_1_Y_1__S_0_Z_0, dtype=float)
    p_X_0_Y_0__S_0_Z_1 = np.asarray(p_X_0_Y_0__S_0_Z_1, dtype=float)
    p_X_1_Y_0__S_0_Z_1 = np.asarray(p_X_1_Y_0__S_0_Z_1, dtype=float)
    p_X_0_Y_1__S_0_Z_1 = np.asarray(p_X_0_Y_1__S_0_Z_1, dtype=float)
    p_X_1_Y_1__S_0_Z_1 = np.asarray(p_X_1_Y_1__S_0_Z_1, dtype=float)
    p_S_1 = np.asarray(p_S_1, dtype=float)
    p_X_0_Y_0__S_1_Z_0 = np.asarray(p_X_0_Y_0__S_1_Z_0, dtype=float)
    p_X_1_Y_0__S_1_Z_0 = np.asarray(p_X_1_Y_0__S_1_Z_0, dtype=float)
    p_X_0_Y_1__S_1_Z_0 = np.asarray(p_X_0_Y_1__S_1_Z_0, dtype=float)
    p_X_1_Y_1__S_1_Z_0 = np.asarray(p_X_1_Y_1__S_1_Z_0, dtype=float)
    p_X_0_Y_0__S_1_Z_1 = np.asarray(p_X_0_Y_0__S_1_Z_1, dtype=float)
    p_X_1_Y_0__S_1_Z_1 = np.asarray(p_X_1_Y_0__S_1_Z_1, dtype=float)
    p_X_0_Y_1__S_1_Z_1 = np.asarray(p_X_0_Y_1__S_1_Z_1, dtype=float)
    p_X_1_Y_1__S_1_Z_1 = np.asarray(p_X_1_Y_1__S_1_Z_1, dtype=float)
    shape = np.broadcast_shapes(
        p_S_0.shape,
        p_X_0_Y_0__S_0_Z_0.shape,
        p_X_1_Y_0__S_0_Z_0.shape,
        p_X_0_Y_1__S_0_Z_0.shape,
        p_X_1_Y_1__S_0_Z_0.shape,
        p_X_0_Y_0__S_0_Z_1.shape,
        p_X_1_Y_0__S_0_Z_1.shape,
        p_X_0_Y_1__S_0_Z_1.shape,
        p_X_1_Y_1__S_0_Z_1.shape,
        p_S_1.shape,
        p_X_0_Y_0__S_1_Z_0.shape,
        p_X_1_Y_0__S_1_Z_0.shape,
        p_X_0_Y_1__S_1_Z_0.shape,
        p_X_1_Y_1__S_1_Z_0.shape,
        p_X_0_Y_0__S_1_Z_1.shape,
        p_X_1_Y_0__S_1_Z_1.shape,
        p_X_0_Y_1__S_1_Z_1.shape,
        p_X_1_Y_1__S_1_Z_1.shape,
    )
    out = np.full(shape, np.inf)
    out = np.minimum(out, np.where(p_S_0 == 0, 0, p_S_0 * (np.minimum(np.minimum(np.minimum(np.minimum(np.minimum(np.minimum(np.minimum(2 - p_X_0_Y_0__S_0_Z_0 - 2*p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1 + p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 + p_X_1_Y_0__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_1), 2 - p_X_0_Y_0__S_0_Z_1 - 2*p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1), 1 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1), 1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0), 1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1), 1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0), 1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1))) + np.where(p_S_1 == 0, 0, p_S_1 * (np.minimum(np.minimum(np.minimum(np.minimum(np.minimum(np.minimum(np.minimum(2 - p_X_0_Y_0__S_1_Z_0 - 2*p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1 + p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 + p_X_1_Y_0__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_1), 2 - p_X_0_Y_0__S_1_Z_1 - 2*p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1), 1 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1), 1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0), 1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1), 1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0), 1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1))))
    return out[()]


def bounds_check(
    p_S_0,
    p_X_0_Y_0__S_0_Z_0,
    p_X_1_Y_0__S_0_Z_0,
    p_X_0_Y_1__S_0_Z_0,
    p_X_1_Y_1__S_0_Z_0,
    p_X_0_Y_0__S_0_Z_1,
    p_X_1_Y_0__S_0_Z_1,
    p_X_0_Y_1__S_0_Z_1,
    p_X_1_Y_1__S_0_Z_1,
    p_S_1,
    p_X_0_Y_0__S_1_Z_0,
    p_X_1_Y_0__S_1_Z_0,
    p_X_0_Y_1__S_1_Z_0,
    p_X_1_Y_1__S_1_Z_0,
    p_X_0_Y_0__S_1_Z_1,
    p_X_1_Y_0__S_1_Z_1,
    p_X_0_Y_1__S_1_Z_1,
    p_X_1_Y_1__S_1_Z_1,
    tol=1e-10,
):
    """True where every testable implication (observable constraint) holds within tol.

    The standard probability constraints (nonnegativity, sums to one) are not checked.
    """
    p_S_0 = np.asarray(p_S_0, dtype=float)
    p_X_0_Y_0__S_0_Z_0 = np.asarray(p_X_0_Y_0__S_0_Z_0, dtype=float)
    p_X_1_Y_0__S_0_Z_0 = np.asarray(p_X_1_Y_0__S_0_Z_0, dtype=float)
    p_X_0_Y_1__S_0_Z_0 = np.asarray(p_X_0_Y_1__S_0_Z_0, dtype=float)
    p_X_1_Y_1__S_0_Z_0 = np.asarray(p_X_1_Y_1__S_0_Z_0, dtype=float)
    p_X_0_Y_0__S_0_Z_1 = np.asarray(p_X_0_Y_0__S_0_Z_1, dtype=float)
    p_X_1_Y_0__S_0_Z_1 = np.asarray(p_X_1_Y_0__S_0_Z_1, dtype=float)
    p_X_0_Y_1__S_0_Z_1 = np.asarray(p_X_0_Y_1__S_0_Z_1, dtype=float)
    p_X_1_Y_1__S_0_Z_1 = np.asarray(p_X_1_Y_1__S_0_Z_1, dtype=float)
    p_S_1 = np.asarray(p_S_1, dtype=float)
    p_X_0_Y_0__S_1_Z_0 = np.asarray(p_X_0_Y_0__S_1_Z_0, dtype=float)
    p_X_1_Y_0__S_1_Z_0 = np.asarray(p_X_1_Y_0__S_1_Z_0, dtype=float)
    p_X_0_Y_1__S_1_Z_0 = np.asarray(p_X_0_Y_1__S_1_Z_0, dtype=float)
    p_X_1_Y_1__S_1_Z_0 = np.asarray(p_X_1_Y_1__S_1_Z_0, dtype=float)
    p_X_0_Y_0__S_1_Z_1 = np.asarray(p_X_0_Y_0__S_1_Z_1, dtype=float)
    p_X_1_Y_0__S_1_Z_1 = np.asarray(p_X_1_Y_0__S_1_Z_1, dtype=float)
    p_X_0_Y_1__S_1_Z_1 = np.asarray(p_X_0_Y_1__S_1_Z_1, dtype=float)
    p_X_1_Y_1__S_1_Z_1 = np.asarray(p_X_1_Y_1__S_1_Z_1, dtype=float)
    shape = np.broadcast_shapes(
        p_S_0.shape,
        p_X_0_Y_0__S_0_Z_0.shape,
        p_X_1_Y_0__S_0_Z_0.shape,
        p_X_0_Y_1__S_0_Z_0.shape,
        p_X_1_Y_1__S_0_Z_0.shape,
        p_X_0_Y_0__S_0_Z_1.shape,
        p_X_1_Y_0__S_0_Z_1.shape,
        p_X_0_Y_1__S_0_Z_1.shape,
        p_X_1_Y_1__S_0_Z_1.shape,
        p_S_1.shape,
        p_X_0_Y_0__S_1_Z_0.shape,
        p_X_1_Y_0__S_1_Z_0.shape,
        p_X_0_Y_1__S_1_Z_0.shape,
        p_X_1_Y_1__S_1_Z_0.shape,
        p_X_0_Y_0__S_1_Z_1.shape,
        p_X_1_Y_0__S_1_Z_1.shape,
        p_X_0_Y_1__S_1_Z_1.shape,
        p_X_1_Y_1__S_1_Z_1.shape,
    )
    ok = np.full(shape, True)
    ok = ok & (np.isnan(p_X_0_Y_0__S_0_Z_1) | np.isnan(p_X_0_Y_1__S_0_Z_1) | np.isnan(p_X_1_Y_0__S_0_Z_0) | np.isnan(p_X_1_Y_0__S_0_Z_1) | (p_X_0_Y_0__S_0_Z_1 + p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1 >= -tol))
    ok = ok & (np.isnan(p_X_0_Y_0__S_0_Z_0) | np.isnan(p_X_0_Y_1__S_0_Z_0) | np.isnan(p_X_1_Y_0__S_0_Z_0) | np.isnan(p_X_1_Y_0__S_0_Z_1) | (p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_1__S_0_Z_0 + p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1 >= -tol))
    ok = ok & (np.isnan(p_X_0_Y_0__S_0_Z_0) | np.isnan(p_X_0_Y_1__S_0_Z_1) | (1 - p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 >= -tol))
    ok = ok & (np.isnan(p_X_0_Y_0__S_0_Z_1) | np.isnan(p_X_0_Y_1__S_0_Z_0) | (1 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 >= -tol))
    ok = ok & (np.isnan(p_X_0_Y_0__S_1_Z_1) | np.isnan(p_X_0_Y_1__S_1_Z_1) | np.isnan(p_X_1_Y_0__S_1_Z_0) | np.isnan(p_X_1_Y_0__S_1_Z_1) | (p_X_0_Y_0__S_1_Z_1 + p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1 >= -tol))
    ok = ok & (np.isnan(p_X_0_Y_0__S_1_Z_0) | np.isnan(p_X_0_Y_1__S_1_Z_0) | np.isnan(p_X_1_Y_0__S_1_Z_0) | np.isnan(p_X_1_Y_0__S_1_Z_1) | (p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_1__S_1_Z_0 + p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1 >= -tol))
    ok = ok & (np.isnan(p_X_0_Y_0__S_1_Z_0) | np.isnan(p_X_0_Y_1__S_1_Z_1) | (1 - p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 >= -tol))
    ok = ok & (np.isnan(p_X_0_Y_0__S_1_Z_1) | np.isnan(p_X_0_Y_1__S_1_Z_0) | (1 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 >= -tol))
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
            return np.nan
        try:
            return data[k]
        except KeyError:
            return np.nan

    args = [column(k) for k in bounds_observables]
    return {
        "lower": bounds_lower(*args),
        "upper": bounds_upper(*args),
        "valid": bounds_check(*args, tol=tol),
    }
