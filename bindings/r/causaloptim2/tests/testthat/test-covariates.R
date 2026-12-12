# Covariate averaging for continuous S, bootstrap, the discrete wrapper and the settings a-f
# (card V2). Python counterpart: bindings/python/tests/test_covariates.py.

p_xy <- c(p_X_0_Y_0 = 0.3, p_X_0_Y_1 = 0.2, p_X_1_Y_0 = 0.1, p_X_1_Y_1 = 0.4)
const_rows <- function(p, n) as.data.frame(t(p))[rep(1L, n), , drop = FALSE]

xy_bounds <- local({
  b <- NULL
  function() {
    if (is.null(b)) b <<- solve(model("X -> Y; X <-> Y", query = "ATE(X -> Y)"))
    b
  }
})
iv_bounds <- local({
  b <- NULL
  function() {
    if (is.null(b)) b <<- solve(model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)"))
    b
  }
})

test_that("constant predictions reproduce the base bound", {
  b <- xy_bounds()
  ev <- evaluate(b, probs = p_xy)
  avg <- average_bounds_predicted(b, const_rows(p_xy, 7))
  expect_equal(avg$lower, ev$lower, tolerance = 1e-12)
  expect_equal(avg$upper, ev$upper, tolerance = 1e-12)
  expect_equal(avg$n, 7L)
  expect_equal(avg$n_invalid, 0L)
  # with an instrument: 8 observables and two conditioning sets
  bi <- iv_bounds()
  pz <- c(
    p_X_0_Y_0__Z_0 = 171, p_X_0_Y_0__Z_1 = 134, p_X_1_Y_0__Z_0 = 311, p_X_1_Y_0__Z_1 = 103,
    p_X_0_Y_1__Z_0 = 302, p_X_0_Y_1__Z_1 = 357, p_X_1_Y_1__Z_0 = 207, p_X_1_Y_1__Z_1 = 397
  ) / 991
  evi <- evaluate(bi, probs = pz)
  avgi <- average_bounds_predicted(bi, const_rows(pz, 5))
  expect_equal(avgi$lower, evi$lower, tolerance = 1e-12)
  expect_equal(avgi$upper, evi$upper, tolerance = 1e-12)
})

test_that("prediction form of average_bounds, column order and display names", {
  b <- xy_bounds()
  preds <- const_rows(p_xy, 3)
  a <- average_bounds(b, preds)
  expect_s3_class(a, "co_averaged")
  rev_cols <- average_bounds(b, predictions = preds[, rev(names(preds))])
  expect_equal(c(a$lower, a$upper), c(rev_cols$lower, rev_cols$upper))
  expect_equal(c(a$lower, a$upper), c(average_bounds(b, as.matrix(preds))$lower,
    average_bounds(b, as.matrix(preds))$upper))
  disp <- vapply(b$result$observables, function(o) o$display, "")
  renamed <- preds
  names(renamed) <- unname(disp[names(preds)])
  expect_equal(average_bounds_predicted(b, renamed)$lower, a$lower)
  # the discrete form still dispatches to the symbolic average
  sym <- average_bounds(b, "S", levels = 2)
  expect_s3_class(sym, "co_bounds")
  expect_equal(sym$result$schema_version, "1.1.0")
  expect_error(average_bounds(b, "S", levels = 2, predictions = preds), "not both")
  expect_error(average_bounds(b), "give `covariate`")
})

test_that("the average is the mean of the unit bounds, with weights", {
  b <- xy_bounds()
  set.seed(3)
  raw <- matrix(rgamma(160, 1), 40, 4)
  raw <- raw / rowSums(raw)
  preds <- as.data.frame(raw)
  names(preds) <- observables(b)
  avg <- average_bounds_predicted(b, preds)
  unit <- do.call(rbind, lapply(seq_len(nrow(preds)), function(i) {
    evaluate(b, probs = unlist(preds[i, ]))[, c("lower", "upper")]
  }))
  expect_equal(avg$lower, mean(unit$lower), tolerance = 1e-12)
  expect_equal(avg$upper, mean(unit$upper), tolerance = 1e-12)
  expect_named(avg$unit, c("lower", "upper", "valid"))
  w <- runif(40, 0.1, 2)
  aw <- average_bounds_predicted(b, preds, weights = w)
  expect_equal(aw$lower, weighted.mean(unit$lower, w), tolerance = 1e-12)
})

