library(testthat)
library(causaloptim2)

compare_draws <- function(m) {
  b <- solve(m)
  d <- sample_distribution(m, 50)
  suppressWarnings({
    ev <- evaluate(b, probs = d, exact = TRUE)
    expect_true(all(ev$valid))
    for (i in seq_len(50)) {
      p <- unlist(d[i, ], use.names = TRUE)
      lp <- solve_at(m, p, exact = TRUE)
      expect_identical(as.character(ev$lower[i]), as.character(lp$lower))
      expect_identical(as.character(ev$upper[i]), as.character(lp$upper))
    }
  })
}

test_that('fifty draws agree with the LP for each observation regime', {
  set.seed(42)
  for (spec in c('X -> Y; X <-> Y', 'Z -> X -> Y; X <-> Y'))
    compare_draws(model(spec, query = 'ATE(X -> Y)'))
  m <- model('X -> Y; X <-> Y', query = 'ATE(X -> Y)')
  compare_draws(set_observation(m, regime = 'marginal',
                                tables = list(list(variables = 'X'), list(variables = 'Y'))))
  compare_draws(set_observation(m, regime = 'joint',
                                arms = list(list(do = list(X = 1), observe = 'Y'))))
})

test_that('incomplete strata rescale only above one', {
  m <- model('X -> Y; X <-> Y', query = 'ATE(X -> Y)')
  b <- solve(m)
  b$result$extensions[['x-normalized-observable-groups']] <- NULL
  b$json <- as.character(jsonlite::toJSON(b$result, auto_unbox = TRUE, null = 'null', digits = NA))
  p <- setNames(c(.5000000001, .5, 0, 0), observables(b))
  expect_warning(ev <- evaluate(b, probs = p, exact = TRUE), 'W402')
  expect_true(ev$valid)
  expect_equal(sum(attr(ev, 'p')[[1]]), gmp::as.bigq(1))
  p <- setNames(c(.25, .25, 0, 0), observables(b))
  expect_no_warning(ev <- evaluate(b, probs = p, exact = TRUE))
  expect_equal(sum(attr(ev, 'p')[[1]]), gmp::as.bigq('1/2'))
})
