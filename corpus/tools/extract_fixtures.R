#!/usr/bin/env Rscript
# corpus/tools/extract_fixtures.R -- 1.1.0 reference data for test fixtures that are not corpus cases.
#
# Runs the F3 extractor (corpus/tools/extract.R, process_case) unchanged on the cases below and writes
#   crates/co-bounds/tests/data/<id>.expected.json
# It does not touch corpus/cases, the coverage scan, the docs or bench/baseline-1.1.0.json.
#
# Usage:  Rscript corpus/tools/extract_fixtures.R
#
# Cases:
#   interventional_direct_explicit
#     The corpus case interventional_direct (same graph, same hand-edited response functions Am = A, Ay = A)
#     with the query written as the explicit nesting
#       p{Y(Ay = 1, M(Am = 1)) = 1} - p{Y(Ay = 0, M(Am = 1)) = 1}.
#     1.1.0 mis-completes the implicit query p{Y(Ay = 1, Am = 1) = 1} - ... silently (deviation D4,
#     spec/query-language.md §5.7; evidence in spec/evidence/interventional_direct/), so co-bounds' solve of the
#     implicit query is compared with this explicit 1.x reference instead, as iv_med_implicit is compared with
#     iv_med_explicit. The sampling seed is that of interventional_direct, so the 20 sample points are the same
#     as in corpus/cases/interventional_direct.expected.json (sample_distribution_rational depends only on the
#     model, which is identical).
# Deterministic: a second run is byte-identical.

file_arg <- sub("^--file=", "", grep("^--file=", commandArgs(FALSE), value = TRUE)[1])
TOOLS_FX <- normalizePath(dirname(file_arg))
ROOT_FX <- normalizePath(file.path(TOOLS_FX, "..", ".."))
FIXTURE_DIR <- file.path(ROOT_FX, "crates", "co-bounds", "tests", "data")

# Load extract.R's definitions without running its main(): evaluate every top-level expression except the
# final main() call, with TOOLS pointing at corpus/tools.
src <- readLines(file.path(TOOLS_FX, "extract.R"))
src <- sub("^file_arg <- .*$", sprintf("file_arg <- %s", deparse(file.path(TOOLS_FX, "extract.R"))), src)
stopifnot(grepl("main()", src[length(src)], fixed = TRUE))   # last line is the (X3-guarded) main() call
src <- src[-length(src)]
# Seed from cs$seed_id when given (default: the case id, exactly as extract.R).
seed_line <- grep("seed <- as.integer\\(\\(sum\\(utf8ToInt\\(id\\)", src)
stopifnot(length(seed_line) == 1L)
src[seed_line] <- gsub("utf8ToInt(id)", "utf8ToInt(seed_id)", src[seed_line], fixed = TRUE)
src[seed_line] <- paste0("  seed_id <- if (is.null(cs$seed_id)) id else cs$seed_id; ", src[seed_line])
eval(parse(text = src), envir = globalenv())
OUTDIR <- FIXTURE_DIR

base <- Filter(function(cs) cs$id == "interventional_direct", CASES)[[1]]
explicit <- base
explicit$id <- "interventional_direct_explicit"
explicit$title <- paste("interventional_direct with the explicitly nested query (co-bounds reference for the implicit",
                        "query, which 1.1.0 mis-completes: deviation D4)")
explicit$effect <- "p{Y(Ay = 1, M(Am = 1)) = 1} - p{Y(Ay = 0, M(Am = 1)) = 1}"
explicit$seed_id <- "interventional_direct"
explicit$cobound_note <- paste(base$cobound_note,
                               "co-bounds fixture: crates/co-bounds/tests/data/interventional_direct_explicit.cobound.")

say("causaloptim %s, rcdd %s", packageVersion("causaloptim"), packageVersion("rcdd"))
for (cs in list(explicit)) {
  r <- process_case(cs)
  say("[ok]   %-32s %-6s |q|=%d |p|=%d terms L/U = %s/%s -> %s", cs$id, r$info$status, r$info$n_q, r$info$n_p,
      r$info$terms_lower, r$info$terms_upper, file.path(OUTDIR, paste0(cs$id, ".expected.json")))
}
