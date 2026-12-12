library(testthat)
library(causaloptim2)

test_that("shared evaluator rejects off-simplex joint cells exactly", {
  m <- model("X -> Y; X <-> Y", query = "ATE(X -> Y)")
  b <- solve(m)
  p <- setNames(rep("0", length(observables(b))), observables(b))
  for (mass in c("2", "1/2", "1")) {
    p["p_X_0_Y_0"] <- mass
    result <- evaluate(b, probs = p, exact = TRUE)
    expect_identical(result$valid, mass == "1")
    expect_length(result$violations[[1]], 0L)
    expect_identical(length(attr(result, "probability_violations")[[1]]) == 0L, mass == "1")
    expect_false(check_observable_constraints(b, probs = p))
    if (mass != "1") expect_error(solve_at(m, p, exact = TRUE), class = "co_error")
    if (mass == "1") {
      lp <- solve_at(m, p, exact = TRUE)
      expect_equal(as.character(result$lower), as.character(lp$lower))
      expect_equal(as.character(result$upper), as.character(lp$upper))
    }
  }
  p["p_X_0_Y_0"] <- "9999999999999999/10000000000000000"
  expect_false(evaluate(b, probs = p, exact = TRUE)$valid)
  p_double <- setNames(rep(0, length(p)), names(p))
  p_double["p_X_0_Y_0"] <- 1 - 1e-15
  expect_warning(expect_true(evaluate(b, probs = p_double)$valid), "W402")
  expect_warning(solve_at(m, p_double), "W402")
  expect_false(evaluate(b, probs = p_double, prob_tol = 0)$valid)
  expect_error(solve_at(m, p_double, prob_tol = 0), class = "co_error")
})

test_that("conditional strata are checked independently", {
  b <- solve(model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)"))
  p <- setNames(rep("1/4", length(observables(b))), observables(b))
  expect_true(evaluate(b, probs = p, exact = TRUE)$valid)
})

test_that("floating probabilities are snapped consistently at both entry points", {
  m <- model("X -> Y; X <-> Y", query = "ATE(X -> Y)")
  b <- solve(m)
  p <- setNames(c(1/3, 1/3, 1/3, 0), observables(b))
  expect_warning(ev <- evaluate(b, probs = p, exact = TRUE), "W402.*max change")
  expect_warning(lp <- solve_at(m, p, exact = TRUE), "W402.*max change")
  expect_true(ev$valid)
  expect_identical(as.character(ev$lower), as.character(lp$lower))
  expect_identical(as.character(ev$upper), as.character(lp$upper))
  exact <- setNames(c("1.000000000001", "0", "0", "0"), observables(b))
  expect_false(evaluate(b, probs = exact)$valid)
  expect_error(solve_at(m, exact), class = "co_error")
  off <- setNames(c(1.001, 0, 0, 0), observables(b))
  expect_false(evaluate(b, probs = off)$valid)
  expect_error(solve_at(m, off), class = "co_error")
  clamp <- setNames(c(-1e-10, 0.5, 0.5, 0), observables(b))
  expect_warning(expect_true(evaluate(b, probs = clamp)$valid), "W402")
  expect_warning(solve_at(m, clamp), "W402")
  noop <- setNames(c(0.25, 0.25, 0.15, 0.35), observables(b))
  expect_no_warning(evaluate(b, probs = noop))
  expect_no_warning(solve_at(m, noop))
})
