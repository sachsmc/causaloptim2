// Bounds exported by causaloptim2 VERSION from a bound result (schema 1.1.0).
// Query: p{Y(X = 1) = 1} - p{Y(X = 0) = 1}
// Sharpness: valid, sharpness not guaranteed (covariate_average_valid, covariate_average_sharp_iff_uniform)
// Bounds: weighted sums of stratum bounds.
// Provenance: model hash sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8
// Solved by: causaloptim2 0.1.0 (backend cddlib)
//
// Observables (keys of the argument object; identifier = meaning [display form]):
//   p_S_0               P(S = 0)   [p[S=0]]
//   p_X_0_Y_0__S_0_Z_0  P(X = 0, Y = 0 | S = 0, Z = 0)   [p[X=0,Y=0|S=0,Z=0]]
//   p_X_1_Y_0__S_0_Z_0  P(X = 1, Y = 0 | S = 0, Z = 0)   [p[X=1,Y=0|S=0,Z=0]]
//   p_X_0_Y_1__S_0_Z_0  P(X = 0, Y = 1 | S = 0, Z = 0)   [p[X=0,Y=1|S=0,Z=0]]
//   p_X_1_Y_1__S_0_Z_0  P(X = 1, Y = 1 | S = 0, Z = 0)   [p[X=1,Y=1|S=0,Z=0]]
//   p_X_0_Y_0__S_0_Z_1  P(X = 0, Y = 0 | S = 0, Z = 1)   [p[X=0,Y=0|S=0,Z=1]]
//   p_X_1_Y_0__S_0_Z_1  P(X = 1, Y = 0 | S = 0, Z = 1)   [p[X=1,Y=0|S=0,Z=1]]
//   p_X_0_Y_1__S_0_Z_1  P(X = 0, Y = 1 | S = 0, Z = 1)   [p[X=0,Y=1|S=0,Z=1]]
//   p_X_1_Y_1__S_0_Z_1  P(X = 1, Y = 1 | S = 0, Z = 1)   [p[X=1,Y=1|S=0,Z=1]]
//   p_S_1               P(S = 1)   [p[S=1]]
//   p_X_0_Y_0__S_1_Z_0  P(X = 0, Y = 0 | S = 1, Z = 0)   [p[X=0,Y=0|S=1,Z=0]]
//   p_X_1_Y_0__S_1_Z_0  P(X = 1, Y = 0 | S = 1, Z = 0)   [p[X=1,Y=0|S=1,Z=0]]
//   p_X_0_Y_1__S_1_Z_0  P(X = 0, Y = 1 | S = 1, Z = 0)   [p[X=0,Y=1|S=1,Z=0]]
//   p_X_1_Y_1__S_1_Z_0  P(X = 1, Y = 1 | S = 1, Z = 0)   [p[X=1,Y=1|S=1,Z=0]]
//   p_X_0_Y_0__S_1_Z_1  P(X = 0, Y = 0 | S = 1, Z = 1)   [p[X=0,Y=0|S=1,Z=1]]
//   p_X_1_Y_0__S_1_Z_1  P(X = 1, Y = 0 | S = 1, Z = 1)   [p[X=1,Y=0|S=1,Z=1]]
//   p_X_0_Y_1__S_1_Z_1  P(X = 0, Y = 1 | S = 1, Z = 1)   [p[X=0,Y=1|S=1,Z=1]]
//   p_X_1_Y_1__S_1_Z_1  P(X = 1, Y = 1 | S = 1, Z = 1)   [p[X=1,Y=1|S=1,Z=1]]
//
// Testable implications (checked by the _check function):
//   p_X_0_Y_0__S_0_Z_1 + p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1 >= 0
//   p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_1__S_0_Z_0 + p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1 >= 0
//   1 - p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 >= 0
//   1 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 >= 0
//   p_X_0_Y_0__S_1_Z_1 + p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1 >= 0
//   p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_1__S_1_Z_0 + p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1 >= 0
//   1 - p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 >= 0
//   1 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 >= 0
//
// Functions: bounds_lower(p), bounds_upper(p), bounds_check(p, tol) and bounds(data, tol).

"use strict";

const bounds_observables = Object.freeze([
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
]);
const bounds_model_hash = "sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8";

