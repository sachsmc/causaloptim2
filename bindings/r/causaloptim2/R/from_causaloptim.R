#' Convert a causaloptim 1.x analysis
#'
#' Takes a causaloptim 1.1.0 object and returns the equivalent `co_model`: the graph with its
#' 1.x attributes (`nvals`, `latent`, `leftside`, `edge.monotone`), the effect as the query, and
#' the constraints. The 1.x query is rewritten into the explicit nested form whose 2.0 meaning
#' (Rule P, `spec/query-language.md` §5) reproduces 1.1.0's path completion, and every rewrite is
#' reported.
#'
#' @section Input:
#' * a `linearcausalproblem` from `causaloptim::analyze_graph()` or
#'   `causaloptim::create_linearcausalproblem()`: the graph, the effect (`unparsed.query`) and the
#'   user constraints are all taken from it;
#' * a `causalmodel` from `causaloptim::create_causalmodel()`: `effectt` supplies the query;
#' * an `igraph` with the 1.x vertex attributes (`nvals` or `levels`, `latent`, `leftside`) and
#'   edge attribute `edge.monotone`: `effectt` supplies the query. A graph without attributes is
#'   initialised as `causaloptim::initialize_graph()` does: vertices named `U…` are latent and the
#'   left side is empty if `Ur` is absent, otherwise it contains variables outside `Ur` and its
#'   children.
#'
#' @section What is converted:
#' * `Ul`/`Ur` latent vertices become latent sets over their children (a latent with a
#'   single child carries no information and is dropped).
#' * Endogenous variables flagged `latent` are kept in the graph and omitted from the observed
#'   table. For a `causalmodel`, the stored observation table and any missing cells are retained.
#' * `leftside` becomes a `sides` override **only** when it differs from the automatic 2.0
#'   partition.
#' * `edge.monotone` becomes the model's monotone edges.
#' * Variable names that violate the 2.0 name rule are renamed and reported in `renames`; the
#'   query and the constraints are rewritten accordingly.
#' * Legacy variable-valued constraint arguments expand over binary levels on each side
#'   independently, rather than pairing the levels as a new 2.0 constraint would. They use
#'   flat potential outcomes and single-letter bound variable names, as in the 1.x parser.
#' * The query is rewritten so that 2.0's Rule P reproduces 1.1.0's completion. Only paths
#'   starting at a variable set by the query are completed. A query whose
#'   1.x meaning depends on the left side (the D4 case of `spec/query-language.md` §5.7, where
#'   1.1.0 silently accepts a query it should reject) is **not** converted: an error is raised
#'   instead, because no 2.0 query reproduces its `c0`.
#'
#' @param x A 1.x `linearcausalproblem`, `causalmodel` or `igraph`.
#' @param effectt The effect string, when `x` does not carry one.
#' @param constraints Constraint strings, when `x` does not carry them.
#' @return A `co_model`. Its attributes hold `renames` (named character vector of changed
#'   variable names), `rewrites` (list with `query_1x`, `query_2x` and `changed`), `names_1x`
#'   (1.x parameter names mapped to 2.0 observables, for [evaluate()]) and `query_1x`.
#' @seealso [model()], [from_igraph()]
#' @examples
#' \dontrun{
#' b <- igraph::graph_from_literal(Z -+ X, X -+ Y, Ur -+ X, Ur -+ Y)
#' m <- from_causaloptim(b, effectt = "p{Y(X = 1) = 1} - p{Y(X = 0) = 1}")
#' solve(m)
#' }
#' @export
from_causaloptim <- function(x, effectt = NULL, constraints = NULL) {
  obs_data <- NULL
  if (inherits(x, "linearcausalproblem")) {
    g <- x$graph
    if (is.null(effectt)) effectt <- x$unparsed.query
    if (is.null(constraints)) constraints <- x$user.constraints
    if (is.null(g) && !is.null(x$causal_model)) g <- x$causal_model$data$graph
    obs_data <- x$causal_model$data
  } else if (inherits(x, "causalmodel")) {
    g <- x$data$graph
    if (is.null(constraints)) constraints <- x$data$user_constraints
    obs_data <- x$data
  } else if (inherits(x, "igraph")) {
    g <- x
  } else {
    stop("`x` must be a causaloptim 1.x linearcausalproblem, causalmodel or igraph", call. = FALSE)
  }
  if (is.null(g)) {
    stop("`x` carries no graph", call. = FALSE)
  }
  if (is.null(effectt) || !nzchar(effectt)) {
    stop("no effect: pass `effectt` (the 1.x object carries none)", call. = FALSE)
  }
  .co_need_igraph()
  info <- .co_1x_graph_info(g)
  .co_1x_check_query_vars(effectt, constraints, info)
  renames <- .co_1x_renames(names(info$levels))
  renamed <- function(x) {
    hit <- x %in% names(renames)
    x[hit] <- unname(renames[x[hit]])
    x
  }
  query_2x <- .co_1x_rename(effectt, renames)
  legacy_binders <- names(info$levels)[nchar(names(info$levels)) == 1L]
  constraints_2x <- unlist(lapply(as.character(constraints %||% character(0)), function(s) {
    .co_1x_expand_constraint(.co_1x_rename(s, renames), renamed(legacy_binders))
  }), use.names = FALSE)
  if (!length(constraints_2x)) constraints_2x <- NULL
  parents <- stats::setNames(lapply(info$parents, renamed), renamed(names(info$parents)))
  rewritten <- .co_1x_rewrite_query(query_2x, parents, renamed(names(info$levels)))
  observation <- .co_1x_observation(info, obs_data, renamed)
  rename_edge <- function(e) list(from = renamed(e$from), to = renamed(e$to))
  doc <- .co_doc(
    variables = lapply(info$variables, function(v) { v$name <- renamed(v$name); v }),
    edges = lapply(info$edges, rename_edge),
    latent_sets = lapply(info$latent_sets, function(s) list(members = renamed(s$members))),
    monotone_edges = lapply(info$monotone_edges, rename_edge),
    sides = if (!is.null(info$sides)) lapply(info$sides, renamed),
    observation = observation,
    query = rewritten$query,
    constraints = constraints_2x,
    metadata = list(citation = "Converted from causaloptim 1.x by causaloptim2::from_causaloptim()")
  )
  m <- .co_new_model(doc)
  if (!is.null(info$sides)) {
    m <- .co_drop_redundant_sides(m)
  }
  attr(m, "renames") <- renames
  attr(m, "rewrites") <- list(
    query_1x = effectt, query_2x = rewritten$query, changed = rewritten$changed
  )
  attr(m, "query_1x") <- effectt
  form <- obs_data$prob.form
  attr(m, "names_1x") <- .co_names_1x_for(
    m, out = renamed(as.character(form$out)), given = renamed(as.character(form$cond))
  )
  m
}

