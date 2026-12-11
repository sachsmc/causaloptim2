library(testthat)
library(causaloptim2)

test_that("budget fallback warns and returns both original bounds", {
  m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
  expect_warning(b <- solve(m, prune_budget = 0), "W302")
  plain <- solve(m, prune = FALSE)
  expect_identical(b$result$provenance$options$prune, FALSE)
  expect_identical(b$result$provenance$options$prune_skipped_reason, "budget_exceeded")
  expect_identical(b$result$lower, plain$result$lower)
  expect_identical(b$result$upper, plain$result$upper)
  for (invalid in list(-1, 1.5, Inf, NA_real_, 2^53)) {
    expect_error(solve(m, prune_budget = invalid), "prune_budget")
  }
})
