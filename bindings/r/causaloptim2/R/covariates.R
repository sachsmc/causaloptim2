#' Covariate-conditional and covariate-averaged bounds
#'
#' Tools for bounds that use a covariate `S` (Jonzon et al., 2025; proposal section 6). With a discrete
#' `S` the average `Lbar = sum_s p(S = s) L_s(p(. | S = s))` is an exact symbolic bound
#' (`average_bounds(b, covariate, levels)`, a bound of the kind `average`, which [evaluate()],
#' [bootstrap()] and [export()] accept like any other). With a continuous or high-dimensional
#' `S`, supply fitted conditional probabilities `p_hat(. | S_i)` from any model and the package
#' computes `n^-1 sum_i L(p_hat(. | S_i))` ([average_bounds_predicted()]), with bootstrap
#' confidence intervals that refit the model in every replicate ([bootstrap_averaged()]). The
#' package does not fit the model and implements no influence-function estimator (decision D5).
#'
#' @section Which bound is which:
#' * `cm`: the marginal (base) bound, ignoring `S`. Valid when the base model holds.
#' * `ca`: the covariate-averaged bound. Valid under the graphical conditions of the paper
#'   (reported as a hint, not a guarantee; see the validity audit of [covariate_bounds()]).
#' * `co`: the sharp bound of the `S`-augmented model, when that model is admissible in
#'   2.0 (otherwise reported as unavailable).
#'
#' @name covariates
#' @aliases covariate-bounds
NULL

# ---------------------------------------------------------------- discrete S (symbolic)

#' The base bound conditioned on a covariate level
#'
#' Every observable of `b` is conditioned on `covariate = level` (no new enumeration): the
#' stratum bound `L_s`.
#'
#' @param b A `co_bounds` for the base model (without the covariate).
#' @param covariate Name of the covariate `S`.
#' @param level Zero-based level of `S`.
#' @return A `co_bounds` whose observables carry `S` in their conditioning set.
#' @seealso [average_bounds()], [covariate_bounds()]
#' @export
condition_bounds <- function(b, covariate, level = 0L) {
  .co_check_bounds(b)
  res <- .co_call(
    "condition_bounds", bounds = b$json, covariate = .co_cov_name(covariate),
    level = as.integer(level)
  )
  .new_bounds(res, b$model)
}

#' Covariate-averaged bounds
#'
#' Two forms share the name, chosen by the second argument.
#'
#' * **Discrete `S`** (`average_bounds(b, covariate, levels)`): the symbolic bound
#'   `Lbar = sum_s p(S = s) L_s`, an exact bound of the kind `average` (bound-result schema 1.1) that
#'   is evaluated at data containing `S`, bootstrapped and exported like any other bound.
#'   Strata with weight zero are skipped.
#' * **Predictions** (`average_bounds(b, predictions)`, a data frame or matrix as the second
#'   argument, or `predictions =` by name): the numeric average `n^-1 sum_i L(p_hat(. | S_i))` over
#'   fitted conditional observable probabilities; this is [average_bounds_predicted()].
#'
#' @param b A `co_bounds` for the base model (without the covariate).
#' @param covariate Name of the covariate (discrete form), or a data frame / matrix of
#'   predictions (prediction form).
#' @param levels Number of levels of the covariate (discrete form).
#' @param predictions,weights See [average_bounds_predicted()].
#' @return A `co_bounds` of the kind `average` (discrete form) or a `co_averaged`
#'   (prediction form).
#' @seealso [average_bounds_predicted()], [average_bounds_discrete()], [bootstrap_averaged()]
#' @export
#' @examples
#' b <- solve(model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)"))
#' avg <- average_bounds(b, "S", levels = 2)
#' avg
average_bounds <- function(b, covariate = NULL, levels = NULL, predictions = NULL, weights = NULL) {
  .co_check_bounds(b)
  if (is.data.frame(covariate) || is.matrix(covariate)) {
    predictions <- covariate
    covariate <- NULL
  }
  if (!is.null(predictions)) {
    if (!is.null(covariate) || !is.null(levels)) {
      stop("give either `predictions` or (`covariate`, `levels`), not both", call. = FALSE)
    }
    return(average_bounds_predicted(b, predictions, weights = weights))
  }
  if (is.null(covariate) || is.null(levels)) {
    stop("give `covariate` and `levels` (discrete S) or `predictions` (fitted p(. | S_i))",
      call. = FALSE)
  }
  if (!is.null(weights)) stop("`weights` apply to predictions only", call. = FALSE)
  if (!is.numeric(levels) || length(levels) != 1L || !is.finite(levels) || levels < 1 ||
      levels != floor(levels)) {
    stop("`levels` must be a positive integer", call. = FALSE)
  }
  res <- .co_call(
    "average_bounds", bounds = b$json, covariate = .co_cov_name(covariate),
    levels = as.integer(levels)
  )
  .new_bounds(res, b$model)
}

