# Bounds exported by causaloptim2 VERSION from a bound result (schema 1.0.0).
# Query: p{Y(X = 1) = 1} - p{Y(X = 0) = 1}
# Sharpness: sharp (conditions_hold, only_r_holds)
# Lower bound: max of 8 term(s). Upper bound: min of 8 term(s).
# Provenance: model hash sha256:594cab0cda49b19c319ef1588ca32b7c52047d5f9c2ddc65b68177b4a244f193
# Solved by: causaloptim2 0.1.0 (backend cddlib)
#
# Observables (function arguments; identifier = meaning [display form]):
#   p_X_0_Y_0__Z_0  P(X = 0, Y = 0 | Z = 0)   [p[X=0,Y=0|Z=0]]
#   p_X_1_Y_0__Z_0  P(X = 1, Y = 0 | Z = 0)   [p[X=1,Y=0|Z=0]]
#   p_X_0_Y_1__Z_0  P(X = 0, Y = 1 | Z = 0)   [p[X=0,Y=1|Z=0]]
#   p_X_1_Y_1__Z_0  P(X = 1, Y = 1 | Z = 0)   [p[X=1,Y=1|Z=0]]
#   p_X_0_Y_0__Z_1  P(X = 0, Y = 0 | Z = 1)   [p[X=0,Y=0|Z=1]]
#   p_X_1_Y_0__Z_1  P(X = 1, Y = 0 | Z = 1)   [p[X=1,Y=0|Z=1]]
#   p_X_0_Y_1__Z_1  P(X = 0, Y = 1 | Z = 1)   [p[X=0,Y=1|Z=1]]
#   p_X_1_Y_1__Z_1  P(X = 1, Y = 1 | Z = 1)   [p[X=1,Y=1|Z=1]]
#
# Testable implications (checked by the _check function):
#   p_X_0_Y_0__Z_1 + p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1 >= 0
#   p_X_0_Y_0__Z_0 + p_X_0_Y_1__Z_0 + p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1 >= 0
#   1 - p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1 >= 0
#   1 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 >= 0
#
# Functions: bounds_lower(), bounds_upper(), bounds_check() and bounds(data, ...); all vectorised.

bounds_observables <- c(
  "p_X_0_Y_0__Z_0",
  "p_X_1_Y_0__Z_0",
  "p_X_0_Y_1__Z_0",
  "p_X_1_Y_1__Z_0",
  "p_X_0_Y_0__Z_1",
  "p_X_1_Y_0__Z_1",
  "p_X_0_Y_1__Z_1",
  "p_X_1_Y_1__Z_1"
)

bounds_model_hash <- "sha256:594cab0cda49b19c319ef1588ca32b7c52047d5f9c2ddc65b68177b4a244f193"

#' Lower bound: the maximum of 8 terms
#'
#' Vectorised: the arguments are numeric vectors, recycled as in `pmax()`.
#'
#' @param p_X_0_Y_0__Z_0 P(X = 0, Y = 0 | Z = 0)
#' @param p_X_1_Y_0__Z_0 P(X = 1, Y = 0 | Z = 0)
#' @param p_X_0_Y_1__Z_0 P(X = 0, Y = 1 | Z = 0)
#' @param p_X_1_Y_1__Z_0 P(X = 1, Y = 1 | Z = 0)
#' @param p_X_0_Y_0__Z_1 P(X = 0, Y = 0 | Z = 1)
#' @param p_X_1_Y_0__Z_1 P(X = 1, Y = 0 | Z = 1)
#' @param p_X_0_Y_1__Z_1 P(X = 0, Y = 1 | Z = 1)
#' @param p_X_1_Y_1__Z_1 P(X = 1, Y = 1 | Z = 1)
#' @return A numeric vector.
bounds_lower <- function(
    p_X_0_Y_0__Z_0,
    p_X_1_Y_0__Z_0,
    p_X_0_Y_1__Z_0,
    p_X_1_Y_1__Z_0,
    p_X_0_Y_0__Z_1,
    p_X_1_Y_0__Z_1,
    p_X_0_Y_1__Z_1,
    p_X_1_Y_1__Z_1) {
  pmax(
    -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - 2*p_X_0_Y_1__Z_0 - 2*p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1,
    -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0,
    -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
    p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
    p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - 2*p_X_0_Y_1__Z_1 + p_X_1_Y_0__Z_0 - 2*p_X_1_Y_0__Z_1,
    p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1,
    -p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0,
    -p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1
  )
}

