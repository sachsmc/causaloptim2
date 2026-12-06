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
#' * `data`: individual-level data, one row per unit, one column per observed variable; factor
#'   levels are read as `0..k-1` (in the order of the model's labels when the bound knows them).
#'
#' @param b A `co_bounds`.
#' @param probs,counts,data The data (see Details).
#' @param exact Return `gmp::bigq` values instead of doubles.
#' @return A `co_evaluation` data frame with one row per scenario: `lower`, `upper`, `lower_term`,
#'   `upper_term` (index of the first active term), `valid` (every observable constraint holds
#'   and no probability is negative) and `violations` (a list column of violated constraint
#'   indices). The probability vector actually used is attached as the `p` attribute.
#' @seealso [check_observable_constraints()], [as_function()], [bootstrap()]
#' @examples
#' m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
#' b <- solve(m)
#' p <- stats::setNames(rep(1 / 8, 8), observables(b))
#' evaluate(b, probs = p)
#' @export
evaluate <- function(b, probs = NULL, counts = NULL, data = NULL, exact = FALSE) {
  .co_check_bounds(b)
  n_given <- sum(!is.null(probs), !is.null(counts), !is.null(data))
  if (n_given != 1L) {
    stop("give exactly one of `probs`, `counts` and `data`", call. = FALSE)
  }
  req <- .co_data_json(b, probs = probs, counts = counts, data = data)
  res <- .co_call("evaluate", bounds = b$json, data = req, exact = isTRUE(exact))
  rows <- res$rows %||% list()
  if (!length(rows)) {
    return(.empty_evaluation(exact))
  }
  out <- data.frame(
    lower = .co_num(lapply(rows, `[[`, "lower"), exact),
    upper = .co_num(lapply(rows, `[[`, "upper"), exact),
    lower_term = vapply(rows, function(r) as.integer(r$lower_term) + 1L, integer(1)),
    upper_term = vapply(rows, function(r) as.integer(r$upper_term) + 1L, integer(1)),
    valid = vapply(rows, function(r) isTRUE(r$valid), logical(1)),
    violations = I(lapply(rows, function(r) as.integer(unlist(r$violations)) + 1L)),
    stringsAsFactors = FALSE
  )
  attr(out, "p") <- lapply(rows, function(r) .co_num_map(r$p, exact))
  structure(out, class = c("co_evaluation", "data.frame"))
}

#' @keywords internal
.empty_evaluation <- function(exact) {
  out <- data.frame(
    lower = numeric(), upper = numeric(), lower_term = integer(), upper_term = integer(),
    valid = logical(), violations = I(list()), stringsAsFactors = FALSE
  )
  attr(out, "p") <- list()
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
        stats::setNames(lapply(probs, function(col) .co_rat(col[i])), nms)
      })
      return(list(probabilities = scen))
    }
    weight <- which(tolower(names(probs)) %in% c("prob", "p", "probability"))
    if (length(weight) != 1L) {
      stop("a probability data frame must have one column per observable, or one column per variable plus a `prob` column", call. = FALSE)
    }
    return(list(counts = .co_table_json(probs, names(probs)[weight], b = b)))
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
  wcol <- NULL
  if (!is.null(weight)) {
    wcol <- match(weight, nms)
    if (is.na(wcol)) wcol <- NULL
  }
  var_cols <- setdiff(seq_along(nms), wcol)
  vars <- nms[var_cols]
  rows <- lapply(seq_len(nrow(x)), function(i) {
    levels <- lapply(var_cols, function(j) {
      v <- x[[j]][i]
      if (is.factor(v)) {
        lab <- if (!is.null(b)) .co_labels_for(b, nms[j]) else NULL
        label <- as.character(v)
        if (!is.null(lab)) {
          v <- match(label, unlist(lab)) - 1L
          if (is.na(v)) stop(sprintf("unknown level %s for %s", sQuote(label), sQuote(nms[j])), call. = FALSE)
        } else if (all(grepl("^[0-9]+$", levels(x[[j]])))) {
          v <- as.integer(label)
        } else {
          v <- as.integer(v) - 1L
        }
      } else if (is.character(v) && !is.na(v)) {
        lab <- if (!is.null(b)) .co_labels_for(b, nms[j]) else NULL
        if (!is.null(lab)) {
          v <- match(v, unlist(lab)) - 1L
        } else if (grepl("^[0-9]+$", v)) {
          v <- as.integer(v)
        }
      }
      if (length(v) != 1L || is.na(v) || !is.numeric(v) || !is.finite(v) || v < 0 || v != floor(v)) {
        stop(sprintf("invalid level for %s", sQuote(nms[j])), call. = FALSE)
      }
      as.integer(v)
    })
    if (!is.null(wcol)) c(levels, list(x[[wcol]][i])) else levels
  })
  list(variables = I(vars), rows = rows)
}

#' Names of the model's variables
#' @keywords internal
.co_model_vars <- function(b) {
  m <- b$model
  if (is.null(m)) {
    return(character(0))
  }
  vapply(m$document$variables, function(v) as.character(v$name), character(1))
}

#' @keywords internal
.co_labels_for <- function(b, variable) {
  m <- b$model
  if (is.null(m)) {
    return(NULL)
  }
  for (v in m$document$variables) {
    if (identical(v$name, variable)) {
      return(v$labels %||% NULL)
    }
  }
  NULL
}

#' The observable probability vector a bound uses
#'
#' The `p` vector the bounds are functions of (conditional cells under the observation regime),
#' computed from counts or individual-level data.
#'
#' @param x A `co_bounds` (a `co_model` is solved first, which needs vertex enumeration).
#' @param counts,data As in [evaluate()].
#' @param exact Return `gmp::bigq` instead of doubles.
#' @return A named numeric vector over the observables.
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
#' implied by the model at the given distribution(s) and reports which fail.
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
#' @return An R closure `f(probs)` returning a named numeric vector `c(lower = , upper = )`; the
#'   vectorised form `f(probs, data.frame = TRUE)` returns the data frame of [evaluate()].
#' @export
as_function <- function(b, exact = FALSE) {
  .co_check_bounds(b)
  force(b)
  function(probs, data.frame = FALSE) {
    if (isTRUE(data.frame)) {
      return(evaluate(b, probs = probs, exact = exact))
    }
    ev <- evaluate(b, probs = probs, exact = exact)
    c(lower = ev$lower[[1]], upper = ev$upper[[1]])
  }
}
