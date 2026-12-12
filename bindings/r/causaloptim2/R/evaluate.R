#' Evaluate bounds on data
#'
#' Evaluates the lower and upper bound at one or more distributions of the observables, exactly
#' (rational arithmetic in Rust), and reports the active terms and the testable implications that
#' fail. Exactly one of `probs`, `counts` and `data` must be given; all forms are vectorised over
#' rows.
#'
#' @section Input forms:
#' * `probs`: a named vector (identifier form `p_X_1_Y_0__Z_1`, display form
#'   `p[X=1,Y=0|Z=1]`, or the 1.x names `p10_1` for a `from_causaloptim()` bound); a data frame
#'   with one column per observable (one row per scenario); or a joint-probability table (one
#'   column per variable plus a `prob` column).
#' * `counts`: a data frame (or table) with one column per variable and a `count`, `n`,
#'   `Freq`, or `prob` column; or a named vector of cell counts using observable names.
#'   Named cells must refer to the same set of variables. Conditional observables are
#'   normalised within their conditioning stratum, exactly.
#' * Model variables take precedence over weight-column aliases. Give the weight column
#'   a name distinct from all observed variables. `..count` works for both kinds of tables.
#' * `data`: individual-level data, one row per unit, one column per observed variable. Use
#'   zero-based integer indices or the model's declared labels. Character and factor values are
#'   matched by label, never by factor order. Without a declared label mapping, strings such
#'   as `"0"` and `"1"` are interpreted as indices, and nonnumeric labels are rejected.
#'
#' @param b A `co_bounds`.
#' @param probs,counts,data The data (see Details).
#' @param exact Return `gmp::bigq` values instead of doubles.
#' @param prob_tol Nonnegative tolerance for snapping double probabilities to the simplex;
#'   default `1e-9`, or zero for strict exact checks. Exact inputs are never snapped.
#' @return A `co_evaluation` data frame with one row per scenario: `lower`, `upper`, `lower_term`,
#'   `upper_term` (index of the first active term), `valid` (standard probability checks and
#'   all listed observable constraints hold), and `violations` (a list column of violated
#'   model-specific constraint indices). Standard probability errors are separately attached
#'   as the `probability_violations` attribute; `p` contains the probability vector used.
#'   Double inputs within `prob_tol` are snapped exactly to the simplex with warning W402
#'   when changed. Rational strings, `bigq`, counts and data are checked exactly.
#'   Older saved bounds lacking normalization metadata cannot detect all sub-unit totals;
#'   re-solve the model to include the metadata.
#' @seealso [check_observable_constraints()], [as_function()], [bootstrap()]
#' @examples
#' m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
#' b <- solve(m)
#' p <- stats::setNames(rep(1 / 4, 8), observables(b))
#' evaluate(b, probs = p)
#' @export
evaluate <- function(b, probs = NULL, counts = NULL, data = NULL, exact = FALSE, prob_tol = 1e-9) {
  .co_check_bounds(b)
  n_given <- sum(!is.null(probs), !is.null(counts), !is.null(data))
  if (n_given != 1L) {
    stop("give exactly one of `probs`, `counts` and `data`", call. = FALSE)
  }
  req <- .co_data_json(b, probs = probs, counts = counts, data = data)
  tol <- if (!is.null(req$probabilities) && .co_has_double(probs)) .co_prob_tol(prob_tol) else NULL
  .co_evaluate_request(b, req, exact, tol)
}

.co_has_double <- function(x) {
  if (inherits(x, "bigq")) return(FALSE)
  if (is.data.frame(x) || is.list(x)) return(any(vapply(x, .co_has_double, logical(1))))
  is.double(x)
}

.co_prob_tol <- function(x) {
  if (length(x) != 1L || !is.numeric(x) || is.na(x) || !is.finite(x) || x < 0) {
    stop("`prob_tol` must be a finite nonnegative number", call. = FALSE)
  }
  .co_rat(x)
}

