# Extract the causaloptim 1.1.0 side assignments (`leftside`) of the test-suite and vignette
# models, for the side-assignment report of card E2 (spec/reports/side-assignment.md).
#
# Usage (from the repository root):
#   Rscript crates/co-model/tools/onex_side_cases.R crates/co-model/tests/data/onex_side_cases.json
#
# Each graph is built exactly as in the cited 1.x source: graph_from_literal() followed by
# initialize_graph() (which derives `leftside` from the children of Ur), or with the explicit
# `leftside`/`nvals` vectors of the source. 1.x latent vertices become latent sets: the observed
# children of each latent vertex with at least two observed children form one set (a latent
# with a single child is just that variable's own error term). The top-level outcome variables
# of every query are read with causaloptim:::parse_effect (the names of each atomic term).
#
# The golden corpus of card F3 does not exist yet; when it lands, its .cobound files are
# loaded by crates/co-model/tests/corpus.rs automatically and this list can be cross-checked.

suppressMessages({
    library(causaloptim)
    library(igraph)
    library(jsonlite)
})

TKB <- "tests/testthat/test-known-bounds.R"
TCE <- "tests/testthat/test-certification.R"
TCL <- "tests/testthat/test-check-linearity.R"
TPR <- "tests/testthat/test-processing.R"
TSV <- "tests/testthat/test-server.R"
VEX <- "vignettes/example-code.Rmd"
VHA <- "vignettes/hyperarc-example.Rmd"
VCE <- "vignettes/certification.Rmd"

ATE <- "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"

set_attrs <- function(g, leftside = NULL, nvals = NULL) {
    if (!is.null(leftside)) V(g)$leftside <- leftside
    if (!is.null(nvals)) V(g)$nvals <- nvals
    initialize_graph(g)
}

