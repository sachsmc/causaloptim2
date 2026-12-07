#' Build a causal model
#'
#' The model is the immutable object every other function takes: a graph (as a string or an
#' `igraph`), optional response-type restrictions, a query, parameters and an observation
#' regime. Builder functions return a **new** model; they never modify their argument.
#'
#' @section Graph strings:
#' `graph` is a string in the grammar of [graph-strings]: `"Z -> X -> Y; X <-> Y"`,
#' `"Z[3] -> X -> Y; {X, M, Y}"`. Use [from_igraph()] for an `igraph` object.
#'
#' @param graph A graph string (see [graph-strings]).
#' @param levels Optional named integer vector of level counts, overriding the `[k]`
#'   annotations in the string.
#' @param query Optional query string (`spec/query-language.md`), e.g.
#'   `"p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"` or `"ATE(X -> Y)"`.
#' @param constraints Optional character vector of constraint strings, e.g.
#'   `"X(Z = 1) >= X(Z = 0)"`.
#'
#' @return A `co_model`.
#' @seealso [from_igraph()], [set_query()], [add_constraint()], [solve()]
#' @examples
#' m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
#' m
#' @export
model <- function(graph, levels = NULL, query = NULL, constraints = NULL) {
  parsed <- .co_parse_graph_string(graph)
  if (!is.null(levels)) {
    if (is.null(names(levels)) || any(!nzchar(names(levels)))) {
      stop("`levels` must be a named integer vector", call. = FALSE)
    }
    for (nm in names(levels)) {
      hit <- FALSE
      for (i in seq_along(parsed$variables)) {
        if (parsed$variables[[i]]$name == nm) {
          parsed$variables[[i]]$levels <- as.integer(levels[[nm]])
          hit <- TRUE
        }
      }
      if (!hit) {
        parsed$variables[[length(parsed$variables) + 1L]] <-
          list(name = nm, levels = as.integer(levels[[nm]]))
      }
    }
  }
  doc <- .co_doc(
    variables = parsed$variables,
    edges = parsed$edges,
    latent_sets = parsed$latent_sets,
    query = query,
    constraints = constraints
  )
  .co_new_model(doc)
}

#' An empty model document
#' @keywords internal
.co_doc <- function(variables = list(), edges = list(), latent_sets = list(),
                    monotone_edges = list(), sides = NULL, observation = NULL,
                    constraints = character(), query = NULL, parameters = list(),
                    metadata = NULL, layout = NULL, extensions = NULL,
                    schema_version = "1.1.0") {
  doc <- list(schema_version = schema_version, variables = variables, edges = edges)
  if (length(latent_sets)) doc$latent_sets <- latent_sets
  if (length(monotone_edges)) doc$monotone_edges <- monotone_edges
  if (!is.null(sides)) doc$sides <- sides
  if (!is.null(observation)) doc$observation <- observation
  if (length(constraints)) doc$constraints <- as.character(constraints)
  if (!is.null(query)) doc$query <- query
  if (length(parameters)) doc$parameters <- parameters
  if (!is.null(metadata)) doc$metadata <- metadata
  if (!is.null(layout)) doc$layout <- layout
  if (!is.null(extensions)) doc$extensions <- extensions
  doc
}

