#!/usr/bin/env Rscript
# corpus/tools/extract_x3.R -- causaloptim 1.1.0 reference data for the relaxation cases (card X3).
#
# Bellot (2026, arXiv:2611.33950v1, sections 4.1-4.4) gives graphs that lie outside the
# Sachs et al. (2023) class because their drawn confounding is narrower than Conditions 3-4:
#   * the mediated chain X <-> W -> Y (Y unconfounded),
#   * the pair chain X -> W -> Y with two latent sets {X, W}, {W, Y},
#   * the instrument confounded with the treatment, Z <-> X and X <-> Y,
#   * two independent instruments Z1, Z2 (no latent common cause of Z1 and Z2).
# causaloptim 1.x cannot draw these: it has one right-side latent Ur (a parent of every
# right-side variable) and one left-side latent Ul. Drawing the narrower confounding with
# Ur/Ul either fails (the mediated chain with Ur -> X, W only puts Y on the left: "No edges can
# go from right to left") or is silently read as the merged model. So the 1.x reference is the
# per-side merge, which is what 1.x would have to be given and what 2.0 solves (and reports):
# one Ur over the whole outcome side. The two-instrument graph needs no Ul in 1.x either: 1.x
# conditions on the left side whatever its confounding.
#
# The drawn models are the hand-written corpus/relaxation/<id>.cobound (Bellot's latent sets,
# no sides override). This script writes corpus/relaxation/<id>.expected.json in the format of
# corpus/tools/extract.R (corpus/README.md; it reuses that script's functions), with Bellot's
# tables as extra points (published one-hyperedge intervals checked to their printed digits),
# and `relaxation_case` (the 1.x graph and why it is the merged one). The expected labels are in
# corpus/sharpness-labels.json.
#
# Usage:  Rscript corpus/tools/extract_x3.R      (deterministic: a second run is byte-identical)

options(corpus.extract.no_main = TRUE)
file_arg_x3 <- sub("^--file=", "", grep("^--file=", commandArgs(FALSE), value = TRUE)[1])
source(file.path(normalizePath(dirname(file_arg_x3)), "extract.R"))   # functions only; defines ROOT, TOOLS

RELAX_DIR <- file.path(ROOT, "corpus", "relaxation")
SCRATCH <- file.path(tempdir(), "x3-extract")
dir.create(SCRATCH, showWarnings = FALSE, recursive = TRUE)
OUTDIR <- SCRATCH            # process_case writes here; the expected.json is moved below

B26 <- "refs/bellot2026-arXiv2611.33950v1.pdf"
ATE <- "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"

# Exact rational of a decimal string ("0.3543" -> "3543/10000").
dec_q <- function(s) {
  if (!grepl("\\.", s)) return(as.character(rcdd::q2q(s)))
  parts <- strsplit(s, ".", fixed = TRUE)[[1]]
  as.character(rcdd::q2q(paste0(parts[1], parts[2], "/1", strrep("0", nchar(parts[2])))))
}

# Tables of Bellot's examples: joint law of the named variables, keys are digit strings in
# `order`. Values are exact rationals.
TAB13 <- local({   # mediated chain: P(x, w) and P(Y = 1 | W = w); P(x, w, y) = P(x, w) P(y | w)
  pxw <- matrix(c("1/4", "1/4", "3/20", "7/20"), 2, byrow = TRUE); k <- c("2/5", "3/5")
  v <- c()
  for (x in 0:1) for (w in 0:1) for (y in 0:1)
    v[paste0(x, w, y)] <- rcdd::qxq(pxw[x + 1, w + 1], if (y == 1) k[w + 1] else rcdd::qmq("1", k[w + 1]))
  list(order = c("X", "W", "Y"), p = v)
})
TAB14 <- list(order = c("Z", "X", "Y"), p = vapply(c("000" = "0.3543", "001" = "0.1173", "010" = "0.2024", "011" = "0.0860",
                                                     "100" = "0.0377", "101" = "0.0421", "110" = "0.0923", "111" = "0.0679"), dec_q, ""))