# Expand the flat 1.x syntax without executing constraint text or depending on causaloptim.
.co_1x_expand_constraint <- function(text, legacy_binders) {
  con <- parse_constraint(text)$ast
  if (!identical(con$type, "response_type")) return(text)
  is_quantifier <- function(a) identical(a$type, "forall")
  if (!any(vapply(c(.co_flat_args(con$lhs), .co_flat_args(con$rhs)), is_quantifier, logical(1)))) return(text)
  unsupported <- function() {
    .co_abort(list(list(code = "X104", severity = "error",
      message = "1.x level quantifiers use flat potential outcomes and single-letter bound variable names")))
  }
  expand_side <- function(t) {
    if (identical(t$type, "level")) return(as.character(t$value))
    if (any(vapply(t$args, function(a) identical(a$type, "nested"), logical(1)))) unsupported()
    quant <- vapply(t$args, is_quantifier, logical(1))
    if (!any(quant)) return(.co_print_cf(t))
    con_args <- t$args[quant]
    if (any(!vapply(con_args, function(a) a$bound$name %in% legacy_binders, logical(1)))) unsupported()
    fixed <- t$args[!quant]
    # expand_cond() in 1.1.0 uses paste recycling within a side (not a Cartesian
    # product); parse_constraints() crosses the two resulting vectors.
    vapply(seq_len(max(2L, length(fixed))), function(i) {
      t$args <- if (length(fixed)) fixed[(i - 1L) %% length(fixed) + 1L] else list()
      t$args <- c(t$args, lapply(con_args, function(a) {
        list(type = "set", var = a$var, level = list(value = (i - 1L) %% 2L))
      }))
      .co_print_cf(t)
    }, character(1))
  }
  as.vector(outer(expand_side(con$lhs), expand_side(con$rhs), paste,
    sep = paste0(" ", con$rel$rel, " ")))
}

