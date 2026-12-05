# corpus/tools/cases.R -- the hand-maintained case list of the golden corpus
# (card F3, decision D10: the models of the causaloptim 1.1.0 test suite).
#
# Every case is one bounding problem. Fields:
#   id          file stem of corpus/cases/<id>.{cobound,expected.json}
#   title       one line
#   source      character vector of `file:line` references (paths relative to
#               the causaloptim 1.1.0 checkout, or `refs/...` for the RJ paper)
#   graph       R code that builds the 1.x igraph (evaluated with igraph and
#               causaloptim attached); identical to the code of the source
#   effect      1.x query string (`effectt`)
#   constraints character vector of 1.x constraint strings (NULL if none)
#   prob_form   NULL = what analyze_graph() does (right = left side 0 and
#               observed, cond = left side 1 and observed); otherwise the list
#               passed to create_causalmodel(prob.form = )
#   p_vals      NULL (as analyze_graph) or R code for the p.vals data frame
#   custom_model R code returning the causalmodel (cases that hand-edit the
#               response functions); `g` is the case graph
#   observation NULL (joint regime) or list(regime = "selection", condition = list(S = 1))
#   expect      "ok" (default) or "error"
#   error_stage stage that must fail for expect == "error"
#   error_note  note recorded with the expected error
#   redundant   TRUE: also run create_causalmodel/optimize_effect_2 with redundant = TRUE
#   graph_files test-graphs/* files that must describe the same graph
#   extra_points list(list(label, values (named by 1.x parameter), published))
#   legacy_bounds test-graphs file holding an old 1.x result for the same problem
#   cobound     FALSE if the model cannot be written as .cobound v1 (reason in cobound_note)
#   skip        non-NULL: the case is listed but not run (reason)

SRC_KB   <- "tests/testthat/test-known-bounds.R"
SRC_CERT <- "tests/testthat/test-certification.R"
SRC_LIN  <- "tests/testthat/test-check-linearity.R"
SRC_INEQ <- "tests/testthat/test-inequalities.R"
SRC_PROC <- "tests/testthat/test-processing.R"

ATE <- "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"

G_UNCONF <- "igraph::graph_from_literal(X -+ Y, Ur -+ Y) |> initialize_graph()"
G_CONF   <- "igraph::graph_from_literal(X -+ Y, Ur -+ X, Ur -+ Y) |> initialize_graph()"
G_CONF_X3 <- "local({ b <- igraph::graph_from_literal(X -+ Y, Ur -+ X, Ur -+ Y) |> initialize_graph(); V(b)$nvals <- c(3,2,2); b })"
G_IV     <- "igraph::graph_from_literal(Z -+ X, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ Y) |> initialize_graph()"
G_MED    <- "igraph::graph_from_literal(X -+ Z, Z -+ Y, X -+ Y, Ur -+ Z, Ur -+ Y) |> initialize_graph()"
G_IV_Y3  <- "local({ g <- graph_from_literal(Z -+ X, Ul -+ Z, X -+ Y, Ur -+ X, Ur -+ Y); g <- initialize_graph(g); V(g)$nvals[V(g)$name == 'Y'] <- 3; V(g)$nvals[V(g)$name == 'X'] <- 2; V(g)$nvals[V(g)$name == 'Z'] <- 2; g })"
G_MIV    <- "graph_from_literal(Z1 -+ X, Z2 -+ X, Z2 -+ Z1, Ul -+ Z1, Ul -+ Z2, X -+ Y, Ur -+ X, Ur -+ Y) |> initialize_graph()"
G_RJ_MED <- paste0("local({ b <- igraph::graph_from_literal(X -+ Y, X -+ M, M -+ Y, Ur -+ Y, Ur -+ M); ",
                   "V(b)$leftside <- c(1, 0, 0, 0); V(b)$latent <- c(0, 0, 0, 1); V(b)$nvals <- c(2, 2, 2, 2); ",
                   "E(b)$rlconnect <- c(0, 0, 0, 0, 0); E(b)$edge.monotone <- c(0, 0, 0, 0, 0); b })")