.co_cov_name <- function(covariate) {
  if (!is.character(covariate) || length(covariate) != 1L || is.na(covariate) || !nzchar(covariate)) {
    stop("`covariate` must be a single variable name", call. = FALSE)
  }
  covariate
}

#' Discrete covariate: symbolic average, estimate and bootstrap in one call
#'
#' A convenience wrapper over the symbolic average of [average_bounds()]: builds
#' `Lbar = sum_s p(S = s) L_s`, evaluates it at `data`, and optionally computes bootstrap
#' confidence intervals by resampling rows ([bootstrap()]). The estimate equals
#' `average_bounds_predicted(b, stratified_predictions(b, data, covariate))`.
#'
#' @param b A `co_bounds` for the base model (without the covariate).
#' @param covariate Name of the covariate: a column of `data` with zero-based integer levels
#'   (or a factor; its level order gives the codes).
#' @param data Individual-level data: one row per unit, one column per observed variable of
#'   `b` plus the covariate.
#' @param levels Number of levels of the covariate; default: one more than the largest code in
#'   `data`.
#' @param n_boot Bootstrap replicates; `0` (the default) skips the bootstrap.
#' @param level,method,seed,strata As in [bootstrap()].
#' @return A list with `bounds` (the symbolic `co_bounds` of kind `average`), `estimate` (the
#'   one-row [evaluate()] result at `data`) and `bootstrap` (a `co_bootstrap`, or `NULL`).
#' @seealso [average_bounds()], [stratified_predictions()], [bootstrap_averaged()]
#' @export
average_bounds_discrete <- function(b, covariate, data, levels = NULL, n_boot = 0L, level = 0.95,
                                    method = c("percentile", "basic"), seed = NULL, strata = NULL) {
  .co_check_bounds(b)
  method <- match.arg(method)
  covariate <- .co_cov_name(covariate)
  if (!is.data.frame(data) || !covariate %in% names(data)) {
    stop("`data` must be a data frame with a column named by `covariate`", call. = FALSE)
  }
  data[[covariate]] <- .co_cov_codes(data[[covariate]], covariate)
  if (is.null(levels)) levels <- max(data[[covariate]]) + 1L
  avg <- average_bounds(b, covariate, levels)
  est <- tryCatch(evaluate(avg, data = data), error = function(e) {
    msg <- conditionMessage(e)
    miss <- regmatches(msg, regexpr("no value for observable [A-Za-z0-9_]+", msg))
    if (length(miss)) {
      stop(sprintf(paste0(
        "no observations in the conditioning stratum needed for %s: every level of `%s` with ",
        "data needs observations at each value of the base bound's conditioning variables"),
        sub("no value for observable ", "", miss), covariate), call. = FALSE)
    }
    stop(e)
  })
  boot <- if (n_boot > 0) {
    bootstrap(avg, data = data, n_boot = n_boot, level = level, method = method, seed = seed,
      strata = strata)
  }
  list(bounds = avg, estimate = est, bootstrap = boot)
}

.co_cov_codes <- function(s, covariate) {
  if (is.factor(s)) s <- as.integer(s) - 1L
  if (!is.numeric(s) || anyNA(s) || any(s < 0 | s != floor(s))) {
    stop(sprintf("covariate `%s` must hold zero-based integer levels (or be a factor)", covariate),
      call. = FALSE)
  }
  as.integer(s)
}

