#' Bootstrap confidence intervals for the bounds
#'
#' Resamples the data and evaluates the bounds at every replicate, giving a confidence interval
#' for the lower bound and for the upper bound. Individual-level `data` is bootstrapped
#' nonparametrically over rows; `counts` is resampled from a multinomial with the observed
#' cell probabilities. With `strata`, both inputs are resampled separately within each stratum,
#' holding the observed stratum sizes fixed (a conditional rather than i.i.d. bootstrap).
#' For bounds that use conditional probabilities, stratify by the conditioning variables
#' if their sample sizes are fixed by design.
#'
#' @param b A `co_bounds`.
#' @param data Individual-level data (one row per unit). Supply `counts` instead for cell counts.
#' @param n_boot Number of replicates.
#' @param level Confidence level.
#' @param method `"percentile"` or `"basic"` (the reflected percentile interval).
#' @param strata Optional vector of column names in `data` or `counts` defining the strata.
#' @param seed Optional seed for reproducibility.
#' @param counts A table of cell counts (see [evaluate()]); alternative to `data`.
#' @param exact Return the two point bounds as a named list of scalar `gmp::bigq` values
#'   (rather than a named numeric vector). Confidence intervals and replicates remain numeric.
#' @param missing_strata For a replicate with no observations in a required conditioning
#'   stratum, `"error"` (default) reports the first undefined replicate; `"na"` retains all
#'   draws with `NA` endpoints for undefined draws. The latter returns `NA` confidence
#'   intervals if any draw is undefined; it does not omit, redraw or impute those draws.
#'   The original input must always define the point bounds.
#' @return A list with `point` (the bounds at the observed data), `ci` (a list with `lower` and
#'   `upper`, each a named vector `c(lo, hi)`: the confidence interval for the lower bound and
#'   for the upper bound), `level`, `method`, `n_boot`, `strata`, `missing_strata` and
#'   `replicates` (a data frame with the replicate bounds and `defined` indicator).
#' @seealso [evaluate()]
#' @export
bootstrap <- function(b, data = NULL, n_boot = 1000, level = 0.95,
                      method = c("percentile", "basic"), strata = NULL, seed = NULL,
                      counts = NULL, exact = FALSE, missing_strata = c("error", "na")) {
  .co_check_bounds(b)
  method <- match.arg(method)
  missing_strata <- match.arg(missing_strata)
  if (!is.null(seed)) {
    set.seed(seed)
  }
  if (sum(!is.null(data), !is.null(counts)) != 1L) {
    stop("give exactly one of `data` or `counts`", call. = FALSE)
  }
  if (!is.numeric(n_boot) || length(n_boot) != 1L || !is.finite(n_boot) || n_boot < 1 ||
      n_boot != floor(n_boot) || n_boot > .Machine$integer.max) {
    stop("`n_boot` must be a positive integer", call. = FALSE)
  }
  if (!is.numeric(level) || length(level) != 1L || is.na(level) || level <= 0 || level >= 1) {
    stop("`level` must be between 0 and 1", call. = FALSE)
  }
  tab <- .co_boot_table(b, data, counts, strata)
  ev <- .co_evaluate_request(b, list(counts = tab$cells), exact)
  point <- list(lower = ev$lower[[1L]], upper = ev$upper[[1L]])
  reps <- .co_boot_draws(b, tab, n_boot, missing_strata)
  lo <- reps$lower
  up <- reps$upper
  a <- (1 - level) / 2
  qs <- qu <- c(NA_real_, NA_real_)
  if (all(reps$defined)) {
    qs <- stats::quantile(lo, probs = c(a, 1 - a), names = FALSE)
    qu <- stats::quantile(up, probs = c(a, 1 - a), names = FALSE)
  }
  if (method == "basic") {
    qs <- 2 * as.numeric(point$lower) - rev(qs)
    qu <- 2 * as.numeric(point$upper) - rev(qu)
  }
  ci <- list(lower = c(lo = qs[1L], hi = qs[2L]), upper = c(lo = qu[1L], hi = qu[2L]))
  structure(
    list(
      point = if (isTRUE(exact)) point else unlist(point),
      ci = ci, level = level, method = method, n_boot = n_boot, strata = strata,
      missing_strata = missing_strata, replicates = reps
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

fmt <- function(x) if (inherits(x, "bigq")) as.character(x) else format(x, digits = 6)

.co_boot_table <- function(b, data, counts, strata) {
  tab <- if (is.null(counts)) data else .co_counts_frame(counts, b)
  if (!is.data.frame(tab)) stop("`data` must be a data frame", call. = FALSE)
  wcol <- if (!is.null(counts)) attr(tab, "weight")
  w <- if (is.null(counts)) rep(1L, nrow(tab)) else tab[[wcol]]
  if (!is.numeric(w) || any(!is.finite(w) | w < 0 | w != floor(w)) || sum(w) <= 0) {
    stop("bootstrap counts must be non-negative integers with positive total", call. = FALSE)
  }
  if (length(strata) && (!is.character(strata) || anyDuplicated(strata) ||
      !all(strata %in% setdiff(names(tab), wcol)) || anyNA(tab[strata]))) {
    stop("`strata` must name distinct, non-missing columns in the input other than the count column", call. = FALSE)
  }
  groups <- if (length(strata)) {
    keys <- lapply(tab[strata], function(col) match(col, unique(col)))
    split(seq_along(w), unname(keys), drop = TRUE)
  } else list(seq_along(w))
  groups <- lapply(groups, function(idx) idx[w[idx] > 0])
  groups <- Filter(length, groups)
  if (any(vapply(groups, function(idx) sum(w[idx]) > .Machine$integer.max, logical(1)))) {
    stop("each multinomial sample size must fit in an R integer", call. = FALSE)
  }
  cells <- .co_table_json(tab, wcol, b)
  if (is.null(counts)) {
    row_key <- vapply(cells$rows, function(r) paste(c("cell", r), collapse = ","), character(1))
    # Aggregating equal rows inside each stratum gives exactly the row bootstrap in counts form.
    by_group <- lapply(groups, function(idx) split(idx, row_key[idx]))
    by_cell <- do.call(c, unname(by_group))
    w <- lengths(by_cell)
    cells$rows <- lapply(by_cell, function(idx) cells$rows[[idx[[1L]]]])
    groups <- split(seq_along(w), rep(seq_along(by_group), lengths(by_group)))
    cells$rows <- unname(Map(function(row, weight) c(row, list(weight)), cells$rows, w))
  }
  list(cells = cells, groups = groups, weights = w)
}

.co_boot_draws <- function(b, tab, n_boot, missing_strata) {
  cells <- tab$cells
  idx_given <- lapply(unique(lapply(b$result$observables, `[[`, "given")), function(given) {
    cols <- match(names(given), cells$variables)
    vals <- as.integer(unlist(given, use.names = FALSE))
    which(vapply(cells$rows, function(r) all(as.integer(r[cols]) == vals), logical(1)))
  })
  undef <- data.frame(lower = NA_real_, upper = NA_real_, lower_term = NA_integer_,
    upper_term = NA_integer_, valid = NA, violations = I(list(integer())), defined = FALSE)
  reps <- vector("list", n_boot)
  for (r in seq_len(n_boot)) {
    draw <- integer(length(tab$weights))
    for (idx in tab$groups) {
      w <- tab$weights[idx]
      draw[idx] <- stats::rmultinom(1L, size = sum(w), prob = w)[, 1L]
    }
    if (any(vapply(idx_given, function(idx) !any(draw[idx] > 0), logical(1)))) {
      if (missing_strata == "error") {
        stop(sprintf(paste0("bootstrap replicate %d has an empty conditioning stratum; ",
          "set `strata` for a conditional bootstrap or `missing_strata = \"na\"` to retain undefined replicates"), r), call. = FALSE)
      }
      reps[[r]] <- undef
      next
    }
    cells$rows <- unname(Map(function(row, weight) {
      row[[length(row)]] <- weight
      row
    }, cells$rows, draw))
    estimates <- .co_evaluate_request(b, list(counts = cells), exact = FALSE)
    estimates$defined <- TRUE
    reps[[r]] <- estimates
  }
  out <- do.call(rbind, reps)
  attr(out, "p") <- lapply(reps, function(e) attr(e, "p")[[1L]])
  out
}

#' @keywords internal
.co_counts_frame <- function(counts, b = NULL) {
  if (is.table(counts) || (is.array(counts) && length(dim(counts)) > 1L)) {
    counts <- as.data.frame(as.table(counts), responseName = "..count", stringsAsFactors = FALSE)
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
    counts[["..count"]] <- values
  }
  if (!is.data.frame(counts)) {
    stop("`counts` must be a data frame, table or named vector", call. = FALSE)
  }
  attr(counts, "weight") <- .co_weight_column(counts, b,
    c("count", "n", "freq", "prob", "p", "probability", "..count"),
    "`counts` needs exactly one count, n, Freq, prob or ..count weight column apart from observed variables")
  counts
}
