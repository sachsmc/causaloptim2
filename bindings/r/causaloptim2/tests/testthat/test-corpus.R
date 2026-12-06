library(testthat)
library(causaloptim2)

rat <- function(s) {
  parts <- strsplit(s, "/", fixed = TRUE)[[1]]
  as.numeric(parts[1]) / as.numeric(parts[2])
}

test_that("read_cobound + solve on iv_ate: 8+8 Balke-Pearl terms, print and format", {
  f <- system.file("extdata", "iv_ate.cobound", package = "causaloptim2")
  expect_true(nzchar(f))
  m <- read_cobound(f)
  expect_s3_class(m, "co_model")
  b <- solve(m)
  expect_s3_class(b, "co_bounds")
  expect_equal(b$result$query, "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}")
  expect_equal(length(b$result$lower$terms), 8)
  expect_equal(length(b$result$upper$terms), 8)
  out <- capture.output(vis <- withVisible(print(b)))
  expect_false(vis$visible)
  expect_true(any(grepl("MAX", format(b, notation = "symbol"))))
  probs <- c(
    p_X_0_Y_0__Z_0 = "171/991", p_X_0_Y_0__Z_1 = "134/991",
    p_X_1_Y_0__Z_0 = "311/991", p_X_1_Y_0__Z_1 = "103/991",
    p_X_0_Y_1__Z_0 = "302/991", p_X_0_Y_1__Z_1 = "357/991",
    p_X_1_Y_1__Z_0 = "207/991", p_X_1_Y_1__Z_1 = "397/991"
  )
  ev <- evaluate(b, probs = probs)
  expect_equal(nrow(ev), 1L)
  expect_equal(ev$lower, rat("-423/991"))
  expect_equal(ev$upper, rat("304/991"))
  expect_true(ev$valid)
  expect_equal(length(ev$violations[[1]]), 0L)
  # the reported active term must itself attain the bound at p
  co <- lower_terms(b)$coefficients[[ev$lower_term]]
  pnum <- vapply(probs, rat, numeric(1))
  expect_equal(sum(co * pnum[names(co)]), ev$lower)
})

test_that("confounded_x3_1v0 gives Manski bounds (1 term per side)", {
  f <- system.file("extdata", "confounded_x3_1v0.cobound", package = "causaloptim2")
  b <- solve(read_cobound(f))
  expect_equal(length(b$result$lower$terms), 1)
  expect_equal(length(b$result$upper$terms), 1)
  probs <- c(
    p_X_0_Y_0 = "40/329", p_X_1_Y_0 = "61/329", p_X_2_Y_0 = "137/987",
    p_X_0_Y_1 = "41/329", p_X_1_Y_1 = "304/987", p_X_2_Y_1 = "40/329"
  )
  ev <- evaluate(b, probs = probs)
  expect_equal(ev$lower, rat("-563/987"))
  expect_equal(ev$upper, rat("227/329"))
  expect_true(ev$valid)
})

test_that("iv_monotone gives 1+1 monotone-IV terms", {
  f <- system.file("extdata", "iv_monotone.cobound", package = "causaloptim2")
  b <- solve(read_cobound(f))
  expect_equal(length(b$result$lower$terms), 1)
  expect_equal(length(b$result$upper$terms), 1)
  probs <- c(
    p_X_0_Y_0__Z_0 = "294/995", p_X_0_Y_0__Z_1 = "201/995",
    p_X_1_Y_0__Z_0 = "131/995", p_X_1_Y_0__Z_1 = "284/995",
    p_X_0_Y_1__Z_0 = "214/995", p_X_0_Y_1__Z_1 = "27/995",
    p_X_1_Y_1__Z_0 = "356/995", p_X_1_Y_1__Z_1 = "483/995"
  )
  ev <- evaluate(b, probs = probs)
  expect_equal(ev$lower, rat("-218/995"))
  expect_equal(ev$upper, rat("497/995"))
  expect_true(ev$valid)
})

test_that("models can be given as JSON text as well as a path", {
  f <- system.file("extdata", "iv_ate.cobound", package = "causaloptim2")
  txt <- paste(readLines(f, warn = FALSE), collapse = "\n")
  b <- solve(from_json(txt))
  expect_equal(length(b$result$lower$terms), 8)
})

test_that("invalid input fails with a readable message and a co_error", {
  expect_error(read_cobound(tempfile()), "no such file")
  err <- tryCatch(from_json("{\"x\": 1}"), error = function(e) e)
  expect_s3_class(err, "co_error")
  expect_true(is.data.frame(err$diagnostics))
  expect_true(nrow(err$diagnostics) >= 1L)
})