#' Stratified empirical predictions for a discrete covariate
#'
#' For each unit, the observable probabilities of `b` estimated within the unit's own stratum
#' `S = S_i` (exact empirical frequencies). Use it as the `fit` of [bootstrap_averaged()] when
#' `S` is discrete: `average_bounds_predicted()` of these predictions equals the symbolic
#' average of [average_bounds()] evaluated at the data.
#'
#' @param b A `co_bounds` for the base model.
#' @param data Individual-level data with the covariate column.
#' @param covariate Name of the covariate column.
#' @return A data frame with one row per unit and one column per observable of `b`
#'   (identifier form).
#' @export
stratified_predictions <- function(b, data, covariate) {
  .co_check_bounds(b)
  covariate <- .co_cov_name(covariate)
  if (!is.data.frame(data) || !covariate %in% names(data)) {
    stop("`data` must be a data frame with a column named by `covariate`", call. = FALSE)
  }
  s <- data[[covariate]]
  ids <- observables(b)
  out <- matrix(NA_real_, nrow(data), length(ids), dimnames = list(NULL, ids))
  rest <- data[, setdiff(names(data), covariate), drop = FALSE]
  for (lv in unique(s)) {
    rows <- which(s == lv)
    p <- observable_probs(b, data = rest[rows, , drop = FALSE])
    out[rows, ] <- rep(as.numeric(p[ids]), each = length(rows))
  }
  as.data.frame(out)
}

# ---------------------------------------------------------------- predictions (numeric)

# Everything a numeric evaluation needs from a plain affine bound, extracted once.
.co_avg_prepare <- function(b) {
  .co_check_bounds(b)
  r <- b$result
  if (identical(r$lower$kind, "average") || identical(r$upper$kind, "average")) {
    stop("`b` is already covariate-averaged; give the base bound (without S)", call. = FALSE)
  }
  if (length(r$parameters)) {
    stop("bounds with free parameters are not supported here; fix the parameters first",
      call. = FALSE)
  }
  ids <- names(r$observables)
  terms <- function(side) {
    tt <- r[[side]]$terms
    const <- .co_rat_to_double(vapply(tt, function(t) as.character(t$constant %||% "0"), character(1)))
    coef <- matrix(0, length(ids), length(tt), dimnames = list(ids, NULL))
    for (j in seq_along(tt)) {
      co <- tt[[j]]$coefficients
      if (length(co)) coef[names(co), j] <- .co_rat_to_double(unlist(co, use.names = FALSE))
    }
    list(const = const, coef = coef)
  }
  cons <- r$observable_constraints %||% list()
  cmat <- matrix(0, length(ids), length(cons), dimnames = list(ids, NULL))
  for (j in seq_along(cons)) {
    co <- cons[[j]]$coefficients
    if (length(co)) cmat[names(co), j] <- .co_rat_to_double(unlist(co, use.names = FALSE))
  }
  # Same strata as the engine's probability check (co_bounds::eval::probability_violations):
  # (event variable set, conditioning set, intervention).
  tag <- function(x) {
    if (!length(x)) return("")
    o <- order(names(x))
    paste(names(x)[o], unlist(x)[o], sep = "=", collapse = ",")
  }
  key <- vapply(r$observables, function(o) {
    paste(paste(sort(names(o$event)), collapse = ","), tag(o$given), tag(o[["do"]]), sep = "|")
  }, character(1))
  # Groups recorded as normalised by the solver must sum to one; every stratum sums to at most one.
  norm <- lapply(r$extensions[["x-normalized-observable-groups"]], function(g) {
    match(unlist(g), ids)
  })
  list(
    ids = ids, display = vapply(r$observables, function(o) as.character(o$display %||% ""), character(1)),
    lower = terms("lower"), upper = terms("upper"),
    lower_kind = r$lower$kind, upper_kind = r$upper$kind,
    con_const = .co_rat_to_double(vapply(cons, function(cc) as.character(cc$constant %||% "0"), character(1))),
    con_coef = cmat, con_eq = vapply(cons, function(cc) identical(cc$relation, "=="), logical(1)),
    strata = unname(split(seq_along(ids), key)), normalized = norm
  )
}

