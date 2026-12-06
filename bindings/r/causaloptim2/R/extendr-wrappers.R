#' Solve a .cobound model given as a file path or as JSON text.

# nolint start

#'
#' Returns the bound result as pretty-printed JSON (bound-result schema
#' version 1.0.0). The file-path check looks for an existing path;
#' otherwise the input is treated as JSON text.
#'
#' @param path_or_json Path to a .cobound file, or .cobound JSON text.
#' @keywords internal
solve_cobound_rs <- function(path_or_json) .Call(wrap__solve_cobound_rs, path_or_json)

#' Evaluate bounds at a probability distribution.
#'
#' `bounds_json` is the JSON output of `solve_cobound_rs`; `probs` is a named
#' numeric vector in R (observable symbol -> probability). Returns JSON with
#' exact rationals as "p/q" strings.
#'
#' @param bounds_json JSON text of a bound result (from `solve_cobound_rs`).
#' @param probs Named numeric vector of observable probabilities (or exact
#'   "p/q" strings), keyed by F2 code identifiers.
#' @keywords internal
evaluate_bounds_rs <- function(bounds_json, probs) .Call(wrap__evaluate_bounds_rs, bounds_json, probs)

evaluate_parameters_rs <- function(bounds_json, probs, parameters) .Call(wrap__evaluate_parameters_rs, bounds_json, probs, parameters)
evaluate_grid_rs <- function(bounds_json, probs, points) .Call(wrap__evaluate_grid_rs, bounds_json, probs, points)


# nolint end