#' @keywords internal
.co_1x_observation <- function(info, data, rename) {
  cells <- data$p.vals
  vars <- if (is.null(cells)) info$observed else names(cells)
  if (!length(vars) || !all(vars %in% names(info$levels))) {
    .co_abort(list(list(code = "X102", severity = "error",
      message = "the 1.x observation table must refer to declared response variables")))
  }
  table <- list(variables = rename(vars))
  if (!is.null(cells) && nrow(unique(cells)) < prod(info$levels[vars])) {
    grid <- expand.grid(lapply(info$levels[vars], function(k) seq_len(k) - 1L),
      KEEP.OUT.ATTRS = FALSE)
    key <- function(x) do.call(paste, c(unname(as.list(x)), sep = ","))
    missing <- grid[!key(grid) %in% key(cells), , drop = FALSE]
    names(missing) <- rename(vars)
    table$missing_cells <- lapply(seq_len(nrow(missing)), function(i) as.list(missing[i, ]))
  }
  if (setequal(vars, names(info$levels)) && is.null(table$missing_cells)) return(NULL)
  list(regime = "marginal", tables = list(table))
}

#' @keywords internal
.co_drop_redundant_sides <- function(m) {
  doc <- m$document
  with_override <- doc
  doc$sides <- NULL
  auto <- tryCatch(.co_new_model(doc), error = function(e) NULL)
  if (is.null(auto)) {
    return(m)
  }
  if (identical(sort(with_override$sides$left), sort(auto$document$sides$left)) ||
    .co_sides_equal(m, auto)) {
    return(auto)
  }
  m
}

#' @keywords internal
.co_sides_equal <- function(m1, m2) {
  s1 <- .co_call("compile", model = m1$json, options = list(merge_columns = TRUE))
  s2 <- tryCatch(suppressMessages(suppressWarnings(.co_call("compile", model = m2$json,
    options = list(merge_columns = TRUE)))), co_error = function(e) NULL)
  if (is.null(s2)) return(FALSE)
  identical(sort(as.character(unlist(s1$sides$left))), sort(as.character(unlist(s2$sides$left))))
}

# ------------------------------------------------------------------ 1.x graph reading

