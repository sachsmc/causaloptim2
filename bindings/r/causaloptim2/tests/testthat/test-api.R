library(testthat)
library(causaloptim2)

# The R column of spec/api.md: one block per section of the contract.

m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
b <- solve(m)
rat <- function(s) {
  parts <- strsplit(s, "/", fixed = TRUE)[[1]]
  if (length(parts) == 1) as.numeric(parts[1]) else as.numeric(parts[1]) / as.numeric(parts[2])
}

test_that("model construction and graph editing", {
  expect_s3_class(m, "co_model")
  expect_equal(nrow(variables(m)), 3L)
  expect_true(all(c("name", "levels") %in% names(variables(m))))
  # edges() lists directed edges; a bidirected arc is a latent set
  expect_equal(nrow(edges(m)), 2L)
  expect_length(latent_sets(m), 1L)
  expect_equal(latent_sets(m)[[1]], c("X", "Y"))
  expect_length(monotone_edges(m), 0L)
  expect_equal(nrow(edges(add_edge(m, "Z", "Y"))), 3L)
  expect_equal(nrow(edges(remove_edge(add_edge(m, "Z", "Y"), "Z", "Y"))), 2L)
  expect_length(latent_sets(add_latent(m, c("Z", "Y"))), 2L)
  expect_length(latent_sets(remove_latent(m, c("X", "Y"))), 0L)
  m3 <- set_levels(m, c(X = 3))
  expect_equal(variables(m3)$levels[variables(m3)$name == "X"], 3L)
  expect_length(monotone_edges(set_monotone(m, "X -> Y")), 1L)
  expect_s3_class(to_igraph(m), "igraph")
  g <- to_igraph(m)
  expect_s3_class(from_igraph(g, query = "ATE(X -> Y)"), "co_model")
})

test_that("observation regimes, sides, metadata, checks", {
  for (mm in list(
    set_observation(m, regime = "joint"),
    set_observation(m, regime = "selection", condition = list(Z = 1)),
    set_observation(m, regime = "marginal", tables = list(
      list(variables = c("X", "Z")), list(variables = c("Y", "Z"))
    )),
    set_observation(m, regime = "joint", arms = list(list(do = list(X = 1), observe = "Y")))
  )) {
    expect_s3_class(mm, "co_model")
  }
  expect_s3_class(set_sides(m, "Z", c("X", "Y")), "co_model")
  expect_s3_class(set_sides(m, NULL), "co_model")
  expect_equal(set_metadata(m, title = "t", description = "d", citation = "c")$document$metadata$title, "t")
  chk <- check_model(m)
  expect_true(chk$ok)
  expect_true(is.data.frame(chk$diagnostics))
  s <- sides(m)
  expect_equal(s$left, "Z")
  expect_equal(s$right, c("X", "Y"))
  expect_true(is.data.frame(sides(m, alternatives = TRUE)$alternatives))
  expect_true(is.list(model_used(m)))
  expect_gt(model_size(m)$n_response_types, 0)
})

test_that("query, constraints and parsing", {
  expect_true(nzchar(set_query(m, "ATE(X -> Y)")$document$query))
  expect_length(constraints(add_constraint(m, "Y(X = 1) >= Y(X = 0)")), 1L)
  expect_length(constraints(set_constraints(m, c("Y(X = 1) >= Y(X = 0)", "p{X = 1} <= 1/2"))), 2L)
  expect_length(add_parameter(m, "theta", "0", "1", default = "1/2")$document$parameters, 1L)
  expect_true(is.list(parse_query("ATE(X -> Y)")$ast))
  expect_true(is.list(parse_constraint("Y(X = 1) >= Y(X = 0)")$ast))
  expect_type(canonical_query("ATE(X -> Y)"), "character")
  expect_type(expand_query(m), "character")
  expect_true(length(intervention_paths(m)) > 0)
  expect_true(nrow(check_query(m)) >= 1)
  expect_true(length(shorthands()) > 0)
})

