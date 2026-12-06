test_that("parameter evaluation enforces the joint domain and preserves grid errors", {
  model <- '{"schema_version":"1.0.0",
    "variables":[{"name":"Z","levels":2},{"name":"X","levels":2},{"name":"Y","levels":2}],
    "edges":[{"from":"Z","to":"X"},{"from":"X","to":"Y"}],
    "latent_sets":[{"members":["X","Y"]}],"query":"ATE(X -> Y)",
    "constraints":["p{X(Z = 0) = 1} == delta"],
    "parameters":[{"name":"delta","lower":"0","upper":"1"},
                  {"name":"unused","lower":"1/4","upper":"1/2"}]}'
  b <- solve_cobound(model)
  expect_equal(b$schema_version, "1.2.0")
  p <- setNames(rep("1/4", length(b$observables)), names(b$observables))
  theta <- c(delta = "1/2", unused = "1/4")
  ev <- evaluate_bounds(b, p, theta)
  expect_true(ev$valid)
  expect_error(evaluate_bounds(b, p), "parameter")
  expect_error(evaluate_bounds(b, p, c(delta = "1/2")), "parameter")
  expect_error(evaluate_bounds(b, p, c(theta, extra = 0)), "parameter")
  expect_error(evaluate_bounds(b, p[-1], theta), "observable")
  expect_error(evaluate_bounds(b, p, c(delta = "0", unused = "1/4")), "infeasible")
  expect_error(evaluate_bounds(b, p, c(delta = "1/2", unused = "1")), "infeasible")
  grid <- evaluate_parameter_grid(b, p, list(theta, c(delta = "0", unused = "1/4"),
    c(delta = "1/2", unused = "1/2"), c(delta = "bad", unused = "1/4")))
  expect_length(grid, 4)
  expect_equal(grid[[1]]$result$lower, ev$lower)
  expect_equal(grid[[1]]$result$upper, ev$upper)
  expect_identical(grid[[1]]$result$lower, "-1/2")
  expect_identical(grid[[1]]$result$upper, "1/2")
  expect_equal(grid[[1]]$result$lower_term, 1)
  expect_equal(grid[[1]]$result$upper_term, 4)
  expect_equal(unlist(grid[[1]]$result$lower_active), c(1, 5, 6, 7))
  expect_equal(unlist(grid[[1]]$result$upper_active), c(4, 5, 6, 7))
  expect_null(grid[[1]]$error)
  expect_null(grid[[2]]$result)
  expect_match(grid[[2]]$error, "infeasible")
  expect_null(grid[[3]]$error)
  expect_identical(grid[[3]]$result, grid[[1]]$result)
  expect_true(is.character(grid[[4]]$error))
  expect_length(evaluate_parameter_grid(b, p, list()), 0)
  expect_error(evaluate_bounds(b, p, c(delta = "1/2", delta = "1/2", unused = "1/4")), "duplicate")
  expect_error(evaluate_bounds(b, p, list(delta = NA_integer_, unused = "1/4")), "NA")
})
