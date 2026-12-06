#' Bootstrap confidence intervals for the bounds
#'
#' Resamples the data and evaluates the bounds at every replicate, giving a confidence interval
#' for the lower bound and for the upper bound. Individual-level `data` is bootstrapped
#' nonparametrically over rows (within `strata` when given); `counts` is resampled from the
#' multinomial distribution with the observed cell probabilities.
#'
#' @param b A `co_bounds`.
#' @param data Individual-level data (one row per unit) or, when `data` is missing, `counts` is
#'   taken from `...`.
#' @param n_boot Number of replicates.
#' @param level Confidence level.
#' @param method `"percentile"` or `"basic"` (the reflected percentile interval).
#' @param strata Optional column name; rows are resampled within each stratum.
#' @param seed Optional seed for reproducibility.
#' @param counts A table of cell counts (see [evaluate()]); alternative to `data`.
#' @param exact Return `gmp::bigq` values for the point bounds.
#' @return A list with `point` (the bounds at the observed data), `ci` (a list with `lower` and
#'   `upper`, each a named vector `c(lo, hi)`: the confidence interval for the lower bound and
#'   for the upper bound), `level`, `method`, `n_boot` and `replicates` (a data frame with the
#'   replicate bounds).
#' @seealso [evaluate()]
#' @export
bootstrap <- function(b, data = NULL, n_boot = 1000, level = 0.95,
                      method = c("percentile", "basic"), strata = NULL, seed = NULL,
                      counts = NULL, exact = FALSE) {
  .co_check_bounds(b)
  method <- match.arg(method)
  if (!is.null(seed)) {
    set.seed(seed)
  }
  if (is.null(data) && is.null(counts)) {
    stop("give `data` (individual level) or `counts` (cell counts)", call. = FALSE)
  }
  obs <- b$result$observables
  point <- if (!is.null(data)) {
    evaluate(b, data = data, exact = exact)
  } else {
    evaluate(b, counts = counts, exact = exact)
  }
  reps <- if (!is.null(data)) {
    .co_boot_rows(b, data, n_boot, strata)
  } else {
    .co_boot_counts(b, counts, n_boot)
  }
  lo <- reps$lower
  up <- reps$upper
  a <- (1 - level) / 2
  qs <- stats::quantile(lo, probs = c(a, 1 - a), names = FALSE, na.rm = TRUE)
  qu <- stats::quantile(up, probs = c(a, 1 - a), names = FALSE, na.rm = TRUE)
  ci <- if (method == "percentile") {
    list(lower = c(lo = qs[1], hi = qs[2]), upper = c(lo = qu[1], hi = qu[2]))
  } else {
    list(
      lower = c(lo = 2 * point$lower[[1]] - qs[2], hi = 2 * point$lower[[1]] - qs[1]),
      upper = c(lo = 2 * point$upper[[1]] - qu[2], hi = 2 * point$upper[[1]] - qu[1])
    )
  }
  structure(
    list(
      point = c(lower = point$lower[[1]], upper = point$upper[[1]]),
      ci = ci, level = level, method = method, n_boot = n_boot, replicates = reps
    ),
    class = "co_bootstrap"
  )
}

#' @export
print.co_bootstrap <- function(x, ...) {
  cat(sprintf(
    "%d%% %s bootstrap CI (%d replicates)\n", round(100 * x$level), x$method, x$n_boot
  ))
  cat(sprintf(
    "  lower bound: %s  CI [%s, %s]\n", fmt(x$point[["lower"]]),
    fmt(x$ci$lower[["lo"]]), fmt(x$ci$lower[["hi"]])
  ))
  cat(sprintf(
    "  upper bound: %s  CI [%s, %s]\n", fmt(x$point[["upper"]]),
    fmt(x$ci$upper[["lo"]]), fmt(x$ci$upper[["hi"]])
  ))
  invisible(x)
}

fmt <- function(x) format(x, digits = 6)

