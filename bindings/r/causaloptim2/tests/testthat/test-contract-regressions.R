test_that("saved bounds keep the model encoding independent of factor order", {
  m <- model("X -> Y; X <-> Y", query = "ATE(X -> Y)")
  m <- set_levels(m, c(X = 2L, Y = 2L), list(X = c("off", "on"), Y = c("no", "yes")))
  b <- solve(m)
  d <- data.frame(X = factor(rep(c("off", "on"), each = 2L)),
                  Y = factor(rep(c("no", "yes"), each = 2L), levels = c("yes", "no")))
  expected <- evaluate(b, data = d)
  expect_true(expected$valid)
  expect_equal(c(expected$lower, expected$upper), c(0, 1))
  f <- tempfile(fileext = ".json")
  write_bounds(b, f)
  for (saved in list(read_bounds(f), from_json(to_json(b, pretty = FALSE)), from_json(export(b, "json")))) {
    expect_null(saved$model)
    expect_identical(evaluate(saved, data = d), expected)
    expect_identical(evaluate(saved, counts = transform(d[c(1, 3), ], count = 2L)), expected)
  }
  # A bound from an engine without this extension cannot infer nonnumeric labels.
  bare <- from_json(b$json)
  expect_error(evaluate(bare, data = d), "no declared level labels")
  numeric_labels <- data.frame(X = c(0L, 0L, 1L, 1L), Y = factor(c(0, 0, 1, 1), levels = c(1, 0)))
  expect_identical(evaluate(bare, data = numeric_labels), expected)
})

test_that("empirical ingestion rejects out-of-range levels even in an unused cell", {
  b <- solve(model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)"))
  d <- expand.grid(Z = 0:1, X = 0:1, Y = 0:1)
  d <- rbind(d, data.frame(Z = 0L, X = 2L, Y = 0L))
  for (bound in list(b, from_json(to_json(b)))) {
    expect_error(evaluate(bound, data = d), "level out of range.*X")
    expect_error(evaluate(bound, counts = transform(d, count = 1L)), "level out of range.*X")
    expect_error(evaluate(bound, probs = transform(d, prob = 1/9)), "level out of range.*X")
  }
})

test_that("empirical weights cannot shadow observed variables", {
  b <- solve(model("N -> Y; N <-> Y", query = "ATE(N -> Y)"))
  ct <- data.frame(N = 0:1, Y = 0:1, count = c(2L, 1L))
  rows <- ct[rep(1:2, ct$count), c("N", "Y")]
  expected <- evaluate(b, data = rows)
  expect_identical(evaluate(b, counts = ct), expected)
  expect_identical(evaluate(from_json(to_json(b)), counts = ct), expected)
  expect_error(evaluate(b, counts = transform(ct, Freq = 1L)), "exactly one.*weight column")
  boot <- bootstrap(b, counts = ct, n_boot = 8L, seed = 1L)
  expect_identical(unname(boot$point), c(expected$lower, expected$upper))
  set.seed(1L)
  draws <- lapply(1:8, function(i) {
    evaluate(b, counts = transform(ct, count = stats::rmultinom(1L, 3L, ct$count)[, 1L]))
  })
  expect_identical(attr(boot$replicates, "p"), lapply(draws, function(ev) attr(ev, "p")[[1L]]))

  b <- solve(model("P -> Y; P <-> Y", query = "ATE(P -> Y)"))
  tab <- data.frame(P = 0:1, Y = 0:1, prob = c("2/3", "1/3"))
  expect_identical(evaluate(b, probs = tab), evaluate(b, data = data.frame(P = rows$N, Y = rows$Y)))
  expect_error(evaluate(b, probs = transform(tab, probability = prob)), "exactly one.*weight column")

  b <- solve(model("count -> Freq; count <-> Freq", query = "ATE(count -> Freq)"))
  d <- data.frame(count = rows$N, Freq = rows$Y)
  expected <- evaluate(b, data = d)
  expect_identical(evaluate(b, counts = table(d)), expected)
  expect_identical(evaluate(b, counts = 3 * attr(expected, "p")[[1L]]), expected)
})

