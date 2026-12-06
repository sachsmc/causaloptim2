#' The single R entry point: a JSON request in, a JSON envelope out.

# nolint start

#'
#' @export
co_api <- function(request) .Call(wrap__co_api, request)

#' The engine's bound result rendered as text (used by `print`/`format`).
#'
#' @export
co_bounds_text <- function(bounds_json) .Call(wrap__co_bounds_text, bounds_json)


# nolint end