#' Read a 1.x igraph into model pieces
#' @keywords internal
.co_1x_graph_info <- function(g) {
  nm <- igraph::V(g)$name
  if (!igraph::is_directed(g) || is.null(nm) || anyNA(nm) || anyDuplicated(nm)) {
    stop("the 1.x graph must be directed with unique vertex names", call. = FALSE)
  }
  n <- length(nm)
  lat <- igraph::vertex_attr(g, "latent")
  if (is.null(lat)) {
    lat <- as.integer(grepl("^U", nm))
  }
  lat[is.na(lat)] <- 0L
  is_lat <- as.integer(lat) == 1L
  lv <- igraph::vertex_attr(g, "nvals")
  if (is.null(lv)) lv <- igraph::vertex_attr(g, "levels")
  if (is.null(lv)) lv <- rep(2L, n)
  lv[is.na(lv)] <- 2L
  left <- igraph::vertex_attr(g, "leftside")
  if (is.null(left)) {
    left <- rep(0L, n)
    if ("Ur" %in% nm) {
      kids <- igraph::neighbors(g, "Ur", mode = "out")
      left[setdiff(seq_len(n), c(match("Ur", nm), kids))] <- 1L
    }
  }
  left[is.na(left)] <- 0L
  ed <- igraph::as_edgelist(g, names = TRUE)
  # A U-root is exogenous noise; a hidden response variable such as Y in Y -> Y2
  # has its own response function and must remain a node of the directed graph.
  exo <- is_lat & grepl("^U", nm) & !nm %in% ed[, 2]
  keep_idx <- which(!exo)
  observed <- nm[!is_lat]
  variables <- lapply(keep_idx, function(i) list(name = nm[i], levels = as.integer(lv[i])))
  edges <- list()
  latent_sets <- list()
  if (nrow(ed)) {
    for (i in seq_len(nrow(ed))) {
      a <- ed[i, 1]
      b <- ed[i, 2]
      ia <- match(a, nm)
      ib <- match(b, nm)
      if (exo[ia]) {
        kids <- unique(ed[ed[, 1] == a, 2])
        kids <- kids[!exo[match(kids, nm)]]
        latent_sets[[a]] <- kids
        next
      }
      if (exo[ib]) next
      edges[[length(edges) + 1L]] <- list(from = a, to = b)
    }
  }
  latent_sets <- unname(latent_sets[vapply(latent_sets, length, integer(1)) >= 2L])
  latent_sets <- lapply(latent_sets, function(mb) list(members = as.character(mb)))
  mono <- list()
  em <- igraph::edge_attr(g, "edge.monotone")
  if (!is.null(em) && nrow(ed)) {
    keep <- !is.na(em) & em == 1 & !exo[match(ed[, 1], nm)] & !exo[match(ed[, 2], nm)]
    for (i in which(keep)) mono[[length(mono) + 1L]] <- list(from = ed[i, 1], to = ed[i, 2])
  }
  sides <- NULL
  ln <- nm[keep_idx][as.integer(left[keep_idx]) == 1L]
  if (length(setdiff(nm[keep_idx], ln))) {
    sides <- list(left = ln, right = setdiff(nm[keep_idx], ln))
  }
  parents <- split(ed[, 1], ed[, 2])
  parents <- lapply(parents[names(parents) %in% nm[keep_idx]],
    function(pa) unique(pa[!exo[match(pa, nm)]]))
  list(
    variables = variables, edges = edges, latent_sets = latent_sets,
    monotone_edges = mono, sides = sides, observed = observed, parents = parents,
    latent_names = nm[exo],
    levels = stats::setNames(as.integer(lv[keep_idx]), nm[keep_idx])
  )
}

#' Reject a 1.x query that refers to an exogenous noise node
#'

#' @keywords internal
.co_1x_check_query_vars <- function(effectt, constraints, info) {
  lat <- setdiff(info$latent_names %||% character(0), info$observed)
  if (!length(lat)) {
    return(invisible(NULL))
  }
  txt <- c(effectt, as.character(constraints %||% character(0)))
  for (nm in lat) {
    pat <- paste0("(?<![A-Za-z0-9_])", .co_escape(nm), "(?![A-Za-z0-9_])")
    if (any(vapply(txt, function(s) grepl(pat, s, perl = TRUE), logical(1)))) {
      .co_abort(list(list(
        code = "X102", severity = "error",
        message = sprintf(
          paste0(
            "the 1.x expression refers to exogenous noise `%s`, which becomes a latent set and has no ",
            "response function in causaloptim2. Declare `%s` as a substantive variable if intended."
          ),
          nm, nm
        )
      )))
    }
  }
  invisible(NULL)
}

# ------------------------------------------------------------------ names