cases <- list(
    list(id = "unconfounded-xy", sources = paste0(TKB, ":5"),
         build = function() initialize_graph(graph_from_literal(X -+ Y, Ur -+ Y)),
         queries = ATE),
    list(id = "confounded-xy", sources = c(paste0(TKB, ":23"), paste0(TCE, ":41"), paste0(TPR, ":5"),
                                           paste0(VCE, ":89"), paste0(VEX, ":27")),
         build = function() initialize_graph(graph_from_literal(X -+ Y, Ur -+ X, Ur -+ Y)),
         queries = ATE),
    list(id = "confounded-xy-ternary-x", sources = c(paste0(TKB, ":37"), paste0(TPR, ":8")),
         build = function() {
             g <- initialize_graph(graph_from_literal(X -+ Y, Ur -+ X, Ur -+ Y))
             V(g)$nvals <- c(3, 2, 2)
             g
         },
         queries = "p{Y(X = 2) = 1} - p{Y(X = 0) = 1}"),
    list(id = "iv", sources = c(paste0(TKB, ":55"), paste0(TCE, ":105"), paste0(TCL, ":22"),
                                paste0(VCE, ":200"), paste0(TSV, ":595")),
         build = function() initialize_graph(graph_from_literal(Z -+ X, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ Y)),
         queries = c(ATE,
                     "p{X(Z = 1) = 1; X(Z = 0) = 0} - p{X(Z = 1) = 0; X(Z = 0) = 1}",
                     "p{Y(X = 1) = 1; X = 1} - p{Y(X = 0) = 1; X = 1}")),
    list(id = "iv-ternary-z", sources = c(paste0(TPR, ":19"), paste0(TSV, ":458")),
         build = function() set_attrs(graph_from_literal(X -+ Y, Ur -+ X, Ur -+ Y, Z -+ X, Ul -+ Z),
                                      leftside = c(0, 0, 0, 1, 1), nvals = c(2, 2, 2, 3, 2)),
         queries = ATE),
    list(id = "iv-ternary-y", sources = paste0(TKB, ":405"),
         build = function() {
             g <- initialize_graph(graph_from_literal(Z -+ X, Ul -+ Z, X -+ Y, Ur -+ X, Ur -+ Y))
             V(g)$nvals[V(g)$name == "Y"] <- 3
             g
         },
         queries = "p{Y(X=1)=1} - p{Y(X=0)=1} + p{Y(X=1)=2} - p{Y(X=0)=2} + p{Y(X=1)=2} - p{Y(X=0)=2}"),
    list(id = "iv-contaminated", sources = paste0(TCL, ":4"),
         build = function() initialize_graph(graph_from_literal(Z -+ X, X -+ Y, Ur -+ X, Z -+ Y, Ur -+ Y)),
         queries = "p{Y(X = 1) = 1}"),
    list(id = "mediator", sources = c(paste0(TKB, ":137"), paste0(TCE, ":208"), paste0(VCE, ":296")),
         build = function() initialize_graph(graph_from_literal(X -+ Z, Z -+ Y, X -+ Y, Ur -+ Z, Ur -+ Y)),
         queries = c("p{Y(Z(X = 1), X = 1) = 1}",
                     "p{Y(X = 1, Z(X = 1)) = 1}",
                     "p{Y(X = 1, Z = 0) = 1} - p{Y(X = 0, Z = 0) = 1}",
                     "p{Y(X = 1, Z(X = 0)) = 1} - p{Y(X = 0, Z(X = 0)) = 1}")),
    list(id = "mediation-x-left", sources = c(paste0(TSV, ":378"), paste0(TSV, ":1298")),
         build = function() set_attrs(graph_from_literal(X -+ Y, X -+ M, M -+ Y, Ul -+ X, Ur -+ M, Ur -+ Y),
                                      leftside = c(1, 0, 0, 1, 0)),
         queries = c("p{Y(M(X = 1, X = 1))=1} - p{Y(M(X = 0, X = 0))=1}",
                     "p{Y(M = 0, X = 1) = 1} - p{Y(M = 0, X = 0) = 1}",
                     "p{Y(M(X = 0), X = 1) = 1} - p{Y(M(X = 0), X = 0) = 1}",
                     "p{Y(M = 1)=1} - p{Y(M = 0)=1}")),
    list(id = "two-ivs", sources = c(paste0(TKB, ":255"), paste0(VEX, ":47")),
         build = function() initialize_graph(graph_from_literal(Z1 -+ X, Z2 -+ X, Z2 -+ Z1, Ul -+ Z1, Ul -+ Z2,
                                                                X -+ Y, Ur -+ X, Ur -+ Y)),
         queries = ATE),
    list(id = "two-ternary-ivs", sources = paste0(TSV, ":365"),
         build = function() set_attrs(graph_from_literal(Z1 -+ Z2, Z1 -+ X, Z2 -+ X, X -+ Y,
                                                         Ul -+ Z1, Ul -+ Z2, Ur -+ X, Ur -+ Y),
                                      leftside = c(1, 1, 0, 0, 1, 0), nvals = c(3, 3, 2, 2, 2, 2)),
         queries = c("p{Y(X = 1)=1} - p{Y(X = 0)=1}",
                     "p{X(Z2(Z1 = 1, Z1 = 1))=1} - p{X(Z2(Z1 = 0, Z1 = 0))=1}",
                     "p{Y(X(Z2 = 1))=1} - p{Y(X(Z2 = 0))=1}")),
    list(id = "two-mediators-x-left", sources = paste0(TKB, ":302"),
         build = function() initialize_graph(graph_from_literal(X -+ Y, Ul -+ X, X -+ M1, X -+ M2, M1 -+ Y, M2 -+ Y,
                                                                Ur -+ M1, Ur -+ M2, Ur -+ Y, M1 -+ M2)),
         queries = "p{Y(X = 1, M1 = 1, M2(X = 1, M1 = 1)) = 1}"),
    list(id = "one-mediator-x-left", sources = paste0(TKB, ":334"),
         build = function() initialize_graph(graph_from_literal(X -+ M1, M1 -+ Y, X -+ Y, Ul -+ X, Ur -+ M1, Ur -+ Y)),
         queries = "p{Y(X = 1) = 1}"),
    list(id = "ods-case-control", sources = paste0(TKB, ":376"),
         build = function() initialize_graph(graph_from_literal(X -+ Y, Y -+ S, Ur -+ X, Ur -+ Y, Ur -+ S)),
         queries = ATE),
    list(id = "ods-iv", sources = paste0(TKB, ":387"),
         build = function() initialize_graph(graph_from_literal(Z -+ X, X -+ Y, Y -+ S, Ur -+ X, Ur -+ Y, Ur -+ S)),
         queries = ATE),
    list(id = "iv-mediator", sources = c(paste0(TPR, ":33"), paste0(TPR, ":60")),
         build = function() set_attrs(graph_from_literal(Z -+ X, X -+ Y, Ul -+ Z, Ur -+ X, Ur -+ Y, X -+ M, M -+ Y, Ur -+ M),
                                      leftside = c(1, 0, 0, 1, 0, 0)),
         queries = "p{Y(M(X = 1), X = 1) = 1} - p{Y(M(X = 0), X = 0) = 1}"),
    list(id = "single-iv-vignette", sources = paste0(VEX, ":59"),
         build = function() set_attrs(graph_from_literal(Z1 -+ X, Ul -+ Z1, X -+ Y, Ur -+ X, Ur -+ Y),
                                      leftside = c(1, 0, 1, 0, 0)),
         queries = ATE),
    list(id = "quaternary-iv-vignette", sources = paste0(VEX, ":73"),
         build = function() set_attrs(graph_from_literal(Z3 -+ X, Ul -+ Z3, X -+ Y, Ur -+ X, Ur -+ Y),
                                      leftside = c(1, 0, 1, 0, 0), nvals = c(4, 2, 2, 2, 2)),
         queries = ATE),
    list(id = "measurement-error", sources = paste0(VEX, ":259"),
         build = function() set_attrs(graph_from_literal(Ul -+ X -+ Y -+ Y2, Ur -+ Y, Ur -+ Y2),
                                      leftside = c(1, 1, 0, 0, 0)),
         queries = ATE),
    list(id = "hyperarc-chain", sources = c(paste0(VHA, ":43"), paste0(VHA, ":193")),
         build = function() initialize_graph(graph_from_literal(X1 -+ X2, X2 -+ X3, Ur -+ X2:X3)),
         queries = "p{X3(X2 = 1) = 1}")
)

