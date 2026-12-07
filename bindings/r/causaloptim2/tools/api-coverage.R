#!/usr/bin/env Rscript
# Coverage of the R column of `spec/api.md` by this package.
#
# Run from the package root in a checkout of the monorepo (the spec is not shipped in the CRAN
# tarball):
#
#     Rscript tools/api-coverage.R
#
# For every table row of spec/api.md §1-§9 and §11 it reads the first backticked call in the R
# column and checks that the name is exported (or is an S3 method of a base generic, or an
# internal helper). §10 (covariates, cards V1/V2) and §12 (the engine JSON API, card B2) are not
# part of this package's contract and are skipped. The test suite (tests/testthat/test-api.R) has
# one block per section that exercises the same functions.
#
# Exit status is 1 when a name is missing, so this can be used as a check.

args <- commandArgs(trailingOnly = TRUE)
spec_path <- if (length(args)) args[1] else "../../../spec/api.md"
if (!file.exists(spec_path)) {
  stop("cannot find ", spec_path, ": run this from the package root of a monorepo checkout")
}
if (!requireNamespace("causaloptim2", quietly = TRUE)) {
  stop("install the package first (R CMD INSTALL .)")
}

spec <- readLines(spec_path, warn = FALSE)
sec_start <- grep("^## [0-9]+\\.", spec)
sec_end <- c(sec_start[-1] - 1L, length(spec))
sec_num <- as.integer(sub("^## ([0-9]+)\\..*$", "\\1", spec[sec_start]))

table_rows <- function(i) {
  block <- spec[sec_start[i]:sec_end[i]]
  rows <- grep("^\\|", block, value = TRUE)
  rows <- rows[!grepl("^\\|[\\s|:-]+\\|\\s*$", rows)]
  rows[!grepl("^\\| *Purpose *\\|", rows)]
}

r_calls <- function(row) {
  cells <- trimws(strsplit(row, "|", fixed = TRUE)[[1]])
  if (length(cells) < 3) return(character(0))
  hits <- regmatches(cells[3], gregexpr("`[^`]+`", cells[3]))[[1]]
  hits <- gsub("`", "", hits)
  hits <- hits[grepl("\\($|\\(.*\\)$", hits)]
  out <- sub("\\(.*$", "", hits)
  out <- out[grepl("^[.]?[A-Za-z][A-Za-z0-9._]*$", out)]
  unique(out)
}

rows <- do.call(rbind, lapply(seq_along(sec_start), function(i) {
  rr <- table_rows(i)
  if (!length(rr)) return(NULL)
  do.call(rbind, lapply(rr, function(row) {
    fns <- r_calls(row)
    if (!length(fns)) return(NULL)
    data.frame(
      section = sec_num[i],
      purpose = trimws(strsplit(row, "|", fixed = TRUE)[[1]][2]),
      r = fns,
      stringsAsFactors = FALSE
    )
  }))
}))
rows <- rows[!rows$section %in% c(10, 12), ]
# §4's "result" row names the Python class in its R cell ("data frame / `Evaluation`")
rows <- rows[!(rows$section == 4 & rows$r == "Evaluation"), ]

ns <- asNamespace("causaloptim2")
exported <- getNamespaceExports("causaloptim2")
internal <- ls(ns, all.names = TRUE)
s3 <- c("print", "format", "solve")

rows$status <- vapply(rows$r, function(f) {
  if (f %in% exported) return("exported")
  if (f %in% s3) {
    meths <- paste0(f, c(".co_model", ".co_bounds", ".co_problem", ".co_certificates", ".co_bootstrap"))
    meths <- meths[meths %in% internal]
    if (length(meths)) return(paste0("S3: ", paste(meths, collapse = ", ")))
  }
  if (f %in% internal) return("internal")
  "MISSING"
}, character(1))

cat("| § | Purpose | R | Status |\n|---|---|---|---|\n")
for (i in seq_len(nrow(rows))) {
  cat(sprintf("| %d | %s | `%s` | %s |\n", rows$section[i], rows$purpose[i], rows$r[i], rows$status[i]))
}
cat(sprintf("\n%d rows, %d missing\n", nrow(rows), sum(rows$status == "MISSING")))
if (any(rows$status == "MISSING")) {
  cat("missing:", paste(unique(rows$r[rows$status == "MISSING"]), collapse = ", "), "\n")
  quit(status = 1)
}