test_that("solve, accessors, print and format", {
  expect_s3_class(b, "co_bounds")
  expect_s3_class(solve(m, backend = "cddlib"), "co_bounds")
  expect_s3_class(solve(m, prune = FALSE), "co_bounds")
  expect_s3_class(solve(m, timeout = 60), "co_bounds")
  expect_length(solve_many(list(m, m)), 2L)
  expect_equal(length(observables(b)), 8L)
  expect_true(all(grepl("\\[", observables(b, display = TRUE))))
  lt <- lower_terms(b)
  expect_true(is.data.frame(lt))
  expect_true(all(c("term", "constant", "coefficients") %in% names(lt)))
  expect_equal(nrow(upper_terms(b)), length(b$result$upper$terms))
  expect_true(length(observable_constraints(b)) > 0)
  expect_true(is.list(sharpness(b)))
  expect_true(is.list(provenance(b)))
  expect_true(same_bounds(b, solve(m)))
  expect_false(vis <- withVisible(print(b))$visible)
  expect_type(format(b), "character")
  expect_type(format(b, notation = "display"), "character")
  expect_false(withVisible(print(m))$visible)
  expect_type(format(m), "character")
})

test_that("evaluate on probabilities, counts and data", {
  p <- stats::setNames(rep(1 / 8, 8), observables(b))
  ev <- evaluate(b, probs = p)
  expect_equal(nrow(ev), 1L)
  expect_true(all(c("lower", "upper", "lower_term", "upper_term", "valid", "violations") %in% names(ev)))
  expect_true(ev$valid)
  expect_s3_class(evaluate(b, probs = p, exact = TRUE), "data.frame")
  cnt <- data.frame(
    X = rep(0:1, each = 4), Y = rep(rep(0:1, each = 2), 2), Z = rep(0:1, 4),
    count = c(10, 12, 14, 16, 11, 13, 15, 17)
  )
  expect_equal(nrow(evaluate(b, counts = cnt)), 1L)
  set.seed(1)
  d <- data.frame(X = rbinom(200, 1, 0.5), Y = rbinom(200, 1, 0.5), Z = rbinom(200, 1, 0.5))
  expect_equal(nrow(evaluate(b, data = d)), 1L)
  df <- as.data.frame(matrix(rep(1 / 8, 16), nrow = 2, dimnames = list(NULL, observables(b))))
  expect_equal(nrow(evaluate(b, probs = df)), 2L)
  expect_error(evaluate(b, probs = p, data = d), "exactly one")
  op <- observable_probs(b, counts = cnt)
  expect_equal(length(op), 8L)
  expect_false(check_observable_constraints(b, probs = p))
  f <- as_function(b)
  v <- f(p)
  expect_equal(length(v), 2L)
  expect_equal(unname(v[1]), ev$lower)
})

test_that("bootstrap", {
  set.seed(2)
  d <- data.frame(X = rbinom(80, 1, 0.5), Y = rbinom(80, 1, 0.5), Z = rbinom(80, 1, 0.5))
  bo <- bootstrap(b, data = d, n_boot = 20, seed = 1)
  expect_s3_class(bo, "co_bootstrap")
  expect_named(bo$ci, c("lower", "upper"))
  expect_true(bo$ci$lower[["lo"]] <= bo$ci$lower[["hi"]])
  expect_true(bo$ci$upper[["lo"]] <= bo$ci$upper[["hi"]])
  expect_equal(nrow(bo$replicates), 20L)
  expect_false(withVisible(print(bo))$visible)
  cnt <- data.frame(
    X = rep(0:1, each = 4), Y = rep(rep(0:1, each = 2), 2), Z = rep(0:1, 4),
    count = c(10, 12, 14, 16, 11, 13, 15, 17)
  )
  expect_s3_class(bootstrap(b, counts = cnt, n_boot = 10, seed = 1), "co_bootstrap")
  expect_s3_class(
    bootstrap(b, data = d, n_boot = 10, method = "basic", strata = "Z", seed = 1),
    "co_bootstrap"
  )
})