#' Rename variables that violate the 2.0 name rule
#' @keywords internal
.co_1x_renames <- function(observed) {
  reserved <- c("p", "ATE", "CDE", "NDE", "NIE", "PNS", "via")
  out <- character(0)
  used <- character(0)
  for (nm in observed) {
    new <- nm
    if (!grepl("^[A-Za-z][A-Za-z0-9]*$", new) || nchar(new) > 64L || new %in% reserved) {
      new <- gsub("[^A-Za-z0-9]", "", new)
      if (!grepl("^[A-Za-z]", new)) new <- paste0("V", new)
      stem <- substr(new, 1L, 64L)
      new <- stem
      i <- 1L
      while (new %in% c(reserved, used, observed)) {
        suffix <- paste0("V", i)
        new <- paste0(substr(stem, 1L, 64L - nchar(suffix)), suffix)
        i <- i + 1L
      }
    }
    used <- c(used, new)
    if (!identical(new, nm)) out[nm] <- new
  }
  out
}

#' Whole-word rename in a query or constraint string
#' @keywords internal
.co_1x_rename <- function(text, renames) {
  if (!length(renames)) {
    return(text)
  }
  for (old in names(renames)) {
    text <- gsub(paste0("(?<![A-Za-z0-9_])", .co_escape(old), "(?![A-Za-z0-9_])"),
      renames[[old]], text,
      perl = TRUE
    )
  }
  text
}

#' @keywords internal
.co_escape <- function(s) {
  gsub("([][{}()+*^$|\\\\?.])", "\\\\\\1", s)
}

#' 1.x parameter names of a model's observables
#' @keywords internal
.co_names_1x_for <- function(m, out = character(), given = character()) {
  doc <- m$document
  s <- .co_call("compile", model = m$json, options = list(merge_columns = TRUE))
  left <- as.character(unlist(s$sides$left))
  right <- as.character(unlist(s$sides$right))
  order_v <- vapply(doc$variables, function(v) v$name, character(1))
  right <- if (length(out)) out else order_v[order_v %in% right]
  left <- if (length(given)) given else order_v[order_v %in% left]
  levels_v <- stats::setNames(vapply(doc$variables, function(v) as.integer(v$levels), integer(1)), order_v)
  if (any(levels_v > 10L)) {
    return(NULL)
  }
  obs <- as.character(unlist(s$observables, use.names = FALSE))
  out <- vapply(obs, function(id) {
    parts <- strsplit(as.character(id), "__", fixed = TRUE)[[1]]
    parse_part <- function(txt) {
      if (is.na(txt) || !nzchar(txt)) {
        return(stats::setNames(integer(0), character(0)))
      }
      bits <- strsplit(txt, "_", fixed = TRUE)[[1]]
      # identifier form: a leading "p" prefix, then variable/level pairs
      if (length(bits) && identical(bits[1], "p")) {
        bits <- bits[-1]
      }
      if (length(bits) %% 2L != 0L) {
        return(NULL)
      }
      vals <- as.integer(bits[seq(2L, length(bits), by = 2L)])
      stats::setNames(vals, bits[seq(1L, length(bits), by = 2L)])
    }
    ev <- parse_part(parts[1])
    gi <- if (length(parts) > 1L) parse_part(parts[2]) else stats::setNames(integer(0), character(0))
    if (is.null(ev) || is.null(gi) || any(grepl("^do_", names(c(ev, gi))))) {
      return(NA_character_)
    }
    # 1.x parameter names: "p" + levels of the outcome-side variables + "_" + levels of the
    # conditioning-side variables (the trailing underscore is kept when there are none).
    paste0(
      "p", paste(ev[right[right %in% names(ev)]], collapse = ""), "_",
      paste(gi[left[left %in% names(gi)]], collapse = "")
    )
  }, character(1))
  if (anyNA(out) || anyDuplicated(out)) {
    return(NULL)
  }
  stats::setNames(obs, out)
}

# ------------------------------------------------------------------ query rewriting