.co_evaluate_request <- function(b, req, exact, prob_tol = NULL) {
  res <- .co_call("evaluate", bounds = b$json, data = req, exact = isTRUE(exact), prob_tol = prob_tol)
  rows <- res$rows %||% list()
  if (!length(rows)) {
    return(.empty_evaluation(exact))
  }
  out <- data.frame(
    lower = .co_num(lapply(rows, `[[`, "lower"), exact),
    upper = .co_num(lapply(rows, `[[`, "upper"), exact),
    # A covariate-averaged bound has no single active term: `NA`.
    lower_term = vapply(rows, function(r) if (is.null(r$lower_term)) NA_integer_ else as.integer(r$lower_term) + 1L, integer(1)),
    upper_term = vapply(rows, function(r) if (is.null(r$upper_term)) NA_integer_ else as.integer(r$upper_term) + 1L, integer(1)),
    valid = vapply(rows, function(r) isTRUE(r$valid), logical(1)),
    violations = I(lapply(rows, function(r) as.integer(unlist(r$violations)) + 1L)),
    stringsAsFactors = FALSE
  )
  attr(out, "p") <- lapply(rows, function(r) .co_num_map(r$p, exact))
  attr(out, "probability_violations") <- lapply(rows, function(r) as.character(unlist(r$probability_violations)))
  structure(out, class = c("co_evaluation", "data.frame"))
}

#' @keywords internal
.empty_evaluation <- function(exact) {
  out <- data.frame(
    lower = numeric(), upper = numeric(), lower_term = integer(), upper_term = integer(),
    valid = logical(), violations = I(list()), stringsAsFactors = FALSE
  )
  attr(out, "p") <- list()
  attr(out, "probability_violations") <- list()
  structure(out, class = c("co_evaluation", "data.frame"))
}

#' @keywords internal
.co_data_json <- function(b, probs = NULL, counts = NULL, data = NULL) {
  if (!is.null(probs)) {
    return(.co_probs_data_json(b, probs))
  }
  if (!is.null(counts)) {
    counts <- .co_counts_frame(counts, b)
    return(list(counts = .co_table_json(counts, attr(counts, "weight"), b = b)))
  }
  list(rows = .co_table_json(data, NULL, b = b))
}

#' @keywords internal
.co_probs_data_json <- function(b, probs) {
  if (is.data.frame(probs)) {
    obs <- observables(b)
    disp <- observables(b, display = TRUE)
    nms <- .co_translate_names(b, names(probs))
    is_obs_col <- nms %in% c(obs, disp)
    if (all(is_obs_col)) {
      scen <- lapply(seq_len(nrow(probs)), function(i) {
        row <- vapply(probs, function(col) .co_rat(col[i]), character(1))
        .co_probs_json(stats::setNames(row, nms), b)
      })
      return(list(probabilities = scen))
    }
    weight <- .co_weight_column(probs, b, c("prob", "p", "probability", "..count"),
      "a probability table needs exactly one `prob`, `p`, `probability` or `..count` weight column apart from observed variables")
    return(list(counts = .co_table_json(probs, weight, b = b)))
  }
  list(probabilities = .co_probs_json(probs, b))
}

#' Translate causaloptim 1.x parameter names to identifier-form observables
#' @keywords internal
.co_translate_names <- function(b, nms) {
  map <- attr(b, "names_1x")
  if (is.null(map) || !length(map)) {
    return(nms)
  }
  out <- nms
  hit <- nms %in% names(map)
  out[hit] <- unname(map[nms[hit]])
  out
}

