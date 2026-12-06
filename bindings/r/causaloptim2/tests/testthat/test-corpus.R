library(testthat)
library(causaloptim2)

# Exact rational comparison via strings ("p/q" canonical form).
# Test data: corpus/cases/*.expected.json sample_points[0] (1.x-derived).
rat_to_num <- function(s) {
  parts <- strsplit(s, "/", fixed = TRUE)[[1]]
  as.numeric(parts[1]) / as.numeric(parts[2])
}

test_that("solve_cobound on iv_ate returns 8+8 Balke-Pearl terms and print works", {
  f <- system.file("extdata", "iv_ate.cobound", package = "causaloptim2")
  expect_true(nzchar(f))
  b <- solve_cobound(f)
  expect_true(inherits(b, "co_bounds"))
  expect_equal(b$query, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}")
  expect_equal(length(b$lower$terms), 8)
  expect_equal(length(b$upper$terms), 8)
  # print method runs and invisibly returns the object
  out <- capture.output(vis <- withVisible(print(b)))
  expect_true(vis$visible == FALSE)
  expect_true(any(grepl("lower = MAX", out)))
  expect_true(any(grepl("upper = MIN", out)))
  # evaluate at the corpus sample point reproduces the exact rationals
  # (character rationals are parsed exactly; doubles would be inexact)
  probs <- c(
    p_X_0_Y_0__Z_0 = "171/991", p_X_0_Y_0__Z_1 = "134/991",
    p_X_1_Y_0__Z_0 = "311/991", p_X_1_Y_0__Z_1 = "103/991",
    p_X_0_Y_1__Z_0 = "302/991", p_X_0_Y_1__Z_1 = "357/991",
    p_X_1_Y_1__Z_0 = "207/991", p_X_1_Y_1__Z_1 = "397/991"
  )
  ev <- evaluate_bounds(b, probs)
  expect_equal(ev$lower, "-423/991")
  expect_equal(ev$upper, "304/991")
  expect_true(isTRUE(ev$valid))
  expect_equal(length(ev$violations), 0)
})

test_that("solve_cobound on confounded_x3_1v0 gives Manski bounds (1 term/side)", {
  f <- system.file("extdata", "confounded_x3_1v0.cobound", package = "causaloptim2")
  b <- solve_cobound(f)
  expect_true(inherits(b, "co_bounds"))
  expect_equal(length(b$lower$terms), 1)
  expect_equal(length(b$upper$terms), 1)
  probs <- c(
    p_X_0_Y_0 = "40/329", p_X_1_Y_0 = "61/329", p_X_2_Y_0 = "137/987",
    p_X_0_Y_1 = "41/329", p_X_1_Y_1 = "304/987", p_X_2_Y_1 = "40/329"
  )
  ev <- evaluate_bounds(b, probs)
  expect_equal(ev$lower, "-563/987")
  expect_equal(ev$upper, "227/329")
  expect_true(isTRUE(ev$valid))
})

test_that("solve_cobound on iv_monotone gives 1+1 monotone-IV terms", {
  f <- system.file("extdata", "iv_monotone.cobound", package = "causaloptim2")
  b <- solve_cobound(f)
  expect_true(inherits(b, "co_bounds"))
  expect_equal(length(b$lower$terms), 1)
  expect_equal(length(b$upper$terms), 1)
  probs <- c(
    p_X_0_Y_0__Z_0 = "294/995", p_X_0_Y_0__Z_1 = "201/995",
    p_X_1_Y_0__Z_0 = "131/995", p_X_1_Y_0__Z_1 = "284/995",
    p_X_0_Y_1__Z_0 = "214/995", p_X_0_Y_1__Z_1 = "27/995",
    p_X_1_Y_1__Z_0 = "356/995", p_X_1_Y_1__Z_1 = "483/995"
  )
  ev <- evaluate_bounds(b, probs)
  expect_equal(ev$lower, "-218/995")
  expect_equal(ev$upper, "497/995")
  expect_true(isTRUE(ev$valid))
})

test_that("solve_cobound accepts a JSON string as well as a path", {
  f <- system.file("extdata", "iv_ate.cobound", package = "causaloptim2")
  txt <- paste(readLines(f, warn = FALSE), collapse = "\n")
  b <- solve_cobound(txt)
  expect_true(inherits(b, "co_bounds"))
  expect_equal(length(b$lower$terms), 8)
})

test_that("invalid input fails with a readable message, not a Debug dump", {
  expect_error(solve_cobound("{\"x\":1}"), "invalid .cobound model")
})