test_that("named exact maps index by rational element and round-trip into the engine", {
  skip_if_not_installed("gmp")
  m <- model("X -> Y; X <-> Y", query = "ATE(X -> Y)")
  b <- solve(m)
  d <- data.frame(X = c(0L, 0L, 1L), Y = c(0L, 0L, 1L))
  p <- observable_probs(b, data = d, exact = TRUE)
  ids <- observables(b)
  expect_s3_class(p, "bigq")
  expect_setequal(names(p), ids)
  expect_length(names(p), length(p))
  expect_identical(names(p[rev(ids)]), rev(ids))
  expect_identical(names(p[2:3]), names(p)[2:3])
  expect_identical(as.character(p["p_X_0_Y_0"]), "2/3")
  expect_identical(as.character(p[["p_X_0_Y_0"]]), "2/3")
  expect_identical(is.na(p[c("no_such_cell", "p_X_0_Y_0")]), c(TRUE, FALSE))
  expect_identical(as.character(sum(p)), "1")
  expect_error(p[["no_such_cell"]], "subscript out of bounds")
  expect_identical(evaluate(b, probs = p[rev(ids)], exact = TRUE), evaluate(b, data = d, exact = TRUE))
  expect_identical(as.character(as_function(b, exact = TRUE)(p)[["upper"]]), "1")
  at <- solve_at(m, p, exact = TRUE)
  expect_identical(as.character(at$lower), "0")
  expect_identical(as.character(at$upper), "1")
  wit <- certify_at(b, p)
  expect_true(verify_certificate(wit, p))
  expect_identical(as.character(wit$witnesses$at[[1L]][["p_X_0_Y_0"]]), "2/3")
  q <- wit$witnesses$q[[1L]]
  nm <- names(q)[which(q != 0)[1L]]
  wit$witnesses$q[[1L]][[nm]] <- q[[nm]] + gmp::as.bigq("1/1000000000000")
  expect_identical(verify_certificate(wit, p)$code, "C401")

  term <- lower_terms(b, exact = TRUE)
  ev <- evaluate(b, probs = p, exact = TRUE)
  v <- term$coefficients[[ev$lower_term]]
  expect_s3_class(v, "bigq")
  expect_true(length(v) > 0L)
  expect_identical(v[[names(v)[1L]]], v[[1L]])
  expect_true(term$constant[ev$lower_term] + sum(v * p[names(v)]) == ev$lower)
})

test_that("bootstrap does not discard or resample empty strata", {
  b <- solve(model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)"))
  d <- data.frame(Z = 0:1, X = 0:1, Y = 0:1)
  point <- evaluate(b, data = d)
  stopifnot(point$valid)
  input <- list(list(data = d), list(counts = transform(d, count = 1L)))
  for (args in input) {
    run <- function(...) do.call(bootstrap, c(list(b = b, n_boot = 8, seed = 1, ...), args))
    expect_error(run(), "replicate.*empty conditioning stratum")
    loose <- run(missing_strata = "na")
    expect_equal(nrow(loose$replicates), 8L)
    expect_true(any(loose$replicates$defined))
    expect_true(any(!loose$replicates$defined))
    expect_identical(is.na(loose$replicates$lower), !loose$replicates$defined)
    expect_true(all(is.na(unlist(loose$ci))))
    fixed <- run(strata = "Z")
    expect_true(all(fixed$replicates$defined))
    expect_true(all(fixed$replicates$lower == point$lower))
    expect_true(all(fixed$replicates$upper == point$upper))
    expect_equal(unname(unlist(fixed$ci)), rep(c(point$lower, point$upper), each = 2L))
  }
  expect_error(bootstrap(b, data = d[1, ], strata = "Z", missing_strata = "na"), "no observations in the conditioning stratum")
})

test_that("stratified counts use the product of within-stratum multinomials", {
  b <- solve(model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)"))
  d <- expand.grid(Z = 0:1, X = 0:1, Y = 0:1)
  d$count <- c(2L, 3L, 5L, 1L, 1L, 4L, 1L, 2L)
  got <- bootstrap(b, counts = d, strata = "Z", seed = 12L, n_boot = 6L)
  set.seed(12L)
  expected <- lapply(seq_len(6L), function(i) {
    draw <- d
    for (z in 0:1) {
      idx <- d$Z == z
      w <- d$count[idx]
      draw$count[idx] <- stats::rmultinom(1L, sum(w), w)[, 1L]
    }
    evaluate(b, counts = draw)
  })
  expect_identical(attr(got$replicates, "p"), lapply(expected, function(e) attr(e, "p")[[1L]]))
  expect_identical(got$replicates$lower, vapply(expected, `[[`, numeric(1), "lower"))
  expect_identical(got$replicates$upper, vapply(expected, `[[`, numeric(1), "upper"))
})