#' @keywords internal
.co_table_json <- function(x, weight = NULL, b = NULL) {
  if (is.table(x) || (is.array(x) && length(dim(x)) > 1L)) {
    x <- as.data.frame(x, stringsAsFactors = FALSE)
    if (is.null(weight)) {
      weight <- names(x)[ncol(x)]
    }
  }
  if (!is.data.frame(x)) {
    stop("`counts` and `data` must be a data frame, table or array", call. = FALSE)
  }
  nms <- names(x)
  if (anyDuplicated(nms)) stop("data column names must be unique", call. = FALSE)
  wcol <- NULL
  if (!is.null(weight)) {
    wcol <- match(weight, nms)
    if (is.na(wcol)) wcol <- NULL
  }
  var_cols <- setdiff(seq_along(nms), wcol)
  if (!is.null(b)) var_cols <- var_cols[nms[var_cols] %in% .co_observed_vars(b)]
  vars <- nms[var_cols]
  encoding <- .co_variable_encoding(b)
  indices <- lapply(var_cols, function(j) .co_encode_levels(x[[j]], nms[j], encoding[[nms[j]]]))
  rows <- lapply(seq_len(nrow(x)), function(i) {
    levels <- lapply(indices, `[[`, i)
    if (!is.null(wcol)) c(levels, list(x[[wcol]][i])) else levels
  })
  list(variables = I(vars), rows = rows)
}

.co_observed_vars <- function(b) {
  unique(as.character(unlist(lapply(b$result$observables, function(o) c(names(o$event), names(o$given))))))
}

.co_weight_column <- function(x, b, aliases, message) {
  nms <- names(x)
  if (anyDuplicated(nms)) stop("data column names must be unique", call. = FALSE)
  matches <- nms[tolower(nms) %in% aliases & !nms %in% .co_observed_vars(b)]
  if (length(matches) != 1L) stop(message, call. = FALSE)
  matches[[1L]]
}

.co_variable_encoding <- function(b) {
  vars <- b$model$document$variables
  if (is.null(vars)) return(b$result$extensions[["x-causaloptim2-r-encoding"]]$variables)
  stats::setNames(lapply(vars, function(v) {
    out <- list(levels = v$levels)
    if (!is.null(v$labels)) out$labels <- as.list(v$labels)
    out
  }), vapply(vars, `[[`, character(1), "name"))
}

.co_encode_levels <- function(v, variable, encoding) {
  lab <- unlist(encoding$labels, use.names = FALSE)
  if (is.factor(v)) v <- as.character(v)
  if (is.character(v)) {
    if (length(lab)) {
      if (anyDuplicated(lab)) {
        stop(sprintf("ambiguous level labels for %s; use zero-based level indices", sQuote(variable)), call. = FALSE)
      }
      v <- match(v, lab) - 1L
    } else {
      if (any(!is.na(v) & !grepl("^[0-9]+$", v))) {
        stop(sprintf("no declared level labels for %s; use zero-based level indices", sQuote(variable)), call. = FALSE)
      }
      v <- as.numeric(v)
    }
  }
  if (!is.numeric(v) || any(!is.finite(v) | v < 0 | v != floor(v) | v > .Machine$integer.max)) {
    stop(sprintf("invalid or unknown level for %s", sQuote(variable)), call. = FALSE)
  }
  if (length(encoding$levels) && any(v >= encoding$levels)) {
    stop(sprintf("level out of range for %s (expected 0 to %d)", sQuote(variable), encoding$levels - 1L), call. = FALSE)
  }
  as.integer(v)
}

#' The observable probability vector a bound uses
#'
#' The `p` vector the bounds are functions of (conditional cells under the observation regime),
#' computed from counts or individual-level data.
#'
#' @param x A `co_bounds` (a `co_model` is solved first, which needs vertex enumeration).
#' @param counts,data As in [evaluate()].
#' @param exact Return `gmp::bigq` instead of doubles.
#' @return A named vector over the observables (numeric or `gmp::bigq`, as requested).
#' @export
observable_probs <- function(x, counts = NULL, data = NULL, exact = FALSE) {
  b <- if (inherits(x, "co_model")) solve(x) else x
  .co_check_bounds(b)
  if (sum(!is.null(counts), !is.null(data)) != 1L) {
    stop("give exactly one of `counts` and `data`", call. = FALSE)
  }
  req <- .co_data_json(b, counts = counts, data = data)
  res <- .co_call("evaluate", bounds = b$json, data = req, exact = TRUE)
  rows <- res$rows %||% list()
  if (!length(rows)) {
    return(stats::setNames(numeric(0), character(0)))
  }
  .co_num_map(rows[[1]]$p, exact)
}