TAB15 <- list(order = c("Z1", "Z2", "X", "Y"), p = vapply(c(
  "0000" = "0.0159", "0001" = "0.0062", "0010" = "0.0059", "0011" = "0.0069",
  "0100" = "0.0254", "0101" = "0.0084", "0110" = "0.0122", "0111" = "0.0117",
  "1000" = "0.0953", "1001" = "0.0439", "1010" = "0.0669", "1011" = "0.1358",
  "1100" = "0.2643", "1101" = "0.1175", "1110" = "0.0711", "1111" = "0.1126"), dec_q, ""))
TAB16 <- list(order = c("X", "W", "Y"), p = vapply(c("000" = "0.20", "001" = "0.05", "010" = "0.10", "011" = "0.15",
                                                     "100" = "0.05", "101" = "0.10", "110" = "0.10", "111" = "0.25"), dec_q, ""))
stopifnot(identical(rcdd::qsum(TAB13$p), "1"), identical(rcdd::qsum(TAB14$p), "1"),
          identical(rcdd::qsum(TAB15$p), "1"), identical(rcdd::qsum(TAB16$p), "1"))

G_MERGED_CHAIN <- "igraph::graph_from_literal(X -+ W, W -+ Y, Ur -+ X, Ur -+ W, Ur -+ Y) |> initialize_graph()"
G_MERGED_IVZX  <- "igraph::graph_from_literal(Z -+ X, X -+ Y, Ur -+ Z, Ur -+ X, Ur -+ Y) |> initialize_graph()"
G_TWO_IVS      <- "igraph::graph_from_literal(Z1 -+ X, Z2 -+ X, X -+ Y, Ur -+ X, Ur -+ Y) |> initialize_graph()"

X3_CASES <- list(
  list(id = "bellot_mediated_chain", title = "Mediated chain X <-> W -> Y (ATE): 1.x on the merged model",
       source = c(paste0(B26, " section 4.1"), "spec/evidence/bellot_check.R (3)"), graph = G_MERGED_CHAIN, effect = ATE,
       table = TAB13, label = "Bellot table (13): P(X, W) = [[.25, .25], [.15, .35]], P(Y = 1 | W) = (.4, .6)",
       published = list(lower = -0.48, upper = 0.52, digits = 2L),
       why = "The drawn model has one latent set {X, W}; Y is unconfounded. 2.0 puts Y on the outcome side, OnlyR fails (Y(X = x) = Y(W(X = x)) reads W), the outcome side is enlarged to {W, X, Y}, and Condition 4 merges its confounding. 1.x cannot draw the narrower model (Ur -> X, W only leaves Y on the left: 'No edges can go from right to left'), so its graph is the merged one. Bellot's sharp interval with Y pinned is [-0.08, 0.12]."),
  list(id = "bellot_pair_chain_pns", title = "Pair chain X -> W -> Y, latent sets {X, W} and {W, Y} (PNS): 1.x on the merged model",
       source = c(paste0(B26, " section 4.4"), "spec/evidence/bellot_check.R (2)"), graph = G_MERGED_CHAIN,
       effect = "p{Y(X = 1) = 1; Y(X = 0) = 0}", table = TAB16, label = "Bellot table (16)",
       published = list(lower = 0, upper = 0.65, digits = 2L),
       why = "Two independent latents {X, W} and {W, Y}; 1.x has one Ur, so its graph is the one-hyperedge model {X, W, Y}. Bellot's sharp interval with two hyperedges is [0, 0.6]."),
  list(id = "bellot_pair_chain_py1", title = "Pair chain X -> W -> Y, latent sets {X, W} and {W, Y} (P(Y(X = 1) = 1)): 1.x on the merged model",
       source = c(paste0(B26, " section 4.4"), "spec/evidence/bellot_check.R (2)"), graph = G_MERGED_CHAIN,
       effect = "p{Y(X = 1) = 1}", table = TAB16, label = "Bellot table (16)",
       published = list(lower = 0.35, upper = 0.85, digits = 2L),
       why = "Two independent latents {X, W} and {W, Y}; 1.x has one Ur, so its graph is the one-hyperedge model {X, W, Y}. The exact LP with Bellot's constraint (25) gives the same interval [7/20, 17/20] here (spec/evidence/bellot_check.R (1))."),
  list(id = "bellot_iv_zx", title = "Instrument with Z <-> X and X <-> Y (P(Y(X = 1) = 1)): 1.x on the merged model",
       source = c(paste0(B26, " section 4.2")), graph = G_MERGED_IVZX, effect = "p{Y(X = 1) = 1}",
       table = TAB14, label = "Bellot table (14)", published = NULL,
       why = "Two independent latents {Z, X} and {X, Y}; 1.x has one Ur, so its graph is the one-hyperedge model {Z, X, Y}. Bellot's sharp interval is the Balke-Pearl range [0.283, 0.615]."),
  list(id = "bellot_iv_zx_joint", title = "Instrument with Z <-> X and X <-> Y (P(Y(X = 1) = 1, Z = 0)): 1.x on the merged model",
       source = c(paste0(B26, " section 4.2")), graph = G_MERGED_IVZX, effect = "p{Y(X = 1) = 1; Z = 0}",
       table = TAB14, label = "Bellot table (14)", published = list(lower = 0.086, upper = 0.558, digits = 3L),
       why = "Two independent latents {Z, X} and {X, Y}; 1.x has one Ur, so its graph is the one-hyperedge model {Z, X, Y}, for which Bellot reports [0.086, 0.558]; his sharp interval is [0.215, 0.468]."),
  list(id = "bellot_two_ivs", title = "Two independent instruments Z1, Z2 for X -> Y (ATE): 1.x without Ul",
       source = c(paste0(B26, " section 4.3"), "corpus case two_ivs"), graph = G_TWO_IVS, effect = ATE,
       table = TAB15, label = "Bellot table (15)", published = NULL,
       why = "Z1 and Z2 have no latent common cause (the drawn model fails Condition 3). 1.x conditions on the left side {Z1, Z2} whatever its confounding, so the graph without Ul is the 1.x model, and the bounds equal those of corpus case two_ivs (Ul over Z1, Z2 and an edge Z2 -> Z1). Bellot's query P(Y(X = 1) = 1, Z1 = 1) + P(Y(X = 0) = 0, Z2 = 1) weights by left-side variables (Tier B1, out of 2.0 scope), so the ATE is used.")
)

