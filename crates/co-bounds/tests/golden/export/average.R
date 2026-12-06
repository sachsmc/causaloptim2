# Bounds exported by causaloptim2 VERSION from a bound result (schema 1.1.0).
# Query: p{Y(X = 1) = 1} - p{Y(X = 0) = 1}
# Sharpness: valid, sharpness not guaranteed (covariate_average_valid, covariate_average_sharp_iff_uniform)
# Bounds: weighted sums of stratum bounds.
# Provenance: model hash sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8
# Solved by: causaloptim2 0.1.0 (backend cddlib)
#
# Observables (function arguments; identifier = meaning [display form]):
#   p_S_0               P(S = 0)   [p[S=0]]
#   p_X_0_Y_0__S_0_Z_0  P(X = 0, Y = 0 | S = 0, Z = 0)   [p[X=0,Y=0|S=0,Z=0]]
#   p_X_1_Y_0__S_0_Z_0  P(X = 1, Y = 0 | S = 0, Z = 0)   [p[X=1,Y=0|S=0,Z=0]]
#   p_X_0_Y_1__S_0_Z_0  P(X = 0, Y = 1 | S = 0, Z = 0)   [p[X=0,Y=1|S=0,Z=0]]
#   p_X_1_Y_1__S_0_Z_0  P(X = 1, Y = 1 | S = 0, Z = 0)   [p[X=1,Y=1|S=0,Z=0]]
#   p_X_0_Y_0__S_0_Z_1  P(X = 0, Y = 0 | S = 0, Z = 1)   [p[X=0,Y=0|S=0,Z=1]]
#   p_X_1_Y_0__S_0_Z_1  P(X = 1, Y = 0 | S = 0, Z = 1)   [p[X=1,Y=0|S=0,Z=1]]
#   p_X_0_Y_1__S_0_Z_1  P(X = 0, Y = 1 | S = 0, Z = 1)   [p[X=0,Y=1|S=0,Z=1]]
#   p_X_1_Y_1__S_0_Z_1  P(X = 1, Y = 1 | S = 0, Z = 1)   [p[X=1,Y=1|S=0,Z=1]]
#   p_S_1               P(S = 1)   [p[S=1]]
#   p_X_0_Y_0__S_1_Z_0  P(X = 0, Y = 0 | S = 1, Z = 0)   [p[X=0,Y=0|S=1,Z=0]]
#   p_X_1_Y_0__S_1_Z_0  P(X = 1, Y = 0 | S = 1, Z = 0)   [p[X=1,Y=0|S=1,Z=0]]
#   p_X_0_Y_1__S_1_Z_0  P(X = 0, Y = 1 | S = 1, Z = 0)   [p[X=0,Y=1|S=1,Z=0]]
#   p_X_1_Y_1__S_1_Z_0  P(X = 1, Y = 1 | S = 1, Z = 0)   [p[X=1,Y=1|S=1,Z=0]]
#   p_X_0_Y_0__S_1_Z_1  P(X = 0, Y = 0 | S = 1, Z = 1)   [p[X=0,Y=0|S=1,Z=1]]
#   p_X_1_Y_0__S_1_Z_1  P(X = 1, Y = 0 | S = 1, Z = 1)   [p[X=1,Y=0|S=1,Z=1]]
#   p_X_0_Y_1__S_1_Z_1  P(X = 0, Y = 1 | S = 1, Z = 1)   [p[X=0,Y=1|S=1,Z=1]]
#   p_X_1_Y_1__S_1_Z_1  P(X = 1, Y = 1 | S = 1, Z = 1)   [p[X=1,Y=1|S=1,Z=1]]
#
# Testable implications (checked by the _check function):
#   p_X_0_Y_0__S_0_Z_1 + p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1 >= 0
#   p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_1__S_0_Z_0 + p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1 >= 0
#   1 - p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 >= 0
#   1 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 >= 0
#   p_X_0_Y_0__S_1_Z_1 + p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1 >= 0
#   p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_1__S_1_Z_0 + p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1 >= 0
#   1 - p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 >= 0
#   1 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 >= 0
#
# Functions: bounds_lower(), bounds_upper(), bounds_check() and bounds(data, ...); all vectorised.