#' Check the testable implications of a model at data
#'
#' Port of causaloptim 1.x `check_constraints_violated`: evaluates every observable constraint
#' implied by the model at the given distribution(s) and reports which fail. Standard
#' probability checks, including normalization, are separate; see [evaluate()] and its
#' `probability_violations` attribute.
#'
#' @param b A `co_bounds`.
#' @param probs,counts,data As in [evaluate()].
#' @param tol Numerical tolerance (`0`, the default, compares exact rationals).
#' @return A logical vector, one entry per scenario, `TRUE` where a constraint is violated. The
#'   violated constraint indices and the exact residuals are attached as the `violations` and
#'   `residual` attributes. A message names the violated constraints, as in 1.x.
#' @export
check_observable_constraints <- function(b, probs = NULL, counts = NULL, data = NULL, tol = 0) {
  .co_check_bounds(b)
  n_given <- sum(!is.null(probs), !is.null(counts), !is.null(data))
  if (n_given != 1L) {
    stop("give exactly one of `probs`, `counts` and `data`", call. = FALSE)
  }
  req <- .co_data_json(b, probs = probs, counts = counts, data = data)
  res <- .co_call("check_constraints", bounds = b$json, data = req, tol = as.numeric(tol))
  rows <- res$rows %||% list()
  violated <- vapply(rows, function(r) length(unlist(r$violations)) > 0L, logical(1))
  violations <- lapply(rows, function(r) as.integer(unlist(r$violations)) + 1L)
  residual <- lapply(rows, function(r) as.character(unlist(r$residual)))
  if (any(violated)) {
    which_bad <- unique(unlist(violations[violated]))
    cons <- observable_constraints(b)
    labels <- .co_constraint_labels(b, which_bad)
    message(
      "Equality and inequality constraints violated: ", paste(labels, collapse = ", "),
      " (checked with tolerance ", format(tol), ")"
    )
  } else {
    message("Constraints not violated")
  }
  attr(violated, "violations") <- violations
  attr(violated, "residual") <- residual
  violated
}

#' @keywords internal
.co_constraint_labels <- function(b, idx) {
  cons <- b$result$observable_constraints %||% list()
  vapply(idx, function(i) {
    if (i < 1L || i > length(cons)) {
      return(paste0("constraint ", i))
    }
    cc <- cons[[i]]
    co <- cc$coefficients %||% list()
    nm <- names(co)
    parts <- character(0)
    if (!.co_is_zero(cc$constant)) parts <- c(parts, as.character(cc$constant))
    for (k in seq_along(nm)) {
      v <- as.character(co[[nm[k]]])
      if (.co_is_zero(v)) next
      parts <- c(parts, if (v == "1") nm[k] else if (v == "-1") paste0("-", nm[k]) else paste0(v, "*", nm[k]))
    }
    rel <- if (identical(cc$relation, "==")) "=" else ">="
    paste0(paste(parts, collapse = " + "), " ", rel, " 0")
  }, character(1))
}

#' Bounds as a function
#'
#' @param b A `co_bounds`.
#' @param exact Return `gmp::bigq` values instead of doubles.
#' @return An R closure `f(probs)` returning a named vector with `lower` and `upper` (numeric
#'   or `gmp::bigq`, as requested); `f(probs, data.frame = TRUE)` returns the data frame of
#'   [evaluate()].
#' @export
as_function <- function(b, exact = FALSE) {
  .co_check_bounds(b)
  force(b)
  function(probs, data.frame = FALSE) {
    if (isTRUE(data.frame)) {
      return(evaluate(b, probs = probs, exact = exact))
    }
    ev <- evaluate(b, probs = probs, exact = exact)
    if (isTRUE(exact)) {
      return(.co_num_map(list(lower = as.character(ev$lower[[1L]]), upper = as.character(ev$upper[[1L]])), TRUE))
    }
    c(lower = ev$lower[[1]], upper = ev$upper[[1]])
  }
}