function bounds_value(p, k) {
  const v = p[k];
  if (v === undefined && !(k === "p_S_0" || k === "p_S_1" || k === "p_S_0" || k === "p_S_1")) return NaN;
  if (typeof v !== "number") {
    throw new TypeError("bounds: observable " + k + " must be a number, got " + typeof v);
  }
  return v;
}

/**
 * Lower bound: a weighted sum of stratum bounds.
 * @param {Object<string, number>} p observables by identifier (bounds_observables)
 * @returns {number}
 */
function bounds_lower(p) {
  const p_S_0 = bounds_value(p, "p_S_0");
  const p_X_0_Y_0__S_0_Z_0 = bounds_value(p, "p_X_0_Y_0__S_0_Z_0");
  const p_X_1_Y_0__S_0_Z_0 = bounds_value(p, "p_X_1_Y_0__S_0_Z_0");
  const p_X_0_Y_1__S_0_Z_0 = bounds_value(p, "p_X_0_Y_1__S_0_Z_0");
  const p_X_1_Y_1__S_0_Z_0 = bounds_value(p, "p_X_1_Y_1__S_0_Z_0");
  const p_X_0_Y_0__S_0_Z_1 = bounds_value(p, "p_X_0_Y_0__S_0_Z_1");
  const p_X_1_Y_0__S_0_Z_1 = bounds_value(p, "p_X_1_Y_0__S_0_Z_1");
  const p_X_0_Y_1__S_0_Z_1 = bounds_value(p, "p_X_0_Y_1__S_0_Z_1");
  const p_X_1_Y_1__S_0_Z_1 = bounds_value(p, "p_X_1_Y_1__S_0_Z_1");
  const p_S_1 = bounds_value(p, "p_S_1");
  const p_X_0_Y_0__S_1_Z_0 = bounds_value(p, "p_X_0_Y_0__S_1_Z_0");
  const p_X_1_Y_0__S_1_Z_0 = bounds_value(p, "p_X_1_Y_0__S_1_Z_0");
  const p_X_0_Y_1__S_1_Z_0 = bounds_value(p, "p_X_0_Y_1__S_1_Z_0");
  const p_X_1_Y_1__S_1_Z_0 = bounds_value(p, "p_X_1_Y_1__S_1_Z_0");
  const p_X_0_Y_0__S_1_Z_1 = bounds_value(p, "p_X_0_Y_0__S_1_Z_1");
  const p_X_1_Y_0__S_1_Z_1 = bounds_value(p, "p_X_1_Y_0__S_1_Z_1");
  const p_X_0_Y_1__S_1_Z_1 = bounds_value(p, "p_X_0_Y_1__S_1_Z_1");
  const p_X_1_Y_1__S_1_Z_1 = bounds_value(p, "p_X_1_Y_1__S_1_Z_1");
  return Math.max(
    (p_S_0 == 0 ? 0 : p_S_0 * (Math.max(-p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - 2*p_X_0_Y_1__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1, -p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, -p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - 2*p_X_0_Y_1__S_0_Z_1 + p_X_1_Y_0__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1, -p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, -p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1))) + (p_S_1 == 0 ? 0 : p_S_1 * (Math.max(-p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - 2*p_X_0_Y_1__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1, -p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, -p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - 2*p_X_0_Y_1__S_1_Z_1 + p_X_1_Y_0__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1, -p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, -p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1)))
  );
}

/**
 * Upper bound: a weighted sum of stratum bounds.
 * @param {Object<string, number>} p observables by identifier (bounds_observables)
 * @returns {number}
 */
