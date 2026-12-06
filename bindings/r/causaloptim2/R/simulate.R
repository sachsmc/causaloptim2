#' Simulation helpers
#'
#' Ports of the causaloptim 1.x sampling functions (`R/utils.R`, `R/causal-model.R`): draw
#' response-type distributions from the model's allowed response types, map them to observables with `p = P q`,
#' and study how well the bounds cover the true query value.
#'
#' @name simulation
#' @keywords internal
NULL

#' Random observable distribution from a model
#'
#' Draws a response-type distribution `q` from `sampler` (uniform on the simplex by default) and
#' returns the implied distribution of the observables, `p = P q`, exactly as the engine computes
#' it (over the unmerged response types, so this is the 1.x sampling scheme).
#' Response-type restrictions (including monotone edges) filter those types. Sampling with
#' additional linear probability constraints is not supported: these restrict mixtures of types,
#' and a draw from the simplex need not satisfy them. All three simulation helpers reject such models.
#'
#' @param m A `co_model`.
#' @param n Number of draws.
#' @param sampler A function `f(k)` returning a probability vector of length `k`; the default is
#'   uniform on the simplex (symmetric Dirichlet with parameter 1).
#' @return A data frame with `n` rows and one column per observable (identifier form).
#' @seealso [sample_distribution_rational()], [simulate_bounds()]
#' @examples
#' m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
#' sample_distribution(m, n = 3)
#' @export
sample_distribution <- function(m, n = 1, sampler = NULL) {
  prob <- .co_sampling_problem(m)
  P <- .co_full_p(prob)
  q <- .co_draw_simplex(n, ncol(P), sampler)
  out <- q %*% t(P)
  colnames(out) <- rownames(P)
  as.data.frame(out)
}

#' Random observable distribution as exact rationals
#'
#' The exact counterpart of [sample_distribution()]: `q` is drawn on the grid `1/denominator`,
#' normalised, and `p = P q` is returned as reduced `"num/den"` strings (the scheme the corpus
#' generator uses). If rounding down removes all mass, a single type is drawn with the
#' original weights, so a custom sampler's zero weights remain zero.
#'
#' @param m A `co_model`.
#' @param n Number of draws.
#' @param denominator Grid denominator.
#' @param sampler As in [sample_distribution()].
#' @return A data frame of character rationals with `n` rows.
#' @export
sample_distribution_rational <- function(m, n = 1, denominator = 1000L, sampler = NULL) {
  .co_check_sample_size(n, "n")
  .co_check_sample_size(denominator, "denominator")
  prob <- .co_sampling_problem(m)
  P <- .co_full_p(prob)
  k <- ncol(P)
  out <- matrix("0", n, nrow(P), dimnames = list(NULL, rownames(P)))
  for (r in seq_len(n)) {
    u <- .co_simplex_draw(k, sampler)
    q <- floor(denominator * u)
    if (sum(q) == 0) q[sample.int(k, 1L, prob = u)] <- 1
    tot <- sum(q)
    for (j in seq_len(nrow(P))) {
      num <- sum(q[P[j, ] != 0])
      out[r, j] <- .co_reduce(num, tot)
    }
  }
  as.data.frame(out, stringsAsFactors = FALSE)
}

#' @keywords internal
.co_reduce <- function(num, den) {
  if (num == 0) {
    return("0")
  }
  a <- num
  b <- den
  while (b != 0) {
    t <- b
    b <- a %% b
    a <- t
  }
  paste0(num / a, "/", den / a)
}

#' @keywords internal
.co_draw_simplex <- function(n, k, sampler = NULL) {
  .co_check_sample_size(n, "n")
  out <- matrix(0, n, k)
  for (r in seq_len(n)) {
    out[r, ] <- .co_simplex_draw(k, sampler)
  }
  out
}

#' One draw from the simplex, as in 1.x
#'
#' The default is the 1.x default `rdirichlet(k, alpha = 1)`: uniform on the simplex, which is a
#' normalised vector of `k` iid `Exp(1)` draws. (Normalising `k` iid uniforms is *not* uniform on
#' the simplex, so it would not reproduce the 1.x sampling scheme.)
#' @keywords internal
.co_simplex_draw <- function(k, sampler = NULL) {
  u <- if (is.null(sampler)) stats::rexp(k) else sampler(k)
  if (length(u) != k) {
    stop(sprintf("the sampler returned %d values, expected %d", length(u), k), call. = FALSE)
  }
  if (!is.numeric(u) || any(!is.finite(u) | u < 0) || !is.finite(sum(u)) || sum(u) == 0) {
    stop("the sampler must return non-negative finite weights with positive finite sum", call. = FALSE)
  }
  u / sum(u)
}

.co_check_sample_size <- function(n, name) {
  if (!is.numeric(n) || length(n) != 1L || !is.finite(n) || n < 1 ||
      n != floor(n) || n > .Machine$integer.max) {
    stop(sprintf("`%s` must be a positive R integer", name), call. = FALSE)
  }
}