test_that("simulators refuse extra linear rows for both equalities and inequalities", {
  m <- model("X -> Y; X <-> Y", query = "ATE(X -> Y)")
  for (rel in c("==", "<=")) {
    constrained <- add_constraint(m, paste("p{Y(X = 1) = 1}", rel, "0"))
    for (fn in list(sample_distribution, sample_distribution_rational, simulate_bounds)) {
      e <- tryCatch(fn(constrained), co_error = identity)
      expect_s3_class(e, "co_error")
      expect_identical(e$diagnostics$code, "X105")
    }
  }
  restricted <- add_constraint(m, "Y(X = 1) == 0")
  set.seed(1)
  b <- solve(restricted)
  ev <- evaluate(b, probs = sample_distribution_rational(restricted, n = 5))
  expect_true(all(ev$valid))
  expect_true(all(ev$upper <= 0))
  expect_true(all(simulate_bounds(restricted, b, n_sim = 5)$covered))
  expect_error(sample_distribution(m, sampler = function(k) rep(0, k)), "positive finite sum")
})

test_that("simulation compares the true value and endpoints on the same exact draw", {
  for (q in c("p{Y=1}", "2*p{Y=1}", "p{Y=1} + p{Y=0}", "p{Y=1} - p{Y=0}")) {
    set.seed(64)
    s <- simulate_bounds(model("X -> Y; X <-> Y", query = q), n_sim = 100L)
    expect_true(all(s$covered))
    expect_identical(s$truth, s$lower)
    expect_identical(s$truth, s$upper)
    expect_true(all(s$width == 0))
  }

  m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
  pr <- compile_model(m, merge_columns = FALSE)
  P <- p_matrix(pr)
  w <- rep(1, ncol(P))
  w[1L] <- w[1L] + sum(w)
  p <- stats::setNames(paste0(as.vector(P %*% w), "/", sum(w)), rownames(P))
  ev <- evaluate(solve(m), probs = p)
  s <- simulate_bounds(m, n_sim = 1L, sampler = function(k) w)
  expect_equal(c(s$lower, s$upper), c(ev$lower, ev$upper))
  expect_equal(s$truth, sum(objective(pr)$total * w) / sum(w))
  expect_gt(s$width, 0)
  expect_true(s$covered && ev$valid)
})

test_that("grid rounding never introduces an unsupported response type", {
  m <- model("X -> Y; X <-> Y", query = "ATE(X -> Y)")
  P <- p_matrix(compile_model(m, merge_columns = FALSE))
  # Choose two response types with different observable cells.
  support <- c(1L, which(colSums(P != P[, 1L]) > 0)[1L])
  vertex <- t(P[, support, drop = FALSE])
  sampler <- function(k) replace(numeric(k), support, 0.5)
  set.seed(64)
  draws <- sample_distribution_rational(m, n = 40L, denominator = 1L, sampler = sampler)
  expect_identical(names(draws), rownames(P))
  # At denominator 1, all counts round down to zero before the support-only fallback.
  expect_true(all(as.matrix(draws) %in% c("0", "1/1")))
  observed <- apply(draws == "1/1", 1L, paste0, collapse = "-")
  expect_setequal(observed, apply(vertex == 1, 1L, paste0, collapse = "-"))
})

