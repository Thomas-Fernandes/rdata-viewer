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
export const PREPARE_OBJECT_R = `
function(x, max_rows) {
  not_a_table <- function() {
    stop("This object (", paste(class(x), collapse = "/"), ") cannot be shown as",
      " a table yet. Data frames, matrices and lists of equal-length columns can.",
      call. = FALSE)
  }

  # integer64 (bigint columns from databases) stores 64-bit integers in the
  # bits of a double. Above 2^53 a double is no longer exact: return text.
  integer64_text <- function(v) {
    bytes <- writeBin(as.vector(unclass(v)), raw(), endian = "little")
    words <- readBin(bytes, "integer", 2 * length(v), endian = "little")
    words <- matrix(as.numeric(words), nrow = 2)
    low <- words[1, ]
    high <- words[2, ]
    # R reads the bits of -2^31 as NA. In integer64 only -2^63 (low == 0) is NA.
    low[is.na(low)] <- -2^31
    high[is.na(high) & low != 0] <- -2^31
    low <- ifelse(low < 0, low + 2^32, low)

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

  # Classes with their own format() method: dates, durations, versions, roman
  # numerals... The stored value is not what R prints.
  formatted <- sub("format.", "", fixed = TRUE,
    grep("^format[.]", ls(get(".__S3MethodsTable__.", baseenv())), value = TRUE))

  as_text <- function(v, text) {
    text[is.na(v)] <- NA
    text
  }

  # Dates are sent as text, which still sorts in order: Perspective shifts its
  # own date type by a day in time zones west of UTC.
  plain <- function(v) {
    if (inherits(v, "AsIs")) oldClass(v) <- setdiff(oldClass(v), "AsIs")
    if (is.factor(v)) as.character(v)
    else if (inherits(v, "integer64")) {
      text <- integer64_text(v)
      value <- as.numeric(text)
      if (all(abs(value) < 2^53, na.rm = TRUE)) value else text
    }
    else if (inherits(v, "POSIXt")) as_text(v, format(v, usetz = TRUE))
    else if (inherits(v, formatted) && !is.data.frame(v)) as_text(v, trimws(format(v)))
    else if (is.list(v)) vapply(v, cell, "", USE.NAMES = FALSE)
    else if (is.complex(v) || is.raw(v)) as_text(v, format(v))
    else v
  }

  # The text of one value of a list column.
  cell <- function(v) {
    if (is_opaque(v)) return(refusal(v))
    if (!is.atomic(v) && !(is.list(v) && length(v) > 0)) return(format(list(v)))
    text <- if (inherits(v, "integer64")) integer64_text(v) else plain(v)
    if (length(text) != length(v)) return(refusal(v))
    if (is.numeric(text)) text <- format(text, trim = TRUE)
    paste(text, collapse = ", ")
  }

  # Only the package that defines these classes knows what their parts mean.
  is_opaque <- function(v) isS4(v) || inherits(v, "vctrs_rcrd")
  refusal <- function(v) paste0("<", class(v)[1], ": cannot be shown yet>")

  # R drops the class of a part of a column when its package is not loaded.
  keep_class <- function(part, whole) {
    oldClass(part) <- oldClass(whole)
    part
  }

  # NULL for the classes that cannot give one of their columns, such as hexmode.
  split_matrix <- function(v) {
    tryCatch({
      columns <- lapply(seq_len(ncol(v)), function(j) keep_class(v[, j], v))
      names(columns) <- colnames(v)
      columns
    }, error = function(e) NULL)
  }

  # Matrix and data frame columns become one column each, named as R does.
  flatten <- function(v, name) {
    parts <- if (is.data.frame(v)) flatten_all(v) else if (is.matrix(v)) split_matrix(v)
    if (length(parts) == 0) return(structure(list(v), names = name))

    inner <- names(parts)
    if (length(parts) == 1) names(parts) <- if (is.null(inner)) name else inner
    if (length(parts) > 1) {
      names(parts) <- paste(name, if (is.null(inner)) seq_along(parts) else inner, sep = ".")
    }
    parts
  }
  flatten_all <- function(columns) {
    labels <- names(columns)
    if (is.null(labels)) labels <- character(length(columns))
    do.call(c, unname(Map(flatten, unclass(columns), labels)))
  }

  row_labels <- function(v) {
    if (is.data.frame(v)) {
      labels <- attr(v, "row.names")
      if (is.character(labels)) labels
    }
    else if (is.matrix(v)) rownames(v)
    else names(v)
  }

  is_column <- function(v) {
    is.atomic(v) || (is.list(v) && (!is.object(v) || inherits(v, formatted)))
  }

  # Its row and column labels are not those of a matrix.
  if (inherits(x, "ftable")) x <- as.data.frame(x)

  if (is.data.frame(x)) {
    total_rows <- nrow(x)
    labels <- row_labels(x)
  } else if (is.matrix(x)) {
    total_rows <- nrow(x)
    labels <- row_labels(x)
    parts <- split_matrix(x)
    if (is.null(parts)) not_a_table()
    x <- parts
    if (is.null(names(x))) names(x) <- sprintf("[,%d]", seq_along(x))
  } else {
    if (!is.list(x) || !is_column(x)) not_a_table()
    if (is.object(x)) x <- list(x = x)
    total_rows <- unique(vapply(x, NROW, 1L))
    if (length(total_rows) > 1 || !all(vapply(x, is_column, NA))) not_a_table()
    labels <- unique(Filter(length, lapply(x, row_labels)))
    labels <- if (length(labels) == 1) labels[[1]]
    if (is.null(names(x))) names(x) <- character(length(x))
    names(x) <- ifelse(nzchar(names(x)), names(x), sprintf("[[%d]]", seq_along(x)))
  }

  columns <- flatten_all(x)
  if (length(columns) == 0) stop("This object has no columns.", call. = FALSE)
  if (!is.null(labels)) columns <- c(list("(row names)" = labels), columns)

  shown_rows <- min(total_rows, max_rows)
  readable <- function(v) {
    if (length(v) != total_rows || is_opaque(v)) return(NULL)
    # A part of a POSIXlt whose fields have different lengths is NA.
    if (inherits(v, "POSIXlt")) v <- balancePOSIXlt(v)
    plain(keep_class(v[seq_len(shown_rows)], v))
  }
  # A column that fails must not hide the others.
  columns <- lapply(columns, function(v) {
    shown <- tryCatch(readable(v), error = function(e) NULL)
    if (is.atomic(shown) && length(shown) == shown_rows) shown
    else rep(refusal(v), shown_rows)
  })
  types <- vapply(columns, function(v) {
    switch(typeof(v), logical = "boolean", integer = "integer", double = "float", "string")
  }, "")

  list(
    names = make.unique(ifelse(is.na(names(columns)), "<NA>", names(columns))),
    types = unname(types),
    columns = unname(columns),
    total_rows = total_rows,
    shown_rows = shown_rows
  )
}
`;