#' Rewrite a 1.x query into explicit nesting
#'
#' Reproduces 1.1.0's `create_effect_vector` completion as an explicit nested query, so that
#' 2.0's Rule P gives the same meaning.
#' @keywords internal
.co_1x_rewrite_query <- function(query, parents, observed) {
  ast <- parse_query(query)
  if (is.null(ast$ast)) {
    .co_abort(ast$diagnostics)
  }
  out <- ast$ast
  terms <- out$expr$terms %||% list()
  for (i in seq_along(terms)) {
    f <- terms[[i]]$body$factor
    if (is.null(f)) next
    if (identical(f$type, "group")) {
      out$expr$terms[[i]]$body$factor <- .co_1x_rewrite_expr(f$expr, parents, observed)
      next
    }
    if (!identical(f$type, "prob")) next
    events <- f$events
    for (j in seq_along(events)) {
      if (!identical(events[[j]]$type, "counterfactual")) next
      events[[j]]$term <- .co_1x_complete(events[[j]]$term, parents, observed)
    }
    out$expr$terms[[i]]$body$factor$events <- events
  }
  list(query = .co_ast_print_query(out), changed = !identical(.co_ast_print_query(out), ast$canonical))
}

#' @keywords internal
.co_1x_rewrite_expr <- function(expr, parents, observed) {
  terms <- expr$terms %||% list()
  for (i in seq_along(terms)) {
    f <- terms[[i]]$body$factor
    if (is.null(f)) next
    if (identical(f$type, "group")) {
      expr$terms[[i]]$body$factor <- .co_1x_rewrite_expr(f$expr, parents, observed)
      next
    }
    if (!identical(f$type, "prob")) next
    events <- f$events
    for (j in seq_along(events)) {
      if (!identical(events[[j]]$type, "counterfactual")) next
      events[[j]]$term <- .co_1x_complete(events[[j]]$term, parents, observed)
    }
    expr$terms[[i]]$body$factor$events <- events
  }
  expr
}

#' Apply 1.x completion to one counterfactual term
#' @keywords internal
.co_1x_complete <- function(term, parents, observed) {
  paths <- .co_1x_intervene(term, parents)
  outcome <- as.character(term$var$name)
  top <- vapply(term$args %||% list(), function(a) as.character(a$var$name), character(1))
  triggered <- length(setdiff(parents[[outcome]] %||% character(0), top)) > 0
  if (triggered) {
    bases <- unique(vapply(Filter(function(a) identical(a$type, "set"), .co_flat_args(term)),
      function(a) as.character(a$var$name), character(1)
    ))
    for (b in bases) {
      if (length(parents[[b]] %||% character(0))) {
        # A non-root with all its reachable paths already set is not D4. In
        # particular, fixing a mediator is valid and cuts the paths through it.
        missing <- setdiff(.co_root_paths(parents, outcome, from = b), names(paths))
        if (!any(vapply(missing, function(p) {
          !.co_1x_path_cut(strsplit(p, " -> ", fixed = TRUE)[[1L]], paths)
        }, logical(1)))) next
        .co_abort(list(list(
          code = "X101", severity = "error",
          message = sprintf(
            paste0(
              "the 1.x query cannot be converted: its path completion is triggered for %s, ",
              "which has an observed parent, so 1.1.0's coefficients come from an event that ",
              "depends on the left side (spec/query-language.md section 5.7, case D4). Write the ",
              "explicit nested query you mean instead."
            ), sQuote(b)
          )
        )))
      }
    }
  }
  args <- term$args %||% list()
  completed <- character()
  for (p in names(paths)) {
    nodes <- strsplit(p, " -> ", fixed = TRUE)[[1]]
    n <- length(nodes)
    if (n < 2L || !all(vapply(seq_len(n - 1L), function(j) {
      nodes[j] %in% parents[[nodes[j + 1L]]]
    }, logical(1)))) next
    # A shorter assignment on the same path prevents 1.x from reaching this node.
    if (.co_1x_path_cut(nodes, paths)) next
    args <- .co_insert_path(args, nodes, paths[[p]])
    if (n > 2L) completed <- c(completed, nodes[1L])
  }
  # Remove shortcuts now written explicitly, without removing direct assignments
  # or nested contexts (which can override a root's level on one path).
  term$args <- Filter(function(a) {
    v <- as.character(a$var$name)
    !identical(a$type, "set") || !v %in% completed || v %in% parents[[outcome]]
  }, args)
  term
}