test_that("exact bootstrap endpoints are addressable and print with both CIs", {
  skip_if_not_installed("gmp")
  b <- solve(model("X -> Y; X <-> Y", query = "ATE(X -> Y)"))
  d <- data.frame(X = c(0L, 0L, 1L), Y = c(0L, 1L, 1L))
  for (method in c("percentile", "basic")) {
    x <- bootstrap(b, data = d, n_boot = 40L, seed = 1L, exact = TRUE, method = method)
    numeric <- bootstrap(b, data = d, n_boot = 40L, seed = 1L, method = method)
    expect_s3_class(x$point[["lower"]], "bigq")
    expect_s3_class(x$point[["upper"]], "bigq")
    expect_identical(as.character(x$point[["lower"]]), "-1/3")
    expect_identical(as.character(x$point[["upper"]]), "2/3")
    expect_identical(x$replicates, numeric$replicates)
    expect_equal(x$ci, numeric$ci)
    expect_true(all(vapply(x$ci, function(ci) diff(ci) > 0, logical(1))))
    output <- capture.output(print(x))
    expect_length(output, 3L)
    for (side in c("lower", "upper")) {
      expected <- sprintf("%s bound: %s  CI [%s, %s]", side,
        as.character(x$point[[side]]), format(x$ci[[side]][["lo"]], digits = 6),
        format(x$ci[[side]][["hi"]], digits = 6))
      expect_true(any(grepl(expected, output, fixed = TRUE)))
    }
  }
})

test_that("exact intermediate labels recover matrix coordinates and dual term IDs", {
  skip_if_not_installed("gmp")
  m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
  pr <- compile_model(m)
  b <- solve(m)
  P <- p_matrix(pr)
  Pq <- p_matrix(pr, exact = TRUE)
  expect_s3_class(Pq, "bigq")
  expect_identical(dimnames(Pq), dimnames(P))
  expect_identical(colnames(Pq), response_types(pr)$name)
  row_name <- "p_X_1_Y_0__Z_0"
  j <- which(P[row_name, ] != 0)[1L]
  col_name <- colnames(P)[j]
  cell <- Pq[match(row_name, rownames(Pq)), match(col_name, colnames(Pq))]
  expect_true(all(cell == gmp::as.bigq(P[row_name, col_name])))
  L <- lp(pr, exact = TRUE)
  expect_identical(dimnames(L$A_eq), list(c("normalisation", rownames(P)), colnames(P)))
  expect_identical(dim(L$A_ineq), c(0L, ncol(P)))
  expect_identical(colnames(L$A_ineq), colnames(P))

  p <- unlist(sample_distribution_rational(m, n = 1L)[1L, ])
  p <- stats::setNames(as.numeric(gmp::as.bigq(p)), names(p))
  for (side in c("lower", "upper")) {
    d <- dual_vertices(pr, side)
    terms <- if (side == "lower") lower_terms(b) else upper_terms(b)
    expect_s3_class(d$vertices, "bigq")
    expect_identical(d$coordinates, colnames(d$vertices))
    expect_setequal(d$term_of_vertex, terms$term)
    d_numeric <- dual_vertices(pr, side, exact = FALSE)
    vertex_values <- as.vector(d_numeric$vertices %*% c(1, p[d$coordinates[-1L]]))
    term_values <- vapply(d$term_of_vertex, function(i) {
      a <- terms$coefficients[[i]]
      terms$constant[i] + sum(a * p[names(a)])
    }, numeric(1L))
    expect_equal(vertex_values, term_values, tolerance = 1e-12)
  }
})

test_that("igraph latent names cannot shadow substantive U names", {
  skip_if_not_installed("igraph")
  m <- model("U1[3] -> Y; U1 <-> Y; U2 -> Y; U2 <-> Y")
  g <- to_igraph(m)
  expect_setequal(igraph::V(g)$name, c("U1", "U2", "U3", "U4", "Y"))
  rec <- from_igraph(g)
  expect_equal(variables(rec), variables(m))
  expect_equal(edges(rec), edges(m))
  expect_equal(latent_sets(rec), latent_sets(m))
})

test_that("intervention paths come from expanded events, including nonroot cuts", {
  m <- model("Z -> X -> Y", query = "ATE(X -> Y)")
  path <- intervention_paths(m)
  expect_identical(path$term, 1:2)
  expect_identical(path$event, c(1L, 1L))
  expect_identical(path$level, c(1L, 0L))
  expect_identical(path$path, rep("X -> Y", 2))
  expect_equal(intervention_paths(set_query(m, "p{Y(X = 1) = 1}")), path[1, ])
  expect_identical(intervention_paths(set_query(m, "p{Y(Z = 1) = 1}"))$path, "Z -> X -> Y")

  g <- "W1 -> W2 -> W3; W1 -> W3"
  spec <- model(g, query = "p{W3(W2(W1 = 0), W1 = 1) = 1; W3(W2 = 0, W1 = 1) = 0}")
  p <- intervention_paths(spec)
  expect_identical(p$term, rep(1L, 4L))
  expect_setequal(paste(p$event, p$path, p$level), c(
    "1 W1 -> W2 -> W3 0", "1 W1 -> W3 1", "2 W1 -> W3 1", "2 W2 -> W3 0"
  ))
})