#' Upper bound: the minimum of 8 terms
#'
#' Vectorised: the arguments are numeric vectors, recycled as in `pmin()`.
#'
#' @param p_X_0_Y_0__Z_0 P(X = 0, Y = 0 | Z = 0)
#' @param p_X_1_Y_0__Z_0 P(X = 1, Y = 0 | Z = 0)
#' @param p_X_0_Y_1__Z_0 P(X = 0, Y = 1 | Z = 0)
#' @param p_X_1_Y_1__Z_0 P(X = 1, Y = 1 | Z = 0)
#' @param p_X_0_Y_0__Z_1 P(X = 0, Y = 0 | Z = 1)
#' @param p_X_1_Y_0__Z_1 P(X = 1, Y = 0 | Z = 1)
#' @param p_X_0_Y_1__Z_1 P(X = 0, Y = 1 | Z = 1)
#' @param p_X_1_Y_1__Z_1 P(X = 1, Y = 1 | Z = 1)
#' @return A numeric vector.
bounds_upper <- function(
    p_X_0_Y_0__Z_0,
    p_X_1_Y_0__Z_0,
    p_X_0_Y_1__Z_0,
    p_X_1_Y_1__Z_0,
    p_X_0_Y_0__Z_1,
    p_X_1_Y_0__Z_1,
    p_X_0_Y_1__Z_1,
    p_X_1_Y_1__Z_1) {
  pmin(
    2 - p_X_0_Y_0__Z_0 - 2*p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
    1 + p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1 + p_X_1_Y_0__Z_0 - 2*p_X_1_Y_0__Z_1,
    2 - p_X_0_Y_0__Z_1 - 2*p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
    1 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - 2*p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1,
    1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0,
    1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_1,
    1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0,
    1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1
  )
}

#' Testable implications: TRUE where every observable constraint holds (within `tol`)
#'
#' The standard probability constraints (nonnegativity, sums to one) are not checked.
#'
#' @param p_X_0_Y_0__Z_0 P(X = 0, Y = 0 | Z = 0)
#' @param p_X_1_Y_0__Z_0 P(X = 1, Y = 0 | Z = 0)
#' @param p_X_0_Y_1__Z_0 P(X = 0, Y = 1 | Z = 0)
#' @param p_X_1_Y_1__Z_0 P(X = 1, Y = 1 | Z = 0)
#' @param p_X_0_Y_0__Z_1 P(X = 0, Y = 0 | Z = 1)
#' @param p_X_1_Y_0__Z_1 P(X = 1, Y = 0 | Z = 1)
#' @param p_X_0_Y_1__Z_1 P(X = 0, Y = 1 | Z = 1)
#' @param p_X_1_Y_1__Z_1 P(X = 1, Y = 1 | Z = 1)
#' @param tol Tolerance.
#' @return A logical vector.
bounds_check <- function(
    p_X_0_Y_0__Z_0,
    p_X_1_Y_0__Z_0,
    p_X_0_Y_1__Z_0,
    p_X_1_Y_1__Z_0,
    p_X_0_Y_0__Z_1,
    p_X_1_Y_0__Z_1,
    p_X_0_Y_1__Z_1,
    p_X_1_Y_1__Z_1,
    tol = 1e-10) {
  ok <- TRUE
  ok <- ok & (p_X_0_Y_0__Z_1 + p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1 >= -tol)
  ok <- ok & (p_X_0_Y_0__Z_0 + p_X_0_Y_1__Z_0 + p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1 >= -tol)
  ok <- ok & (1 - p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1 >= -tol)
  ok <- ok & (1 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 >= -tol)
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
  if (length(missing) > 0L) {
    stop("missing observables: ", paste(missing, collapse = ", "))
  }
  args <- args[bounds_observables]
  n <- max(lengths(args))
  data.frame(
    lower = rep_len(do.call(bounds_lower, args), n),
    upper = rep_len(do.call(bounds_upper, args), n),
    valid = rep_len(do.call(bounds_check, c(args, list(tol = tol))), n)
  )
}