.co_sampling_problem <- function(m) {
  pr <- compile_model(m)
  if (length(pr$compile$constraint_rows)) {
    .co_abort(list(list(code = "X105", severity = "error",
      message = "simulation does not support additional linear probability constraints")))
  }
  pr
}

#' The dense `P` matrix over the unmerged response types
#' @keywords internal
.co_full_p <- function(problem) {
  p <- problem$compile$P_full
  rows <- as.character(unlist(p$rows))
  cols <- as.character(unlist(p$columns))
  m <- matrix(0, length(rows), length(cols), dimnames = list(rows, cols))
  for (e in p$entries %||% list()) {
    m[e[[1]] + 1L, e[[2]] + 1L] <- 1
  }
  m
}

#' Simulate the bounds
#'
#' For each replicate: a random response-type distribution `q`, the true query value `alpha'q + c0`,
#' and the bounds at `p = P q`. Reports the width of the interval and whether it covers the
#' truth. The sampled weights are normalised as exact rationals, and coverage is checked before
#' rounding the truth and endpoints to doubles. Like [sample_distribution()], it does not
#' support additional linear probability constraints.
#'
#' @param m A `co_model`.
#' @param b A `co_bounds` for `m`; computed when `NULL`.
#' @param n_sim Number of replicates.
#' @param sampler As in [sample_distribution()].
#' @return A data frame with `n_sim` rows: `truth`, `lower`, `upper`, `width`, `covered`.
#' @export
simulate_bounds <- function(m, b = NULL, n_sim = 1000, sampler = NULL) {
  .co_check_sample_size(n_sim, "n_sim")
  prob <- .co_sampling_problem(m)
  if (is.null(b)) {
    b <- solve(m)
  }
  .co_check_bounds(b)
  if (!identical(provenance(b)$model_hash, model_hash(m))) {
    stop("`b` was not solved for `m`", call. = FALSE)
  }
  if (is.null(prob$compile$objective_full)) {
    stop("the model has no query, so there is nothing to simulate", call. = FALSE)
  }
  q <- .co_draw_simplex(n_sim, prob$compile$P_full$n_cols, sampler)
  draws <- lapply(seq_len(n_sim), function(i) as.list(q[i, ]))
  rows <- .co_call("simulate", model = m$json, bounds = b$json, draws = draws)$rows
  data.frame(
    truth = vapply(rows, `[[`, numeric(1), "truth"),
    lower = vapply(rows, `[[`, numeric(1), "lower"),
    upper = vapply(rows, `[[`, numeric(1), "upper"),
    width = vapply(rows, `[[`, numeric(1), "width"),
    covered = vapply(rows, `[[`, logical(1), "covered")
  )
}

#' A random model
#'
#' The differential-testing generator: a random DAG over `n_vars` categorical variables with up
#' to `max_levels` levels, an optional latent set, and the ATE from the first to the last
#' variable as the query.
#'
#' @param n_vars Number of observed variables.
#' @param max_levels Maximum number of levels.
#' @param seed Optional seed.
#' @param edge_prob Probability of each admissible edge.
#' @param latent_prob Probability of adding one random latent set.
#' @return A `co_model` with a query.
#' @export
random_model <- function(n_vars = 4, max_levels = 2, seed = NULL, edge_prob = 0.4,
                         latent_prob = 0.3) {
  if (!is.null(seed)) {
    set.seed(seed)
  }
  n_vars <- as.integer(n_vars)
  if (n_vars < 2L) {
    stop("`n_vars` must be at least 2", call. = FALSE)
  }
  nm <- paste0("V", seq_len(n_vars))
  lv <- sample.int(max_levels - 1L, n_vars, replace = TRUE) + 1L
  stmts <- character(0)
  for (i in seq_len(n_vars - 1L)) {
    for (j in (i + 1L):n_vars) {
      if (stats::runif(1) < edge_prob) stmts <- c(stmts, paste(nm[i], "->", nm[j]))
    }
  }
  if (!any(grepl(paste0("-> ", nm[n_vars], "$"), stmts))) {
    stmts <- c(stmts, paste(nm[n_vars - 1L], "->", nm[n_vars]))
  }
  if (n_vars >= 3L && stats::runif(1) < latent_prob) {
    pair <- sort(sample.int(n_vars, 2L))
    stmts <- c(stmts, paste0("{", nm[pair[1]], ", ", nm[pair[2]], "}"))
  }
  stmts <- c(stmts, vapply(seq_len(n_vars), function(i) {
    if (lv[i] == 2L) nm[i] else paste0(nm[i], "[", lv[i], "]")
  }, character(1)))
  m <- model(paste(stmts, collapse = "; "), query = sprintf("ATE(%s -> %s)", nm[1], nm[n_vars]))
  m
}
