#' Read and write `.cobound` projects
#'
#' `write_cobound()` writes the canonical 2-space-indented UTF-8 JSON the engine produces (so the
#' file is byte-for-byte the engine's normal form, and `metadata`, `layout` and `extensions` are
#' preserved). `read_cobound()` validates the file against the model schema and the normative
#' checks and returns a `co_model`.
#'
#' @param m A `co_model`.
#' @param path A file path.
#' @return `write_cobound()` returns `path` invisibly; `read_cobound()` returns a `co_model`.
#' @seealso [read_bounds()], [to_json()]
#' @examples
#' m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
#' f <- tempfile(fileext = ".cobound")
#' write_cobound(m, f)
#' identical(model_hash(read_cobound(f)), model_hash(m))
#' @export
read_cobound <- function(path) {
  if (!is.character(path) || length(path) != 1L) {
    stop("`path` must be a single file path", call. = FALSE)
  }
  if (!file.exists(path)) {
    stop(sprintf("no such file: %s", path), call. = FALSE)
  }
  txt <- paste(readLines(path, warn = FALSE), collapse = "\n")
  res <- .co_call("model", model = txt)
  doc <- .co_doc_normalize(jsonlite::fromJSON(res$document_json, simplifyVector = FALSE))
  structure(
    list(document = doc, json = res$document_json, hash = res$model_hash, info = res),
    class = "co_model"
  )
}

#' @rdname read_cobound
#' @export
write_cobound <- function(m, path) {
  .co_check_model(m)
  con <- file(path, open = "wb")
  on.exit(close(con))
  writeBin(charToRaw(enc2utf8(paste0(m$json, "\n"))), con)
  invisible(path)
}

#' Read and write bound results
#'
#' R writes the model's level labels and cardinalities as a namespaced JSON extension, when
#' available. Reloaded bounds can evaluate labeled data without solving the model again.
#' For bound results without that extension, use zero-based level indices in empirical data.
#'
#' @param b A `co_bounds`.
#' @param path A file path.
#' @return `read_bounds()` returns a `co_bounds`; an embedded model is hash-checked and restored
#'   so certificates can be reconstructed. `write_bounds()` returns `path` invisibly.
#' @export
read_bounds <- function(path) {
  if (!file.exists(path)) {
    stop(sprintf("no such file: %s", path), call. = FALSE)
  }
  txt <- paste(readLines(path, warn = FALSE), collapse = "\n")
  parsed <- jsonlite::fromJSON(txt, simplifyVector = FALSE)
  if (is.null(parsed$schema_version) || is.null(parsed$lower) || is.null(parsed$upper)) {
    .co_abort(list(list(
      code = "X001", severity = "error",
      message = sprintf("%s is not a bound-result JSON file", path)
    )))
  }
  .co_read_bound_result(parsed, txt)
}

#' @rdname read_bounds
#' @export
write_bounds <- function(b, path) {
  .co_check_bounds(b)
  con <- file(path, open = "wb")
  on.exit(close(con))
  writeBin(charToRaw(enc2utf8(paste0(to_json(b), "\n"))), con)
  invisible(path)
}

#' JSON text of a model or a bound result
#'
#' @param x A `co_model` or a `co_bounds`.
#' @param pretty Pretty-print (2-space indent).
#' @return A string.
#' @export
to_json <- function(x, pretty = TRUE) {
  if (inherits(x, "co_model")) {
    return(if (isTRUE(pretty)) x$json else .co_model_json(x$document))
  }
  if (inherits(x, "co_bounds")) {
    result <- x$result
    vars <- .co_variable_encoding(x)
    if (length(vars)) {
      enc <- list(variables = vars)
      map <- attr(x, "names_1x")
      if (length(map)) enc$names_1x <- as.list(map)
      result$extensions[["x-causaloptim2-r-encoding"]] <- enc
    }
    return(as.character(jsonlite::toJSON(result, auto_unbox = TRUE, null = "null",
      pretty = pretty, digits = NA
    )))
  }
  stop("`x` must be a co_model or a co_bounds", call. = FALSE)
}

#' Model or bounds from JSON text
#'
#' Dispatches on the content: a document with `variables` and `schema_version` is a model, a
#' document with `lower` and `upper` is a bound result.
#'
#' @param text JSON text.
#' @return A `co_model` or a `co_bounds`.
#' @export
from_json <- function(text) {
  parsed <- jsonlite::fromJSON(text, simplifyVector = FALSE)
  if (!is.null(parsed$variables) && !is.null(parsed$schema_version)) {
    return(read_cobound_text(text))
  }
  if (!is.null(parsed$lower) && !is.null(parsed$upper)) {
    return(.co_read_bound_result(parsed, text))
  }
  .co_abort(list(list(
    code = "X001", severity = "error",
    message = "the JSON is neither a .cobound model nor a bound result"
  )))
}

.co_read_bound_result <- function(parsed, text) {
  # The Rust reader validates the entire result, including the canonical hash of
  # any embedded model, before exposing it to callers.
  checked <- .co_call("validate_bounds", bounds = text)
  model <- if (!is.null(checked$model_json)) read_cobound_text(checked$model_json) else NULL
  b <- structure(list(result = parsed, json = text, model = model, problem = NULL),
    class = "co_bounds")
  map <- parsed$extensions[["x-causaloptim2-r-encoding"]]$names_1x
  if (length(map)) attr(b, "names_1x") <- unlist(map, use.names = TRUE)
  b
}

#' @keywords internal
read_cobound_text <- function(text) {
  res <- .co_call("model", model = text)
  doc <- .co_doc_normalize(jsonlite::fromJSON(res$document_json, simplifyVector = FALSE))
  structure(
    list(document = doc, json = res$document_json, hash = res$model_hash, info = res),
    class = "co_model"
  )
}

#' Model hash
#'
#' The SHA-256 hash of the canonical model JSON (`spec/README.md` §4). Presentation (metadata,
#' layout, declaration order) does not affect it.
#'
#' @param m A `co_model`.
#' @return A string `"sha256:…"`.
#' @export
model_hash <- function(m) {
  .co_check_model(m)
  m$hash
}

#' causaloptim 1.x parameter names of a bound result
#'
#' Maps the 1.x observable names (`p10_1`) to the 2.0 identifier form, when every level is a
#' single digit (otherwise the 1.x names are ambiguous and `NULL` is returned).
#'
#' @param b A `co_bounds`.
#' @return A named character vector (names: 1.x names, values: identifier-form observables), or
#'   `NULL`.
#' @export
parameter_names_1x <- function(b) {
  .co_check_bounds(b)
  map <- attr(b, "names_1x")
  if (is.null(map) && !is.null(b$model)) {
    map <- .co_names_1x_for(b$model, NULL)
  }
  map
}
