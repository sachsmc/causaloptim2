#!/usr/bin/env Rscript
# Cross-check helper: solve every corpus case with the R package and write the
# bound-result JSON (the engine result, before to_json() adds any extension) to
# one JSON file: {case_id: result}. Invoked by scripts/cross_check.py.
#
# Usage: Rscript scripts/cross_check.R <corpus/cases dir> <out.json>
args <- commandArgs(trailingOnly = TRUE)
cases_dir <- args[1]
out_path <- args[2]

library(causaloptim2)
library(jsonlite)

files <- sort(list.files(cases_dir, pattern = "\\.cobound$", full.names = TRUE))
results <- list()
for (f in files) {
  id <- sub("\\.cobound$", "", basename(f))
  results[[id]] <- tryCatch(
    solve(read_cobound(f), backend = "cddlib", prune = FALSE)$result,
    error = function(e) list(error = conditionMessage(e))
  )
}
writeLines(toJSON(results, auto_unbox = TRUE, null = "null", digits = NA), out_path)