G_IVMED  <- paste0("local({ graph <- graph_from_literal(Z -+ X, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ Y, X -+ M, M -+ Y, Ur -+ M); ",
                   "V(graph)$leftside <- c(1, 0, 0, 1, 0, 0); V(graph)$latent <- c(0, 0, 0, 1, 1, 0); V(graph)$nvals <- c(2, 2, 2, 2, 2, 2); ",
                   "E(graph)$rlconnect <- c(0, 0, 0, 0, 0, 0, 0, 0); E(graph)$edge.monotone <- c(0, 0, 0, 0, 0, 0, 0, 0); graph })")
G_MEDXL  <- "graph_from_literal(X -+ M1, M1 -+ Y, X -+ Y, Ul -+ X, Ur -+ M1, Ur -+ Y) |> initialize_graph()"
G_MR     <- paste0("local({ b <- igraph::graph_from_literal(Z -+ X, X -+ Y, Ur -+ X, Ur -+ Y); ",
                   "V(b)$leftside <- c(1, 0, 0, 0); V(b)$latent <- c(0, 0, 0, 1); V(b)$nvals <- c(3, 2, 2, 2); ",
                   "E(b)$rlconnect <- c(0, 0, 0, 0); E(b)$edge.monotone <- c(0, 0, 0, 0); b })")

MONO2 <- c("Z(X = 1) >= Z(X = 0)",
           "Y(X = 1, Z = 0) >= Y(X = 0, Z = 0)",
           "Y(X = 1, Z = 1) >= Y(X = 0, Z = 1)",
           "Y(X = 0, Z = 1) >= Y(X = 0, Z = 0)",
           "Y(X = 1, Z = 1) >= Y(X = 1, Z = 0)")

# Sjolander (2009) Table IV data, exact (RJ paper section 5.1); keys are 1.x names.
SJOLANDER <- c(p00_0 = "1426/1888", p10_0 = "97/1888", p01_0 = "332/1888", p11_0 = "33/1888",
               p00_1 = "1081/1918", p10_1 = "86/1918", p01_1 = "669/1918", p11_1 = "82/1918")
# Meleady et al. (2003) / Palmer (2011) data (RJ paper section 5.2), exact.
PALMER <- c(p00_0 = "83/100", p10_0 = "11/100", p01_0 = "5/100", p11_0 = "1/100",
            p00_1 = "88/100", p10_1 = "5/100", p01_1 = "6/100", p11_1 = "1/100",
            p00_2 = "72/100", p10_2 = "20/100", p01_2 = "5/100", p11_2 = "3/100")

rj_med_points <- function(lo, hi) list(list(label = "Sjolander (2009) Table IV (RJ paper 5.1)",
                                            values = SJOLANDER, published = list(lower = lo, upper = hi, digits = 2L)))