# A data frame / matrix of predictions -> numeric matrix with the columns in observable order.
.co_avg_matrix <- function(b, prep, predictions, check, tol) {
  if (is.matrix(predictions)) predictions <- as.data.frame(predictions)
  if (!is.data.frame(predictions) || ncol(predictions) == 0L) {
    stop("`predictions` must be a data frame (or matrix) with one column per observable",
      call. = FALSE)
  }
  nm <- .co_translate_names(b, names(predictions))
  hit <- match(nm, prep$display)
  nm[!is.na(hit)] <- prep$ids[hit[!is.na(hit)]]
  if (anyDuplicated(nm)) stop("`predictions` has duplicate observable columns", call. = FALSE)
  unknown <- setdiff(nm, prep$ids)
  if (length(unknown)) {
    stop(sprintf("`predictions` has columns that are not observables of the bound: %s",
      paste(utils::head(unknown, 5), collapse = ", ")), call. = FALSE)
  }
  missing_cols <- setdiff(prep$ids, nm)
  if (length(missing_cols)) {
    stop(sprintf("`predictions` lacks observable columns: %s",
      paste(utils::head(missing_cols, 5), collapse = ", ")), call. = FALSE)
  }
  P <- vapply(predictions, function(col) {
    if (!is.numeric(col)) stop("`predictions` columns must be numeric", call. = FALSE)
    as.numeric(col)
  }, numeric(nrow(predictions)))
  P <- matrix(P, nrow = nrow(predictions), ncol = length(nm))
  colnames(P) <- nm
  P <- P[, prep$ids, drop = FALSE]
  if (nrow(P) == 0L) stop("`predictions` has no rows", call. = FALSE)
  if (anyNA(P) || any(!is.finite(P))) stop("`predictions` must be finite (no NA)", call. = FALSE)
  if (isTRUE(check)) {
    if (any(P < -tol | P > 1 + tol)) {
      stop("`predictions` must be probabilities in [0, 1]", call. = FALSE)
    }
    for (g in prep$normalized) {
      s <- rowSums(P[, g, drop = FALSE])
      bad <- which(abs(s - 1) > tol)
      if (length(bad)) {
        stop(sprintf(paste0(
          "predicted probabilities of %s must sum to 1; row %d sums to ",
          "%s (tolerance %g). Pass `check = FALSE` to skip this check."),
          paste(prep$ids[g], collapse = ", "), bad[[1L]], format(s[[bad[[1L]]]], digits = 8), tol),
          call. = FALSE)
      }
    }
    for (g in prep$strata) {
      s <- rowSums(P[, g, drop = FALSE])
      bad <- which(s > 1 + tol)
      if (length(bad)) {
        stop(sprintf(paste0(
          "predicted probabilities of %s sum to more than 1; row %d sums to ",
          "%s (tolerance %g). Pass `check = FALSE` to skip this check."),
          paste(prep$ids[g], collapse = ", "), bad[[1L]], format(s[[bad[[1L]]]], digits = 8), tol),
          call. = FALSE)
      }
    }
  }
  P
}

.co_eval_side <- function(P, tm, kind) {
  M <- P %*% tm$coef
  M <- M + rep(tm$const, each = nrow(M))
  agg <- if (identical(kind, "max")) pmax else pmin
  out <- M[, 1L]
  for (j in seq_len(ncol(M))[-1L]) out <- agg(out, M[, j])
  out
}

# Per-unit bounds, and per-unit satisfaction of the model's testable implications.
.co_unit_bounds <- function(prep, P, tol) {
  valid <- rep(TRUE, nrow(P))
  if (ncol(prep$con_coef)) {
    V <- P %*% prep$con_coef + rep(prep$con_const, each = nrow(P))
    ok <- vapply(seq_len(ncol(V)), function(j) {
      if (prep$con_eq[[j]]) abs(V[, j]) <= tol else V[, j] >= -tol
    }, logical(nrow(P)))
    valid <- rowSums(matrix(!ok, nrow = nrow(P))) == 0L
  }
  data.frame(
    lower = .co_eval_side(P, prep$lower, prep$lower_kind),
    upper = .co_eval_side(P, prep$upper, prep$upper_kind),
    valid = valid
  )
}

.co_check_weights <- function(weights, n) {
  if (is.null(weights)) return(rep(1, n))
  if (!is.numeric(weights) || length(weights) != n || anyNA(weights) || any(!is.finite(weights)) ||
      any(weights < 0) || sum(weights) <= 0) {
    stop("`weights` must be one non-negative finite number per unit with a positive sum",
      call. = FALSE)
  }
  as.numeric(weights)
}

.co_average_matrix <- function(prep, P, weights, tol) {
  unit <- .co_unit_bounds(prep, P, tol)
  w <- weights / sum(weights)
  list(lower = sum(w * unit$lower), upper = sum(w * unit$upper), unit = unit, weights = weights)
}