#' Normalise a document read from JSON into the R representation
#' @keywords internal
.co_doc_normalize <- function(doc) {
  if (is.null(doc)) {
    return(.co_doc())
  }
  doc$variables <- lapply(doc$variables %||% list(), function(v) {
    out <- list(name = as.character(v$name), levels = as.integer(v$levels))
    if (!is.null(v$labels)) out$labels <- as.character(unlist(v$labels))
    if (!is.null(v$role)) out$role <- as.character(v$role)
    if (!is.null(v$description)) out$description <- as.character(v$description)
    out
  })
  doc$edges <- lapply(doc$edges %||% list(), function(e) {
    list(from = as.character(e$from), to = as.character(e$to))
  })
  if (!is.null(doc$latent_sets)) {
    doc$latent_sets <- lapply(doc$latent_sets, function(s) {
      if (!is.list(s)) {
        return(list(members = as.character(s)))
      }
      out <- list(members = as.character(unlist(s$members)))
      if (!is.null(s$name)) out$name <- as.character(s$name)
      if (!is.null(s$description)) out$description <- as.character(s$description)
      out
    })
  }
  if (!is.null(doc$monotone_edges)) {
    doc$monotone_edges <- lapply(doc$monotone_edges, function(e) {
      out <- list(from = as.character(e$from), to = as.character(e$to))
      if (!is.null(e$direction)) out$direction <- as.character(e$direction)
      out
    })
  }
  if (!is.null(doc$sides)) {
    doc$sides <- list(
      left = as.character(unlist(doc$sides$left)),
      right = as.character(unlist(doc$sides$right))
    )
  }
  if (!is.null(doc$constraints)) doc$constraints <- as.character(unlist(doc$constraints))
  if (!is.null(doc$parameters)) {
    doc$parameters <- lapply(doc$parameters, function(p) {
      list(
        name = as.character(p$name),
        lower = as.character(p$lower %||% "0/1"),
        upper = as.character(p$upper %||% "1/1"),
        default = as.character(p$default %||% p$lower %||% "0/1")
      )
    })
  }
  if (!is.null(doc$query)) doc$query <- as.character(doc$query)
  doc
}

#' Serialise a model document to JSON text
#' @keywords internal
.co_model_json <- function(doc) {
  doc <- .co_doc_normalize(doc)
  if (!is.null(doc$variables)) {
    doc$variables <- lapply(doc$variables, function(v) {
      if (!is.null(v$labels)) v$labels <- I(as.character(v$labels))
      v
    })
  }
  if (!is.null(doc$constraints)) doc$constraints <- I(as.character(doc$constraints))
  if (!is.null(doc$sides)) {
    doc$sides <- list(left = I(as.character(doc$sides$left)), right = I(as.character(doc$sides$right)))
  }
  if (!is.null(doc$metadata)) {
    if (!is.null(doc$metadata$authors)) doc$metadata$authors <- I(as.character(doc$metadata$authors))
    if (!is.null(doc$metadata$keywords)) doc$metadata$keywords <- I(as.character(doc$metadata$keywords))
  }
  if (!is.null(doc$observation)) doc$observation <- .co_observation_json(doc$observation)
  as.character(jsonlite::toJSON(doc, auto_unbox = TRUE, null = "null", digits = NA, na = "null"))
}

#' @keywords internal
.co_observation_json <- function(obs) {
  for (key in c("variables", "observe")) {
    if (!is.null(obs[[key]])) obs[[key]] <- I(as.character(unlist(obs[[key]])))
  }
  if (!is.null(obs$tables)) {
    obs$tables <- lapply(obs$tables, function(t) {
      if (!is.null(t$variables)) t$variables <- I(as.character(unlist(t$variables)))
      t
    })
  }
  if (!is.null(obs$arms)) {
    obs$arms <- lapply(obs$arms, function(a) {
      if (!is.null(a$observe)) a$observe <- I(as.character(unlist(a$observe)))
      a
    })
  }
  obs
}

#' Construct and validate a `co_model`
#' @keywords internal
.co_new_model <- function(doc) {
  json <- .co_model_json(doc)
  res <- .co_call("model", model = json)
  structure(
    list(document = .co_doc_normalize(doc), json = res$document_json,
         hash = res$model_hash, info = res),
    class = "co_model"
  )
}

#' @keywords internal
.co_rebuild <- function(m, doc) {
  .co_new_model(doc)
}