CASES <- list(

  list(id = "unconfounded_xy", title = "Unconfounded X -> Y (ATE)",
       source = paste0(SRC_KB, ":8"), graph = G_UNCONF, effect = ATE,
       graph_files = "test-graphs/simple-unconfounded.RData"),

  list(id = "confounded_xy", title = "Confounded binary X -> Y (ATE): Manski bounds",
       source = c(paste0(SRC_KB, ":26"), paste0(SRC_CERT, ":42"), paste0(SRC_INEQ, ":18"),
                  "vignettes/example-code.Rmd:30", "vignettes/certification.Rmd:90"),
       graph = G_CONF, effect = ATE, graph_files = "test-graphs/simple-confounded.RData", redundant = TRUE),

  list(id = "confounded_x3_2v0", title = "Confounded X -> Y with a 3-level exposure, Y(X = 2) - Y(X = 0)",
       source = c(paste0(SRC_KB, ":40"), paste0(SRC_CERT, ":86"), paste0(SRC_PROC, ":11"), "vignettes/example-code.Rmd:34"),
       graph = G_CONF_X3, effect = "p{Y(X = 2) = 1} - p{Y(X = 0) = 1}"),

  list(id = "confounded_x3_1v0", title = "Confounded X -> Y with a 3-level exposure, Y(X = 1) - Y(X = 0)",
       source = "vignettes/example-code.Rmd:30", graph = G_CONF_X3, effect = ATE),

  list(id = "confounded_x3_2v1", title = "Confounded X -> Y with a 3-level exposure, Y(X = 2) - Y(X = 1)",
       source = "vignettes/example-code.Rmd:38", graph = G_CONF_X3, effect = "p{Y(X = 2) = 1} - p{Y(X = 1) = 1}"),

  list(id = "iv_ate", title = "Instrumental variable Z -> X -> Y (ATE): Balke-Pearl bounds",
       source = c(paste0(SRC_KB, ":59"), paste0(SRC_CERT, ":107"), paste0(SRC_CERT, ":166"), paste0(SRC_INEQ, ":8"),
                  "vignettes/certification.Rmd:201", "refs/jonzon2023-rjournal.md:345"),
       graph = G_IV, effect = ATE, graph_files = "test-graphs/instrument.RData", redundant = TRUE,
       extra_points = list(list(label = "violates the instrumental inequalities (test-certification.R:169-176)",
                                values = c(p00_0 = "1", p00_1 = "0", p10_0 = "0", p10_1 = "0",
                                           p01_0 = "0", p01_1 = "1", p11_0 = "0", p11_1 = "0"),
                                violates_constraints = TRUE))),

  list(id = "iv_monotone", title = "Instrumental variable with monotonicity X(Z = 1) >= X(Z = 0)",
       source = c(paste0(SRC_KB, ":85"), "vignettes/shinyapp.Rmd:30", "tests/testthat/test-server.R:1173"),
       graph = G_IV, effect = ATE, constraints = "X(Z = 1) >= X(Z = 0)"),

  list(id = "iv_complier_defier", title = "Instrumental variable: compliers minus defiers",
       source = paste0(SRC_KB, ":98"), graph = G_IV,
       effect = "p{X(Z = 1) = 1; X(Z = 0) = 0} - p{X(Z = 1) = 0; X(Z = 0) = 1}"),

  list(id = "iv_treated_nonlinear", title = "Instrumental variable: effect among the treated (not linear in the DAG)",
       source = c(paste0(SRC_KB, ":112"), paste0(SRC_KB, ":116")), graph = G_IV,
       effect = "p{Y(X = 1) = 1; X = 1} - p{Y(X = 0) = 1; X = 1}",
       expect = "error", error_stage = "create_linearcausalproblem",
       error_note = "1.x correctly rejects this query: the objective is not linear under the DAG (the test expects an error)."),

  list(id = "med_total", title = "Mediator X -> Z -> Y, total effect p{Y(Z(X = 1), X = 1) = 1}",
       source = paste0(SRC_KB, ":143"), graph = G_MED, effect = "p{Y(Z(X = 1), X = 1) = 1}",
       graph_files = "test-graphs/mediator.RData"),

  list(id = "med_total_alt", title = "Mediator X -> Z -> Y, total effect written p{Y(X = 1, Z(X = 1)) = 1}",
       source = paste0(SRC_KB, ":155"), graph = G_MED, effect = "p{Y(X = 1, Z(X = 1)) = 1}"),

  list(id = "med_cde", title = "Mediator: controlled direct effect at Z = 0",
       source = c(paste0(SRC_KB, ":169"), paste0(SRC_CERT, ":210"), "vignettes/certification.Rmd:297"),
       graph = G_MED, effect = "p{Y(X = 1, Z = 0) = 1} - p{Y(X = 0, Z = 0) = 1}"),

  list(id = "med_cde_mono", title = "Mediator: controlled direct effect at Z = 0 under five monotonicity constraints",
       source = paste0(SRC_KB, ":193"), graph = G_MED,
       effect = "p{Y(X = 1, Z = 0) = 1} - p{Y(X = 0, Z = 0) = 1}", constraints = MONO2),

  list(id = "med_nde", title = "Mediator: natural direct effect p{Y(X = 1, Z(X = 0)) = 1} - p{Y(X = 0, Z(X = 0)) = 1}",
       source = paste0(SRC_KB, ":211"), graph = G_MED,
       effect = "p{Y(X = 1, Z(X = 0)) = 1} - p{Y(X = 0, Z(X = 0)) = 1}"),

  list(id = "med_nde_mono", title = "Mediator: natural direct effect under five monotonicity constraints",
       source = paste0(SRC_KB, ":223"), graph = G_MED,
       effect = "p{Y(X = 1, Z(X = 0)) = 1} - p{Y(X = 0, Z(X = 0)) = 1}", constraints = MONO2),

  list(id = "med_nde_arvid", title = "Mediator: natural direct effect with Z(X=0) <= Z(X=1) (Sjolander 2009)",
       source = paste0(SRC_KB, ":239"), graph = G_MED,
       effect = "p{Y(X = 1, Z(X = 0)) = 1} - p{Y(X = 0, Z(X = 0)) = 1}", constraints = "Z(X=0)<=Z(X=1)"),

  list(id = "two_ivs", title = "Two instruments Z1, Z2 (Z2 -> Z1) for X -> Y (ATE)",
       source = c(paste0(SRC_KB, ":265"), "vignettes/example-code.Rmd:55", "vignettes/vertexenum-speed.Rmd:71"),
       graph = G_MIV, effect = ATE, graph_files = "test-graphs/multi-instrument-graph.rds",
       legacy_bounds = "test-graphs/MIV-bounds-result.RData"),

  list(id = "ods_case_control", title = "Outcome-dependent sampling (case-control), X -> Y -> S, S = 1",
       source = c(paste0(SRC_KB, ":379"), paste0(SRC_KB, ":381")),
       graph = "initialize_graph(graph_from_literal(X -+ Y, Y -+ S, Ur -+ X, Ur -+ Y, Ur -+ S))", effect = ATE,
       prob_form = list(out = c("X", "Y", "S"), cond = NULL), p_vals = "expand.grid(X = 0:1, Y = 0:1, S = 1)",
       observation = list(regime = "selection", condition = list(S = 1L))),

  list(id = "ods_iv", title = "IV with outcome-dependent sampling, Z -> X -> Y -> S, S = 1",
       source = c(paste0(SRC_KB, ":390"), paste0(SRC_KB, ":392")),
       graph = "initialize_graph(graph_from_literal(Z -+ X, X -+ Y, Y -+ S, Ur -+ X, Ur -+ Y, Ur -+ S))", effect = ATE,
       prob_form = list(out = c("X", "Y", "S"), cond = "Z"), p_vals = "expand.grid(X = 0:1, Y = 0:1, S = 1, Z = 0:1)",
       observation = list(regime = "selection", condition = list(S = 1L))),

  list(id = "iv_y3_true", title = "IV with a 3-level outcome (Sina's problem), effect as intended",
       source = c(paste0(SRC_KB, ":425")), graph = G_IV_Y3,
       effect = "p{Y(X=1)=1} - p{Y(X=0)=1} + p{Y(X=1)=2} - p{Y(X=0)=2} + p{Y(X=1)=2} - p{Y(X=0)=2} "),

  list(id = "iv_y3_eff1", title = "IV with a 3-level outcome, effect with the positive terms first",
       source = c(paste0(SRC_KB, ":428")), graph = G_IV_Y3,
       effect = "p{Y(X=1)=1} + p{Y(X=1)=2} + p{Y(X=1)=2} - p{Y(X=0)=1} - p{Y(X=0)=2} - p{Y(X=0)=2} "),

  list(id = "iv_y3_eff2", title = "IV with a 3-level outcome, effect with the repeated terms last",
       source = c(paste0(SRC_KB, ":431")), graph = G_IV_Y3,
       effect = "p{Y(X=1)=1} - p{Y(X=0)=1} + p{Y(X=1)=2} + p{Y(X=1)=2} - p{Y(X=0)=2} - p{Y(X=0)=2} "),

  list(id = "iv_contaminated", title = "Contaminated IV (Z -> Y direct): p{Y(X = 1) = 1} is not linear",
       source = paste0(SRC_LIN, ":12"),
       graph = "initialize_graph(graph_from_literal(Z -+ X, X -+ Y, Ur -+ X, Z -+ Y, Ur -+ Y))",
       effect = "p{Y(X = 1) = 1}",
       prob_form = list(out = c("X", "Y"), cond = "Z"), p_vals = "expand.grid(Z = 0:1, X = 0:1, Y = 0:1)",
       expect = "error", error_stage = "create_linearcausalproblem",
       error_note = "1.x correctly rejects this query: check_linear_objective() is FALSE for the contaminated IV (the test expects FALSE)."),

  list(id = "iv_yx_order", title = "Regular IV with the right-hand variables in the order (Y, X): p{Y(X = 1) = 1}",
       source = paste0(SRC_LIN, ":27"),
       graph = "initialize_graph(graph_from_literal(Z -+ X, X -+ Y, Ur -+ X, Ur -+ Y))",
       effect = "p{Y(X = 1) = 1}",
       prob_form = list(out = c("Y", "X"), cond = "Z"), p_vals = "expand.grid(Z = 0:1, X = 0:1, Y = 0:1)"),

  list(id = "interventional_direct", title = "Interventional direct effects with latent arm variables Am, Ay (hand-edited response functions)",
       source = c(paste0(SRC_LIN, ":57"), paste0(SRC_LIN, ":65")),
       graph = paste0("local({ graph <- initialize_graph(graph_from_literal(A -+ Am, A -+ Ay, Ul -+ A, Ul -+ Am, Ul -+ Ay, ",
                      "Am -+ M, Ay -+ Y, M -+ Y, Ur -+ M, Ur -+ Y)); V(graph)$latent <- c(0, 1,1,1, 0, 0, 1); graph })"),
       effect = "p{Y(Ay = 1, Am = 1) = 1} - p{Y(Ay = 0, Am = 1) = 1}",
       custom_model = paste0("local({ graph <- g; p.vals <- expand.grid(A = 0:1, M = 0:1, Y = 0:1); respvars <- create_response_function(graph); ",
                             "respvars$Ay$index <- respvars$Ay$index[1]; respvars$Ay$values <- respvars$Ay$values[3]; ",
                             "respvars$Am$index <- respvars$Am$index[1]; respvars$Am$values <- respvars$Am$values[3]; ",
                             "create_causalmodel(respvars = respvars, p.vals = p.vals, prob.form = list(out = c('Y', 'M'), cond = c('A')), right.vars = c('M', 'Y')) })"),
       cobound = FALSE,
       cobound_note = paste("The model has latent response variables Am and Ay with restricted response functions (Am = A, Ay = A);",
                            ".cobound v1 declares observed variables only, so it cannot be written. The 1.x data are still recorded.")),

  list(id = "mr_ternary_iv", title = "Mendelian randomization: ternary instrument Z, binary X and Y (RJ paper 5.2)",
       source = c("refs/jonzon2023-rjournal.md:969", paste0(SRC_PROC, ":25")), graph = G_MR, effect = ATE,
       extra_points = list(list(label = "Meleady et al. (2003) / Palmer (2011) data (RJ paper 5.2)", values = PALMER,
                                published = list(lower = -0.09, upper = 0.74, digits = 2L)))),

  list(id = "rj_med_cde0", title = "RJ paper 5.1: controlled direct effect CDE(0)",
       source = "refs/jonzon2023-rjournal.md:874", graph = G_RJ_MED,
       effect = "p{Y(M = 0, X = 1) = 1}- p{Y(M = 0, X = 0) = 1}", extra_points = rj_med_points(-0.20, 0.39)),

  list(id = "rj_med_cde1", title = "RJ paper 5.1: controlled direct effect CDE(1)",
       source = "refs/jonzon2023-rjournal.md:874", graph = G_RJ_MED,
       effect = "p{Y(M = 1, X = 1) = 1}- p{Y(M = 1, X = 0) = 1}", extra_points = rj_med_points(-0.78, 0.63)),

  list(id = "rj_med_nde0", title = "RJ paper 5.1: natural direct effect NDE(0)",
       source = c("refs/jonzon2023-rjournal.md:874", "tests/testthat/test-server.R:1292"), graph = G_RJ_MED,
       effect = "p{Y(M(X = 0), X = 1) = 1} - p{Y(M(X = 0), X = 0) = 1}", extra_points = rj_med_points(-0.07, 0.56)),

  list(id = "rj_med_nde1", title = "RJ paper 5.1: natural direct effect NDE(1)",
       source = "refs/jonzon2023-rjournal.md:874", graph = G_RJ_MED,
       effect = "p{Y(M(X = 1), X = 1) = 1} - p{Y(M(X = 1), X = 0) = 1}", extra_points = rj_med_points(-0.55, 0.09)),

  list(id = "hyperarc_iv", title = "Hyperarc vignette: X1 -> X2 -> X3 with X2, X3 confounded, p{X3(X2 = 1) = 1}",
       source = c("vignettes/hyperarc-example.Rmd:69", "vignettes/hyperarc-example.Rmd:192"),
       graph = "graph_from_literal(X1 -+ X2, X2 -+ X3, Ur -+ X2:X3) |> initialize_graph()",
       effect = "p{X3(X2 = 1) = 1}"),

  list(id = "iv_z4", title = "Single 4-level instrument for X -> Y (ATE)",
       source = "vignettes/example-code.Rmd:83",
       graph = paste0("local({ b3 <- graph_from_literal(Z3 -+ X, Ul -+ Z3, X -+ Y, Ur -+ X, Ur -+ Y); ",
                      "V(b3)$leftside <- c(1, 0, 1, 0, 0); V(b3)$latent <- c(0, 0, 1, 0, 1); V(b3)$nvals <- c(4, 2, 2, 2, 2); ",
                      "E(b3)$rlconnect <- c(0, 0,  0, 0, 0); E(b3)$edge.monotone <- c(0, 0, 0, 0, 0); b3 })"),
       effect = ATE),

  list(id = "iv_single_z1", title = "Single binary instrument written Z1 (Ul -> Z1), ATE",
       source = "vignettes/example-code.Rmd:69",
       graph = paste0("local({ b2 <- graph_from_literal(Z1 -+ X, Ul -+ Z1, X -+ Y, Ur -+ X, Ur -+ Y); ",
                      "V(b2)$leftside <- c(1, 0, 1, 0, 0); V(b2)$latent <- c(0, 0, 1, 0, 1); V(b2)$nvals <- c(2, 2, 2, 2, 2); ",
                      "E(b2)$rlconnect <- c(0, 0,  0, 0, 0); E(b2)$edge.monotone <- c(0, 0, 0, 0, 0); b2 })"),
       effect = ATE),

  list(id = "meas_error_outcome", title = "Measurement error in the outcome: X -> Y -> Y2 with latent Y",
       source = "vignettes/example-code.Rmd:266",
       graph = paste0("local({ b <- graph_from_literal(Ul -+ X -+ Y -+ Y2, Ur -+ Y, Ur -+ Y2); V(b)$leftside <- c(1, 1, 0, 0, 0); ",
                      "V(b)$latent <- c(1, 0, 1, 0, 1); V(b)$nvals <- c(2, 2, 2, 2, 2); E(b)$rlconnect <- c(0, 0, 0, 0, 0); ",
                      "E(b)$edge.monotone <- c(0, 0, 0, 0, 0); b })"),
       effect = ATE, constraints = "Y2(Y = 1) >= Y2(Y = 0)",
       cobound = FALSE,
       cobound_note = paste("The outcome Y is latent (it has an observed parent X and the observed child Y2); .cobound v1 declares",
                            "observed variables only, so it cannot be written. The 1.x data are still recorded.")),

  # ---- the two known 1.x path-completion failures and their explicit equivalents
  list(id = "iv_med_implicit", title = "IV + mediator, p{Y(X = 1) = 1} (path-completion failure in 1.x)",
       source = c(paste0(SRC_PROC, ":33"), "spec/query-language.md section 5.6"), graph = G_IVMED, effect = "p{Y(X = 1) = 1}",
       expect = "error", error_stage = "create_linearcausalproblem",
       error_note = "1.x path-completion inconsistency; 2.0 must succeed"),

  list(id = "iv_med_explicit", title = "IV + mediator, explicitly nested p{Y(M(X = 1), X = 1) = 1}",
       source = c(paste0(SRC_PROC, ":33"), "spec/query-language.md section 5.6"), graph = G_IVMED, effect = "p{Y(M(X = 1), X = 1) = 1}"),

  list(id = "med_xleft_implicit", title = "Mediator with X on the left, p{Y(X = 1) = 1} (path-completion failure in 1.x)",
       source = c(paste0(SRC_KB, ":334"), "spec/query-language.md section 5.6"), graph = G_MEDXL, effect = "p{Y(X = 1) = 1}",
       expect = "error", error_stage = "create_linearcausalproblem",
       error_note = "1.x path-completion inconsistency; 2.0 must succeed"),

  list(id = "med_xleft_explicit", title = "Mediator with X on the left, explicitly nested p{Y(M1(X = 1), X = 1) = 1}",
       source = c(paste0(SRC_KB, ":334"), "spec/query-language.md section 5.6"), graph = G_MEDXL, effect = "p{Y(M1(X = 1), X = 1) = 1}"),

  # ---- listed but not run: a stretch problem (not an analyze_graph call in the 1.1.0 tests)
  list(id = "chain_m1m2_stretch", title = "X -> M1 -> M2 -> Y with X -> M2, X -> Y, M1 -> Y (stretch problem)",
       source = paste0(SRC_KB, ":302"),
       graph = paste0("graph_from_literal(X -+ Y, Ul -+ X, X -+ M1, X -+ M2, M1 -+ Y, M2 -+ Y, Ur -+ M1, Ur -+ M2, Ur -+ Y, M1 -+ M2) |> initialize_graph()"),
       effect = "p{Y(X = 1, M1 = 1, M2(X = 1, M1 = 1)) = 1}",
       skip = paste("graph b2 of 'Missing paths filling in works properly' (the test only parses the query). Measured with 1.1.0 on 2026-12-05:",
                    "|q| = 16384, analyze_graph 98 s, optimize_effect_2 35 s, point-identified (1 lower and 1 upper term). Kept out of the corpus",
                    "(about 6 MB of exact data); candidate for the P1 stretch suite."))
)

