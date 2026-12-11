#!/usr/bin/env Rscript
# Cross-check helper: solve every corpus case with the R package and write the
# bound-result JSON (the engine result, before to_json() adds any extension) to
# one JSON file: {case_id: result}. Invoked by scripts/cross_check.py.
#
# Usage: Rscript scripts/cross_check.R <corpus/cases dir> <out.json>
#
# On error, each entry is {"error": "<message>", "codes": ["Q120", ...]} where
# codes are the engine diagnostic codes (the condition's $diagnostics$code), so
# the Python side can compare codes, not just "both errored".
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
    error = function(e) {
      diag <- e$diagnostics
      codes <- if (is.data.frame(diag) && !is.null(diag$code)) {
        as.character(diag$code)
      } else {
        character()
      }
      # I() stops jsonlite auto_unbox from collapsing a length-1 vector to a
      # scalar string (which Python would iterate as characters).
      list(error = conditionMessage(e), codes = I(codes))
    }
  )
}
meta <- list(
  package_version = as.character(utils::packageVersion("causaloptim2")),
  package_path = find.package("causaloptim2"),
  r_version = R.version.string
)
writeLines(toJSON(list(meta = meta, results = results), auto_unbox = TRUE, null = "null", digits = NA), out_path)
