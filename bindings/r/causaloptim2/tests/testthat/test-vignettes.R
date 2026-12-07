# The fixture comes from the live causaloptim 1.1.0 oracle; see make-vignettes-1x.R.
skip_if_not_installed("igraph")
fixture <- readRDS(test_path("fixtures", "vignettes-1x.rds"))
cases <- stats::setNames(fixture, vapply(fixture, `[[`, character(1), "id"))
migrate <- function(case) from_causaloptim(case$graph, case$effectt, case$constraints)
endpoints <- function(e) unname(c(e$lower, e$upper))
within_1e12 <- function(x, y) expect_lte(max(abs(x - y)), 1e-12)
num_p <- function(p) {
  ans <- vapply(strsplit(p, "/", fixed = TRUE), function(parts) {
    as.numeric(parts[1]) / if (length(parts) == 1L) 1 else as.numeric(parts[2])
  }, numeric(1))
  stats::setNames(ans, names(p))
}

for (case in fixture) {
  test_that(paste0("1.x vignette example reproduced: ", case$id), {
    m <- migrate(case)
    expect_s3_class(m, "co_model")
    b <- solve(m)
    for (point in case$points) {
      ev <- evaluate(b, probs = point$p)
      within_1e12(endpoints(ev), point$values)
      expect_true(ev$valid)
    }
  })
}

test_that("example-code compares both IV encodings on the same vignette draws", {
  paired <- attr(fixture, "paired_iv")
  bounds <- lapply(cases[names(paired[[1L]])], function(case) solve(migrate(case)))
  for (draw in paired) {
    interval <- Map(function(b, point) {
      ev <- evaluate(b, probs = point$p)
      within_1e12(endpoints(ev), point$values)
      endpoints(ev)
    }, bounds, draw)
    within_1e12(interval[[1L]], interval[[3L]])
  }
})

test_that("hyperarc-example matches both 1.x encodings", {
  case <- cases[["hyperarc-local"]]
  m <- migrate(case)
  ref <- attr(fixture, "hyperarc")
  expect_equal(ncol(p_matrix(compile_model(m, merge_columns = FALSE))), ref$local)
  expect_equal(ref$local - ref$compact, 4L)
  h <- compile_model(m, hyperarc = TRUE)
  expect_equal(h$compile$sizes$n_hyperarcs, ref$compact)
  expect_lte(h$compile$sizes$n_hyperarc_fibers, ref$local)
  expect_equal(explain(h)$hyperarc$n_hyperarcs, ref$compact)
  local <- solve(m, prune = FALSE)
  b <- solve(m, hyperarc = TRUE, prune = TRUE)
  expect_false(provenance(local)$options$prune)
  expect_true(provenance(b)$options$prune)
  expect_true(provenance(b)$options$hyperarc)
  for (i in seq_along(case$points)) {
    within_1e12(endpoints(evaluate(local, probs = case$points[[i]]$p)), ref$values[[i]])
    within_1e12(endpoints(evaluate(b, probs = case$points[[i]]$p)), ref$values[[i]])
  }
})

test_that("certification vignette cross-checks primal LP, witnesses and incompatibility", {
  skip_if_not_installed("gmp")
  for (id in c("confounded", "iv", "mediator")) {
    case <- cases[[paste0("certification-", id)]]
    m <- migrate(case)
    b <- solve(m, certificates = TRUE)
    expect_true(verify_certificate(b))
    cert <- certificates(b, side = "upper")
    expect_equal(nrow(cert$validity), if (id == "iv") 8L else nrow(upper_terms(b)))
    expect_true(verify_certificate(cert))
    point <- case$points[[1L]]
    wit <- certify_at(b, point$p)
    expect_true(verify_certificate(wit, point$p))
    expect_equal(wit$witnesses$term,
      unlist(evaluate(b, probs = point$p)[c("lower_term", "upper_term")], use.names = FALSE))
    within_1e12(endpoints(solve_at(m, point$p)), point$values)
  }
  b <- solve(migrate(cases[["certification-iv"]]))
  invalid <- c(p00_0 = "1", p00_1 = "0", p10_0 = "0", p10_1 = "0",
               p01_0 = "0", p01_1 = "1", p11_0 = "0", p11_1 = "0")
  expect_true(isTRUE(suppressMessages(check_observable_constraints(b, probs = invalid))))
  expect_error(certify_at(b, invalid), class = "co_error")
  expect_error(solve_at(b$model, invalid), class = "co_error")
})

