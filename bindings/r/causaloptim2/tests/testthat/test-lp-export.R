# The observable system is conditional on Z, hence each Z block sums to one.
lp_export_model <- function(constrained = FALSE) {
  m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y) + 1/2")
  if (constrained) m <- set_constraints(m, c(
    "p{Y(X = 1) = 1} <= 1/2", "p{Y(X = 0) = 1} = 1/2"
  ))
  m
}

test_that("exact LP matrices retain row order, shape, and symbolic RHS", {
  skip_if_not_installed("gmp")
  for (constrained in c(FALSE, TRUE)) for (merge in c(FALSE, TRUE)) {
    pr <- compile_model(lp_export_model(constrained), merge_columns = merge)
    a <- lp(pr); e <- lp(pr, exact = TRUE)
    expect_equal(dim(e$A_eq), dim(a$A_eq))
    expect_equal(as.numeric(e$A_eq), as.vector(a$A_eq))
    expect_equal(dim(e$A_ineq), dim(a$A_ineq))
    expect_equal(if (nrow(e$A_ineq)) as.numeric(e$A_ineq) else numeric(), as.vector(a$A_ineq))
    expect_equal(e$b_eq, a$b_eq)
    expect_equal(e$b_eq_kind, a$b_eq_kind)
    expect_equal(e$variable_names, a$variable_names)
    expect_equal(as.numeric(e$objective), unname(a$objective))
    expect_equal(unname(a$objective), unname(objective(pr)$total))
    expect_equal(unname(objective(pr)$alpha + objective(pr)$constant), unname(a$objective))
    expect_equal(as.numeric(objective(pr, exact = TRUE)$total), unname(a$objective))
    expect_equal(unname(a$A_eq[1L + seq_len(nrow(p_matrix(pr))), ]), unname(p_matrix(pr)))
    if (constrained) {
      expect_equal(tail(a$row_names, 2), c("constraint 1", "constraint 0"))
      expect_equal(tail(a$b_eq, 1), "1/2")
      expect_equal(a$b_ineq, "1/2")
    }
  }
})

test_that("LP and JSON preserve affine right-hand sides", {
  m <- add_parameter(lp_export_model(), "delta", "0", "1")
  m <- add_constraint(m, "p{Y(X = 1) = 1} <= 1/4 + 1/2*delta")
  p <- compile_model(m)
  expect_equal(lp(p)$b_ineq, "1/4")
  expect_equal(lp(p)$b_ineq_parameters[[1L]], c(delta = 0.5))
  out <- jsonlite::fromJSON(export_lp(p, "json"), simplifyVector = FALSE)
  expect_identical(out$b_ineq_parameters[[1L]]$delta, "1/2")
})

test_that("symbolic Pstar and Lambda agree with P", {
  pr <- compile_model(lp_export_model())
  P <- p_matrix(pr); ps <- p_matrix(pr, "Pstar"); lambda <- p_matrix(pr, "Lambda")
  expect_equal(dim(ps), dim(P))
  expect_true(all(ps[P == 0] == "0"))
  for (i in seq_len(nrow(P))) {
    expect_true(all(ps[i, P[i, ] == 1] == lambda[i, i]))
  }
})

test_that("free MPS columns reproduce the primal P matrix", {
  pr <- compile_model(lp_export_model())
  at <- setNames(rep("1/4", nrow(p_matrix(pr))), rownames(p_matrix(pr)))
  P <- unname(p_matrix(pr))
  for (side in c("lower", "upper")) {
    text <- export_lp(pr, "mps", side = side, at = at)
    lines <- strsplit(text, "\n", fixed = TRUE)[[1]]
    expect_match(text, if (side == "lower") "OBJSENSE\\n MINIMIZE" else "OBJSENSE\\n MAXIMIZE")
    section <- lines[seq.int(match("COLUMNS", lines) + 1L, match("RHS", lines) - 1L)]
    entries <- strsplit(trimws(section), "[[:space:]]+")
    result <- matrix(0, nrow(P), ncol(P))
    for (x in entries) if (startsWith(x[2], "OBS")) {
      j <- as.integer(sub("^X", "", x[1])) + 1L
      i <- as.integer(sub("^OBS", "", x[2])) + 1L
      result[i, j] <- as.numeric(x[3])
    }
    expect_equal(result, P)
  }
})

test_that("HiGHS parses and solves both numeric export formats", {
  candidates <- unique(c(Sys.which("python3"), "/usr/bin/python3"))
  candidates <- candidates[nzchar(candidates) & file.exists(candidates)]
  probe <- tempfile(fileext = ".py")
  writeLines(c("import highspy", "print('available')"), probe)
  python <- NULL
  for (candidate in candidates) {
    result <- suppressWarnings(system2(candidate, probe, stdout = TRUE, stderr = TRUE))
    if (identical(result, "available")) { python <- candidate; break }
  }
  if (is.null(python)) skip("Python highspy is not installed")
  script <- tempfile(fileext = ".py")
  writeLines(c(
    "import sys, highspy",
    "h = highspy.Highs()",
    "h.setOptionValue('output_flag', False)",
    "assert h.readModel(sys.argv[1]) == highspy.HighsStatus.kOk",
    "assert h.run() == highspy.HighsStatus.kOk",
    "assert h.getModelStatus() == highspy.HighsModelStatus.kOptimal",
    "print(h.getObjectiveValue())"
  ), script)
  for (constrained in c(FALSE, TRUE)) {
    m <- lp_export_model(constrained); pr <- compile_model(m)
    at <- setNames(rep("1/4", nrow(p_matrix(pr))), rownames(p_matrix(pr)))
    expected <- evaluate(solve(m), probs = at)
    for (side in c("lower", "upper")) for (format in c("mps", "lp")) {
      file <- tempfile(fileext = paste0(".", format))
      export_lp(pr, format, file = file, side = side, at = at)
      result <- suppressWarnings(system2(python, c(script, file), stdout = TRUE, stderr = TRUE))
      expect_null(attr(result, "status"), info = paste(format, side, paste(result, collapse = "\n")))
      expect_equal(as.numeric(result), expected[[side]], tolerance = 1e-8, info = paste(format, side))
    }
  }
})
