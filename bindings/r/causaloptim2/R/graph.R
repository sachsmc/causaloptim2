#' Graph strings and igraph conversion
#'
#' `model()` accepts a graph written as a string. Statements are separated by `;` or
#' newlines, and each statement is one of
#'
#' * a directed chain, `Z -> X -> Y`;
#' * bidirected arcs, `X <-> Y` (each one a latent set of size 2);
#' * a latent set, `{X, M, Y}` (one unmeasured common cause of the members);
#' * a declaration of an isolated variable, `X` or `X[3]`.
#'
#' A variable is written `NAME` or `NAME[levels]`; the number of levels defaults to 2 and a
#' variable mentioned with two different level counts is an error. See `spec/api.md` §1.
#'
#' @name graph-strings
#' @keywords internal
NULL

#' @keywords internal
.co_graph_error <- function(message, code = "G001") {
  .co_abort(list(list(code = code, severity = "error", message = message)), call = NULL)
}

#' Parse one node token (`X` or `X[3]`)
#' @keywords internal
.co_graph_node <- function(token) {
  token <- trimws(token)
  m <- regmatches(token, regexec("^([A-Za-z][A-Za-z0-9]*)(?:\\[([0-9]+)\\])?$", token))[[1]]
  if (!length(m)) {
    .co_graph_error(sprintf("cannot read the variable %s in the graph string (expected NAME or NAME[levels])", sQuote(token)))
  }
  levels <- if (nzchar(m[3])) as.integer(m[3]) else NA_integer_
  list(name = m[2], levels = levels)
}

#' Parse a graph string into variables, edges and latent sets
#'
#' @param text The graph string.
#' @return A list with `variables` (name, levels), `edges` and `latent_sets`.
#' @keywords internal
.co_parse_graph_string <- function(text) {
  if (!is.character(text) || length(text) != 1L) {
    .co_graph_error("`graph` must be a single string")
  }
  statements <- unlist(strsplit(text, "[;\n]"), use.names = FALSE)
  statements <- trimws(statements)
  statements <- statements[nzchar(statements)]
  if (!length(statements)) {
    .co_graph_error("the graph string is empty")
  }
  vars <- list()
  order <- character()
  add_var <- function(node) {
    if (!node$name %in% order) {
      order <<- c(order, node$name)
      vars[[node$name]] <<- node$levels
      return(invisible(NULL))
    }
    if (!is.na(node$levels)) {
      if (is.na(vars[[node$name]])) {
        vars[[node$name]] <<- node$levels
      } else if (vars[[node$name]] != node$levels) {
        .co_graph_error(sprintf(
          "the variable %s is declared with %d and with %d levels", sQuote(node$name),
          vars[[node$name]], node$levels
        ))
      }
    }
    invisible(NULL)
  }
  edges <- list()
  latent <- list()
  for (st in statements) {
    if (grepl("^\\{", st)) {
      inner <- sub("^\\{", "", sub("\\}$", "", st))
      members <- trimws(strsplit(inner, ",")[[1]])
      members <- members[nzchar(members)]
      if (length(members) < 2L) {
        .co_graph_error(sprintf("the latent set %s needs at least two members", sQuote(st)))
      }
      for (mb in members) {
        add_var(.co_graph_node(mb))
      }
      names_mb <- vapply(members, function(mb) .co_graph_node(mb)$name, character(1))
      latent[[length(latent) + 1L]] <- names_mb
      next
    }
    ops <- regmatches(st, gregexpr("<->|->", st))[[1]]
    nodes <- strsplit(st, "\\s*(<->|->)\\s*")[[1]]
    if (length(nodes) < 2L) {
      if (length(ops)) {
        .co_graph_error(sprintf("cannot read the statement %s", sQuote(st)))
      }
      add_var(.co_graph_node(st))
      next
    }
    if (length(ops) != length(nodes) - 1L) {
      .co_graph_error(sprintf("cannot read the statement %s (a node is missing)", sQuote(st)))
    }
    parsed <- lapply(nodes, .co_graph_node)
    for (nd in parsed) add_var(nd)
    for (i in seq_along(ops)) {
      a <- parsed[[i]]$name
      b <- parsed[[i + 1L]]$name
      if (ops[i] == "->") {
        edges[[length(edges) + 1L]] <- list(from = a, to = b)
      } else {
        latent[[length(latent) + 1L]] <- c(a, b)
      }
    }
  }
  variables <- lapply(order, function(nm) {
    list(name = nm, levels = if (is.na(vars[[nm]])) 2L else as.integer(vars[[nm]]))
  })
  list(variables = variables, edges = edges, latent_sets = latent)
}

#' Directed edges of a model document
#' @keywords internal
.co_doc_edges <- function(doc) {
  lapply(doc$edges, function(e) c(e$from, e$to))
}