test_that("the Shiny vignette's returned bounds can be used, simulated and exported", {
  case <- cases[["shinyapp-iv-monotone"]]
  m <- migrate(case)
  b <- solve(m)
  point <- case$points[[1L]]
  within_1e12(unname(as_function(b)(point$p)), point$values)
  set.seed(5)
  sim <- simulate_bounds(m, b, 100)
  expect_equal(nrow(sim), 100L)
  expect_true(all(sim$covered))
  expect_match(latex(b), "\\text{Lower bound}", fixed = TRUE)
})

test_that("live 1.x objects retain constraints, custom cells and variable order", {
  skip_if_not_installed("causaloptim", minimum_version = "1.1.0")
  case <- cases[["example-code-measurement-error"]]
  old <- causaloptim::analyze_graph(case$graph, case$constraints, case$effectt)
  f <- causaloptim::interpret_bounds(causaloptim::optimize_effect_2(old)$bounds, old$parameters)
  for (m in list(from_causaloptim(old), from_causaloptim(old$causal_model, case$effectt))) {
    expect_setequal(variables(m)$name, c("X", "Y", "Y2"))
    b <- solve(m)
    for (point in case$points) {
      within_1e12(endpoints(evaluate(b, probs = point$p)),
        unlist(do.call(f, as.list(num_p(point$p)))))
    }
  }
  case <- cases[["certification-iv"]]
  cm <- causaloptim::create_causalmodel(case$graph,
    prob.form = list(out = c("Y", "X"), cond = "Z"),
    p.vals = expand.grid(X = 0:1, Y = 0:1, Z = 0L))
  b <- solve(from_causaloptim(cm, case$effectt))
  expect_setequal(names(parameter_names_1x(b)), unname(as.character(cm$data$parameters)))
  expect_true(all(grepl("__Z_0$", observables(b))))
})

test_that("from_causaloptim reports renames and rewrites", {
  g <- igraph::graph_from_literal(Z -+ X, X -+ Y, Ur -+ X, Ur -+ Y)
  m <- from_causaloptim(g, effectt = "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}")
  rw <- attr(m, "rewrites")
  expect_named(rw, c("query_1x", "query_2x", "changed"))
  expect_false(rw$changed)
  expect_length(attr(m, "renames"), 0L)
  b <- solve(m)
  expect_equal(unname(parameter_names_1x(b)[c("p00_0", "p11_1")]),
    c("p_X_0_Y_0__Z_0", "p_X_1_Y_1__Z_1"))
})

test_that("1.x renames keep edges, queries and monotonicity on the same variable", {
  g <- igraph::graph_from_literal(Z -+ X -+ Y, Ur -+ X:Y)
  igraph::V(g)$name <- c("Z", "X_1", "Y", "Ur")
  igraph::E(g)$edge.monotone <- c(1L, 0L, 0L, 0L)
  m <- from_causaloptim(g, "p{Y(X_1 = 1) = 1}")
  expect_equal(attr(m, "renames"), c(X_1 = "X1"))
  expect_setequal(variables(m)$name, c("Z", "X1", "Y"))
  expect_equal(monotone_edges(m), "Z -> X1")
  expect_s3_class(solve(m), "co_bounds")
})

test_that("from_causaloptim converts a 1.x completion into explicit nesting", {
  g <- igraph::graph_from_literal(X -+ M, M -+ Y, X -+ Y)
  m <- from_causaloptim(g, effectt = "p{Y(M(X = 1)) = 1}")
  expect_true(attr(m, "rewrites")$changed)
  expect_equal(attr(m, "rewrites")$query_2x, "p{Y(M(X = 1), X = 1) = 1}")
})

test_that("from_causaloptim rejects a D4 query (left-side-dependent completion)", {
  g <- igraph::graph_from_literal(Z -+ X, X -+ M, M -+ Y, X -+ Y)
  igraph::V(g)$latent <- c(0, 0, 0, 0)
  igraph::V(g)$leftside <- c(1, 0, 0, 0)
  err <- tryCatch(from_causaloptim(g, effectt = "p{Y(X = 1) = 1}"), error = identity)
  expect_s3_class(err, "co_error")
  expect_equal(err$diagnostics$code[1], "X101")
})

