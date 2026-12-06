# Exit status 0 if causaloptim (1.x) is installed (crates/co-bounds/tests/export.rs).
quit(status = if (requireNamespace("causaloptim", quietly = TRUE)) 0L else 1L)