#' Resample rows and evaluate at every replicate
#' @keywords internal
.co_boot_rows <- function(b, data, n_boot, strata = NULL) {
  if (!is.data.frame(data)) {
    stop("`data` must be a data frame", call. = FALSE)
  }
  # keep every model variable in the table: the observables may be conditional on the stratum
  # variable, and resampling within a stratum keeps each stratum's size and level fixed.
  model_vars <- .co_model_vars(b)
  vars <- if (length(model_vars)) intersect(names(data), model_vars) else names(data)
  if (!is.null(strata) && !strata %in% names(data)) {
    stop(sprintf("the data have no column %s", sQuote(strata)), call. = FALSE)
  }
  tab <- .co_cell_counts(data, vars, strata)
  if (!is.null(strata)) {
    groups <- split(tab, tab$..stratum)
  } else {
    groups <- list(tab)
  }
  p_rows <- vector("list", n_boot)
  for (r in seq_len(n_boot)) {
    acc <- list()
    for (g in groups) {
      w <- g$..count
      draw <- as.vector(stats::rmultinom(1, size = sum(w), prob = w))
      gg <- g
      gg$..count <- draw
      acc[[length(acc) + 1L]] <- gg
    }
    tabr <- do.call(rbind, acc)
    p_rows[[r]] <- .co_observables_from_counts(b, tabr, vars)
  }
  p <- do.call(rbind, p_rows)
  colnames(p) <- observables(b)
  evaluate(b, probs = as.data.frame(p))
}

#' @keywords internal
.co_boot_counts <- function(b, counts, n_boot) {
  tab <- .co_counts_frame(counts)
  wcol <- attr(tab, "weight")
  vars <- setdiff(names(tab), wcol)
  n <- sum(tab[[wcol]])
  prob <- tab[[wcol]] / n
  p_rows <- vector("list", n_boot)
  for (r in seq_len(n_boot)) {
    tabr <- tab
    tabr[[wcol]] <- as.vector(stats::rmultinom(1, size = n, prob = prob))
    p_rows[[r]] <- .co_observables_from_counts(b, tabr, vars, wcol)
  }
  p <- do.call(rbind, p_rows)
  colnames(p) <- observables(b)
  evaluate(b, probs = as.data.frame(p))
}

#' @keywords internal
.co_cell_counts <- function(data, vars, strata = NULL) {
  key <- lapply(vars, function(v) .co_level_int(data[[v]]))
  names(key) <- vars
  df <- as.data.frame(key, stringsAsFactors = FALSE)
  if (!is.null(strata)) df$..stratum <- data[[strata]]
  out <- stats::aggregate(list(..count = rep(1L, nrow(df))), by = df, FUN = sum)
  out
}

#' @keywords internal
.co_counts_frame <- function(counts) {
  if (is.table(counts) || (is.array(counts) && length(dim(counts)) > 1L)) {
    counts <- as.data.frame(counts, stringsAsFactors = FALSE)
  }
  if (!is.data.frame(counts)) {
    stop("`counts` must be a data frame or a table", call. = FALSE)
  }
  wcol <- names(counts)[tolower(names(counts)) %in% c("count", "n", "freq")]
  if (!length(wcol)) {
    stop("`counts` needs a `count` (or `n`) column", call. = FALSE)
  }
  attr(counts, "weight") <- wcol[1]
  counts
}

#' 0-based level codes of a variable column
#' @keywords internal
.co_level_int <- function(x) {
  if (is.factor(x)) as.integer(x) - 1L else as.integer(x)
}

#' The observable probabilities of a table of cell counts
#' @keywords internal
.co_observables_from_counts <- function(b, tab, vars, wcol = NULL) {
  if (is.null(wcol)) {
    wcol <- attr(tab, "weight") %||% names(tab)[ncol(tab)]
  }
  w <- as.numeric(tab[[wcol]])
  names(w) <- do.call(paste, c(lapply(vars, function(v) .co_level_int(tab[[v]])), sep = "\r"))
  obs <- b$result$observables
  out <- vapply(obs, function(o) {
    ev <- unlist(o$event)
    gi <- unlist(o$given)
    num <- .co_sum_levels(w, vars, ev)
    den <- .co_sum_levels(w, vars, gi)
    if (den == 0) NA_real_ else num / den
  }, numeric(1))
  out
}

#' @keywords internal
.co_sum_levels <- function(w, vars, assign) {
  if (!length(assign)) {
    return(sum(w))
  }
  keep <- rep(TRUE, length(w))
  keys <- strsplit(names(w), "\r", fixed = TRUE)
  for (v in names(assign)) {
    j <- match(v, vars)
    if (is.na(j)) {
      stop(sprintf("the data have no column %s", sQuote(v)), call. = FALSE)
    }
    keep <- keep & vapply(keys, function(k) as.integer(k[j]) == as.integer(assign[[v]]), logical(1))
  }
  sum(w[keep])
}
