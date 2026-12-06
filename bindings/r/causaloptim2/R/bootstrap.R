#' Bootstrap confidence intervals for the bounds
#'
#' Resamples the data and evaluates the bounds at every replicate, giving a confidence interval
#' for the lower bound and for the upper bound. Individual-level `data` is bootstrapped
#' nonparametrically over rows (within `strata` when given); `counts` is resampled from the
#' multinomial distribution with the observed cell probabilities.
#'
#' @param b A `co_bounds`.
#' @param data Individual-level data (one row per unit). Supply `counts` instead for cell counts.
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
  if (sum(!is.null(data), !is.null(counts)) != 1L) {
    stop("give exactly one of `data` or `counts`", call. = FALSE)
  }
  if (length(n_boot) != 1L || is.na(n_boot) || n_boot < 1 || n_boot != floor(n_boot)) stop("`n_boot` must be a positive integer", call. = FALSE)
  if (length(level) != 1L || is.na(level) || level <= 0 || level >= 1) stop("`level` must be between 0 and 1", call. = FALSE)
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
      lower = c(lo = 2 * as.numeric(point$lower[[1]]) - qs[2], hi = 2 * as.numeric(point$lower[[1]]) - qs[1]),
      upper = c(lo = 2 * as.numeric(point$upper[[1]]) - qu[2], hi = 2 * as.numeric(point$upper[[1]]) - qu[1])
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
    p_rows[[r]] <- evaluate(b, counts = tabr[c(vars, "..count")])
  }
  do.call(rbind, p_rows)
}

#' @keywords internal
.co_boot_counts <- function(b, counts, n_boot) {
  tab <- .co_counts_frame(counts, b)
  wcol <- attr(tab, "weight")
  n <- sum(tab[[wcol]])
  if (!is.numeric(tab[[wcol]]) || anyNA(tab[[wcol]]) || any(!is.finite(tab[[wcol]])) ||
      any(tab[[wcol]] < 0) || any(tab[[wcol]] != floor(tab[[wcol]])) || n <= 0) {
    stop("bootstrap counts must be non-negative integers with positive total", call. = FALSE)
  }
  prob <- tab[[wcol]] / n
  p_rows <- vector("list", n_boot)
  for (r in seq_len(n_boot)) {
    tabr <- tab
    tabr[[wcol]] <- as.vector(stats::rmultinom(1, size = n, prob = prob))
    p_rows[[r]] <- evaluate(b, counts = tabr)
  }
  do.call(rbind, p_rows)
}

#' @keywords internal
.co_cell_counts <- function(data, vars, strata = NULL) {
  key <- lapply(vars, function(v) data[[v]])
  names(key) <- vars
  df <- as.data.frame(key, stringsAsFactors = FALSE)
  if (!is.null(strata)) df$..stratum <- data[[strata]]
  out <- stats::aggregate(list(..count = rep(1L, nrow(df))), by = df, FUN = sum)
  out
}

#' @keywords internal
.co_counts_frame <- function(counts, b = NULL) {
  if (is.table(counts) || (is.array(counts) && length(dim(counts)) > 1L)) {
    counts <- as.data.frame(counts, stringsAsFactors = FALSE)
  }
  if (!is.data.frame(counts) && is.atomic(counts) && !is.null(names(counts)) && !is.null(b)) {
    values <- unname(counts)
    ids <- .co_translate_names(b, names(counts))
    displays <- observables(b, display = TRUE)
    hit <- match(ids, displays)
    ids[!is.na(hit)] <- names(displays)[hit[!is.na(hit)]]
    obs <- b$result$observables[ids]
    if (!length(ids) || anyNA(ids) || anyDuplicated(ids) || any(!ids %in% names(b$result$observables))) {
      stop("named counts must have unique observable cell names", call. = FALSE)
    }
    assignments <- lapply(obs, function(o) c(o$event, o$given))
    vars <- names(assignments[[1L]])
    if (anyDuplicated(vars) || any(!vapply(assignments, function(a) setequal(names(a), vars) && !anyDuplicated(names(a)), logical(1)))) {
      stop("named counts must describe cells over the same variables", call. = FALSE)
    }
    counts <- as.data.frame(do.call(rbind, lapply(assignments, function(a) unlist(a[vars]))))
    counts$count <- values
  }
  if (!is.data.frame(counts)) {
    stop("`counts` must be a data frame, table or named vector", call. = FALSE)
  }
  wcol <- names(counts)[tolower(names(counts)) %in% c("count", "n", "freq", "prob", "p", "probability", "..count")]
  if (length(wcol) != 1L) {
    stop("`counts` needs exactly one count, n, Freq or prob column", call. = FALSE)
  }
  attr(counts, "weight") <- wcol[1]
  counts
}