test_that("constant predictions pass the default check for marginal-regime and arm bounds", {
  # Cells of different marginal tables share a conditioning set; a joint table and a do() arm
  # both have an empty conditioning set. Only the solver's normalized groups must sum to one.
  iv <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
  marg_m <- set_observation(iv, "marginal",
    tables = list(list(variables = c("X", "Z")), list(variables = c("Y", "Z"))))
  arm_m <- set_observation(model("X -> Y; X <-> Y", query = "ATE(X -> Y)"), "joint",
    arms = list(list(do = list(X = 1L), observe = "Y")))
  for (m in list(marg_m, arm_m)) {
    b <- solve(m)
    p <- sample_distribution(m, 1)
    ev <- evaluate(b, probs = unlist(p))
    avg <- average_bounds_predicted(b, p[rep(1L, 6), , drop = FALSE])
    expect_equal(avg$lower, ev$lower, tolerance = 1e-12)
    expect_equal(avg$upper, ev$upper, tolerance = 1e-12)
    expect_equal(avg$n_invalid, 0L)
  }
  # The checks still bite: a normalized group off one, and a stratum above one.
  b <- solve(arm_m)
  p <- sample_distribution(arm_m, 1)[rep(1L, 3), , drop = FALSE]
  bad_arm <- p
  bad_arm$p_Y_0__do_X_1 <- p$p_Y_0__do_X_1 + 0.2
  expect_error(average_bounds_predicted(b, bad_arm), "p_Y_0__do_X_1.*must sum to 1")
  expect_no_error(average_bounds_predicted(b, bad_arm, check = FALSE))
  bad_joint <- p
  bad_joint$p_X_0_Y_0 <- p$p_X_0_Y_0 + 0.2
  expect_error(average_bounds_predicted(b, bad_joint), "must sum to 1")
  # A stratum can exceed one only if the solver recorded no normalization for it.
  b_nogroup <- b
  b_nogroup$result$extensions <- NULL
  expect_error(average_bounds_predicted(b_nogroup, bad_joint), "sum to more than 1")
  short_arm <- p
  short_arm$p_Y_0__do_X_1 <- p$p_Y_0__do_X_1 * 0.5
  expect_error(average_bounds_predicted(b, short_arm), "must sum to 1")
  expect_no_error(average_bounds_predicted(b_nogroup, short_arm))  # at most one is then enough
  expect_error(average_bounds_predicted(b_nogroup, bad_arm), "sum to more than 1")
})

test_that("predictions are validated", {
  b <- xy_bounds()
  good <- const_rows(p_xy, 4)
  expect_error(average_bounds_predicted(b, good[, -1]), "lacks observable")
  expect_error(average_bounds_predicted(b, cbind(good, extra = 0.1)), "not observables")
  bad_sum <- good
  bad_sum$p_X_0_Y_0 <- 0.5
  expect_error(average_bounds_predicted(b, bad_sum), "sum to 1")
  expect_no_error(average_bounds_predicted(b, bad_sum, check = FALSE))
  neg <- good
  neg$p_X_0_Y_0 <- -0.1
  neg$p_X_0_Y_1 <- 0.6
  expect_error(average_bounds_predicted(b, neg), "probabilities")
  na <- good
  na$p_X_0_Y_0 <- NA_real_
  expect_error(average_bounds_predicted(b, na), "finite")
  expect_error(average_bounds_predicted(b, good, weights = c(1, 2)), "weights")
  expect_error(average_bounds_predicted(b, good, weights = c(-1, 1, 1, 1)), "weights")
  expect_error(average_bounds_predicted(b, 1:4), "data frame")
})

test_that("units violating the testable implications are counted, not rejected", {
  b <- iv_bounds()
  bad <- setNames(rep(0, 8), observables(b))
  bad[c("p_X_0_Y_0__Z_0", "p_X_0_Y_1__Z_1")] <- 1
  ok <- c(
    p_X_0_Y_0__Z_0 = 171, p_X_0_Y_0__Z_1 = 134, p_X_1_Y_0__Z_0 = 311, p_X_1_Y_0__Z_1 = 103,
    p_X_0_Y_1__Z_0 = 302, p_X_0_Y_1__Z_1 = 357, p_X_1_Y_1__Z_0 = 207, p_X_1_Y_1__Z_1 = 397
  ) / 991
  avg <- average_bounds_predicted(b, rbind(const_rows(bad, 3), const_rows(ok, 2)))
  expect_equal(avg$n_invalid, 3L)
  expect_equal(avg$unit$valid, c(FALSE, FALSE, FALSE, TRUE, TRUE))
})

