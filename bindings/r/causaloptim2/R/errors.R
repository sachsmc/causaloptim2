#' Errors and diagnostics
#'
#' Every failure of the engine is signalled as a condition of class `co_error` whose
#' `diagnostics` element is a data frame with one row per engine diagnostic
#' (`code`, `severity`, `message`, `path`, `span_start`, `span_end`, `fix`). Codes are
#' those of `spec/query-language.md` §3 (`Q###`, `W###`), `M###` (model), `L2##`
#' (construction), `B3##` (solve) and `C401` (certificates).
#'
#' @name co_error
#' @keywords internal
NULL

.chr <- function(x) if (is.null(x) || !length(x)) NA_character_ else as.character(x)

.co_diagnostics_df <- function(diags) {
  empty <- data.frame(
    code = character(), severity = character(), message = character(),
    path = character(), span_start = integer(), span_end = integer(),
    fix = character(), stringsAsFactors = FALSE
  )
  if (is.null(diags) || !length(diags)) {
    return(empty)
  }
  if (is.data.frame(diags)) {
    return(diags)
  }
  rows <- lapply(diags, function(d) {
    span <- d$span
    data.frame(
      code = .chr(d$code),
      severity = if (is.null(d$severity)) "error" else .chr(d$severity),
      message = .chr(d$message),
      path = .chr(d$path),
      span_start = if (is.null(span$start)) NA_integer_ else as.integer(span$start),
      span_end = if (is.null(span$end)) NA_integer_ else as.integer(span$end),
      fix = .chr(d$fix),
      stringsAsFactors = FALSE
    )
  })
  do.call(rbind, rows)
}

.format_diagnostics <- function(df) {
  if (!nrow(df)) {
    return("causaloptim2: unknown error")
  }
  lines <- paste0(df$severity, "[", df$code, "]",
    ifelse(is.na(df$path), "", paste0(" ", df$path)), ": ", df$message,
    ifelse(is.na(df$fix), "", paste0("\n  fix: ", df$fix))
  )
  paste(lines, collapse = "\n")
}

.co_abort <- function(diags, call = NULL) {
  df <- .co_diagnostics_df(diags)
  cond <- structure(
    class = c("co_error", "error", "condition"),
    list(message = .format_diagnostics(df), call = call, diagnostics = df)
  )
  stop(cond)
}

#' Surface engine diagnostics
#'
#' Engine diagnostics have a severity: `error` (raised as a `co_error` by [.co_call()]),
#' `warning` (raised as an R warning of class `co_warning`) and `info` (a `message()`, so that
#' benign model notices — an enlarged side, an added latent common cause — stay visible without
#' making every `solve()` look like it went wrong). `suppressMessages()` silences the info level.
#' @keywords internal
.co_warn <- function(diags) {
  df <- .co_diagnostics_df(diags)
  df <- df[!is.na(df$severity) & df$severity != "error", , drop = FALSE]
  if (!nrow(df)) {
    return(invisible(NULL))
  }
  is_warning <- df$severity == "warning"
  if (any(is_warning)) {
    cond <- structure(
      class = c("co_warning", "warning", "condition"),
      list(message = .format_diagnostics(df[is_warning, , drop = FALSE]), call = NULL,
        diagnostics = df[is_warning, , drop = FALSE])
    )
    warning(cond)
  }
  if (any(!is_warning)) {
    message(.format_diagnostics(df[!is_warning, , drop = FALSE]))
  }
  invisible(NULL)
}

#' @export
print.co_error <- function(x, ...) {
  cat(conditionMessage(x), "\n", sep = "")
  invisible(x)
}

#' Engine call
#'
#' Sends one JSON request to the Rust engine and returns the `result` member, raising a
#' `co_error` for a failed request and warning for engine warnings.
#'
#' @param op The operation name (see `src/rust/src/lib.rs`).
#' @param ... Request fields.
#' @return The `result` member of the engine envelope, parsed from JSON.
#' @keywords internal
.co_call <- function(op, ..., call = NULL, .timeout = Inf) {
  req <- list(op = op, ...)
  req <- req[!vapply(req, is.null, logical(1))]
  txt <- .co_json_budget(req, "options")
  raw <- if (is.infinite(.timeout)) {
    co_api(as.character(txt))
  } else {
    # R time limits do not interrupt a native library call. Kill an isolated worker instead.
    tryCatch(callr::r(function(request) {
      get("co_api", envir = asNamespace("causaloptim2"), inherits = FALSE)(request)
    }, args = list(as.character(txt)), timeout = .timeout), callr_timeout_error = function(e) {
      .co_abort(list(list(code = "X103", severity = "error",
        message = sprintf("solve exceeded its %g-second timeout", .timeout))), call = call)
    })
  }
  out <- jsonlite::fromJSON(raw, simplifyVector = FALSE)
  if (!isTRUE(out$ok)) {
    .co_abort(out$diagnostics, call = call)
  }
  if (length(out$diagnostics)) {
    .co_warn(out$diagnostics)
  }
  out$result
}

# jsonlite emits doubles >= 1e15 in scientific notation with insufficient digits.
# Encode the validated integer as a quoted decimal first, then unquote only its
# budget field. This preserves all integers up to the public R limit of 2^53 - 1.
.co_json_budget <- function(x, path, pretty = FALSE) {
  parent <- x
  for (key in path) parent <- parent[[key]]
  budget <- parent$prune_budget
  if (!is.numeric(budget) || length(budget) != 1L || !is.finite(budget) ||
      budget < 0 || budget != floor(budget) || budget > 2^53 - 1) {
    return(as.character(jsonlite::toJSON(x, auto_unbox = TRUE, null = "null", digits = NA,
                                        pretty = pretty)))
  }
  decimal <- sprintf("%.0f", budget)
  # Choose a sentinel absent from the entire input, including user model text.
  original <- as.character(jsonlite::toJSON(x, auto_unbox = TRUE, null = "null", digits = NA,
                                           pretty = pretty))
  marker <- paste0("__co_exact_budget_", decimal, "__")
  while (grepl(marker, original, fixed = TRUE)) marker <- paste0(marker, "_")
  replace_budget <- function(obj, keys) {
    if (!length(keys)) {
      obj$prune_budget <- marker
    } else {
      obj[[keys[[1L]]]] <- replace_budget(obj[[keys[[1L]]]], keys[-1L])
    }
    obj
  }
  txt <- as.character(jsonlite::toJSON(replace_budget(x, path), auto_unbox = TRUE,
                                      null = "null", digits = NA, pretty = pretty))
  sep <- if (isTRUE(pretty)) ": " else ":"
  sub(paste0('"prune_budget"', sep, '"', marker, '"'),
      paste0('"prune_budget"', sep, decimal), txt, fixed = TRUE)
}

#' @keywords internal
.co_version <- local({
  cached <- NULL
  function() {
    if (is.null(cached)) {
      cached <<- .co_call("version")
    }
    cached
  }
})