.co_1x_path_cut <- function(nodes, paths) {
  n <- length(nodes)
  n > 2L && any(vapply(2L:(n - 1L), function(j) {
    paste(nodes[j:n], collapse = " -> ") %in% names(paths)
  }, logical(1)))
}

#' All arguments of a counterfactual term, at any depth
#' @keywords internal
.co_flat_args <- function(term) {
  out <- list()
  for (a in term$args %||% list()) {
    out[[length(out) + 1L]] <- a
    if (identical(a$type, "nested")) out <- c(out, .co_flat_args(a))
  }
  out
}

#' 1.1.0's `thisintervene`: path string -> forced level
#' @keywords internal
.co_1x_intervene <- function(term, parents) {
  paths <- list()
  walk <- function(t, name) {
    for (a in t$args %||% list()) {
      if (identical(a$type, "set")) {
        path <- paste(as.character(a$var$name), "->", name)
        if (is.null(paths[[path]])) paths[[path]] <<- as.integer(a$level$value)
      } else if (identical(a$type, "nested")) {
        walk(a, paste(as.character(a$var$name), "->", name))
      }
    }
  }
  outcome <- as.character(term$var$name)
  walk(term, outcome)
  top <- vapply(term$args %||% list(), function(a) as.character(a$var$name), character(1))
  if (length(setdiff(parents[[outcome]] %||% character(0), top)) > 0) {
    root <- function(path) sub(" -> .*$", "", path)
    missing <- setdiff(.co_root_paths(parents, outcome), names(paths))
    first <- match(root(missing), root(names(paths) %||% character()))
    for (i in which(!is.na(first))) {
      # Only complete paths starting at this explicitly set root, using the
      # level of its first occurrence, as in 1.1.0's create_effect_vector.
      paths[[missing[[i]]]] <- paths[[first[[i]]]]
    }
  }
  paths
}

#' All directed paths starting at roots (or a specified node) and ending at the outcome
#' @keywords internal
.co_root_paths <- function(parents, outcome, from = NULL) {
  acc <- character(0)
  rec <- function(node, prefix) {
    pa <- parents[[node]] %||% character(0)
    if (identical(node, from) || (is.null(from) && !length(pa))) {
      acc <<- c(acc, paste(c(node, prefix), collapse = " -> "))
      return(invisible(NULL))
    }
    for (p in pa) rec(p, c(node, prefix))
    invisible(NULL)
  }
  rec(outcome, character(0))
  acc
}

#' Insert one explicit path into an argument list
#' @keywords internal
.co_insert_path <- function(args, nodes, level) {
  k <- length(nodes)
  # nodes[k] is the outcome; the argument added to it is nodes[k-1] (nested) or nodes[1] (set)
  if (k == 2L) {
    # a direct edge root -> outcome: the outcome gets the forced level of the root
    return(.co_merge_one(args, list(type = "set", var = list(name = nodes[1]), level = list(value = level))))
  }
  if (k == 3L) {
    inner <- list(list(type = "set", var = list(name = nodes[1]), level = list(value = level)))
    return(.co_merge_nested(args, nodes[2], inner))
  }
  inner <- .co_args_for(nodes[-k], level)
  .co_merge_nested(args, nodes[k - 1L], inner)
}

#' Arguments for the last node of `nodes`, forcing `nodes[1]` to `level`
#' @keywords internal
.co_args_for <- function(nodes, level) {
  if (length(nodes) == 2L) {
    return(list(list(type = "set", var = list(name = nodes[1]), level = list(value = level))))
  }
  list(.co_nested(nodes[length(nodes)], .co_args_for(nodes[-length(nodes)], level)))
}

#' @keywords internal
.co_nested <- function(var, args) {
  list(type = "nested", var = list(name = var), args = args)
}

