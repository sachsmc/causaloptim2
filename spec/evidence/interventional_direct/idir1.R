# interventional_direct (D4 evidence, step 1 of 3): stock causaloptim 1.1.0 on the implicit query
# p{Y(Ay = 1, Am = 1) = 1} - p{Y(Ay = 0, Am = 1) = 1}. Compares the 1.x c0 with the correct alpha of
# Y(Ay = a, M(Am = 1)) and with the "M natural, union over A" hypothesis, and saves the problem to $IDIR_RDS
# (default $TMPDIR/idir.rds) for steps 2 and 3.
# Usage: Rscript spec/evidence/interventional_direct/idir1.R; then idir2.R and idir3.R
suppressPackageStartupMessages({library(causaloptim); library(rcdd)})
IDIR_RDS <- Sys.getenv("IDIR_RDS", file.path(Sys.getenv("TMPDIR", "/tmp"), "idir.rds"))
set.seed(1)
graph <- initialize_graph(graph_from_literal(A -+ Am, A -+ Ay, Ul -+ A, Ul -+ Am, Ul -+ Ay,
                                             Am -+ M, Ay -+ Y, M -+ Y, Ur -+ M, Ur -+ Y))
V(graph)$latent <- c(0, 1,1,1, 0, 0, 1)
cat("vertex order:", names(V(graph)), "\n")
p.vals <- expand.grid(A = 0:1, M = 0:1, Y = 0:1)
respvars <- create_response_function(graph)
cat("Am response functions before restriction:\n")
for (k in seq_along(respvars$Am$values)) cat("  index", respvars$Am$index[k], ":", deparse(respvars$Am$values[[k]]), "\n")
respvars$Ay$index <- respvars$Ay$index[1]; respvars$Ay$values <- respvars$Ay$values[3]
respvars$Am$index <- respvars$Am$index[1]; respvars$Am$values <- respvars$Am$values[3]
cat("Am kept:", deparse(respvars$Am$values[[1]]), " Ay kept:", deparse(respvars$Ay$values[[1]]), "\n")
medmod <- create_causalmodel(respvars = respvars, p.vals = p.vals,
                             prob.form = list(out = c("Y", "M"), cond = c("A")), right.vars = c("M", "Y"))
effectt <- "p{Y(Ay = 1, Am = 1) = 1} - p{Y(Ay = 0, Am = 1) = 1}"
cat("check_linear_objective:", check_linear_objective(medmod, effectt), "\n")
obj <- create_linearcausalproblem(medmod, effectt)
qv <- medmod$data$q.vals
cat("q.vals columns:", names(qv), "\n"); print(head(qv, 3))
cat("\nfind_all_paths(Am -> Y):", deparse(find_all_paths(medmod$data$response_functions, "Am", "Y")), "\n")
cat("find_all_paths(A -> Y): ", deparse(find_all_paths(medmod$data$response_functions, "A", "Y")), "\n")

## correct objective by hand: Y(Ay = a, M(Am = 1))
fM <- respvars$M; fY <- respvars$Y
vars <- obj$variables
lk <- unique(qv[, c("M", "Y", "vars")])
alpha <- sapply(vars, function(v) {
  r <- lk[lk$vars == v, ][1, ]
  m1 <- do.call(fM$values[[which(fM$index == r$M)]], list(Am = 1))
  y <- function(a) do.call(fY$values[[which(fY$index == r$Y)]], list(Ay = a, M = m1))
  y(1) - y(0)
})
## 1.x hypothesis: M at its *natural* value (Am = A), union over A of the indicator sets
hyp <- sapply(c(1, 0), function(a) sapply(vars, function(v) {
  r <- lk[lk$vars == v, ][1, ]
  any(sapply(0:1, function(A) {
    m <- do.call(fM$values[[which(fM$index == r$M)]], list(Am = A))
    do.call(fY$values[[which(fY$index == r$Y)]], list(Ay = a, M = m)) == 1 }))
}))
hyp <- hyp[, 1] - hyp[, 2]
mtype <- function(i) c("never", "complier", "defier", "always")[1 + which(sapply(0:1, function(am) do.call(fM$values[[which(fM$index == i)]], list(Am = am))) == 0)[0]] 
Mdesc <- sapply(fM$index, function(i) paste(sapply(0:1, function(am) do.call(fM$values[[which(fM$index == i)]], list(Am = am))), collapse = ""))
names(Mdesc) <- fM$index
tab <- data.frame(q = vars, M_type = Mdesc[as.character(lk$M[match(vars, lk$vars)])],
                  Y_idx = lk$Y[match(vars, lk$vars)], c0_1x = obj$c0[, 1], alpha_correct = alpha, hyp_union = hyp)
cat("\nM_type is (M(Am=0), M(Am=1)): 00 never, 01 complier, 10 defier, 11 always\n")
print(tab[tab$c0_1x != tab$alpha_correct | tab$alpha_correct != 0 | tab$c0_1x != 0, ], row.names = FALSE)
cat("\n#q where 1.x c0 != correct alpha:", sum(tab$c0_1x != tab$alpha_correct), "of", nrow(tab), "\n")
cat("1.x c0 == union-over-A hypothesis for all q:", all(tab$c0_1x == tab$hyp_union), "\n")
saveRDS(list(obj = obj, alpha = alpha, medmod = medmod), IDIR_RDS)