bounds_observables <- c(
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
  "p_X_1_Y_1__S_1_Z_1"
)

bounds_model_hash <- "sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8"

#' Lower bound: a weighted sum of stratum bounds
#'
#' Vectorised: the arguments are numeric vectors, recycled as in `pmax()`.
#'
#' @param p_S_0 P(S = 0)
#' @param p_X_0_Y_0__S_0_Z_0 P(X = 0, Y = 0 | S = 0, Z = 0)
#' @param p_X_1_Y_0__S_0_Z_0 P(X = 1, Y = 0 | S = 0, Z = 0)
#' @param p_X_0_Y_1__S_0_Z_0 P(X = 0, Y = 1 | S = 0, Z = 0)
#' @param p_X_1_Y_1__S_0_Z_0 P(X = 1, Y = 1 | S = 0, Z = 0)
#' @param p_X_0_Y_0__S_0_Z_1 P(X = 0, Y = 0 | S = 0, Z = 1)
#' @param p_X_1_Y_0__S_0_Z_1 P(X = 1, Y = 0 | S = 0, Z = 1)
#' @param p_X_0_Y_1__S_0_Z_1 P(X = 0, Y = 1 | S = 0, Z = 1)
#' @param p_X_1_Y_1__S_0_Z_1 P(X = 1, Y = 1 | S = 0, Z = 1)
#' @param p_S_1 P(S = 1)
#' @param p_X_0_Y_0__S_1_Z_0 P(X = 0, Y = 0 | S = 1, Z = 0)
#' @param p_X_1_Y_0__S_1_Z_0 P(X = 1, Y = 0 | S = 1, Z = 0)
#' @param p_X_0_Y_1__S_1_Z_0 P(X = 0, Y = 1 | S = 1, Z = 0)
#' @param p_X_1_Y_1__S_1_Z_0 P(X = 1, Y = 1 | S = 1, Z = 0)
#' @param p_X_0_Y_0__S_1_Z_1 P(X = 0, Y = 0 | S = 1, Z = 1)
#' @param p_X_1_Y_0__S_1_Z_1 P(X = 1, Y = 0 | S = 1, Z = 1)
#' @param p_X_0_Y_1__S_1_Z_1 P(X = 0, Y = 1 | S = 1, Z = 1)
#' @param p_X_1_Y_1__S_1_Z_1 P(X = 1, Y = 1 | S = 1, Z = 1)
#' @return A numeric vector.
bounds_lower <- function(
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
    p_X_1_Y_1__S_1_Z_1) {
  pmax(
    ifelse(p_S_0 == 0, 0, p_S_0 * (pmax(-p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - 2*p_X_0_Y_1__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1, -p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, -p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - 2*p_X_0_Y_1__S_0_Z_1 + p_X_1_Y_0__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1, -p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, -p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1))) + ifelse(p_S_1 == 0, 0, p_S_1 * (pmax(-p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - 2*p_X_0_Y_1__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1, -p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, -p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - 2*p_X_0_Y_1__S_1_Z_1 + p_X_1_Y_0__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1, -p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, -p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1)))
  )
}

