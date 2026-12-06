#' Solve a .cobound model to symbolic bounds
#'
#' Calls the Rust engine (`co-bounds` with the `cdd` backend) to compute
#' lower and upper bounds for the query in a `.cobound` project file,
#' or for a model supplied as JSON text.
#'
#' @param path_or_json Path to a `.cobound` file (JSON, schema version
#'   1.0.0), or the model as JSON text (single string).
#'
#' @return An object of class `co_bounds`. Its fields mirror the
#'   bound-result JSON (schema version 1.0 or 1.2 for sensitivity models):
#'   `query`, `query_expanded`, `constraints`, `lower`, `upper`,
#'   `observables`, `observable_constraints`, `sharpness`, `provenance`.
#'   The raw JSON string is also available as the `json` attribute.
#'
#' @examples
#' \dontrun{
#'   b <- solve_cobound(system.file("extdata", "iv_ate.cobound",
#'     package = "causaloptim2"))
#'   print(b)
#' }
#'
#' @export
solve_cobound <- function(path_or_json) {
  if (!is.character(path_or_json) || length(path_or_json) != 1L) {
    stop("`path_or_json` must be a single string: a .cobound file path or JSON text")
  }
  json_text <- solve_cobound_rs(path_or_json)
  parsed <- jsonlite::fromJSON(json_text, simplifyVector = FALSE)
  # Keep the exact JSON for round-tripping to evaluate_bounds_rs.
  out <- parsed
  class(out) <- c("co_bounds", class(out))
  attr(out, "json") <- json_text
  out
}

#' Print method for `co_bounds` objects
#'
#' @param x A `co_bounds` object from [solve_cobound()].
#' @param ... Unused.
#'
#' @return Invisibly returns `x`.
#'
#' @export
print.co_bounds <- function(x, ...) {
  cat("Sharp bounds for query: ", x$query, "\n", sep = "")
  if (!is.null(x$query_expanded) && !identical(x$query_expanded, x$query)) {
    cat("Expanded: ", x$query_expanded, "\n", sep = "")
  }
  cat("\n")
  .cat_bound("lower", x$lower)
  .cat_bound("upper", x$upper)
  if (!is.null(x$provenance) && !is.null(x$provenance$model_hash)) {
    cat("\nModel hash: ", x$provenance$model_hash, "\n", sep = "")
  }
  cat("Terms: lower ", length(x$lower$terms), ", upper ",
      length(x$upper$terms), " | Observables: ", length(x$observables), "\n",
      sep = "")
  invisible(x)
}

.cat_bound <- function(label, bound) {
  if (is.null(bound)) return(invisible(NULL))
  kw <- if (identical(bound$kind, "max")) "MAX" else "MIN"
  cat(label, " = ", kw, " {\n", sep = "")
  terms <- bound$terms
  n <- length(terms)
  for (i in seq_len(n)) {
    cat("  ", .format_term(terms[[i]]), if (i < n) "," else "", "\n", sep = "")
  }
  cat("}\n")
  invisible(NULL)
}

.format_term <- function(term) {
  # Exact rationals are stored as canonical "p/q" strings. Render the
  # constant first, then coefficient * symbol pairs.
  parts <- character(0)
  cc <- term$constant
  if (!is.null(cc) && !identical(cc, "0")) parts <- c(parts, cc)
  coefs <- c(term$coefficients, term$parameter_coefficients)
  if (!is.null(coefs)) {
    for (nm in names(coefs)) {
      cv <- coefs[[nm]]
      if (identical(cv, "0")) next
      if (identical(cv, "1")) {
        parts <- c(parts, nm)
      } else if (identical(cv, "-1")) {
        parts <- c(parts, paste0("- ", nm))
      } else {
        parts <- c(parts, paste0(cv, " * ", nm))
      }
    }
  }
  if (length(parts) == 0) "0" else paste(parts, collapse = " + ")
}

#' Evaluate bounds on data
#'
#' Evaluates the lower and upper bound at a probability distribution over
#' the observables, exactly (rational arithmetic in Rust). The distribution
#' is keyed by identifier-form observable symbols, e.g. `p_X_1_Y_0__Z_1`.
#'
#' @param bounds A `co_bounds` object from [solve_cobound()].
#' @param probs A named vector or list of probabilities, using observable
#'   identifiers. Numeric values are converted to decimal strings; character
#'   rational strings such as `"1/3"` preserve exact fractions.
#' @param parameters For a parameterized result, a named vector or list of
#'   values for every declared parameter. Omit for an ordinary result. All
#'   observable and parameter coordinates must be present for joint evaluation.
#'
#' @return A list with `lower`, `upper` (exact rational strings "p/q"),
#'   `lower_term` / `upper_term` (first active term indices), `valid`
#'   (logical), `violations` (indices of violated observable
#'   constraints), and `lower_active` / `upper_active`. Term and violation
#'   indices are zero-based. Parameterized evaluation errors on infeasible
#'   joint points instead of returning bounds.
#'
#' @examples
#' \dontrun{
#'   b <- solve_cobound(system.file("extdata", "iv_ate.cobound",
#'     package = "causaloptim2"))
#'   evaluate_bounds(b, c(p_X_0_Y_0__Z_0 = 0.1, p_X_0_Y_0__Z_1 = 0.1))
#' }
#'
#' @export
evaluate_bounds <- function(bounds, probs, parameters = NULL) {
  if (!inherits(bounds, "co_bounds")) {
    stop("`bounds` must be a co_bounds object from solve_cobound()")
  }
  json_text <- attr(bounds, "json")
  if (is.null(json_text)) {
    # Fall back to re-serializing the parsed object.
    json_text <- jsonlite::toJSON(bounds, auto_unbox = TRUE)
  }
  # `evaluate_bounds_rs` takes a VECSXP list; a named numeric vector needs
  # as.list() (length-1 reals) to cross the extendr boundary.
  res_json <- if (is.null(parameters)) {
    evaluate_bounds_rs(json_text, as.list(probs))
  } else {
    evaluate_parameters_rs(json_text, as.list(probs), as.list(parameters))
  }
  jsonlite::fromJSON(res_json)
}

#' Evaluate a grid of parameter points
#'
#' Each point is evaluated independently in the complete joint feasibility
#' domain. The output preserves input order and reports errors per point.
#' @param bounds A `co_bounds` object from [solve_cobound()].
#' @param probs Named observable probabilities, as numbers or exact strings.
#' @param points A list of named parameter vectors or lists, one per point.
#' @return A list of entries, each with `result` (as in [evaluate_bounds()])
#'   and `error`; exactly one is NULL. Result arrays are lists, and indices
#'   are zero-based.
#' @export
evaluate_parameter_grid <- function(bounds, probs, points) {
  if (!inherits(bounds, "co_bounds")) stop("`bounds` must be a co_bounds object from solve_cobound()")
  if (!is.list(points) || is.data.frame(points)) stop("`points` must be a list of named parameter vectors or lists")
  json_text <- attr(bounds, "json")
  if (is.null(json_text)) json_text <- jsonlite::toJSON(bounds, auto_unbox = TRUE)
  points <- lapply(points, as.list)
  jsonlite::fromJSON(evaluate_grid_rs(json_text, as.list(probs), points), simplifyVector = FALSE)
}
