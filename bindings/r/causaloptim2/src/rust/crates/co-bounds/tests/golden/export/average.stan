// Bounds exported by causaloptim2 VERSION from a bound result (schema 1.1.0).
// Query: p{Y(X = 1) = 1} - p{Y(X = 0) = 1}
// Sharpness: valid, sharpness not guaranteed (covariate_average_valid, covariate_average_sharp_iff_uniform)
// Bounds: weighted sums of stratum bounds.
// Provenance: model hash sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8
// Solved by: causaloptim2 0.1.0 (backend cddlib)
//
// Observables (the vector argument p, length 18, in this order; identifier = meaning [display form]):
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
// Functions: bounds_lower(p), bounds_upper(p), bounds_check(p, tol) and bounds(p) = [lower, upper]'.
//
// Index of each observable in p:
//   p[1] = p_S_0
//   p[2] = p_X_0_Y_0__S_0_Z_0
//   p[3] = p_X_1_Y_0__S_0_Z_0
//   p[4] = p_X_0_Y_1__S_0_Z_0
//   p[5] = p_X_1_Y_1__S_0_Z_0
//   p[6] = p_X_0_Y_0__S_0_Z_1
//   p[7] = p_X_1_Y_0__S_0_Z_1
//   p[8] = p_X_0_Y_1__S_0_Z_1
//   p[9] = p_X_1_Y_1__S_0_Z_1
//   p[10] = p_S_1
//   p[11] = p_X_0_Y_0__S_1_Z_0
//   p[12] = p_X_1_Y_0__S_1_Z_0
//   p[13] = p_X_0_Y_1__S_1_Z_0
//   p[14] = p_X_1_Y_1__S_1_Z_0
//   p[15] = p_X_0_Y_0__S_1_Z_1
//   p[16] = p_X_1_Y_0__S_1_Z_1
//   p[17] = p_X_0_Y_1__S_1_Z_1
//   p[18] = p_X_1_Y_1__S_1_Z_1
functions {
  /**
   * Lower bound: a weighted sum of stratum bounds.
   *
   * @param p the observables (length 18, in the order listed above)
   * @return the lower bound
   */
  real bounds_lower(vector p) {
    if (num_elements(p) != 18) {
      reject("bounds_lower: p must have 18 elements; found ", num_elements(p));
    }
    real p_S_0 = p[1];
    real p_X_0_Y_0__S_0_Z_0 = p[2];
    real p_X_1_Y_0__S_0_Z_0 = p[3];
    real p_X_0_Y_1__S_0_Z_0 = p[4];
    real p_X_1_Y_1__S_0_Z_0 = p[5];
    real p_X_0_Y_0__S_0_Z_1 = p[6];
    real p_X_1_Y_0__S_0_Z_1 = p[7];
    real p_X_0_Y_1__S_0_Z_1 = p[8];
    real p_X_1_Y_1__S_0_Z_1 = p[9];
    real p_S_1 = p[10];
    real p_X_0_Y_0__S_1_Z_0 = p[11];
    real p_X_1_Y_0__S_1_Z_0 = p[12];
    real p_X_0_Y_1__S_1_Z_0 = p[13];
    real p_X_1_Y_1__S_1_Z_0 = p[14];
    real p_X_0_Y_0__S_1_Z_1 = p[15];
    real p_X_1_Y_0__S_1_Z_1 = p[16];
    real p_X_0_Y_1__S_1_Z_1 = p[17];
    real p_X_1_Y_1__S_1_Z_1 = p[18];
    return max({
      (p_S_0 == 0 ? 0 : p_S_0 * (max({-p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - 2.0*p_X_0_Y_1__S_0_Z_0 - 2.0*p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1, -p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, -p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - 2.0*p_X_0_Y_1__S_0_Z_1 + p_X_1_Y_0__S_0_Z_0 - 2.0*p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1, -p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, -p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1}))) + (p_S_1 == 0 ? 0 : p_S_1 * (max({-p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - 2.0*p_X_0_Y_1__S_1_Z_0 - 2.0*p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1, -p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, -p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - 2.0*p_X_0_Y_1__S_1_Z_1 + p_X_1_Y_0__S_1_Z_0 - 2.0*p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1, -p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, -p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1})))
    });
  }

  /**
   * Upper bound: a weighted sum of stratum bounds.
   *
   * @param p the observables (length 18, in the order listed above)
   * @return the upper bound
   */
  real bounds_upper(vector p) {
    if (num_elements(p) != 18) {
      reject("bounds_upper: p must have 18 elements; found ", num_elements(p));
    }
    real p_S_0 = p[1];
    real p_X_0_Y_0__S_0_Z_0 = p[2];
    real p_X_1_Y_0__S_0_Z_0 = p[3];
    real p_X_0_Y_1__S_0_Z_0 = p[4];
    real p_X_1_Y_1__S_0_Z_0 = p[5];
    real p_X_0_Y_0__S_0_Z_1 = p[6];
    real p_X_1_Y_0__S_0_Z_1 = p[7];
    real p_X_0_Y_1__S_0_Z_1 = p[8];
    real p_X_1_Y_1__S_0_Z_1 = p[9];
    real p_S_1 = p[10];
    real p_X_0_Y_0__S_1_Z_0 = p[11];
    real p_X_1_Y_0__S_1_Z_0 = p[12];
    real p_X_0_Y_1__S_1_Z_0 = p[13];
    real p_X_1_Y_1__S_1_Z_0 = p[14];
    real p_X_0_Y_0__S_1_Z_1 = p[15];
    real p_X_1_Y_0__S_1_Z_1 = p[16];
    real p_X_0_Y_1__S_1_Z_1 = p[17];
    real p_X_1_Y_1__S_1_Z_1 = p[18];
    return min({
      (p_S_0 == 0 ? 0 : p_S_0 * (min({2.0 - p_X_0_Y_0__S_0_Z_0 - 2.0*p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1.0 + p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 + p_X_1_Y_0__S_0_Z_0 - 2.0*p_X_1_Y_0__S_0_Z_1, 2.0 - p_X_0_Y_0__S_0_Z_1 - 2.0*p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1.0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - 2.0*p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1, 1.0 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, 1.0 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1.0 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0, 1.0 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1}))) + (p_S_1 == 0 ? 0 : p_S_1 * (min({2.0 - p_X_0_Y_0__S_1_Z_0 - 2.0*p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1.0 + p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 + p_X_1_Y_0__S_1_Z_0 - 2.0*p_X_1_Y_0__S_1_Z_1, 2.0 - p_X_0_Y_0__S_1_Z_1 - 2.0*p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1.0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - 2.0*p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1, 1.0 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, 1.0 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1.0 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0, 1.0 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1})))
    });
  }

  /**
   * Testable implications: 1 if every observable constraint holds within tol, else 0.
   * The standard probability constraints are not checked.
   *
   * @param p the observables (length 18, in the order listed above)
   * @param tol tolerance
   * @return 1 or 0
   */
  int bounds_check(vector p, real tol) {
    if (num_elements(p) != 18) {
      reject("bounds_check: p must have 18 elements; found ", num_elements(p));
    }
    real p_X_0_Y_0__S_0_Z_0 = p[2];
    real p_X_1_Y_0__S_0_Z_0 = p[3];
    real p_X_0_Y_1__S_0_Z_0 = p[4];
    real p_X_0_Y_0__S_0_Z_1 = p[6];
    real p_X_1_Y_0__S_0_Z_1 = p[7];
    real p_X_0_Y_1__S_0_Z_1 = p[8];
    real p_X_0_Y_0__S_1_Z_0 = p[11];
    real p_X_1_Y_0__S_1_Z_0 = p[12];
    real p_X_0_Y_1__S_1_Z_0 = p[13];
    real p_X_0_Y_0__S_1_Z_1 = p[15];
    real p_X_1_Y_0__S_1_Z_1 = p[16];
    real p_X_0_Y_1__S_1_Z_1 = p[17];
    int ok = 1;
    if (p_X_0_Y_0__S_0_Z_1 + p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1 < -tol) {
      ok = 0;
    }
    if (p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_1__S_0_Z_0 + p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1 < -tol) {
      ok = 0;
    }
    if (1.0 - p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 < -tol) {
      ok = 0;
    }
    if (1.0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 < -tol) {
      ok = 0;
    }
    if (p_X_0_Y_0__S_1_Z_1 + p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1 < -tol) {
      ok = 0;
    }
    if (p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_1__S_1_Z_0 + p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1 < -tol) {
      ok = 0;
    }
    if (1.0 - p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 < -tol) {
      ok = 0;
    }
    if (1.0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 < -tol) {
      ok = 0;
    }
    return ok;
  }

  /**
   * Both bounds.
   *
   * @param p the observables (length 18, in the order listed above)
   * @return [lower, upper]'
   */
  vector bounds(vector p) {
    return [bounds_lower(p), bounds_upper(p)]';
  }
}