test_that("intermediate objects", {
  pr <- compile_model(m)
  expect_s3_class(pr, "co_problem")
  expect_s3_class(compile_model(m, merge_columns = FALSE), "co_problem")
  expect_false(withVisible(print(pr))$visible)
  rt <- response_types(pr)
  expect_true(is.data.frame(rt))
  expect_true(all(c("name", "label", "name_1x", "merged_column") %in% names(rt)))
  expect_equal(nrow(rt), nrow(p_matrix(pr)) * 2)
  expect_true(is.list(attr(rt, "functions")))
  P <- p_matrix(pr)
  expect_true(is.matrix(P))
  expect_equal(nrow(P), 8L)
  expect_true(all(P %in% c(0, 1)))
  expect_true(is.matrix(p_matrix(pr, type = "Pstar")))
  L <- p_matrix(pr, type = "Lambda")
  expect_true(is.matrix(L))
  expect_equal(nrow(L), 8L)
  expect_equal(sum(L != "0"), 8L)
  expect_true(inherits(p_matrix(pr, exact = TRUE)[1, 1], "bigq"))
  ob <- objective(pr)
  expect_true(all(c("constant", "alpha", "total", "terms") %in% names(ob)))
  expect_equal(length(ob$total), ncol(P))
  expect_true(is.list(objective(pr, full = TRUE)))
  l <- lp(pr)
  expect_true(all(c("A_eq", "b_eq", "A_ineq", "b_ineq", "objective", "sense",
                    "variable_names", "row_names") %in% names(l)))
  expect_equal(l$row_names[[1]], "normalisation")
  expect_true(is.list(lp(pr, side = "upper")))
  expect_true(length(dual_vertices(pr)) > 0)
  expect_true(length(dual_vertices(pr, side = "upper")) > 0)
  oc <- observable_constraints(pr)
  expect_true(all(c("constraints", "hrep") %in% names(oc)))
  expect_true(is.list(explain(pr)))
})

test_that("certificates", {
  ce <- certificates(b)
  expect_s3_class(ce, "co_certificates")
  expect_gt(nrow(ce$validity), 0)
  expect_gt(nrow(ce$sharpness), 0)
  expect_false(withVisible(print(ce))$visible)
  expect_s3_class(certificates(b, side = "lower"), "co_certificates")
  expect_s3_class(certificates(compile_model(m)), "co_certificates")
  # an exact distribution: the engine's LP is exact
  p <- unlist(sample_distribution_rational(m, n = 1, denominator = 1000L)[1, ])
  ca <- certify_at(m, p)
  expect_s3_class(ca, "co_certificates")
  expect_equal(nrow(ca$witnesses), 2L)
  expect_true(isTRUE(verify_certificate(ca)))
  expect_true(isTRUE(verify_certificate(ca, probs = p)))
  # a double p is a hair outside the model, and the diagnostic says so
  err <- tryCatch(certify_at(m, stats::setNames(rep(1 / 8, 8), observables(b))),
    error = function(e) e
  )
  expect_s3_class(err, "co_error")
  expect_match(conditionMessage(err), "exact")
})

test_that("certificates verify from a solved result", {
  bc <- solve(m, certificates = TRUE)
  expect_gt(length(bc$result$certificates$validity), 0)
  expect_true(isTRUE(verify_certificate(bc)))
})

test_that("export", {
  for (fmt in c("latex", "mathml", "markdown", "text", "json", "r", "python", "js", "stan", "julia")) {
    x <- export(b, fmt)
    expect_true(is.character(x) || is.list(x), info = fmt)
  }
  expect_type(export(b, "text", style = "1x"), "character")
  expect_type(latex(b), "character")
  expect_type(latex(b, prob = "Pr"), "character")
  f <- tempfile(fileext = ".tex")
  export(b, "latex", file = f)
  expect_true(file.exists(f))
  for (fmt in c("cdd_ine", "lrs", "mps", "lp", "json")) {
    x <- if (fmt %in% c("mps", "lp")) {
      export_lp(compile_model(m), fmt, at = unlist(sample_distribution_rational(m, 1)[1, ]))
    } else {
      export_lp(compile_model(m), fmt)
    }
    expect_true(is.character(x) || is.list(x), info = fmt)
  }
  f <- tempfile(fileext = ".ine")
  export_lp(compile_model(m), "cdd_ine", file = f)
  expect_true(file.exists(f))
})