#' Upper bound: a weighted sum of stratum bounds
#'
#' Vectorised: the arguments are numeric vectors, recycled as in `pmin()`.
#'
#' @param p_S_0 P(S = 0)
#' @param p_X_0_Y_0__S_0_Z_0 P(X = 0, Y = 0 | S = 0, Z = 0)
#' @param p_X_1_Y_0__S_0_Z_0 P(X = 1, Y = 0 | S = 0, Z = 0)
#' @param p_X_0_Y_1__S_0_Z_0 P(X = 0, Y = 1 | S = 0, Z = 0)
#' @param p_X_1_Y_1__S_0_Z_0 P(X = 1, Y = 1 | S = 0, Z = 0)
#' @param p_X_0_Y_0__S_0_Z_1 P(X = 0, Y = 0 | S = 0, Z = 1)
#' @param p_X_1_Y_0__S_0_Z_1 P(X = 1, Y = 0 | S = 0, Z = 1)
#' @param p_X_0_Y_1__S_0_Z_1 P(X = 0, Y = 1 | S = 0, Z = 1)
#' @param p_X_1_Y_1__S_0_Z_1 P(X = 1, Y = 1 | S = 0, Z = 1)
#' @param p_S_1 P(S = 1)
#' @param p_X_0_Y_0__S_1_Z_0 P(X = 0, Y = 0 | S = 1, Z = 0)
#' @param p_X_1_Y_0__S_1_Z_0 P(X = 1, Y = 0 | S = 1, Z = 0)
#' @param p_X_0_Y_1__S_1_Z_0 P(X = 0, Y = 1 | S = 1, Z = 0)
#' @param p_X_1_Y_1__S_1_Z_0 P(X = 1, Y = 1 | S = 1, Z = 0)
#' @param p_X_0_Y_0__S_1_Z_1 P(X = 0, Y = 0 | S = 1, Z = 1)
#' @param p_X_1_Y_0__S_1_Z_1 P(X = 1, Y = 0 | S = 1, Z = 1)
#' @param p_X_0_Y_1__S_1_Z_1 P(X = 0, Y = 1 | S = 1, Z = 1)
#' @param p_X_1_Y_1__S_1_Z_1 P(X = 1, Y = 1 | S = 1, Z = 1)
#' @return A numeric vector.
bounds_upper <- function(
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
    p_X_1_Y_1__S_1_Z_1) {
  pmin(
    ifelse(p_S_0 == 0, 0, p_S_0 * (pmin(2 - p_X_0_Y_0__S_0_Z_0 - 2*p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1 + p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 + p_X_1_Y_0__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_1, 2 - p_X_0_Y_0__S_0_Z_1 - 2*p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - 2*p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1, 1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, 1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0, 1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1))) + ifelse(p_S_1 == 0, 0, p_S_1 * (pmin(2 - p_X_0_Y_0__S_1_Z_0 - 2*p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1 + p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 + p_X_1_Y_0__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_1, 2 - p_X_0_Y_0__S_1_Z_1 - 2*p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - 2*p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1, 1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, 1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0, 1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1)))
  )
}

