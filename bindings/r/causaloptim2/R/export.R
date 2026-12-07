#' Export bounds
#'
#' Renders a bound result as a document (LaTeX, MathML, Markdown, plain text, JSON) or as code
#' (R, Python, JavaScript, Stan, Julia) through `co_bounds::export` (card B1).
#'
#' @param b A `co_bounds`.
#' @param format One of `"latex"`, `"mathml"`, `"markdown"`, `"text"`, `"json"`, `"r"`,
#'   `"python"`, `"js"`, `"stan"`, `"julia"`.
#' @param file Optional path; when given the text is written there (UTF-8, no BOM) and the path
#'   is returned invisibly.
#' @param ... Options: `name` (code: base name of the generated functions, default `"bounds"`),
#'   `prob` (`"P"` or `"Pr"`), `notation` (`"full"` or `"subscript"`), `env` (`"cases"` or
#'   `"align"`), `standalone`, `uppercase`, `style` (`"report"` or `"1x"`), `order` (1.x
#'   variable order for `style = "1x"`), `math` (Markdown: LaTeX blocks).
#' @return The exported text (a string), or `file` invisibly.
#' @seealso [latex()], [export_lp()]
#' @examples
#' m <- model("Z -> X -> Y; X <-> Y", query = "ATE(X -> Y)")
#' b <- solve(m)
#' cat(latex(b))
#' @export
export <- function(b, format, file = NULL, ...) {
  .co_check_bounds(b)
  formats <- c("latex", "mathml", "markdown", "text", "json", "r", "python", "js", "stan", "julia")
  format <- match.arg(format, formats)
  opts <- list(...)
  known <- c("name", "prob", "notation", "env", "standalone", "uppercase", "style", "order", "math")
  unknown <- setdiff(names(opts), known)
  if (length(unknown)) {
    stop("unknown export options: ", paste(unknown, collapse = ", "), call. = FALSE)
  }
  if (!is.null(opts$order)) opts$order <- I(as.character(opts$order))
  bounds_json <- if (format == "json") to_json(b, pretty = FALSE) else b$json
  res <- .co_call("export", bounds = bounds_json, format = format, options = opts)
  text <- as.character(res$text)
  if (!is.null(file)) {
    con <- file(file, open = "wb")
    on.exit(close(con))
    writeBin(charToRaw(enc2utf8(text)), con)
    return(invisible(file))
  }
  text
}

#' LaTeX for the bounds
#'
#' Shorthand for `export(b, "latex", ...)`.
#'
#' @param b A `co_bounds`.
#' @param prob The probability symbol: `"P"` or `"Pr"`.
#' @param ... Further [export()] options (`notation`, `env`, `standalone`, `uppercase`).
#' @return A LaTeX string.
#' @export
latex <- function(b, prob = "P", ...) {
  export(b, "latex", prob = prob, ...)
}

#' Export the LP
#'
#' Writes the bounds LP in a solver's format. `"cdd_ine"` is the dual H-representation as fed to
#' cddlib, `"lrs"` the same for lrslib, `"mps"` the primal LP in free-format MPS, `"lp"` the
#' primal LP in CPLEX LP format, and `"json"` the primal LP as exact rationals (the same
#' structure as [lp()]).
#'
#' @param problem A `co_problem`.
#' @param format `"cdd_ine"`, `"lrs"`, `"mps"`, `"lp"` or `"json"`.
#' @param file Optional path (as in [export()]).
#' @param side `"lower"` or `"upper"`.
#' @param at For the numeric formats (`"mps"`, `"lp"`): a distribution over the observables,
#'   which fixes the right-hand side of `P q = p`. Required for those formats.
#' @param exact For `"json"`: return the JSON text (the default). Set `FALSE` to return the
#'   R structure from [lp()] if `file` is omitted.
#' @return The text, or `file` invisibly.
#' @export
export_lp <- function(problem, format, file = NULL, side = c("lower", "upper"), at = NULL,
                      exact = TRUE) {
  .co_check_problem(problem)
  format <- match.arg(format, c("cdd_ine", "lrs", "mps", "lp", "json"))
  side <- match.arg(side)
  req <- list(
    op = "export_lp", model = problem$model$json, format = format, side = side,
    options = list(merge_columns = isTRUE(problem$options$merge_columns))
  )
  if (!is.null(at)) req$at <- .co_probs_json(at, problem$model)
  if (format == "json" && !isTRUE(exact) && is.null(file)) return(lp(problem, side = side))
  out <- do.call(.co_call, req)
  text <- as.character(out$text)
  if (!is.null(file)) {
    con <- file(file, open = "wb")
    on.exit(close(con))
    writeBin(charToRaw(enc2utf8(text)), con)
    return(invisible(file))
  }
  text
}
