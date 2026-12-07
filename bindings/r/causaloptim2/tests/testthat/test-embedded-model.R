library(testthat)
library(causaloptim2)

test_that("the R result reader checks embedded model hashes and accepts older results", {
  file <- system.file("extdata", "iv_ate.cobound", package = "causaloptim2")
  model <- paste(readLines(file, warn = FALSE), collapse = "\n")
  result <- attr(solve_cobound(file), "json")
  probabilities <- as.list(setNames(rep("1/4", 8), c(
    "p_X_0_Y_0__Z_0", "p_X_0_Y_0__Z_1", "p_X_1_Y_0__Z_0", "p_X_1_Y_0__Z_1",
    "p_X_0_Y_1__Z_0", "p_X_0_Y_1__Z_1", "p_X_1_Y_1__Z_0", "p_X_1_Y_1__Z_1"
  )))
  read_result <- function(text) causaloptim2:::evaluate_bounds_rs(text, probabilities)
  expect_no_error(read_result(result))
  result <- sub('"schema_version": "1.0.0"', '"schema_version": "1.4.0"', result, fixed = TRUE)
  embedded <- sub("{", paste0('{"model":', model, ','), result, fixed = TRUE)
  expect_no_error(read_result(embedded))
  modified_model <- sub('"levels": 2', '"levels": 3', model, fixed = TRUE)
  expect_false(identical(model, modified_model))
  tampered <- sub("{", paste0('{"model":', modified_model, ','), result, fixed = TRUE)
  expect_error(read_result(tampered), "model hash")
})
