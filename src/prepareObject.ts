/**
 * R function that turns an R object into plain columns the grid can display.
 *
 * Everything whose stored value differs from what R prints (factors, dates,
 * integer64...) is converted here. Sent raw, those columns would show their
 * internal codes instead of their values.
 *
 * Returns list(names, types, columns, total_rows, shown_rows), where types are
 * Perspective column types.
 */
export const PREPARE_OBJECT_R = String.raw`
function(x, max_rows) {
  not_a_table <- function() {
    stop("This object (", paste(class(x), collapse = "/"), ") cannot be shown as",
      " a table yet. Data frames, matrices and lists of equal-length columns can.",
      call. = FALSE)
  }

  # integer64 (bigint columns from databases) stores 64-bit integers in the
  # bits of a double. Above 2^53 a double is no longer exact: return text.
  decode_integer64 <- function(v) {
    bytes <- writeBin(as.vector(unclass(v)), raw(), endian = "little")
    words <- readBin(bytes, "integer", 2 * length(v), endian = "little")
    words <- matrix(as.numeric(words), nrow = 2)
    low <- words[1, ]
    high <- words[2, ] # NA here is how integer64 encodes NA
    low[is.na(low)] <- -2^31
    low <- ifelse(low < 0, low + 2^32, low)
    value <- high * 2^32 + low
    if (all(abs(value) <= 2^53, na.rm = TRUE)) return(value)

    negative <- !is.na(high) & high < 0
    high <- ifelse(negative, -high - (low > 0), high)
    low <- ifelse(negative & low > 0, 2^32 - low, low)
    # 2^32 == 4294 * 1e6 + 967296, so every step below stays exact.
    tail <- high * 967296 + low
    head <- high * 4294 + tail %/% 1e6
    text <- ifelse(head > 0,
      paste0(sprintf("%.0f", head), sprintf("%06.0f", tail %% 1e6)),
      sprintf("%.0f", tail %% 1e6))
    text <- paste0(ifelse(negative, "-", ""), text)
    text[is.na(high)] <- NA
    text
  }

  as_text <- function(v, text) {
    text[is.na(v)] <- NA
    text
  }

  # Dates are sent as ISO text, which still sorts in order: Perspective shifts
  # its own date type by a day in time zones west of UTC.
  plain <- function(v) {
    if (is.factor(v)) as.character(v)
    else if (inherits(v, "Date")) as_text(v, format(v, "%Y-%m-%d"))
    else if (inherits(v, "POSIXt")) as_text(v, format(v, usetz = TRUE))
    else if (inherits(v, "integer64")) decode_integer64(v)
    else if (is.list(v)) format(v)
    else if (is.complex(v) || is.raw(v)) as_text(v, format(v))
    else as.vector(unclass(v))
  }

  # Matrix and data frame columns become one column each.
  flatten <- function(v, name) {
    if (length(dim(v)) != 2L) return(setNames(list(v), name))
    v <- as.data.frame(v)
    do.call(c, lapply(seq_along(v), function(i) {
      flatten(v[[i]], paste(name, names(v)[i], sep = "."))
    }))
  }

  if (!is.data.frame(x)) {
    if (!is.matrix(x) && !is.list(x)) not_a_table()
    x <- tryCatch(as.data.frame(x), error = function(e) not_a_table())
  }
  if (ncol(x) == 0) stop("This data frame has no columns.", call. = FALSE)

  # Tibbles, data.tables, sf... : their packages are not loaded here.
  class(x) <- "data.frame"
  total_rows <- nrow(x)
  if (total_rows > max_rows) x <- x[seq_len(max_rows), , drop = FALSE]

  columns <- do.call(c, lapply(seq_along(x), function(i) flatten(x[[i]], names(x)[i])))
  if (is.character(attr(x, "row.names"))) {
    columns <- c(list("(row names)" = row.names(x)), columns)
  }

  columns <- lapply(columns, plain)
  types <- vapply(columns, function(v) {
    switch(typeof(v), logical = "boolean", integer = "integer", double = "float", "string")
  }, "")

  list(
    names = make.unique(names(columns)),
    types = unname(types),
    columns = unname(columns),
    total_rows = total_rows,
    shown_rows = nrow(x)
  )
}
`;
