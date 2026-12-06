// Bounds exported by causaloptim2 VERSION from a bound result (schema 1.0.0).
// Query: p{Y(X = 1, Z(X = 0)) = 1} - p{Y(X = 0, Z(X = 0)) = 1}
// Sharpness: sharp (conditions_hold, only_r_holds)
// Lower bound: max of 3 term(s). Upper bound: min of 3 term(s).
// Provenance: model hash sha256:99c24bad59d9bd3bf7b1f71c22a76619e611057f908492329d0f31d11d3352c6
// Solved by: causaloptim2 0.1.0 (backend cddlib)
//
// Observables (the vector argument p, length 8, in this order; identifier = meaning [display form]):
//   p_Y_0_Z_0__X_0  P(Y = 0, Z = 0 | X = 0)   [p[Y=0,Z=0|X=0]]
//   p_Y_0_Z_1__X_0  P(Y = 0, Z = 1 | X = 0)   [p[Y=0,Z=1|X=0]]
//   p_Y_1_Z_0__X_0  P(Y = 1, Z = 0 | X = 0)   [p[Y=1,Z=0|X=0]]
//   p_Y_1_Z_1__X_0  P(Y = 1, Z = 1 | X = 0)   [p[Y=1,Z=1|X=0]]
//   p_Y_0_Z_0__X_1  P(Y = 0, Z = 0 | X = 1)   [p[Y=0,Z=0|X=1]]
//   p_Y_0_Z_1__X_1  P(Y = 0, Z = 1 | X = 1)   [p[Y=0,Z=1|X=1]]
//   p_Y_1_Z_0__X_1  P(Y = 1, Z = 0 | X = 1)   [p[Y=1,Z=0|X=1]]
//   p_Y_1_Z_1__X_1  P(Y = 1, Z = 1 | X = 1)   [p[Y=1,Z=1|X=1]]
//
// Testable implications: none beyond the standard probability constraints.
//
// Functions: bounds_lower(p), bounds_upper(p), bounds_check(p, tol) and bounds(p) = [lower, upper]'.
//
// Index of each observable in p:
//   p[1] = p_Y_0_Z_0__X_0
//   p[2] = p_Y_0_Z_1__X_0
//   p[3] = p_Y_1_Z_0__X_0
//   p[4] = p_Y_1_Z_1__X_0
//   p[5] = p_Y_0_Z_0__X_1
//   p[6] = p_Y_0_Z_1__X_1
//   p[7] = p_Y_1_Z_0__X_1
//   p[8] = p_Y_1_Z_1__X_1
functions {
  /**
   * Lower bound: the maximum of 3 terms.
   *
   * @param p the observables (length 8, in the order listed above)
   * @return the lower bound
   */
  real bounds_lower(vector p) {
    if (num_elements(p) != 8) {
      reject("bounds_lower: p must have 8 elements; found ", num_elements(p));
    }
    real p_Y_0_Z_0__X_0 = p[1];
    real p_Y_0_Z_1__X_0 = p[2];
    real p_Y_1_Z_0__X_0 = p[3];
    real p_Y_0_Z_0__X_1 = p[5];
    real p_Y_0_Z_1__X_1 = p[6];
    real p_Y_1_Z_0__X_1 = p[7];
    return max({
      -1.0 + p_Y_0_Z_0__X_0 + p_Y_0_Z_1__X_0,
      -2.0 + 2.0*p_Y_0_Z_0__X_0 + p_Y_0_Z_1__X_0 + p_Y_1_Z_0__X_0 + p_Y_1_Z_0__X_1,
      -p_Y_0_Z_0__X_1 + p_Y_0_Z_1__X_0 - p_Y_0_Z_1__X_1 - p_Y_1_Z_0__X_0 - p_Y_1_Z_0__X_1
    });
  }

  /**
   * Upper bound: the minimum of 3 terms.
   *
   * @param p the observables (length 8, in the order listed above)
   * @return the upper bound
   */
  real bounds_upper(vector p) {
    if (num_elements(p) != 8) {
      reject("bounds_upper: p must have 8 elements; found ", num_elements(p));
    }
    real p_Y_0_Z_0__X_0 = p[1];
    real p_Y_0_Z_1__X_0 = p[2];
    real p_Y_1_Z_0__X_0 = p[3];
    real p_Y_0_Z_0__X_1 = p[5];
    real p_Y_0_Z_1__X_1 = p[6];
    return min({
      p_Y_0_Z_0__X_0 + p_Y_0_Z_1__X_0,
      2.0*p_Y_0_Z_0__X_0 + p_Y_0_Z_1__X_0 - p_Y_0_Z_1__X_1 + p_Y_1_Z_0__X_0,
      1.0 - p_Y_0_Z_0__X_1 + p_Y_0_Z_1__X_0 - p_Y_1_Z_0__X_0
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
    int ok = 1;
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
