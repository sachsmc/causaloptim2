library(testthat)
library(causaloptim2)

# Regression: `.co_rat()` used to call as.numeric() on every character
# rational ("1/4") element, warning "NAs introduced by coercion" on every
# call over a sample_distribution_rational() row (a one-row data.frame of
# rational strings), flooding the rendered book chapters.

rat_m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
rat_b <- solve(rat_m, certificates = TRUE)
rat_p <- sample_distribution_rational(rat_m, n = 3, denominator = 20)

test_that("evaluate on a rational-string row does not warn", {
  expect_no_warning(ev <- evaluate(rat_b, probs = rat_p[1, ]))
  expect_no_warning(ev2 <- evaluate(rat_b, probs = rat_p))
  expect_equal(ev2$lower[1], ev$lower[1])
})

test_that("certify_at on a rational-string row does not warn", {
  expect_no_warning(cert <- certify_at(rat_b, rat_p[1, ]))
  expect_no_warning(verify_certificate(cert, probs = rat_p[1, ]))
})

test_that("export_lp with at = a rational-string row does not warn", {
  prob <- compile_model(rat_m)
  expect_no_warning(txt <- export_lp(prob, "mps", at = rat_p[1, ]))
  expect_true(nzchar(txt))
})