test_that("legacy completion leaves untouched roots natural and preserves each set level", {
  skip_if_not_installed("causaloptim", minimum_version = "1.1.0")
  compare <- function(g, q, d, explicit) {
    g <- causaloptim::initialize_graph(g)
    old <- causaloptim::analyze_graph(g, constraints = NULL, effectt = q)
    oracle <- causaloptim::interpret_bounds(causaloptim::optimize_effect_2(old)$bounds, old$parameters)
    b <- solve(from_causaloptim(g, q))
    aliases <- parameter_names_1x(b)[old$parameters]
    e <- evaluate(b, data = d)
    expect_true(e$valid)
    p <- attr(e, "p")[[1L]]
    expected <- do.call(oracle, as.list(stats::setNames(p[unname(aliases)], old$parameters)))
    within_1e12(endpoints(e), endpoints(expected))
    paths <- function(x) with(intervention_paths(x), paste(path, level))
    expect_setequal(paths(b$model), paths(set_query(b$model, explicit)))
    endpoints(e)
  }
  g <- igraph::graph_from_literal(X -+ M, M -+ Y, Z -+ Y, Ur -+ X:M:Z:Y)
  expect_equal(compare(g, "p{Y(X = 1) = 1}", data.frame(X = 1L, M = 0L, Y = 0L, Z = 0L),
    "p{Y(M(X = 1)) = 1}"), c(0, 0))

  g <- igraph::graph_from_literal(X -+ M, A -+ M, M -+ Y, Ur -+ X:A:M:Y)
  expect_equal(compare(g, "p{Y(X = 1, A = 0) = 1}", data.frame(X = 1L, A = 0L, M = 0L, Y = 0L),
    "p{Y(M(X = 1, A = 0)) = 1}"), c(0, 0))
})

test_that("legacy completion does not cross a fixed mediator", {
  g <- igraph::graph_from_literal(X -+ M, M -+ Y, X -+ N, N -+ Y, Z -+ Y, Ur -+ X:M:N:Z:Y)
  m <- from_causaloptim(g, "p{Y(M = 0, N(X = 1)) = 1}")
  expect_setequal(intervention_paths(m)$path, c("M -> Y", "X -> N -> Y"))
})

test_that("legacy migration reproduces D2, long paths, and an all-right D4", {
  skip_if_not_installed("causaloptim", minimum_version = "1.1.0")
  compare <- function(g, q) {
    g <- causaloptim::initialize_graph(g)
    old <- causaloptim::analyze_graph(g, constraints = NULL, effectt = q)
    oracle <- causaloptim::interpret_bounds(causaloptim::optimize_effect_2(old)$bounds, old$parameters)
    points <- diag(length(old$parameters))
    colnames(points) <- old$parameters
    # Agreement at unit mass alone need not imply agreement in the interior.
    points <- rbind(points, rep(1 / ncol(points), ncol(points)))
    expected <- t(apply(points, 1L, function(p) endpoints(do.call(oracle, as.list(p)))))
    model <- from_causaloptim(g, q)
    got <- evaluate(solve(model), probs = as.data.frame(points))
    expect_true(all(got$valid))
    within_1e12(as.matrix(got[c("lower", "upper")]), expected)
    # Compare the full objective on every response type against 1.x, before projection.
    problem <- compile_model(model, merge_columns = FALSE)
    types <- response_types(problem, full = TRUE)
    lut <- match(types$name_1x, old$variables)
    expect_false(anyNA(lut))
    expect_equal(unname(objective(problem)$total), as.numeric(old$c0)[lut])
    model
  }
  diamond <- igraph::graph_from_literal(X -+ M, M -+ N, N -+ Y, X -+ Y, Ur -+ X:M:N:Y)
  d2 <- compare(diamond, "p{Y(N(X = 0), X = 1) = 1}")
  expect_false("X -> M -> N -> Y" %in% intervention_paths(d2)$path)
  expect_setequal(intervention_paths(d2)$path, c("X -> Y", "N -> Y"))
  # A factual N event supplies the same natural value without a sum.
  joint <- compare(diamond, "p{Y(N(X = 0), X = 1) = 1; N = 0}")
  expect_identical(attr(joint, "rewrites")$query_2x, "p{Y(X = 1, N = 0) = 1; N = 0}")

  chain <- igraph::graph_from_literal(X -+ M, M -+ N, N -+ Y, Ur -+ X:M:N:Y)
  for (q in c("p{Y(X = 1) = 1}", "p{Y(N(M(X = 1))) = 1}")) {
    m <- compare(chain, q)
    expect_identical(intervention_paths(m)$path, "X -> M -> N -> Y")
  }
  all_right <- igraph::graph_from_literal(Z -+ X, X -+ M, M -+ Y, Ur -+ Z:X:M:Y)
  d4 <- compare(all_right, "p{Y(X = 1) = 1}")
  expect_identical(attr(d4, "rewrites")$query_2x, "p{Y = 1}")
})