# Value of every 1.x parameter at a joint table: p(rightvars = r | condvars = c).
point_values <- function(cs, tab) {
  g <- eval_code(cs$graph)
  cm <- make_cm(cs, g)
  params <- cm$data$parameters
  rv <- as.character(unlist(cm$data$prob.form$out)); cv <- as.character(unlist(cm$data$prob.form$cond))
  stopifnot(setequal(c(rv, cv), tab$order))
  pv <- cm$data$p.vals
  joint <- function(a) tab$p[[paste(a[tab$order], collapse = "")]]
  marg <- function(fixed) {
    keys <- names(tab$p)
    keep <- vapply(keys, function(k) {
      d <- setNames(as.integer(strsplit(k, "")[[1]]), tab$order)
      all(d[names(fixed)] == fixed)
    }, TRUE)
    rcdd::qsum(unname(tab$p[keep]))
  }
  vals <- vapply(seq_along(params), function(j) {
    a <- setNames(as.integer(unlist(pv[j, c(rv, cv), drop = FALSE])), c(rv, cv))
    num <- joint(a)
    if (length(cv)) rcdd::qdq(num, marg(a[cv])) else num
  }, "")
  setNames(vals, unname(params))
}

relaxation_case <- NULL
write_json_file_orig <- write_json_file
write_json_file <- function(x, path) {
  if (grepl("\\.expected\\.json$", path)) {
    x$relaxation_case <- relaxation_case
    path <- file.path(RELAX_DIR, basename(path))
  }
  write_json_file_orig(x, path)
}

for (cs in X3_CASES) {
  stopifnot(file.exists(file.path(RELAX_DIR, paste0(cs$id, ".cobound"))))
  ep <- list(label = cs$label, values = point_values(cs, cs$table))
  if (!is.null(cs$published)) ep$published <- cs$published
  cs$extra_points <- list(ep)
  relaxation_case <- list(
    drawn_model = paste0(cs$id, ".cobound"),
    graph_1x = cs$graph,
    note = cs$why,
    generated_by = "corpus/tools/extract_x3.R")
  r <- process_case(cs)
  say("%-24s |q| = %d, |p| = %d, terms %d / %d", cs$id, r$info$n_q, r$info$n_p, r$info$terms_lower, r$info$terms_upper)
}
unlink(SCRATCH, recursive = TRUE)
