# Coverage sanity check for bootstrap_averaged() (card V2; vignette "Covariates and bounds").
#
# Design. Base model X -> Y with X <-> Y (no instrument), query ATE(X -> Y), four observables
# p(x, y). A continuous covariate S ~ N(0, 1) affects both X and Y through logistic models:
#   P(X = 1 | S)        = plogis(0.5 + 0.8 S)
#   P(Y = 1 | X, S)     = plogis(-0.5 + X + 0.7 S)
# (an unmeasured confounder of X and Y is allowed: the bounds only use the observed
# distribution). The estimand is the covariate-averaged bound
#   Lbar = E_S[ L(p(. | S)) ],  Ubar = E_S[ U(p(. | S)) ],
# computed from the true p(. | S) on a fine quantile grid of S (numerically exact). The user's
# `fit` is two logistic regressions (correctly specified), predicting the four cell
# probabilities at each unit's S. In each simulated data set of size n we compute the 95%
# percentile bootstrap interval for the lower bound and for the upper bound
# (bootstrap_averaged(), refitting in every replicate) and record whether each interval covers
# the true Lbar and Ubar.
#
# Usage (from R):
#   source(system.file("scripts", "covariate-coverage.R", package = "causaloptim2"))
#   covariate_coverage_sim(n = 500, n_sims = 200, n_boot = 200, seed = 1)
# From the shell: Rscript covariate-coverage.R [n n_sims n_boot seed]

cov_sim_model_bound <- function() {
  causaloptim2::solve(causaloptim2::model("X -> Y; X <-> Y", query = "ATE(X -> Y)"))
}

cov_sim_cells <- function(px, py1, py0) {
  data.frame(
    p_X_0_Y_0 = (1 - px) * (1 - py0), p_X_0_Y_1 = (1 - px) * py0,
    p_X_1_Y_0 = px * (1 - py1), p_X_1_Y_1 = px * py1
  )
}

cov_sim_true_cells <- function(s) {
  cov_sim_cells(stats::plogis(0.5 + 0.8 * s), stats::plogis(-0.5 + 1 + 0.7 * s),
    stats::plogis(-0.5 + 0.7 * s))
}

cov_sim_data <- function(n) {
  s <- stats::rnorm(n)
  x <- stats::rbinom(n, 1, stats::plogis(0.5 + 0.8 * s))
  y <- stats::rbinom(n, 1, stats::plogis(-0.5 + x + 0.7 * s))
  data.frame(S = s, X = x, Y = y)
}

# The user-supplied model: p(x, y | S_i) from logistic regressions of X on S and Y on (X, S).
cov_sim_fit <- function(d) {
  fx <- stats::glm.fit(cbind(1, d$S), d$X, family = stats::binomial())
  fy <- stats::glm.fit(cbind(1, d$X, d$S), d$Y, family = stats::binomial())
  px <- stats::plogis(drop(cbind(1, d$S) %*% fx$coefficients))
  py1 <- stats::plogis(drop(cbind(1, 1, d$S) %*% fy$coefficients))
  py0 <- stats::plogis(drop(cbind(1, 0, d$S) %*% fy$coefficients))
  cov_sim_cells(px, py1, py0)
}

# @param n Sample size of each simulated data set.
# @param n_sims Number of simulated data sets.
# @param n_boot Bootstrap replicates per data set.
# @return A list: `truth` (true Lbar, Ubar), `summary` (coverage of each interval and its Monte
#'   Carlo standard error, mean interval length, bias of the point bounds) and `runs`.
covariate_coverage_sim <- function(n = 500, n_sims = 200, n_boot = 200, level = 0.95, seed = 1) {
  b <- cov_sim_model_bound()
  grid <- stats::qnorm((seq_len(20000) - 0.5) / 20000)
  tr <- causaloptim2::average_bounds_predicted(b, cov_sim_true_cells(grid))
  truth <- c(lower = tr$lower, upper = tr$upper)
  set.seed(seed)
  runs <- do.call(rbind, lapply(seq_len(n_sims), function(i) {
    d <- cov_sim_data(n)
    bs <- causaloptim2::bootstrap_averaged(b, d, cov_sim_fit, n_boot = n_boot, level = level)
    data.frame(
      est_lower = bs$point[["lower"]], est_upper = bs$point[["upper"]],
      lo_lower = bs$ci$lower[["lo"]], hi_lower = bs$ci$lower[["hi"]],
      lo_upper = bs$ci$upper[["lo"]], hi_upper = bs$ci$upper[["hi"]]
    )
  }))
  cover_l <- runs$lo_lower <= truth[["lower"]] & truth[["lower"]] <= runs$hi_lower
  cover_u <- runs$lo_upper <= truth[["upper"]] & truth[["upper"]] <= runs$hi_upper
  mcse <- function(p) sqrt(p * (1 - p) / n_sims)
  summary <- data.frame(
    bound = c("lower", "upper"),
    truth = unname(truth),
    mean_estimate = c(mean(runs$est_lower), mean(runs$est_upper)),
    coverage = c(mean(cover_l), mean(cover_u)),
    mc_se = c(mcse(mean(cover_l)), mcse(mean(cover_u))),
    mean_ci_length = c(mean(runs$hi_lower - runs$lo_lower), mean(runs$hi_upper - runs$lo_upper))
  )
  list(truth = truth, summary = summary, runs = runs, n = n, n_sims = n_sims, n_boot = n_boot,
    level = level)
}

if (sys.nframe() == 0L && !interactive()) {
  args <- as.numeric(commandArgs(trailingOnly = TRUE))
  a <- function(i, default) if (length(args) >= i && !is.na(args[i])) args[i] else default
  res <- covariate_coverage_sim(n = a(1, 500), n_sims = a(2, 200), n_boot = a(3, 200), seed = a(4, 1))
  cat(sprintf("n = %d, %d simulations, %d bootstrap replicates, nominal %g%%\n", res$n, res$n_sims,
    res$n_boot, 100 * res$level))
  print(res$summary, digits = 3, row.names = FALSE)
}