test_that("D3 legacy completion uses the first occurrence of a root", {
  g <- igraph::graph_from_literal(X -+ M, X -+ N, M -+ Y, N -+ Y, X -+ Y, Ur -+ X:M:N:Y)
  for (args in c("X = 1, M(X = 0)", "M(X = 0), X = 1")) {
    m <- from_causaloptim(g, paste0("p{Y(", args, ") = 1}"))
    p <- intervention_paths(m)
    expect_identical(p$level[match(c("X -> Y", "X -> M -> Y", "X -> N -> Y"), p$path)],
      c(1L, 0L, as.integer(startsWith(args, "X"))))
  }
})

test_that("the 1.x text export is readable by causaloptim 1.x interpret_bounds()", {
  skip_if_not_installed("causaloptim", minimum_version = "1.1.0")
  case <- cases[["certification-iv"]]
  b <- solve(migrate(case))
  p <- case$points[[1L]]$p
  parts <- strsplit(trimws(export(b, "text", style = "1x")), "\n\n")[[1L]]
  expect_length(parts, 2L)
  f1x <- causaloptim::interpret_bounds(parts, names(p))
  v1x <- do.call(f1x, as.list(num_p(p)))
  within_1e12(endpoints(v1x), endpoints(evaluate(b, probs = p)))
})

test_that("legacy variable-valued restrictions are binary and crossed, not paired", {
  skip_if_not_installed("causaloptim", minimum_version = "1.1.0")
  g <- causaloptim::initialize_graph(igraph::graph_from_literal(X -+ Y, M -+ Y, Ur -+ X:M:Y))
  effect <- "p{Y(X = 1, M = 1) = 1} - p{Y(X = 0, M = 0) = 1}"
  restriction <- "Y(X = 1, M = M) >= Y(X = 0, M = M)"
  parsed <- causaloptim::parse_constraints(restriction, c("X", "M", "Y"))
  expect_equal(nrow(parsed), 4L)
  # In installed 1.1.0, analyze_graph can lose the list of variable names needed by
  # its expander. Send the exact restrictions produced by the exported parser.
  side <- function(y, args) paste0(y, "(", gsub("; ", ", ", args, fixed = TRUE), ")")
  explicit <- with(parsed, paste(side(leftout, leftcond), operator, side(rightout, rightcond)))
  old <- causaloptim::analyze_graph(g, explicit, effect)
  oracle <- causaloptim::interpret_bounds(causaloptim::optimize_effect_2(old)$bounds, old$parameters)
  p <- stats::setNames(rep(1 / 8, 8), old$parameters)
  expected <- endpoints(do.call(oracle, as.list(p)))
  expect_equal(expected, c(0, 3 / 4))

  m <- from_causaloptim(g, effect, restriction)
  expect_setequal(constraints(m), c(
    "Y(X = 1, M = 0) >= Y(X = 0, M = 0)", "Y(X = 1, M = 1) >= Y(X = 0, M = 0)",
    "Y(X = 1, M = 0) >= Y(X = 0, M = 1)", "Y(X = 1, M = 1) >= Y(X = 0, M = 1)"
  ))
  for (input in list(m, from_causaloptim(old))) {
    b <- solve(input)
    within_1e12(endpoints(evaluate(b, probs = p)), expected)
    within_1e12(endpoints(evaluate(from_json(to_json(b)), probs = p)), expected)
  }
  paired <- solve(set_constraints(m, restriction))
  p2 <- stats::setNames(rep(1 / 8, 8), observables(paired))
  expect_equal(endpoints(evaluate(paired, probs = p2)), c(-1 / 2, 3 / 4))
})