test_that("the discrete wrapper equals the numeric average of stratified predictions", {
  b <- iv_bounds()
  set.seed(11)
  n <- 600
  s <- rbinom(n, 1, 0.5)
  z <- rbinom(n, 1, 0.3 + 0.4 * s)
  x <- rbinom(n, 1, 0.2 + 0.5 * z)
  y <- rbinom(n, 1, 0.2 + 0.4 * x)
  dat <- data.frame(S = s, Z = z, X = x, Y = y)
  res <- average_bounds_discrete(b, "S", dat, n_boot = 30, seed = 2)
  expect_s3_class(res$bounds, "co_bounds")
  num <- average_bounds_predicted(b, stratified_predictions(b, dat, "S"))
  expect_equal(res$estimate$lower, num$lower, tolerance = 1e-12)
  expect_equal(res$estimate$upper, num$upper, tolerance = 1e-12)
  expect_s3_class(res$bootstrap, "co_bootstrap")
  expect_lte(res$bootstrap$ci$lower[["lo"]], res$bootstrap$ci$lower[["hi"]])
  bs <- bootstrap_averaged(b, dat, function(d) stratified_predictions(b, d, "S"), n_boot = 30,
    seed = 2)
  expect_equal(bs$point[["lower"]], num$lower, tolerance = 1e-12)
  expect_lt(bs$ci$lower[["hi"]] - bs$ci$lower[["lo"]], 0.5)
  expect_error(average_bounds_discrete(b, "S", dat[, -1]), "column named by")
  expect_error(average_bounds_discrete(b, "S", transform(dat, S = S - 1)), "zero-based")
  # a stratum of S that lacks a level of Z gets a plain explanation
  gap <- data.frame(S = c(0, 0, 0, 0, 1, 1, 1, 1), Z = c(0, 0, 1, 1, 0, 0, 0, 0),
    X = c(0, 1, 0, 1, 0, 1, 0, 1), Y = c(0, 1, 1, 0, 1, 1, 0, 0))
  expect_error(average_bounds_discrete(b, "S", gap), "no observations in the conditioning stratum")
})

source_sim <- function() {
  e <- new.env()
  sys.source(system.file("scripts", "covariate-coverage.R", package = "causaloptim2"), envir = e)
  e
}

test_that("bootstrap_averaged: contract, determinism, strata, weights, failures", {
  sim <- source_sim()
  b <- sim$cov_sim_model_bound()
  set.seed(5)
  d <- sim$cov_sim_data(120)
  seen <- integer()
  fit <- function(dd) {
    seen <<- c(seen, nrow(dd))
    sim$cov_sim_fit(dd)
  }
  a <- bootstrap_averaged(b, d, fit, n_boot = 25, seed = 9)
  a2 <- bootstrap_averaged(b, d, sim$cov_sim_fit, n_boot = 25, seed = 9)
  expect_s3_class(a, "co_bootstrap")
  expect_equal(a$ci, a2$ci)
  expect_equal(length(seen), 26L)
  expect_true(all(seen == 120L))
  expect_equal(a$point[["lower"]], a$estimate$lower)
  expect_equal(nrow(a$replicates), 25L)
  expect_equal(a$n_failed, 0L)
  basic <- bootstrap_averaged(b, d, sim$cov_sim_fit, n_boot = 25, seed = 9, method = "basic")
  expect_equal(basic$method, "basic")
  st <- bootstrap_averaged(b, d, sim$cov_sim_fit, n_boot = 10, seed = 1, strata = "Z")
  expect_equal(st$strata, "Z")
  wt <- bootstrap_averaged(b, d, sim$cov_sim_fit, n_boot = 10, seed = 1, weights = rep(1, nrow(d)))
  expect_equal(wt$estimate$lower, a$estimate$lower)
  # `...` goes to fit
  withdots <- bootstrap_averaged(b, d, function(dd, k) {
    stopifnot(k == 3)
    sim$cov_sim_fit(dd)
  }, n_boot = 3, seed = 1, k = 3)
  expect_equal(withdots$n_boot, 3)

  expect_error(
    bootstrap_averaged(b, d, function(dd) sim$cov_sim_fit(dd)[-1, ], n_boot = 3),
    "one row of predictions"
  )
  calls <- 0L
  flaky <- function(dd) {
    calls <<- calls + 1L
    if (calls %in% c(3L, 4L)) stop("no convergence")
    sim$cov_sim_fit(dd)
  }
  expect_error(bootstrap_averaged(b, d, flaky, n_boot = 6, seed = 1), "replicate")
  calls <- 0L
  expect_warning(
    sk <- bootstrap_averaged(b, d, flaky, n_boot = 6, seed = 1, on_error = "skip"),
    "failed and were dropped"
  )
  expect_equal(sk$n_failed, 2L)
  expect_error(bootstrap_averaged(b, d, "nope", n_boot = 3), "must be a function")
  expect_error(bootstrap_averaged(b, d, sim$cov_sim_fit, n_boot = 0), "positive integer")
})