#' Merge a nested argument into an argument list (by variable name)
#' @keywords internal
.co_merge_nested <- function(args, var, inner) {
  for (i in seq_along(args)) {
    if (identical(args[[i]]$type, "nested") && identical(as.character(args[[i]]$var$name), var)) {
      for (a in inner) {
        args[[i]]$args <- .co_merge_one(args[[i]]$args, a)
      }
      return(args)
    }
  }
  c(args, list(.co_nested(var, inner)))
}

#' @keywords internal
.co_merge_one <- function(args, a) {
  if (identical(a$type, "nested")) {
    return(.co_merge_nested(args, as.character(a$var$name), a$args))
  }
  for (i in seq_along(args)) {
    if (identical(args[[i]]$type, "set") && identical(as.character(args[[i]]$var$name), as.character(a$var$name))) {
      return(args)
    }
  }
  c(args, list(a))
}

# ------------------------------------------------------------------ printing

#' Print a query AST back to text
#' @keywords internal
.co_ast_print_query <- function(ast) {
  .co_print_expr(ast$expr)
}

#' @keywords internal
.co_print_expr <- function(expr) {
  terms <- expr$terms %||% list()
  out <- ""
  for (i in seq_along(terms)) {
    t <- terms[[i]]
    sign <- if (identical(t$sign, "minus")) "-" else "+"
    body <- .co_print_body(t$body)
    if (i == 1L) {
      out <- if (identical(sign, "-")) paste0("-", body) else body
    } else {
      out <- paste0(out, " ", sign, " ", body)
    }
  }
  out
}

#' @keywords internal
.co_print_body <- function(body) {
  if (identical(body$type, "constant")) {
    return(as.character(body$value))
  }
  coef <- as.character(body$coefficient %||% "1")
  fac <- .co_print_factor(body$factor)
  if (identical(coef, "1")) fac else paste0(coef, "*", fac)
}

#' @keywords internal
.co_print_factor <- function(f) {
  switch(f$type,
    prob = paste0("p{", paste(vapply(f$events, .co_print_event, character(1)), collapse = "; "), "}"),
    group = paste0("(", .co_print_expr(f$expr), ")"),
    shorthand = .co_print_shorthand(f),
    parameter = as.character(f$name),
    stop("cannot print factor of type ", f$type, call. = FALSE)
  )
}

#' @keywords internal
.co_print_event <- function(ev) {
  if (identical(ev$type, "factual")) {
    return(paste0(ev$var$name, " = ", ev$level$value))
  }
  paste0(.co_print_cf(ev$term), " = ", ev$level$value)
}

#' @keywords internal
.co_print_cf <- function(term) {
  args <- vapply(term$args %||% list(), function(a) {
    if (identical(a$type, "set")) {
      paste0(a$var$name, " = ", a$level$value)
    } else if (identical(a$type, "nested")) {
      .co_print_cf(a)
    } else {
      paste0(a$var$name, " = ", a$bound$name)
    }
  }, character(1))
  paste0(term$var$name, "(", paste(args, collapse = ", "), ")")
}

#' @keywords internal
.co_print_shorthand <- function(f) {
  kw <- f$kind
  txt <- paste0(kw, "(", f$treatment$name, " -> ", f$outcome$name)
  if (length(f$fixed %||% list())) {
    txt <- paste0(txt, " | ", paste(vapply(f$fixed, function(s) {
      paste0(s$var$name, " = ", s$level$value)
    }, character(1)), collapse = ", "))
  }
  if (length(f$mediators %||% list())) {
    txt <- paste0(txt, " via ", paste(vapply(f$mediators, function(n) n$name, character(1)), collapse = ", "))
  }
  txt <- paste0(txt, ")")
  opts <- f$options %||% list()
  if (length(opts)) {
    txt <- paste0(txt, "; ", paste(vapply(opts, function(o) {
      paste0(o$name, " = ", o$value$value)
    }, character(1)), collapse = ", "))
  }
  txt
}