#' Covariate-averaged bounds from fitted conditional probabilities
#'
#' For a continuous or high-dimensional covariate `S`, fit `p(observables | S)` with any model
#' and pass the fitted values here. The result is `n^-1 sum_i L(p_hat(. | S_i))` and its upper
#' counterpart, where `L` is the lower (upper) bound of `b` as a function of the observables.
#'
#' `predictions` has one row per unit and one column per observable of `b`, named by the
#' identifier form (`p_X_1_Y_0__Z_1`; the display form is accepted too). A column is the fitted
#' probability of that observable event for that unit's value of `S`, conditional on `S_i`
#' and, for observables with a conditioning set (such as `Z`), on that set. The function checks
#' (`check`) that each unit's predictions are a possible observed distribution, using the
#' engine's rules from [evaluate()]: every cell is between 0 and 1; the groups of cells that the
#' solver recorded as normalized (for example the four `X, Y` cells given each value of `Z`)
#' sum to one; and the cells of any one stratum (same event variables, conditioning set and
#' `do()` intervention) sum to at most one. Cells of different marginal tables or experimental
#' arms are therefore not forced to share a total.
#'
#' Evaluation is in double precision (vectorized over units). With constant predictions the
#' result equals the base bound at that distribution, [evaluate()].
#'
#' @param b A `co_bounds` for the base model (without the covariate).
#' @param predictions A data frame (or numeric matrix with column names) of fitted probabilities.
#' @param weights Optional non-negative unit weights (for example survey weights); the
#'   average is weighted and normalized.
#' @param check Check that the predictions are probabilities, that the solver's normalized
#'   groups sum to one and that no stratum sums to more than one (default). The tolerance is
#'   `tol`.
#' @param tol Tolerance for the checks and for the per-unit testable-implication check.
#' @return A `co_averaged`: a list with `lower`, `upper` (the averaged bounds), `n`,
#'   `weights`, `unit` (a data frame of the per-unit `lower`, `upper` and `valid`, where `valid`
#'   means the unit's predicted distribution satisfies the model's testable implications) and
#'   `n_invalid` (the number of units where it does not).
#' @seealso [bootstrap_averaged()], [average_bounds()], [evaluate()]
#' @export
#' @examples
#' b <- solve(model("X -> Y; X <-> Y", query = "ATE(X -> Y)"))
#' p <- c(p_X_0_Y_0 = 0.3, p_X_0_Y_1 = 0.2, p_X_1_Y_0 = 0.1, p_X_1_Y_1 = 0.4)
#' preds <- as.data.frame(t(p))[rep(1, 5), ]
#' average_bounds_predicted(b, preds)
#' evaluate(b, probs = p)[, c("lower", "upper")]
average_bounds_predicted <- function(b, predictions, weights = NULL, check = TRUE, tol = 1e-6) {
  prep <- .co_avg_prepare(b)
  P <- .co_avg_matrix(b, prep, predictions, check, tol)
  w <- .co_check_weights(weights, nrow(P))
  res <- .co_average_matrix(prep, P, w, tol)
  structure(
    list(
      lower = res$lower, upper = res$upper, n = nrow(P), weights = w, unit = res$unit,
      n_invalid = sum(!res$unit$valid)
    ),
    class = "co_averaged"
  )
}

#' @export
print.co_averaged <- function(x, ...) {
  cat(sprintf("Covariate-averaged bounds over %d units (fitted conditional probabilities)\n", x$n))
  cat(sprintf("  lower bound: %s\n  upper bound: %s\n", fmt(x$lower), fmt(x$upper)))
  if (x$n_invalid > 0L) {
    cat(sprintf(
      "  %d unit(s) have predicted distributions that violate the model's testable implications\n",
      x$n_invalid
    ))
  }
  invisible(x)
}

# ---------------------------------------------------------------- bootstrap

