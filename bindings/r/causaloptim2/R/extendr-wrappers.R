#' The single R entry point: a JSON request in, a JSON envelope out.

# nolint start

#'
#' @param request A JSON string with an `op` member and that operation's fields.
#' @return The JSON response envelope as a string.
#' @export
co_api <- function(request) .Call(wrap__co_api, request)

#' The engine's bound result rendered as text (used by `print`/`format`).
#'
#' @param bounds_json A bound-result JSON string.
#' @return The engine's text rendering.
#' @export
co_bounds_text <- function(bounds_json) .Call(wrap__co_bounds_text, bounds_json)


# nolint end
