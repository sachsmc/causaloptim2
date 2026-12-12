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

test_that("large R budgets are serialized exactly and recorded in provenance", {
  m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
  for (value in c(1e15, 2^53 - 1)) {
    b <- solve(m, prune_budget = value)
    expect_equal(b$result$provenance$options$prune_budget, value)
    expect_true(b$result$provenance$options$prune)
    # The co_bounds JSON and the parsed result both retain the exact integer.
    expect_match(b$json, paste0('"prune_budget":', sprintf("%.0f", value)), fixed = TRUE)
    expect_equal(jsonlite::fromJSON(b$json, simplifyVector = FALSE)$provenance$options$prune_budget, value)
    for (pretty in c(FALSE, TRUE)) {
      exported <- to_json(b, pretty = pretty)
      expect_equal(jsonlite::fromJSON(exported, simplifyVector = FALSE)$provenance$options$prune_budget, value)
      expect_equal(from_json(exported)$result$provenance$options$prune_budget, value)
    }
  }
  isolated <- solve(m, prune_budget = 2^53 - 1, timeout = 60)
  expect_equal(isolated$result$provenance$options$prune_budget, 2^53 - 1)
})

test_that("the native R dispatch rejects every present non-u64 budget", {
  m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
  co_api <- get("co_api", envir = asNamespace("causaloptim2"))
  for (op in c("solve", "matrices", "certificates")) {
    for (literal in c("null", "-1", "1.5", "1e15", "true", '"3"', "18446744073709551616")) {
      request <- paste0('{"op":"', op, '","model":', jsonlite::toJSON(m$json, auto_unbox = TRUE),
                        ',"options":{"prune_budget":', literal, '}}')
      out <- jsonlite::fromJSON(co_api(request), simplifyVector = FALSE)
      expect_false(out$ok, info = paste(op, literal))
      expect_match(out$diagnostics[[1]]$message, "prune_budget", info = paste(op, literal))
    }
  }
})