test_that("simulation helpers", {
  s <- sample_distribution(m, n = 5)
  expect_equal(nrow(s), 5L)
  expect_equal(ncol(s), 8L)
  expect_equal(colnames(s), rownames(p_matrix(compile_model(m))))
  r <- sample_distribution_rational(m, n = 3)
  expect_equal(dim(r), c(3L, 8L))
  expect_type(r[[1]], "character")
  sim <- simulate_bounds(m, b = b, n_sim = 5)
  expect_true(all(c("truth", "lower", "upper", "width", "covered") %in% names(sim)))
  expect_equal(nrow(sim), 5L)
  expect_true(all(sim$truth >= sim$lower - 1e-9 & sim$truth <= sim$upper + 1e-9))
  expect_s3_class(random_model(4, seed = 1), "co_model")
})

test_that("IO and 1.x conversion", {
  expect_match(model_hash(m), "^sha256:")
  f <- tempfile(fileext = ".cobound")
  write_cobound(m, f)
  m2 <- read_cobound(f)
  expect_s3_class(m2, "co_model")
  expect_equal(model_hash(m2), model_hash(m))
  fb <- tempfile(fileext = ".json")
  write_bounds(b, fb)
  b2 <- read_bounds(fb)
  expect_s3_class(b2, "co_bounds")
  expect_equal(evaluate(b2, probs = stats::setNames(rep(1 / 8, 8), observables(b)))$lower,
    evaluate(b, probs = stats::setNames(rep(1 / 8, 8), observables(b)))$lower)
  expect_type(to_json(m), "character")
  expect_s3_class(from_json(to_json(m)), "co_model")
  expect_s3_class(from_json(to_json(b)), "co_bounds")
  # errors carry the engine's diagnostics
  e <- tryCatch(model("nonsense("), error = function(e) e)
  expect_s3_class(e, "co_error")
  expect_true(is.data.frame(e$diagnostics))
  expect_true(nzchar(e$diagnostics$code[1]))
  expect_false(withVisible(print(e))$visible)
})

test_that("unsupported backends and encodings are co_error diagnostics", {
  e <- tryCatch(solve(m, backend = "native"), error = function(e) e)
  expect_s3_class(e, "co_error")
  expect_equal(e$diagnostics$code[1], "B301")
  e <- tryCatch(compile_model(m, hyperarc = TRUE), error = function(e) e)
  expect_s3_class(e, "co_error")
  expect_equal(e$diagnostics$code[1], "B301")
})

test_that("the solver selects both exact backends and enforces a finite timeout", {
  expect_equal(base::solve(a = diag(2)), diag(2))
  expect_true(same_bounds(b, base::solve(a = m)))
  expect_true(same_bounds(solve(m, backend = "cddlib"), solve(m, backend = "lrslib")))
  expect_true(same_bounds(b, solve(m, timeout = 20)))
  e <- tryCatch(solve(m, timeout = 1e-6), error = identity)
  expect_s3_class(e, "co_error")
  expect_equal(e$diagnostics$code[1L], "X103")
})

test_that("exact certificate verification rejects sub-tolerance tampering", {
  skip_if_not_installed("gmp")
  set.seed(1)
  p <- unlist(sample_distribution_rational(m)[1L, ])
  w <- certify_at(b, p, side = "lower")
  expect_true(verify_certificate(w))
  q <- w$witnesses$q[[1L]]
  raw <- stats::setNames(as.character(q), names(q)[seq_len(length(q))])
  raw[1L] <- as.character(q[1L] + gmp::as.bigq("1/1000000000000"))
  w$witnesses$q[[1L]] <- raw
  expect_equal(verify_certificate(w)$code, "C401")
})

test_that("point solvers and LP export accept display-form observables", {
  p <- stats::setNames(rep("1/4", length(observables(b))), observables(b))
  d <- stats::setNames(unname(p), unname(observables(b, display = TRUE)))
  expect_equal(solve_at(m, d), solve_at(m, p))
  expect_equal(export_lp(compile_model(m), "mps", at = d),
    export_lp(compile_model(m), "mps", at = p))
  skip_if_not_installed("gmp")
  expect_true(verify_certificate(certify_at(m, d), d))
})