#' Bootstrap for covariate-averaged bounds
#'
#' Nonparametric bootstrap over the rows of `data` with the user's `fit` refit in every
#' replicate. Each replicate resamples units with replacement, calls
#' `fit(data_star, ...)` and averages the bound over the returned predictions; the percentile
#' (or basic) interval of the replicate lower bounds is the confidence interval for the lower
#' bound, and likewise for the upper bound (the same convention as [bootstrap()]).
#'
#' `fit(data)` must return the predictions for the rows of the data frame it is given
#' (same rows, same order): a data frame with one column per observable, as in
#' [average_bounds_predicted()]. In a replicate, `fit` receives the resampled data and its
#' predictions are those of the resampled units, so a model refit on the replicate predicts at
#' the replicate's own `S` values.
#'
#' The interval reflects the sampling variability of the fitted model and of the `S`
#' distribution, not the error of a misspecified model.
#'
#' @param b A `co_bounds` for the base model.
#' @param data Individual-level data frame, one row per unit.
#' @param fit A function `fit(data, ...)` returning the predictions (see above).
#' @param n_boot Number of replicates.
#' @param level Confidence level.
#' @param method `"percentile"` or `"basic"`.
#' @param strata Optional column names of `data` to resample within (holding stratum sizes
#'   fixed).
#' @param weights Optional unit weights: a numeric vector with one entry per row of `data`,
#'   or a column name of `data`. They are resampled together with the rows.
#' @param seed Optional seed.
#' @param on_error `"error"` (default) stops at the first failing `fit`; `"skip"` drops
#'   failing replicates (recorded in `n_failed`) with a warning.
#' @param check,tol As in [average_bounds_predicted()].
#' @param ... Further arguments passed to `fit`.
#' @return A `co_bootstrap` (see [bootstrap()]) with `estimate` (the `co_averaged` at the
#'   original data) and `n_failed` added. The replicate bounds are in `replicates`.
#' @seealso [average_bounds_predicted()], [stratified_predictions()], [bootstrap()]
#' @export
bootstrap_averaged <- function(b, data, fit, n_boot = 1000, level = 0.95,
                               method = c("percentile", "basic"), strata = NULL, weights = NULL,
                               seed = NULL, on_error = c("error", "skip"), check = TRUE,
                               tol = 1e-6, ...) {
  method <- match.arg(method)
  on_error <- match.arg(on_error)
  prep <- .co_avg_prepare(b)
  if (!is.data.frame(data) || nrow(data) == 0L) {
    stop("`data` must be a data frame with at least one row", call. = FALSE)
  }
  if (!is.function(fit)) stop("`fit` must be a function: fit(data) -> predictions", call. = FALSE)
  if (!is.numeric(n_boot) || length(n_boot) != 1L || !is.finite(n_boot) || n_boot < 1 ||
      n_boot != floor(n_boot)) {
    stop("`n_boot` must be a positive integer", call. = FALSE)
  }
  if (!is.numeric(level) || length(level) != 1L || is.na(level) || level <= 0 || level >= 1) {
    stop("`level` must be between 0 and 1", call. = FALSE)
  }
  if (length(strata) && (!is.character(strata) || !all(strata %in% names(data)) ||
      anyNA(data[strata]))) {
    stop("`strata` must name non-missing columns of `data`", call. = FALSE)
  }
  if (is.character(weights) && length(weights) == 1L && weights %in% names(data)) {
    weights <- data[[weights]]
  }
  n <- nrow(data)
  w <- .co_check_weights(weights, n)
  if (!is.null(seed)) set.seed(seed)
  run <- function(d, wd) {
    preds <- fit(d, ...)
    if (!(is.data.frame(preds) || is.matrix(preds)) || nrow(preds) != nrow(d)) {
      stop(sprintf("`fit` must return one row of predictions per row of its data (%d), got %s",
        nrow(d), if (is.data.frame(preds) || is.matrix(preds)) nrow(preds) else class(preds)[[1L]]),
        call. = FALSE)
    }
    P <- .co_avg_matrix(b, prep, preds, check, tol)
    res <- .co_average_matrix(prep, P, wd, tol)
    list(res = res, P = P)
  }
  full <- run(data, w)
  estimate <- structure(
    list(lower = full$res$lower, upper = full$res$upper, n = n, weights = w, unit = full$res$unit,
      n_invalid = sum(!full$res$unit$valid)),
    class = "co_averaged"
  )
  groups <- if (length(strata)) {
    unname(split(seq_len(n), unname(lapply(data[strata], function(col) match(col, unique(col)))),
      drop = TRUE))
  } else list(seq_len(n))
  lo <- up <- rep(NA_real_, n_boot)
  failed <- character(n_boot)
  for (r in seq_len(n_boot)) {
    idx <- unlist(lapply(groups, function(g) g[sample.int(length(g), length(g), replace = TRUE)]),
      use.names = FALSE)
    d <- data[idx, , drop = FALSE]
    rownames(d) <- NULL
    out <- tryCatch(run(d, w[idx]), error = function(e) e)
    if (inherits(out, "error")) {
      if (on_error == "error") {
        stop(sprintf("bootstrap replicate %d failed: %s", r, conditionMessage(out)), call. = FALSE)
      }
      failed[[r]] <- conditionMessage(out)
      next
    }
    lo[[r]] <- out$res$lower
    up[[r]] <- out$res$upper
  }
  defined <- !is.na(lo)
  n_failed <- sum(!defined)
  if (n_failed > 0L) {
    warning(sprintf("%d of %d bootstrap replicates failed and were dropped (first error: %s)",
      n_failed, n_boot, failed[which(!defined)[[1L]]]), call. = FALSE)
  }
  if (!any(defined)) stop("every bootstrap replicate failed", call. = FALSE)
  a <- (1 - level) / 2
  qs <- stats::quantile(lo[defined], probs = c(a, 1 - a), names = FALSE)
  qu <- stats::quantile(up[defined], probs = c(a, 1 - a), names = FALSE)
  point <- c(lower = estimate$lower, upper = estimate$upper)
  if (method == "basic") {
    qs <- 2 * point[["lower"]] - rev(qs)
    qu <- 2 * point[["upper"]] - rev(qu)
  }
  structure(
    list(
      point = point,
      ci = list(lower = c(lo = qs[1L], hi = qs[2L]), upper = c(lo = qu[1L], hi = qu[2L])),
      level = level, method = method, n_boot = n_boot, strata = strata,
      missing_strata = NA_character_,
      replicates = data.frame(lower = lo, upper = up, defined = defined),
      estimate = estimate, n_failed = n_failed
    ),
    class = "co_bootstrap"
  )
}

