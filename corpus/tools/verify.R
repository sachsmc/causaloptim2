#!/usr/bin/env Rscript
# corpus/tools/verify.R -- agreement of the stored exact bounds with causaloptim
# 1.1.0's own `interpret_bounds()` (floating point), at every stored sample point
# and extra point, to 1e-9 (card F3 acceptance criterion).
#
# Usage: Rscript corpus/tools/verify.R [id ...]
# Reads only corpus/cases/*.expected.json; uses the printed 1.x bound strings
# (`bounds.printed_1x`) and the 1.x parameter names, so it is independent of the
# structured terms.

suppressPackageStartupMessages({library(causaloptim); library(rcdd); library(jsonlite)})
file_arg <- sub("^--file=", "", grep("^--file=", commandArgs(FALSE), value = TRUE)[1])
ROOT <- normalizePath(file.path(dirname(file_arg), "..", ".."))
ids <- commandArgs(trailingOnly = TRUE)
files <- sort(list.files(file.path(ROOT, "corpus", "cases"), pattern = "\\.expected\\.json$", full.names = TRUE))
if (length(ids)) files <- files[sub("\\.expected\\.json$", "", basename(files)) %in% ids]

bad <- 0L; npts <- 0L; worst <- 0
for (f in files) {
  d <- fromJSON(f, simplifyVector = FALSE)
  if (d$status != "ok") { cat(sprintf("skip  %-26s (%s)\n", d$case, d$status)); next }
  names1x <- vapply(d$parameters, function(x) x$name_1x, "")
  fn <- interpret_bounds(c(lower = d$bounds$printed_1x$lower, upper = d$bounds$printed_1x$upper), names1x)
  pts <- c(d$sample_points, if (!is.null(d$extra_points)) d$extra_points)
  dmax <- 0
  for (pt in pts) {
    p <- unlist(pt$p)
    pd <- as.list(setNames(as.numeric(rcdd::q2d(p)), names1x))
    num <- suppressWarnings(do.call(fn, pd))      # warns when lower > upper (infeasible extra point)
    exact <- c(as.numeric(rcdd::q2d(pt$lower)), as.numeric(rcdd::q2d(pt$upper)))
    dmax <- max(dmax, abs(c(num$lower, num$upper) - exact))
    npts <- npts + 1L
  }
  worst <- max(worst, dmax)
  if (dmax >= 1e-9) { bad <- bad + 1L; cat(sprintf("FAIL  %-26s max |interpret_bounds - exact| = %g\n", d$case, dmax)) }
  else cat(sprintf("ok    %-26s points=%3d max diff %.2e\n", d$case, length(pts), dmax))
}
cat(sprintf("%d/%d cases agree with interpret_bounds to 1e-9 (%d points, worst %.2e)\n",
            length(files) - bad - sum(vapply(files, function(f) fromJSON(f)$status != "ok", TRUE)),
            length(files) - sum(vapply(files, function(f) fromJSON(f)$status != "ok", TRUE)), npts, worst))
quit(status = if (bad) 1L else 0L)