test_that("bootstrap coverage sanity check (documented simulation)", {
  sim <- source_sim()
  res <- sim$covariate_coverage_sim(n = 300, n_sims = 50, n_boot = 100, seed = 7)
  s <- res$summary
  # nominal 0.95, Monte Carlo SE about 0.03: a loose floor still fails for a broken bootstrap
  expect_true(all(s$coverage >= 0.8), info = paste(capture.output(print(s)), collapse = "\n"))
  expect_true(all(s$mean_ci_length > 0))
  expect_true(all(abs(s$mean_estimate - s$truth) < 0.03))
})

jonzon_dir <- function() system.file("extdata", "jonzon", package = "causaloptim2")

run_setting <- function(key, samples = 12L) {
  base <- read_cobound(file.path(jonzon_dir(), "jonzon_base.cobound"))
  m <- read_cobound(file.path(jonzon_dir(), sprintf("jonzon_%s.cobound", key)))
  covariate_bounds(m, "S", base = base, samples = samples, seed = 1)
}

test_that("settings a-f and Figure 4: cm, ca, co and the audits", {
  a <- run_setting("a")
  expect_equal(a$co_status, "available")
  expect_s3_class(a$co, "co_bounds")
  expect_null(a$audit$validity$counterexample)
  expect_equal(a$audit$sharpness$gap_draws, 0L)
  c_ <- run_setting("c")
  expect_equal(c_$co_status, "available")
  expect_gt(c_$audit$sharpness$gap_draws, 0L)
  expect_null(c_$audit$validity$counterexample)
  expect_gt(length(c_$co$result$lower$terms), length(c_$cm$result$lower$terms))
  f4 <- run_setting("fig4")
  expect_equal(f4$co_status, "unavailable")
  expect_null(f4$co)
  expect_null(f4$audit$sharpness)
  expect_true(nzchar(f4$co_reason))
  expect_output(print(f4), "unavailable")
  for (k in c("b", "d", "e", "f")) {
    r <- run_setting(k, 6L)
    expect_equal(r$co_status, "available")
    expect_null(r$audit$validity$counterexample)
  }
})

test_that("covariate_bounds: ancillary role and role checks", {
  m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
  r <- covariate_bounds(m, "S", levels = 2, samples = 5)
  expect_equal(r$role, "ancillary")
  expect_equal(r$co_status, "not_applicable")
  expect_null(r$co)
  expect_output(print(r), "not applicable")
  expect_error(covariate_bounds(m, "S"), "levels")
  expect_error(covariate_bounds(m, "S", role = "placed", levels = 2), "does not match")
})

test_that("the averaged bound evaluates, bootstraps and prints", {
  b <- iv_bounds()
  avg <- average_bounds(b, "S", levels = 2)
  cnt <- expand.grid(X = 0:1, Y = 0:1, Z = 0:1, S = 0:1)
  cnt$count <- 5
  ev <- evaluate(avg, counts = cnt)
  expect_equal(nrow(ev), 1L)
  expect_true(is.na(ev$lower_term))
  expect_true(ev$valid)
  expect_match(format(avg), "AVERAGE over S")
  cl <- condition_bounds(b, "S", level = 0L)
  expect_true(all(grepl("S", observables(cl))))
})
