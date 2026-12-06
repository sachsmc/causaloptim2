// Bounds exported by causaloptim2 VERSION from a bound result (schema 1.0.0).
// Query: p{Y(X = 1) = 1} - p{Y(X = 0) = 1}
// Sharpness: sharp (conditions_hold, only_r_holds)
// Lower bound: max of 8 term(s). Upper bound: min of 8 term(s).
// Provenance: model hash sha256:594cab0cda49b19c319ef1588ca32b7c52047d5f9c2ddc65b68177b4a244f193
// Solved by: causaloptim2 0.1.0 (backend cddlib)
//
// Observables (the vector argument p, length 8, in this order; identifier = meaning [display form]):
//   p_X_0_Y_0__Z_0  P(X = 0, Y = 0 | Z = 0)   [p[X=0,Y=0|Z=0]]
//   p_X_1_Y_0__Z_0  P(X = 1, Y = 0 | Z = 0)   [p[X=1,Y=0|Z=0]]
//   p_X_0_Y_1__Z_0  P(X = 0, Y = 1 | Z = 0)   [p[X=0,Y=1|Z=0]]
//   p_X_1_Y_1__Z_0  P(X = 1, Y = 1 | Z = 0)   [p[X=1,Y=1|Z=0]]
//   p_X_0_Y_0__Z_1  P(X = 0, Y = 0 | Z = 1)   [p[X=0,Y=0|Z=1]]
//   p_X_1_Y_0__Z_1  P(X = 1, Y = 0 | Z = 1)   [p[X=1,Y=0|Z=1]]
//   p_X_0_Y_1__Z_1  P(X = 0, Y = 1 | Z = 1)   [p[X=0,Y=1|Z=1]]
//   p_X_1_Y_1__Z_1  P(X = 1, Y = 1 | Z = 1)   [p[X=1,Y=1|Z=1]]
//
// Testable implications (checked by the _check function):
//   p_X_0_Y_0__Z_1 + p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1 >= 0
//   p_X_0_Y_0__Z_0 + p_X_0_Y_1__Z_0 + p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1 >= 0
//   1 - p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1 >= 0
//   1 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 >= 0
//
// Functions: bounds_lower(p), bounds_upper(p), bounds_check(p, tol) and bounds(p) = [lower, upper]'.
//
// Index of each observable in p:
//   p[1] = p_X_0_Y_0__Z_0
//   p[2] = p_X_1_Y_0__Z_0
//   p[3] = p_X_0_Y_1__Z_0
//   p[4] = p_X_1_Y_1__Z_0
//   p[5] = p_X_0_Y_0__Z_1
//   p[6] = p_X_1_Y_0__Z_1
//   p[7] = p_X_0_Y_1__Z_1
//   p[8] = p_X_1_Y_1__Z_1
functions {
  /**
   * Lower bound: the maximum of 8 terms.
   *
   * @param p the observables (length 8, in the order listed above)
   * @return the lower bound
   */
  real bounds_lower(vector p) {
    if (num_elements(p) != 8) {
      reject("bounds_lower: p must have 8 elements; found ", num_elements(p));
    }
    real p_X_0_Y_0__Z_0 = p[1];
    real p_X_1_Y_0__Z_0 = p[2];
    real p_X_0_Y_1__Z_0 = p[3];
    real p_X_0_Y_0__Z_1 = p[5];
    real p_X_1_Y_0__Z_1 = p[6];
    real p_X_0_Y_1__Z_1 = p[7];
    return max({
      -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - 2.0*p_X_0_Y_1__Z_0 - 2.0*p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1,
      -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0,
      -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
      p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
      p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - 2.0*p_X_0_Y_1__Z_1 + p_X_1_Y_0__Z_0 - 2.0*p_X_1_Y_0__Z_1,
      p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1,
      -p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0,
      -p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1
    });
  }

  /**
   * Upper bound: the minimum of 8 terms.
   *
   * @param p the observables (length 8, in the order listed above)
   * @return the upper bound
   */
  real bounds_upper(vector p) {
    if (num_elements(p) != 8) {
      reject("bounds_upper: p must have 8 elements; found ", num_elements(p));
    }
    real p_X_0_Y_0__Z_0 = p[1];
    real p_X_1_Y_0__Z_0 = p[2];
    real p_X_0_Y_1__Z_0 = p[3];
    real p_X_0_Y_0__Z_1 = p[5];
    real p_X_1_Y_0__Z_1 = p[6];
    real p_X_0_Y_1__Z_1 = p[7];
    return min({
      2.0 - p_X_0_Y_0__Z_0 - 2.0*p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
      1.0 + p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1 + p_X_1_Y_0__Z_0 - 2.0*p_X_1_Y_0__Z_1,
      2.0 - p_X_0_Y_0__Z_1 - 2.0*p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
      1.0 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - 2.0*p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1,
      1.0 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0,
      1.0 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_1,
      1.0 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0,
      1.0 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1
    });
  }

  /**
   * Testable implications: 1 if every observable constraint holds within tol, else 0.
   * The standard probability constraints are not checked.
   *
   * @param p the observables (length 8, in the order listed above)
   * @param tol tolerance
   * @return 1 or 0
   */
  int bounds_check(vector p, real tol) {
    if (num_elements(p) != 8) {
      reject("bounds_check: p must have 8 elements; found ", num_elements(p));
    }
    real p_X_0_Y_0__Z_0 = p[1];
    real p_X_1_Y_0__Z_0 = p[2];
    real p_X_0_Y_1__Z_0 = p[3];
    real p_X_0_Y_0__Z_1 = p[5];
    real p_X_1_Y_0__Z_1 = p[6];
    real p_X_0_Y_1__Z_1 = p[7];
    int ok = 1;
    if (p_X_0_Y_0__Z_1 + p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1 < -tol) {
      ok = 0;
    }
    if (p_X_0_Y_0__Z_0 + p_X_0_Y_1__Z_0 + p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1 < -tol) {
      ok = 0;
    }
    if (1.0 - p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1 < -tol) {
      ok = 0;
    }
    if (1.0 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 < -tol) {
      ok = 0;
    }
    return ok;
  }

  /**
   * Both bounds.
   *
   * @param p the observables (length 8, in the order listed above)
   * @return [lower, upper]'
   */
  vector bounds(vector p) {
    return [bounds_lower(p), bounds_upper(p)]';
  }
}