#' Testable implications: TRUE where every observable constraint holds (within `tol`)
#'
#' The standard probability constraints (nonnegativity, sums to one) are not checked.
#'
#' @param p_S_0 P(S = 0)
#' @param p_X_0_Y_0__S_0_Z_0 P(X = 0, Y = 0 | S = 0, Z = 0)
#' @param p_X_1_Y_0__S_0_Z_0 P(X = 1, Y = 0 | S = 0, Z = 0)
#' @param p_X_0_Y_1__S_0_Z_0 P(X = 0, Y = 1 | S = 0, Z = 0)
#' @param p_X_1_Y_1__S_0_Z_0 P(X = 1, Y = 1 | S = 0, Z = 0)
#' @param p_X_0_Y_0__S_0_Z_1 P(X = 0, Y = 0 | S = 0, Z = 1)
#' @param p_X_1_Y_0__S_0_Z_1 P(X = 1, Y = 0 | S = 0, Z = 1)
#' @param p_X_0_Y_1__S_0_Z_1 P(X = 0, Y = 1 | S = 0, Z = 1)
#' @param p_X_1_Y_1__S_0_Z_1 P(X = 1, Y = 1 | S = 0, Z = 1)
#' @param p_S_1 P(S = 1)
#' @param p_X_0_Y_0__S_1_Z_0 P(X = 0, Y = 0 | S = 1, Z = 0)
#' @param p_X_1_Y_0__S_1_Z_0 P(X = 1, Y = 0 | S = 1, Z = 0)
#' @param p_X_0_Y_1__S_1_Z_0 P(X = 0, Y = 1 | S = 1, Z = 0)
#' @param p_X_1_Y_1__S_1_Z_0 P(X = 1, Y = 1 | S = 1, Z = 0)
#' @param p_X_0_Y_0__S_1_Z_1 P(X = 0, Y = 0 | S = 1, Z = 1)
#' @param p_X_1_Y_0__S_1_Z_1 P(X = 1, Y = 0 | S = 1, Z = 1)
#' @param p_X_0_Y_1__S_1_Z_1 P(X = 0, Y = 1 | S = 1, Z = 1)
#' @param p_X_1_Y_1__S_1_Z_1 P(X = 1, Y = 1 | S = 1, Z = 1)
#' @param tol Tolerance.
#' @return A logical vector.
bounds_check <- function(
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
    tol = 1e-10) {
  ok <- TRUE
  ok <- ok & (is.na(p_X_0_Y_0__S_0_Z_1) | is.na(p_X_0_Y_1__S_0_Z_1) | is.na(p_X_1_Y_0__S_0_Z_0) | is.na(p_X_1_Y_0__S_0_Z_1) | (p_X_0_Y_0__S_0_Z_1 + p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1 >= -tol))
  ok <- ok & (is.na(p_X_0_Y_0__S_0_Z_0) | is.na(p_X_0_Y_1__S_0_Z_0) | is.na(p_X_1_Y_0__S_0_Z_0) | is.na(p_X_1_Y_0__S_0_Z_1) | (p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_1__S_0_Z_0 + p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1 >= -tol))
  ok <- ok & (is.na(p_X_0_Y_0__S_0_Z_0) | is.na(p_X_0_Y_1__S_0_Z_1) | (1 - p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 >= -tol))
  ok <- ok & (is.na(p_X_0_Y_0__S_0_Z_1) | is.na(p_X_0_Y_1__S_0_Z_0) | (1 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 >= -tol))
  ok <- ok & (is.na(p_X_0_Y_0__S_1_Z_1) | is.na(p_X_0_Y_1__S_1_Z_1) | is.na(p_X_1_Y_0__S_1_Z_0) | is.na(p_X_1_Y_0__S_1_Z_1) | (p_X_0_Y_0__S_1_Z_1 + p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1 >= -tol))
  ok <- ok & (is.na(p_X_0_Y_0__S_1_Z_0) | is.na(p_X_0_Y_1__S_1_Z_0) | is.na(p_X_1_Y_0__S_1_Z_0) | is.na(p_X_1_Y_0__S_1_Z_1) | (p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_1__S_1_Z_0 + p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1 >= -tol))
  ok <- ok & (is.na(p_X_0_Y_0__S_1_Z_0) | is.na(p_X_0_Y_1__S_1_Z_1) | (1 - p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 >= -tol))
  ok <- ok & (is.na(p_X_0_Y_0__S_1_Z_1) | is.na(p_X_0_Y_1__S_1_Z_0) | (1 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 >= -tol))
  ok
}

#' Bounds on data: the columns of a data frame (or list) and/or named arguments
#'
#' @param data A data frame or list with one column per observable, named in identifier form
#'   (`bounds_observables`); other columns are ignored. `NULL` to use `...` only.
#' @param ... Observables as named arguments (they take precedence over columns of `data`).
#' @param tol Tolerance of `bounds_check()`.
#' @return A data frame with columns `lower`, `upper` and `valid` (testable implications hold).
bounds <- function(data = NULL, ..., tol = 1e-10) {
  args <- if (is.null(data)) list() else as.list(data)
  dots <- list(...)
  args[names(dots)] <- dots
  missing <- setdiff(bounds_observables, names(args))
  for (k in missing) args[[k]] <- NA_real_
  args <- args[bounds_observables]
  n <- max(lengths(args))
  data.frame(
    lower = rep_len(do.call(bounds_lower, args), n),
    upper = rep_len(do.call(bounds_upper, args), n),
    valid = rep_len(do.call(bounds_check, c(args, list(tol = tol))), n)
  )
}