function bounds_upper(p) {
  const p_S_0 = bounds_value(p, "p_S_0");
  const p_X_0_Y_0__S_0_Z_0 = bounds_value(p, "p_X_0_Y_0__S_0_Z_0");
  const p_X_1_Y_0__S_0_Z_0 = bounds_value(p, "p_X_1_Y_0__S_0_Z_0");
  const p_X_0_Y_1__S_0_Z_0 = bounds_value(p, "p_X_0_Y_1__S_0_Z_0");
  const p_X_1_Y_1__S_0_Z_0 = bounds_value(p, "p_X_1_Y_1__S_0_Z_0");
  const p_X_0_Y_0__S_0_Z_1 = bounds_value(p, "p_X_0_Y_0__S_0_Z_1");
  const p_X_1_Y_0__S_0_Z_1 = bounds_value(p, "p_X_1_Y_0__S_0_Z_1");
  const p_X_0_Y_1__S_0_Z_1 = bounds_value(p, "p_X_0_Y_1__S_0_Z_1");
  const p_X_1_Y_1__S_0_Z_1 = bounds_value(p, "p_X_1_Y_1__S_0_Z_1");
  const p_S_1 = bounds_value(p, "p_S_1");
  const p_X_0_Y_0__S_1_Z_0 = bounds_value(p, "p_X_0_Y_0__S_1_Z_0");
  const p_X_1_Y_0__S_1_Z_0 = bounds_value(p, "p_X_1_Y_0__S_1_Z_0");
  const p_X_0_Y_1__S_1_Z_0 = bounds_value(p, "p_X_0_Y_1__S_1_Z_0");
  const p_X_1_Y_1__S_1_Z_0 = bounds_value(p, "p_X_1_Y_1__S_1_Z_0");
  const p_X_0_Y_0__S_1_Z_1 = bounds_value(p, "p_X_0_Y_0__S_1_Z_1");
  const p_X_1_Y_0__S_1_Z_1 = bounds_value(p, "p_X_1_Y_0__S_1_Z_1");
  const p_X_0_Y_1__S_1_Z_1 = bounds_value(p, "p_X_0_Y_1__S_1_Z_1");
  const p_X_1_Y_1__S_1_Z_1 = bounds_value(p, "p_X_1_Y_1__S_1_Z_1");
  return Math.min(
    (p_S_0 == 0 ? 0 : p_S_0 * (Math.min(2 - p_X_0_Y_0__S_0_Z_0 - 2*p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1 + p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 + p_X_1_Y_0__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_1, 2 - p_X_0_Y_0__S_0_Z_1 - 2*p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1, 1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, 1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0, 1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1))) + (p_S_1 == 0 ? 0 : p_S_1 * (Math.min(2 - p_X_0_Y_0__S_1_Z_0 - 2*p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1 + p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 + p_X_1_Y_0__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_1, 2 - p_X_0_Y_0__S_1_Z_1 - 2*p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1, 1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, 1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0, 1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1)))
  );
}

/**
 * Testable implications: true if every observable constraint holds within tol.
 * The standard probability constraints (nonnegativity, sums to one) are not checked.
 * @param {Object<string, number>} p observables by identifier
 * @param {number} [tol=1e-10] tolerance
 * @returns {boolean}
 */
