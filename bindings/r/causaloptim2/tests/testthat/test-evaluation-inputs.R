library(testthat)
library(causaloptim2)

input_b <- solve(model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)"))
input_cells <- expand.grid(X = 0:1, Y = 0:1, Z = 0:1)
input_cells$count <- c(3, 5, 7, 9, 20, 30, 40, 50)

test_that("count forms and row data share exact engine aggregation", {
  ref <- observable_probs(input_b, counts = input_cells, exact = TRUE)
  for (weight in c("n", "Freq", "prob")) {
    tab <- input_cells
    names(tab)[4] <- weight
    expect_equal(observable_probs(input_b, counts = tab, exact = TRUE), ref)
  }
  tab <- xtabs(count ~ X + Y + Z, input_cells)
  expect_equal(observable_probs(input_b, counts = tab, exact = TRUE), ref)
  rows <- input_cells[rep(seq_len(nrow(input_cells)), input_cells$count), 1:3]
  expect_equal(observable_probs(input_b, data = rows, exact = TRUE), ref)
  vec <- vapply(input_b$result$observables, function(o) {
    a <- c(o$event, o$given)
    i <- Reduce(`&`, lapply(names(a), function(nm) input_cells[[nm]] == a[[nm]]))
    input_cells$count[i]
  }, numeric(1))
  expect_equal(observable_probs(input_b, counts = vec, exact = TRUE), ref)
  names(vec) <- unname(observables(input_b, display = TRUE))
  expect_equal(observable_probs(input_b, counts = vec, exact = TRUE), ref)
  expect_equal(evaluate(input_b, probs = transform(input_cells, prob = count, count = NULL))$lower,
               evaluate(input_b, counts = input_cells)$lower)
})

test_that("factor levels follow graph labels and numeric table labels", {
  m <- set_levels(model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)"),
                  c(X = 2L), labels = list(X = c("low", "high")))
  b <- solve(m)
  fac <- input_cells
  fac$X <- factor(ifelse(fac$X == 0, "low", "high"), levels = c("high", "low"))
  expect_equal(observable_probs(b, counts = fac), observable_probs(b, counts = input_cells))
  rows <- fac[rep(seq_len(nrow(fac)), fac$count), 1:3]
  numeric_rows <- input_cells[rep(seq_len(nrow(input_cells)), input_cells$count), 1:3]
  expect_equal(observable_probs(b, data = rows), observable_probs(b, data = numeric_rows))
  fac$X <- factor(as.character(fac$X), levels = c("high", "low", "unknown"))
  fac$X[1] <- "unknown"
  expect_error(observable_probs(b, counts = fac), "unknown level")
})

test_that("bootstrap replicates use conditional counts", {
  set.seed(19)
  expected <- lapply(seq_len(4), function(i) {
    tab <- input_cells
    tab$count <- as.vector(rmultinom(1, sum(tab$count), tab$count))
    evaluate(input_b, counts = tab)
  })
  boot <- bootstrap(input_b, counts = input_cells, n_boot = 4, seed = 19)
  expect_equal(boot$replicates$lower, vapply(expected, function(x) x$lower, numeric(1)))
  expect_equal(boot$replicates$upper, vapply(expected, function(x) x$upper, numeric(1)))
  rows <- input_cells[rep(seq_len(nrow(input_cells)), input_cells$count), 1:3]
  expect_equal(nrow(bootstrap(input_b, data = rows, strata = "Z", n_boot = 4, seed = 3)$replicates), 4L)
  expect_error(bootstrap(input_b, data = rows, counts = input_cells, n_boot = 2), "exactly one")
})
