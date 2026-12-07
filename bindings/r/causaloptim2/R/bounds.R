#' Solve a .cobound model from a path or JSON text
#'
#' A convenience wrapper for [solve()] with the cddlib backend. Both ordinary
#' and sensitivity models are supported; the latter produce schema 1.2 bounds.
#'
#' @param path_or_json Path to a `.cobound` file or the model as JSON text.
#' @return A `co_bounds` object, with the parsed bound result in `result` and
#'   its JSON in `json`. The bound-result fields can also be read directly with
#'   `$` for compatibility (e.g. `b$schema_version`); the JSON is also in the
#'   `json` attribute. This wrapper retains the unpruned term order.
#' @export
#' @examples
#' b <- solve_cobound(system.file("extdata", "iv_ate.cobound", package = "causaloptim2"))
#' b$schema_version
solve_cobound <- function(path_or_json) {
  if (!is.character(path_or_json) || length(path_or_json) != 1L || is.na(path_or_json)) {
    stop("`path_or_json` must be a single .cobound file path or JSON string", call. = FALSE)
  }
  m <- if (grepl("^\\s*[{\\[]", path_or_json, perl = TRUE) && !file.exists(path_or_json)) {
    read_cobound_text(path_or_json)
  } else {
    read_cobound(path_or_json)
  }
  b <- solve(m, backend = "cddlib", prune = FALSE)
  attr(b, "json") <- b$json
  b
}

#' Evaluate exact bounds at one point
#'
#' For a sensitivity result, give every observable and declared parameter. No
#' defaults are substituted. Points outside the joint feasibility domain raise
#' an error; being in range for every parameter is not sufficient. For vectorized
#' ordinary evaluation including counts or rows, use [evaluate()].
#'
#' @param bounds A `co_bounds` object.
#' @param probs A named vector or list of observable probabilities. Use numbers,
#'   exact rational strings (e.g. `"1/3"`) or named `gmp::bigq` values.
#' @param parameters A named vector or list with one value per declared parameter
#'   (same value formats as `probs`). Omit for an ordinary bound result.
#' @return A list with `lower` and `upper` (exact rational strings), `lower_term`,
#'   `upper_term`, `lower_active`, `upper_active`, `valid` and `violations`.
#'   Term and violation indices are zero-based in this compatibility API.
#' @seealso [evaluate_parameter_grid()]
#' @export
evaluate_bounds <- function(bounds, probs, parameters = NULL) {
  .co_check_bounds(bounds)
  p <- .co_point_map(probs, "probs", bounds)
  theta <- if (!is.null(parameters)) .co_point_map(parameters, "parameters")
  row <- .co_call("evaluate_bounds", bounds = bounds$json, probabilities = p, parameters = theta)
  for (field in c("lower_active", "upper_active", "violations")) {
    if (length(row[[field]])) row[[field]] <- unlist(row[[field]], use.names = FALSE)
  }
  row
}

#' Evaluate a sensitivity parameter grid
#'
#' Points are evaluated independently in the complete joint feasibility domain.
#' Missing or unknown parameters, malformed values and infeasible points are
#' reported per point, without interrupting the rest of the grid.
#'
#' @param bounds A `co_bounds` object from a sensitivity model.
#' @param probs One named vector or list of observable probabilities (as in [evaluate_bounds()]).
#' @param points A list of named parameter vectors or lists, one per point.
#' @return A list in input order, with entries containing `result` (as in
#'   [evaluate_bounds()], but index arrays are lists) and `error` (a message).
#'   Exactly one of these fields is `NULL` per point.
#' @export
evaluate_parameter_grid <- function(bounds, probs, points) {
  .co_check_bounds(bounds)
  if (!is.list(points) || is.data.frame(points)) {
    stop("`points` must be a list of named parameter vectors or lists", call. = FALSE)
  }
  p <- .co_point_map(probs, "probs", bounds)
  grid <- lapply(unname(points), function(point) {
    tryCatch(.co_point_map(point, "parameters"), error = conditionMessage)
  })
  .co_call("evaluate_parameter_grid", bounds = bounds$json, probabilities = p, points = grid)
}

# Build a JSON map without coercing mixed numeric/rational lists. Check names
# before serialization since a JSON parser may silently collapse duplicate keys.
.co_point_map <- function(x, label, b = NULL) {
  nm <- names(x)
  if (inherits(x, "bigq")) {
    x <- as.character(x)
    if (length(nm) > length(x)) nm <- nm[seq_along(x)]
  }
  if (is.data.frame(x) || !is.null(dim(x))) {
    stop(sprintf("`%s` must be a named vector or list", label), call. = FALSE)
  }
  if (!is.null(b)) {
    nm <- .co_translate_names(b, nm)
    hit <- match(nm, observables(b, display = TRUE))
    nm[!is.na(hit)] <- observables(b)[hit[!is.na(hit)]]
  }
  if (length(x) != length(nm) || anyNA(nm) || any(!nzchar(nm)) || anyDuplicated(nm)) {
    stop(sprintf("`%s` must be fully named with no duplicate names", label), call. = FALSE)
  }
  values <- lapply(seq_along(x), function(i) {
    v <- x[[i]]
    if (inherits(v, "bigq")) v <- as.character(v)
    bad <- function(message) stop(sprintf("`%s` entry %s %s", label, nm[i], message), call. = FALSE)
    if (length(v) != 1L || !(is.numeric(v) && !is.complex(v) || is.character(v))) {
      bad("must be a scalar number or rational string")
    }
    if (is.na(v)) bad("must not be NA")
    if (is.numeric(v) && !is.finite(v)) bad("must be finite")
    v
  })
  stats::setNames(values, if (length(nm)) nm else character())
}