# ---------------------------------------------------------------- cm, ca, co side by side

#' Marginal, averaged and optimal bounds side by side, with audits
#'
#' Runs the covariate analysis of Jonzon et al. (2025) for a covariate `S`: the marginal bound
#' `cm`, the covariate-averaged bound `ca` and, when the `S`-augmented model is admissible in
#' 2.0, the optimal bound `co` (otherwise it is reported as unavailable with the engine's
#' diagnostics). Also returns the graphical validity hint, the sharpness audit (Proposition 2:
#' is `ca` as narrow as `co`?) and the validity audit (is every stratum bound valid at random
#' distributions of the augmented model?), computed from `samples` exact random draws.
#'
#' Two ways to specify the model: **placed** (`m` is the `S`-augmented model that contains
#' `S`; give the base model without `S` as `base`, or it is derived by deleting `S`) or
#' **ancillary** (`m` is the base model without `S`, and `levels` gives the number of levels
#' of `S`; only `cm` and `ca` are computed).
#'
#' @param m A `co_model`.
#' @param covariate Name of the covariate.
#' @param role `"placed"` or `"ancillary"`. The role follows from whether `m` contains
#'   `covariate`; if given, it is checked against it.
#' @param data Optional individual-level data frame over the observed variables including `S`
#'   (compares the bounds at the data).
#' @param counts Optional table of counts (alternative to `data`; see [evaluate()]).
#' @param base The base model without `S` (placed role). Pass it explicitly when deleting `S`
#'   changes the model (for example when `S` carries a confounding path).
#' @param levels Number of levels of `S` (required for the ancillary role).
#' @param samples,seed Audit draws and their seed.
#' @return A `co_covariate_bounds`: a list with `cm`, `ca` (`co_bounds`), `co` (a `co_bounds` or
#'   `NULL`), `co_status` (`"available"`, `"unavailable"`, or `"not_applicable"` for an ancillary covariate), `co_diagnostics`, `hint`,
#'   `at_data`, `audit`, `verdicts`, `notes` and the raw engine result `raw`.
#' @seealso [audit_covariate()], [average_bounds()]
#' @export
covariate_bounds <- function(m, covariate, role = c("ancillary", "placed"), data = NULL,
                             base = NULL, levels = NULL, samples = 200L, seed = 1L,
                             counts = NULL) {
  if (!inherits(m, "co_model")) stop("`m` must be a co_model", call. = FALSE)
  covariate <- .co_cov_name(covariate)
  in_model <- covariate %in% as.character(variables(m)$name)
  if (!missing(role)) {
    role <- match.arg(role)
    if ((role == "placed") != in_model) {
      stop(sprintf("role %s does not match the model: it %s the covariate `%s`", dQuote(role),
        if (in_model) "contains" else "does not contain", covariate), call. = FALSE)
    }
  }
  if (!in_model && is.null(levels)) {
    stop("`levels` (the number of levels of the covariate) is required when the model does not contain it",
      call. = FALSE)
  }
  if (!is.null(data) && !is.null(counts)) stop("give at most one of `data` and `counts`", call. = FALSE)
  tab <- if (!is.null(data)) {
    list(rows = .co_table_json(data, NULL, NULL))
  } else if (!is.null(counts)) {
    cf <- .co_counts_frame(counts, NULL)
    list(counts = .co_table_json(cf, attr(cf, "weight"), NULL))
  }
  req <- list(
    api_version = "1", op = "covariates", model = jsonlite::fromJSON(m$json, simplifyVector = FALSE),
    base = if (!is.null(base)) jsonlite::fromJSON(base$json, simplifyVector = FALSE),
    covariate = covariate, levels = if (!is.null(levels)) as.integer(levels),
    data = tab, samples = as.integer(samples), seed = as.integer(seed)
  )
  req <- req[!vapply(req, is.null, logical(1))]
  txt <- as.character(jsonlite::toJSON(req, auto_unbox = TRUE, null = "null", digits = NA))
  out <- jsonlite::fromJSON(co_api(txt), simplifyVector = FALSE)
  if (!isTRUE(out$ok)) .co_abort(out$diagnostics)
  .co_covariate_result(out$result, m)
}