test_that("Pstar equals Lambda P for conditional, joint and mixed regimes", {
  iv <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
  arm <- set_observation(iv, "joint", arms = list(list(do = list(X = 1L), observe = "Y")))
  joint <- model("X -> Y; X <-> Y", query = "ATE(X -> Y)")
  for (m in list(iv, joint, arm)) {
    problem <- compile_model(m)
    P <- p_matrix(problem)
    L <- p_matrix(problem, "Lambda")
    Pstar <- p_matrix(problem, "Pstar")
    const <- !grepl("__Z_", rownames(P), fixed = TRUE)
    expect_true(all(diag(L)[const] == "1"))
    expect_true(all(diag(L)[!const] %in% c("p_Z_0", "p_Z_1")))
    expect_true(all(L[row(L) != col(L)] == "0"))
    expected <- Pstar
    expected[] <- ifelse(P == 1, diag(L)[row(P)], "0")
    expect_identical(Pstar, expected)
    if (identical(m, arm)) expect_true(any(const) && any(!const))
  }
})

test_that("response type rows align with merged LP columns without losing membership", {
  m <- model("X -> Y; X <-> Y", query = "p{Y=1}")
  prob <- compile_model(m)
  merged <- response_types(prob)
  full <- response_types(prob, full = TRUE)
  P <- p_matrix(prob)
  Pfull <- p_matrix(compile_model(m, merge_columns = FALSE))
  expect_equal(nrow(merged), 4L)
  expect_equal(nrow(full), 8L)
  expect_identical(merged$name, colnames(P))
  expect_setequal(unlist(lapply(merged$members, `[[`, "name_1x")), full$name_1x)
  for (i in seq_len(nrow(merged))) {
    members <- merged$members[[i]]
    expect_true(all(members$merged_column == i))
    expect_true(all(Pfull[, members$name, drop = FALSE] == P[, i]))
  }
  expect_identical(response_types(compile_model(m, merge_columns = FALSE), full = TRUE)$name, colnames(Pfull))
})

test_that("graph diagnostics and estimates do not require a query or enumerate types", {
  g <- model("Z -> X -> Y")
  expect_true(check_model(g)$ok)
  expect_false("L208" %in% check_model(g)$diagnostics$code)
  expect_equal(nrow(check_query(g)), 0L)
  expect_null(expand_query(g))
  large <- model("P[12] -> Y[4]", query = "p{Y(P = 0) = 1}")
  expect_equal(model_size(large)$n_response_types, 4^12)
  expect_equal(model_size(large)$n_observables, 48)
  expect_true(check_model(large)$ok)
  expect_true(check_query(large)$holds)
  expect_error(compile_model(large), "L204")
})

test_that("query checks diagnose individual OnlyR failures and alternatives use query outcomes", {
  iv <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
  alt <- sides(iv, alternatives = TRUE)$alternatives
  expect_identical(alt$right, c("X,Y", "X,Y,Z"))
  expect_equal(alt$n_response_types, c(16, 32))
  expect_equal(alt$n_observables, c(8, 8))
  expect_true(all(check_query(iv)$holds))

  treated <- set_query(iv, "p{Y(X = 1) = 1; X = 1} - p{Y(X = 0) = 1; X = 1}")
  fixed <- set_sides(treated, "Z", c("X", "Y"))
  expect_false(check_model(fixed)$ok)
  q <- check_query(fixed)
  expect_identical(q$holds, c(FALSE, FALSE))
  expect_true(any(attr(q, "diagnostics")$code == "Q120"))
  expect_identical(sides(fixed, alternatives = TRUE)$alternatives$right, "X,Y,Z")
  expect_identical(sides(treated)$origin, "enlarged")
  expect_true(all(check_query(treated)$holds))
  one_bad <- set_query(fixed, "p{Y(X=1)=1} - p{Y(X=0)=1; X=1}")
  expect_identical(check_query(one_bad)$holds, c(TRUE, FALSE))
})