# ------------------------------------------------------------------ coverage
# Every test_that block (tests) or code line (vignettes) that calls
# analyze_graph(), create_causalmodel() or create_linearcausalproblem(),
# mapped to case ids. Key: <file>:<line of test_that( or of the call>.
# extract.R scans the sources and fails if this table and the scan disagree.
COVERAGE <- list(
  # test-known-bounds.R
  "tests/testthat/test-known-bounds.R:1"   = c("unconfounded_xy"),
  "tests/testthat/test-known-bounds.R:20"  = c("confounded_xy", "confounded_x3_2v0"),
  "tests/testthat/test-known-bounds.R:49"  = c("iv_ate", "iv_monotone", "iv_complier_defier", "iv_treated_nonlinear"),
  "tests/testthat/test-known-bounds.R:129" = c("med_total", "med_total_alt", "med_cde", "med_cde_mono", "med_nde", "med_nde_mono", "med_nde_arvid"),
  "tests/testthat/test-known-bounds.R:251" = c("two_ivs"),
  "tests/testthat/test-known-bounds.R:371" = c("ods_case_control", "ods_iv"),
  "tests/testthat/test-known-bounds.R:403" = c("iv_y3_true", "iv_y3_eff1", "iv_y3_eff2"),
  # test-certification.R
  "tests/testthat/test-certification.R:39"  = c("confounded_xy"),
  "tests/testthat/test-certification.R:82"  = c("confounded_x3_2v0"),
  "tests/testthat/test-certification.R:103" = c("iv_ate"),
  "tests/testthat/test-certification.R:162" = c("iv_ate"),
  "tests/testthat/test-certification.R:206" = c("med_cde"),
  "tests/testthat/test-certification.R:251" = c("confounded_xy"),
  # test-check-linearity.R, test-inequalities.R, test-processing.R
  "tests/testthat/test-check-linearity.R:1"  = c("iv_contaminated", "iv_yx_order"),
  "tests/testthat/test-check-linearity.R:38" = c("interventional_direct"),
  "tests/testthat/test-inequalities.R:1"     = c("iv_ate", "confounded_xy"),
  "tests/testthat/test-processing.R:1"       = c("confounded_x3_2v0", "mr_ternary_iv"),
  # vignettes (code lines)
  "vignettes/example-code.Rmd:30"  = c("confounded_x3_1v0"),
  "vignettes/example-code.Rmd:34"  = c("confounded_x3_2v0"),
  "vignettes/example-code.Rmd:38"  = c("confounded_x3_2v1"),
  "vignettes/example-code.Rmd:55"  = c("two_ivs"),
  "vignettes/example-code.Rmd:69"  = c("iv_single_z1"),
  "vignettes/example-code.Rmd:83"  = c("iv_z4"),
  "vignettes/example-code.Rmd:266" = c("meas_error_outcome"),
  "vignettes/hyperarc-example.Rmd:69"  = c("hyperarc_iv"),
  "vignettes/hyperarc-example.Rmd:192" = c("hyperarc_iv"),
  "vignettes/shinyapp.Rmd:30"          = c("iv_monotone"),
  "vignettes/vertexenum-speed.Rmd:71"  = c("two_ivs"),
  "vignettes/certification.Rmd:90"  = c("confounded_xy"),
  "vignettes/certification.Rmd:201" = c("iv_ate"),
  "vignettes/certification.Rmd:297" = c("med_cde")
)