#' @export
print.co_model <- function(x, ...) {
  doc <- x$document
  names_v <- vapply(doc$variables, function(v) v$name, character(1))
  levels_v <- vapply(doc$variables, function(v) as.integer(v$levels), integer(1))
  multi <- names_v[levels_v != 2L]
  cat("<co_model>", if (length(names_v)) paste(names_v, collapse = ", ") else "(no variables)", "\n")
  if (length(multi)) {
    cat("  levels:", paste0(multi, "[", levels_v[match(multi, names_v)], "]", collapse = ", "), "\n")
  }
  if (length(doc$edges)) {
    cat("  edges:", paste(vapply(doc$edges, function(e) paste(e$from, "->", e$to), character(1)), collapse = ", "), "\n")
  }
  if (length(doc$latent_sets %||% list())) {
    cat("  latent:", paste(vapply(doc$latent_sets, function(s) paste0("{", paste(s$members, collapse = ", "), "}"), character(1)), collapse = ", "), "\n")
  }
  if (length(doc$monotone_edges %||% list())) {
    cat("  monotone:", paste(vapply(doc$monotone_edges, function(e) paste(e$from, "->", e$to), character(1)), collapse = ", "), "\n")
  }
  if (!is.null(doc$query)) cat("  query:", doc$query, "\n")
  if (length(doc$constraints)) cat("  constraints:", paste(doc$constraints, collapse = "; "), "\n")
  cat("  model hash:", x$hash, "\n")
  invisible(x)
}

#' @export
format.co_model <- function(x, ...) {
  paste(utils::capture.output(print(x)), collapse = "\n")
}

# ------------------------------------------------------------------ inspection

#' Variables of a model
#'
#' @param m A `co_model`.
#' @return A data frame with `name`, `levels` and `latent_set` (the index of the latent set
#'   the variable belongs to, `NA` if none).
#' @export
variables <- function(m) {
  .co_check_model(m)
  doc <- m$document
  nm <- vapply(doc$variables, function(v) v$name, character(1))
  lv <- vapply(doc$variables, function(v) as.integer(v$levels), integer(1))
  lab <- lapply(doc$variables, function(v) v$labels %||% NA_character_)
  ls <- rep(NA_integer_, length(nm))
  for (i in seq_along(doc$latent_sets %||% list())) {
    ls[nm %in% doc$latent_sets[[i]]$members] <- i
  }
  data.frame(
    name = nm, levels = lv,
    labels = vapply(lab, function(l) if (all(is.na(l))) NA_character_ else paste(l, collapse = "|"), character(1)),
    latent_set = ls, stringsAsFactors = FALSE
  )
}

#' Edges of a model
#'
#' @param m A `co_model`.
#' @return A data frame with `from`, `to` and `monotone` (logical).
#' @export
edges <- function(m) {
  .co_check_model(m)
  doc <- m$document
  mono <- vapply(doc$monotone_edges %||% list(), function(e) paste(e$from, e$to), character(1))
  if (!length(doc$edges)) {
    return(data.frame(from = character(), to = character(), monotone = logical()))
  }
  data.frame(
    from = vapply(doc$edges, function(e) e$from, character(1)),
    to = vapply(doc$edges, function(e) e$to, character(1)),
    monotone = vapply(doc$edges, function(e) paste(e$from, e$to) %in% mono, logical(1)),
    stringsAsFactors = FALSE
  )
}

#' Latent sets of a model
#'
#' @param m A `co_model`.
#' @return A list of character vectors, one per latent set.
#' @export
latent_sets <- function(m) {
  .co_check_model(m)
  lapply(m$document$latent_sets %||% list(), function(s) s$members)
}

#' Monotone edges of a model
#'
#' @param m A `co_model`.
#' @return A character vector of `"from -> to"` strings.
#' @export
monotone_edges <- function(m) {
  .co_check_model(m)
  vapply(m$document$monotone_edges %||% list(), function(e) paste(e$from, "->", e$to), character(1))
}

#' Constraints of a model
#'
#' @param m A `co_model`.
#' @return A character vector.
#' @export
constraints <- function(m) {
  .co_check_model(m)
  as.character(m$document$constraints %||% character(0))
}

#' @keywords internal
.co_check_model <- function(m) {
  if (!inherits(m, "co_model")) {
    stop("`m` must be a co_model (see model())", call. = FALSE)
  }
  invisible(m)
}