.co_covariate_result <- function(res, m) {
  co_ok <- identical(res$co$status, "available")
  structure(
    list(
      covariate = res$covariate, role = res$role, levels = res$levels,
      cm = .new_bounds(res$cm), ca = .new_bounds(res$ca, NULL),
      co = if (co_ok) .new_bounds(res$co$result, NULL),
      co_status = res$co$status %||% "unavailable", co_label = res$co$label,
      co_diagnostics = res$co$diagnostics, co_reason = res$co$reason,
      hint = res$hint, at_data = res$at_data, audit = res$audit, verdicts = res$verdicts,
      notes = res$notes, raw = res
    ),
    class = "co_covariate_bounds"
  )
}

#' @export
print.co_covariate_bounds <- function(x, ...) {
  cat(sprintf("Covariate %s (%s role, %s levels)\n", x$covariate, x$role, x$levels))
  cat("  cm (marginal): ", .co_bound_size(x$cm), "\n", sep = "")
  cat("  ca (averaged): ", .co_bound_size(x$ca), "\n", sep = "")
  cat("  co (optimal):  ",
    if (identical(x$co_status, "available")) paste0(x$co_label, ", ", .co_bound_size(x$co))
    else if (identical(x$co_status, "not_applicable")) "not applicable (ancillary role: no S-augmented model)"
    else paste0("unavailable (", x$co_reason %||% "see $co_diagnostics", ")"), "\n", sep = "")
  for (v in unlist(x$verdicts)) cat("  - ", v, "\n", sep = "")
  invisible(x)
}

.co_bound_size <- function(b) {
  side <- function(s) {
    r <- b$result[[s]]
    if (identical(r$kind, "average")) {
      sprintf("%d strata", length(r$strata))
    } else {
      sprintf("%d terms", length(r$terms))
    }
  }
  sprintf("lower %s, upper %s", side("lower"), side("upper"))
}

#' Sharpness and validity audits for a covariate
#'
#' The `audit` member of [covariate_bounds()]: the Proposition 2 sharpness audit (`ca` against
#' `co`, with the exact gap and a counterexample distribution when `ca` is wider than `co`, or
#' narrower, which shows `ca` invalid) and the validity audit (is `L_s <= theta_s <= U_s` at
#' random distributions of the `S`-augmented model?).
#'
#' @inheritParams covariate_bounds
#' @param probs Optional joint distribution of the observed variables including `S`, as a
#'   table with one column per variable and a `prob` column; the engine then also compares
#'   `cm`, `ca` and `co` at it (`at_data` of [covariate_bounds()]).
#' @param n_sample Number of random draws.
#' @param ... Further arguments of [covariate_bounds()] (for example `base`, `levels`).
#' @return The audit list of [covariate_bounds()].
#' @export
audit_covariate <- function(m, covariate, probs = NULL, n_sample = 100L, ...) {
  covariate_bounds(m, covariate, counts = probs, samples = n_sample, ...)$audit
}