# RJ-paper code (refs/ is not in the repository, so these are mapped by hand).
COVERAGE_RJ <- list(
  "refs/jonzon2023-rjournal.md:345" = c("iv_ate"),
  "refs/jonzon2023-rjournal.md:874" = c("rj_med_cde0", "rj_med_cde1", "rj_med_nde0", "rj_med_nde1"),
  "refs/jonzon2023-rjournal.md:969" = c("mr_ternary_iv")
)

# Blocks that do not call the three functions but exercise corpus models
# (informational; listed in coverage.md, not checked by the scan).
COVERAGE_INDIRECT <- list(
  list(key = "tests/testthat/test-known-bounds.R:299", desc = "Missing paths filling in works properly",
       note = "parse_effect()/list_to_path() only; the graph of b1 and the query p{Y(X = 1) = 1} are the case med_xleft_implicit (and its explicit nesting med_xleft_explicit).",
       cases = c("med_xleft_implicit", "med_xleft_explicit")),
  list(key = "tests/testthat/test-processing.R:1 (graph at :33 and :60)", desc = "text processing, get_default_effect() on the IV + mediator graph",
       note = "no analyze_graph call for this graph; it is the case iv_med_implicit / iv_med_explicit.",
       cases = c("iv_med_implicit", "iv_med_explicit")),
  list(key = "tests/testthat/test-server.R:894", desc = "Classic Balke-Pearl works 2 (shiny testServer; optimizeGraph() calls analyze_graph internally)",
       note = "IV graph with explicit leftside, ATE.", cases = "iv_ate"),
  list(key = "tests/testthat/test-server.R:1173", desc = "Classic Balke-Pearl works with monotone IV (optimizeGraph())",
       note = "IV graph, ATE, constraint X(Z = 1) >= X(Z = 0).", cases = "iv_monotone"),
  list(key = "tests/testthat/test-server.R:1854", desc = "Natural direct effect works (optimizeGraph())",
       note = "graph X -> Y, X -> M, M -> Y, Ur -> M, Y with X on the left; effect p{Y(M(X = 0), X = 1) = 1} - p{Y(M(X = 0), X = 0) = 1}.",
       cases = "rj_med_nde0")
)