function bounds_check(p, tol = 1e-10) {
  const p_X_0_Y_0__S_0_Z_0 = bounds_value(p, "p_X_0_Y_0__S_0_Z_0");
  const p_X_1_Y_0__S_0_Z_0 = bounds_value(p, "p_X_1_Y_0__S_0_Z_0");
  const p_X_0_Y_1__S_0_Z_0 = bounds_value(p, "p_X_0_Y_1__S_0_Z_0");
  const p_X_0_Y_0__S_0_Z_1 = bounds_value(p, "p_X_0_Y_0__S_0_Z_1");
  const p_X_1_Y_0__S_0_Z_1 = bounds_value(p, "p_X_1_Y_0__S_0_Z_1");
  const p_X_0_Y_1__S_0_Z_1 = bounds_value(p, "p_X_0_Y_1__S_0_Z_1");
  const p_X_0_Y_0__S_1_Z_0 = bounds_value(p, "p_X_0_Y_0__S_1_Z_0");
  const p_X_1_Y_0__S_1_Z_0 = bounds_value(p, "p_X_1_Y_0__S_1_Z_0");
  const p_X_0_Y_1__S_1_Z_0 = bounds_value(p, "p_X_0_Y_1__S_1_Z_0");
  const p_X_0_Y_0__S_1_Z_1 = bounds_value(p, "p_X_0_Y_0__S_1_Z_1");
  const p_X_1_Y_0__S_1_Z_1 = bounds_value(p, "p_X_1_Y_0__S_1_Z_1");
  const p_X_0_Y_1__S_1_Z_1 = bounds_value(p, "p_X_0_Y_1__S_1_Z_1");
  let ok = true;
  ok = ok && (p_X_0_Y_0__S_0_Z_1 !== p_X_0_Y_0__S_0_Z_1 || p_X_0_Y_1__S_0_Z_1 !== p_X_0_Y_1__S_0_Z_1 || p_X_1_Y_0__S_0_Z_0 !== p_X_1_Y_0__S_0_Z_0 || p_X_1_Y_0__S_0_Z_1 !== p_X_1_Y_0__S_0_Z_1 || (p_X_0_Y_0__S_0_Z_1 + p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1 >= -tol));
  ok = ok && (p_X_0_Y_0__S_0_Z_0 !== p_X_0_Y_0__S_0_Z_0 || p_X_0_Y_1__S_0_Z_0 !== p_X_0_Y_1__S_0_Z_0 || p_X_1_Y_0__S_0_Z_0 !== p_X_1_Y_0__S_0_Z_0 || p_X_1_Y_0__S_0_Z_1 !== p_X_1_Y_0__S_0_Z_1 || (p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_1__S_0_Z_0 + p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1 >= -tol));
  ok = ok && (p_X_0_Y_0__S_0_Z_0 !== p_X_0_Y_0__S_0_Z_0 || p_X_0_Y_1__S_0_Z_1 !== p_X_0_Y_1__S_0_Z_1 || (1 - p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 >= -tol));
  ok = ok && (p_X_0_Y_0__S_0_Z_1 !== p_X_0_Y_0__S_0_Z_1 || p_X_0_Y_1__S_0_Z_0 !== p_X_0_Y_1__S_0_Z_0 || (1 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 >= -tol));
  ok = ok && (p_X_0_Y_0__S_1_Z_1 !== p_X_0_Y_0__S_1_Z_1 || p_X_0_Y_1__S_1_Z_1 !== p_X_0_Y_1__S_1_Z_1 || p_X_1_Y_0__S_1_Z_0 !== p_X_1_Y_0__S_1_Z_0 || p_X_1_Y_0__S_1_Z_1 !== p_X_1_Y_0__S_1_Z_1 || (p_X_0_Y_0__S_1_Z_1 + p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1 >= -tol));
  ok = ok && (p_X_0_Y_0__S_1_Z_0 !== p_X_0_Y_0__S_1_Z_0 || p_X_0_Y_1__S_1_Z_0 !== p_X_0_Y_1__S_1_Z_0 || p_X_1_Y_0__S_1_Z_0 !== p_X_1_Y_0__S_1_Z_0 || p_X_1_Y_0__S_1_Z_1 !== p_X_1_Y_0__S_1_Z_1 || (p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_1__S_1_Z_0 + p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1 >= -tol));
  ok = ok && (p_X_0_Y_0__S_1_Z_0 !== p_X_0_Y_0__S_1_Z_0 || p_X_0_Y_1__S_1_Z_1 !== p_X_0_Y_1__S_1_Z_1 || (1 - p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 >= -tol));
  ok = ok && (p_X_0_Y_0__S_1_Z_1 !== p_X_0_Y_0__S_1_Z_1 || p_X_0_Y_1__S_1_Z_0 !== p_X_0_Y_1__S_1_Z_0 || (1 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 >= -tol));
  return ok;
}

/**
 * Bounds on data.
 * @param {Object|Object[]} data an object of observables (numbers), an array of such objects
 *   (rows), or an object of equally long column arrays
 * @param {number} [tol=1e-10] tolerance of bounds_check
 * @returns {Object} {lower, upper, valid} (numbers or arrays), or an array of them for rows
 */
function bounds(data, tol = 1e-10) {
  const one = (p) => ({ lower: bounds_lower(p), upper: bounds_upper(p), valid: bounds_check(p, tol) });
  if (Array.isArray(data)) {
    return data.map(one);
  }
  const isCol = (c) => Array.isArray(c) || ArrayBuffer.isView(c);
  const cols = bounds_observables.filter((k) => isCol(data[k]));
  if (cols.length === 0) {
    return one(data);
  }
  const n = data[cols[0]].length;
  for (const k of cols) {
    if (data[k].length !== n) {
      throw new RangeError("bounds: column " + k + " has length " + data[k].length + ", expected " + n);
    }
  }
  const out = { lower: new Array(n), upper: new Array(n), valid: new Array(n) };
  for (let i = 0; i < n; i++) {
    const p = {};
    for (const k of bounds_observables) {
      p[k] = isCol(data[k]) ? data[k][i] : data[k];
    }
    const r = one(p);
    out.lower[i] = r.lower;
    out.upper[i] = r.upper;
    out.valid[i] = r.valid;
  }
  return out;
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = { bounds, bounds_lower, bounds_upper, bounds_check, bounds_observables, bounds_model_hash };
}