#' Build an igraph from a model
#'
#' Latent sets become latent vertices named `U1`, `U2`, …, skipping names already in use.
#' Every observed variable carries `levels` (and `nvals`, the causaloptim 1.x name) and `latent`.
#'
#' @param m A `co_model`.
#' @return An `igraph` object.
#' @export
to_igraph <- function(m) {
  if (!inherits(m, "co_model")) {
    stop("`m` must be a co_model (see model())", call. = FALSE)
  }
  .co_need_igraph()
  doc <- m$document
  names_v <- vapply(doc$variables, function(v) v$name, character(1))
  levels_v <- vapply(doc$variables, function(v) as.integer(v$levels), integer(1))
  n_lat <- length(doc$latent_sets %||% list())
  g <- igraph::make_empty_graph(n = length(names_v) + n_lat, directed = TRUE)
  lat_names <- if (n_lat) {
    setdiff(paste0("U", seq_len(n_lat + length(names_v))), names_v)[seq_len(n_lat)]
  } else character(0)
  g <- igraph::set_vertex_attr(g, "name", value = c(names_v, lat_names))
  g <- igraph::set_vertex_attr(g, "levels", value = c(levels_v, rep(NA_integer_, n_lat)))
  g <- igraph::set_vertex_attr(g, "nvals", value = c(levels_v, rep(NA_integer_, n_lat)))
  g <- igraph::set_vertex_attr(g, "latent", value = c(rep(0L, length(names_v)), rep(1L, n_lat)))
  el <- list()
  for (e in doc$edges) el[[length(el) + 1L]] <- c(e$from, e$to)
  if (n_lat) {
    for (i in seq_len(n_lat)) {
      for (mb in doc$latent_sets[[i]]$members) el[[length(el) + 1L]] <- c(lat_names[i], mb)
    }
  }
  if (length(el)) {
    g <- igraph::add_edges(g, unlist(el))
  }
  mono <- vapply(doc$monotone_edges %||% list(), function(e) {
    paste(e$from, e$to, sep = " -> ")
  }, character(1))
  emono <- if (length(el)) {
    vapply(el, function(e) {
      if (e[1] %in% lat_names) 0L else as.integer(paste(e[1], e[2], sep = " -> ") %in% mono)
    }, integer(1))
  } else {
    integer(0)
  }
  if (length(el)) {
    g <- igraph::set_edge_attr(g, "edge.monotone", value = emono)
    g <- igraph::set_edge_attr(g, "rlconnect", value = emono)
  }
  g
}

#' @keywords internal
.co_need_igraph <- function() {
  if (!requireNamespace("igraph", quietly = TRUE)) {
    stop("igraph is needed for this function: install.packages(\"igraph\")", call. = FALSE)
  }
  invisible(TRUE)
}

#' Model from an igraph object
#'
#' Reads the causaloptim 1.x vertex and edge attributes: `levels` (or the 1.x `nvals`),
#' `latent` (0/1; a vertex named `U…` is latent too), `leftside` (a sides override) and
#' `edge.monotone`. A latent vertex becomes a latent set over its observed children (a
#' latent with a single child carries no information and is dropped).
#'
#' @param g An `igraph` object.
#' @param levels,latent Names of the vertex attributes holding the level count and the
#'   latent flag.
#' @param query,constraints Optional query and constraints for the new model.
#' @return A `co_model`.
#' @seealso [model()], [to_igraph()]
#' @export
from_igraph <- function(g, levels = "levels", latent = "latent", query = NULL,
                        constraints = NULL) {
  .co_need_igraph()
  if (!inherits(g, "igraph")) {
    stop("`g` must be an igraph object", call. = FALSE)
  }
  nm <- igraph::V(g)$name
  if (is.null(nm)) {
    nm <- as.character(seq_len(igraph::vcount(g)))
  }
  lv <- igraph::vertex_attr(g, levels)
  if (is.null(lv)) {
    lv <- igraph::vertex_attr(g, "nvals")
  }
  if (is.null(lv)) {
    lv <- rep(2L, length(nm))
  }
  lv[is.na(lv)] <- 2L
  lat <- igraph::vertex_attr(g, latent)
  if (is.null(lat)) {
    lat <- as.integer(grepl("^U", nm))
  }
  lat[is.na(lat)] <- 0L
  is_lat <- as.integer(lat) == 1L
  obs <- nm[!is_lat]
  variables <- lapply(obs, function(n) list(name = n, levels = as.integer(lv[match(n, nm)])))
  ed <- igraph::as_edgelist(g, names = TRUE)
  edges <- list()
  latent_sets <- list()
  if (nrow(ed)) {
    for (i in seq_len(nrow(ed))) {
      a <- ed[i, 1]
      b <- ed[i, 2]
      if (is_lat[match(a, nm)]) {
        # latent -> observed: a member of the latent's children
        idx <- match(a, nm)
        kids <- ed[ed[, 1] == a, 2]
        kids <- unique(kids[!is_lat[match(kids, nm)]])
        latent_sets[[as.character(idx)]] <- kids
        next
      }
      if (is_lat[match(b, nm)]) {
        # observed -> latent is not a causal edge; ignore (1.x never uses it)
        next
      }
      edges[[length(edges) + 1L]] <- list(from = a, to = b)
    }
  }
  latent_sets <- unname(latent_sets[vapply(latent_sets, length, integer(1)) >= 2L])
  latent_sets <- lapply(latent_sets, function(mb) list(members = as.character(mb)))
  mono <- character(0)
  em <- igraph::edge_attr(g, "edge.monotone")
  if (!is.null(em) && nrow(ed)) {
    keep <- !is.na(em) & em == 1 & !is_lat[match(ed[, 1], nm)] & !is_lat[match(ed[, 2], nm)]
    mono <- lapply(which(keep), function(i) list(from = ed[i, 1], to = ed[i, 2]))
  }
  left <- igraph::vertex_attr(g, "leftside")
  sides <- NULL
  if (!is.null(left) && any(!is.na(left))) {
    left <- left[!is_lat]
    lnames <- nm[!is_lat][as.integer(left) == 1L]
    rnames <- setdiff(obs, lnames)
    if (length(lnames)) sides <- list(left = lnames, right = rnames)
  }
  doc <- .co_doc(
    variables = variables, edges = edges, latent_sets = latent_sets,
    monotone_edges = mono, sides = sides, query = query, constraints = constraints
  )
  .co_new_model(doc)
}