# ------------------------------------------------------------------ builders

#' Set the query of a model
#'
#' @param m A `co_model`.
#' @param query A query string (`spec/query-language.md`), e.g. `"ATE(X -> Y)"` or
#'   `"p{Y(X = 1) = 1} - p{Y(X = 0) = 1}"`.
#' @return A new `co_model`.
#' @export
set_query <- function(m, query) {
  .co_check_model(m)
  doc <- m$document
  doc$query <- if (is.null(query)) NULL else as.character(query)
  .co_rebuild(m, doc)
}

#' Add a constraint to a model
#'
#' @param m A `co_model`.
#' @param constraint One constraint string, e.g. `"X(Z = 1) >= X(Z = 0)"`.
#' @return A new `co_model`.
#' @export
add_constraint <- function(m, constraint) {
  .co_check_model(m)
  doc <- m$document
  doc$constraints <- c(as.character(doc$constraints %||% character(0)), as.character(constraint))
  .co_rebuild(m, doc)
}

#' Replace the constraints of a model
#'
#' @param m A `co_model`.
#' @param constraints A character vector of constraint strings (`character(0)` clears them).
#' @return A new `co_model`.
#' @export
set_constraints <- function(m, constraints) {
  .co_check_model(m)
  doc <- m$document
  doc$constraints <- if (length(constraints)) as.character(constraints) else NULL
  .co_rebuild(m, doc)
}

#' Add a directed edge
#'
#' @param m A `co_model`.
#' @param from,to Variable names.
#' @return A new `co_model`.
#' @export
add_edge <- function(m, from, to) {
  .co_check_model(m)
  doc <- m$document
  doc$edges <- c(doc$edges, list(list(from = as.character(from), to = as.character(to))))
  .co_rebuild(m, doc)
}

#' Remove a directed edge
#'
#' @param m A `co_model`.
#' @param from,to Variable names.
#' @return A new `co_model`.
#' @export
remove_edge <- function(m, from, to) {
  .co_check_model(m)
  doc <- m$document
  keep <- !vapply(doc$edges, function(e) e$from == from && e$to == to, logical(1))
  doc$edges <- doc$edges[keep]
  doc$monotone_edges <- Filter(function(e) !(e$from == from && e$to == to), doc$monotone_edges %||% list())
  .co_rebuild(m, doc)
}

#' Add a latent set
#'
#' @param m A `co_model`.
#' @param members Character vector of at least two variable names.
#' @return A new `co_model`.
#' @export
add_latent <- function(m, members) {
  .co_check_model(m)
  members <- as.character(members)
  if (length(members) < 2L) {
    stop("a latent set needs at least two members", call. = FALSE)
  }
  doc <- m$document
  doc$latent_sets <- c(doc$latent_sets %||% list(), list(list(members = members)))
  .co_rebuild(m, doc)
}

#' Remove a latent set
#'
#' @param m A `co_model`.
#' @param members Character vector of members; the set with exactly these members is removed.
#' @return A new `co_model`.
#' @export
remove_latent <- function(m, members) {
  .co_check_model(m)
  key <- sort(as.character(members))
  doc <- m$document
  keep <- !vapply(doc$latent_sets %||% list(), function(s) identical(sort(s$members), key), logical(1))
  doc$latent_sets <- (doc$latent_sets %||% list())[keep]
  if (!length(doc$latent_sets)) doc$latent_sets <- NULL
  .co_rebuild(m, doc)
}

#' Set level counts (and optional labels)
#'
#' @param m A `co_model`.
#' @param levels Named integer vector of level counts.
#' @param labels Optional named list of character vectors, one per variable, with the level
#'   labels.
#' @return A new `co_model`.
#' @export
set_levels <- function(m, levels, labels = NULL) {
  .co_check_model(m)
  if (is.null(names(levels))) {
    stop("`levels` must be a named integer vector", call. = FALSE)
  }
  doc <- m$document
  for (i in seq_along(doc$variables)) {
    nm <- doc$variables[[i]]$name
    if (nm %in% names(levels)) doc$variables[[i]]$levels <- as.integer(levels[[nm]])
    if (!is.null(labels) && nm %in% names(labels)) {
      doc$variables[[i]]$labels <- as.character(labels[[nm]])
    }
  }
  .co_rebuild(m, doc)
}

