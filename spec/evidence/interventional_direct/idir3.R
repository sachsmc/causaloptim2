# interventional_direct (D4 evidence, step 3 of 3): 1.1.0 on the explicit nesting
# p{Y(Ay = 1, M(Am = 1)) = 1} - p{Y(Ay = 0, M(Am = 1)) = 1}: linear, and its c0 equals the corrected alpha.
# Needs $IDIR_RDS from idir1.R.
suppressPackageStartupMessages({library(causaloptim); library(rcdd)})
IDIR_RDS <- Sys.getenv("IDIR_RDS", file.path(Sys.getenv("TMPDIR", "/tmp"), "idir.rds"))
d <- readRDS(IDIR_RDS)
eff <- "p{Y(Ay = 1, M(Am = 1)) = 1} - p{Y(Ay = 0, M(Am = 1)) = 1}"
cat("check_linear_objective(explicit):", check_linear_objective(d$medmod, eff), "\n")
obj3 <- create_linearcausalproblem(d$medmod, eff)
cat("explicit c0 == correct alpha:", all(obj3$c0[, 1] == d$alpha), "\n")
b3 <- optimize_effect_2(obj3)
cat("upper (explicit):", gsub("\n", " ", b3$bounds["upper"]), "\n")