excluded <- list(
    list(id = "interventional-direct-effects", sources = paste0(TCL, ":41"),
         reason = paste("Am and Ay are latent vertices with an observed parent (A -> Am, A -> Ay):",
                        "a latent mediator, not a root common cause, so not representable as .cobound",
                        "latent sets. The test also overrides response functions by hand."))
)

outcomes_of <- function(q) {
    pe <- causaloptim:::parse_effect(q)
    sort(unique(unlist(lapply(pe$vars, names))))
}

convert <- function(case) {
    g <- case$build()
    nm <- V(g)$name
    lat <- V(g)$latent == 1
    obs <- nm[!lat]
    el <- as_edgelist(g, names = TRUE)
    obs_edges <- el[el[, 1] %in% obs & el[, 2] %in% obs, , drop = FALSE]
    latent_sets <- list()
    for (u in nm[lat]) {
        if (length(neighbors(g, u, mode = "in")) > 0) stop("latent with a parent: ", case$id, " ", u)
        ch <- names(neighbors(g, u, mode = "out"))
        if (any(ch %in% nm[lat])) stop("latent with a latent child: ", case$id)
        if (length(ch) >= 2) latent_sets[[length(latent_sets) + 1]] <- list(name = u, members = sort(ch))
    }
    left <- sort(obs[V(g)$leftside[!lat] == 1])
    right <- sort(obs[V(g)$leftside[!lat] == 0])
    list(
        id = case$id,
        sources = as.list(case$sources),
        variables = lapply(seq_along(obs), function(i) list(name = obs[i], levels = V(g)$nvals[!lat][i])),
        edges = lapply(seq_len(nrow(obs_edges)), function(i) list(from = obs_edges[i, 1], to = obs_edges[i, 2])),
        latent_sets = latent_sets,
        onex_left = as.list(left),
        onex_right = as.list(right),
        queries = lapply(case$queries, function(q) list(query = q, outcomes = as.list(outcomes_of(q))))
    )
}

args <- commandArgs(trailingOnly = TRUE)
out <- if (length(args) >= 1) args[[1]] else "onex_side_cases.json"
res <- list(
    generator = "crates/co-model/tools/onex_side_cases.R",
    causaloptim_version = as.character(packageVersion("causaloptim")),
    cases = lapply(cases, convert),
    excluded = excluded
)
writeLines(toJSON(res, auto_unbox = TRUE, pretty = TRUE), out)
cat("wrote", length(res$cases), "cases to", out, "\n")