#' Set the monotone edges
#'
#' @param m A `co_model`.
#' @param edges A character vector of `"from -> to"` strings, or `NULL` to clear them.
#' @return A new `co_model`.
#' @export
set_monotone <- function(m, edges) {
  .co_check_model(m)
  doc <- m$document
  if (is.null(edges) || !length(edges)) {
    doc$monotone_edges <- NULL
    return(.co_rebuild(m, doc))
  }
  parsed <- lapply(as.character(edges), function(s) {
    parts <- trimws(strsplit(s, "->", fixed = TRUE)[[1]])
    if (length(parts) != 2L) {
      stop(sprintf("monotone edge %s must be written \"from -> to\"", sQuote(s)), call. = FALSE)
    }
    list(from = parts[1], to = parts[2])
  })
  doc$monotone_edges <- parsed
  .co_rebuild(m, doc)
}

#' Set the observation regime
#'
#' @param m A `co_model`.
#' @param regime One of `"joint"` (the default), `"selection"`, `"marginal"`,
#'   `"missing_cells"`, `"experimental"`.
#' @param ... Fields of the regime, as in `spec/observation-regimes.md`; e.g.
#'   `condition = list(S = 1)` for a selection regime, `tables = list(list(variables = c("X", "Z")))`
#'   for marginal tables, `arms = list(list(do = list(X = 1), observe = "Y"))` for experimental
#'   arms.
#' @return A new `co_model`.
#' @export
set_observation <- function(m, regime = "joint", ...) {
  .co_check_model(m)
  doc <- m$document
  fields <- list(...)
  if (identical(regime, "joint") && !length(fields)) {
    doc$observation <- NULL
  } else {
    doc$observation <- c(list(regime = regime), fields)
  }
  .co_rebuild(m, doc)
}

#' Set (or clear) the side partition
#'
#' @param m A `co_model`.
#' @param left,right Character vectors partitioning the observed variables. `left = NULL`
#'   restores the automatic partition.
#' @return A new `co_model`.
#' @export
set_sides <- function(m, left, right) {
  .co_check_model(m)
  doc <- m$document
  if (is.null(left)) {
    doc$sides <- NULL
  } else {
    doc$sides <- list(left = as.character(left), right = as.character(right))
  }
  .co_rebuild(m, doc)
}

#' Set model metadata
#'
#' @param m A `co_model`.
#' @param title,description,citation Free text stored in the `.cobound` document (never
#'   affects results and not part of the model hash).
#' @return A new `co_model`.
#' @export
set_metadata <- function(m, title = NULL, description = NULL, citation = NULL) {
  .co_check_model(m)
  doc <- m$document
  md <- doc$metadata %||% list()
  for (f in c("title", "description", "citation")) {
    v <- get(f)
    if (!is.null(v)) md[[f]] <- as.character(v)
  }
  doc$metadata <- if (length(md)) md else NULL
  .co_rebuild(m, doc)
}

#' Add a symbolic parameter
#'
#' Parameters are the Tier A3 sensitivity parameters: named rationals with a range, usable in
#' `prob_constraint` constraints (card X2).
#'
#' @param m A `co_model`.
#' @param name Parameter name.
#' @param lower,upper Rational range.
#' @param default Default value (`lower` when omitted).
#' @return A new `co_model`.
#' @export
add_parameter <- function(m, name, lower, upper, default = NULL) {
  .co_check_model(m)
  doc <- m$document
  doc$parameters <- c(doc$parameters %||% list(), list(list(
    name = as.character(name),
    lower = .co_rat(lower),
    upper = .co_rat(upper),
    default = .co_rat(if (is.null(default)) lower else default)
  )))
  .co_rebuild(m, doc)
}
