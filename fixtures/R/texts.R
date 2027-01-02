# Writes what R shows of each fixture: names, sizes, classes, tables as text,
# and code. Every file with the same JSON in expected/ must give the same texts.
# Usage: Rscript texts.R <stage folder>

source("R/to-json.R") # for quoted, write_utf8
source("R/read.R")
source("R/internals.R")

# Classes that change how a vector is shown. The others are shown as stored.
known <- c(
  "factor", "Date", "POSIXct", "POSIXlt", "difftime", "hms", "ITime", "integer64",
  "numeric_version", "haven_labelled", "yearmon", "yearqtr", "units"
)
# Classes that change nothing, as R says here. "AsIs" does not change strings.
plain <- c(
  "IDate", "R_system_version", "array", "character", "double", "glue", "haven_labelled_spss",
  "integer", "list", "logical", "matrix", "mts", "noquote", "ordered", "package_version", "table", "ts",
  "vctrs_list_of", "vctrs_vctr"
)
# Not inherits(), which needs the package of an S4 class.
has_class <- function(x, class) any(class %in% oldClass(x))
known_class <- function(x) c(intersect(oldClass(x), known), "none")[1]
# R lists these as vectors.
is_vector <- function(x) is.atomic(x) && !is.null(x) || has_class(x, c("POSIXlt", "numeric_version"))

frame_of <- function(x, rows) {
  structure(list(x = x), row.names = .set_row_names(rows), class = "data.frame")
}

# What printing a data frame writes for a column, without the spaces that align
# it, and NA when it is missing.
format_column <- function(x, rows) {
  if (is.factor(x)) x <- as.character(x)
  if (is.character(x)) return(encodeString(x, na.encode = FALSE))
  text <- as.matrix(format.data.frame(frame_of(x, rows), na.encode = FALSE))
  as.vector(if (is.list(x)) encodeString(text) else trimws(text))
}

column_texts <- function(x, rows = length(x)) {
  text <- switch(known_class(x),
    none = format_column(if (all(oldClass(x) %in% c(plain, if (is.character(x)) "AsIs"))) x else unclass(x), rows),
    POSIXct = ,
    POSIXlt = format(x, usetz = TRUE),
    haven_labelled = labelled_texts(x),
    format_column(x, rows)
  )
  as.vector(text)
}

# The value, then its label.
labelled_texts <- function(x) {
  labels <- attr(x, "labels")
  value <- as.vector(unclass(x))
  text <- format_column(value, length(value))
  tag <- if (is.double(value)) haven::na_tag(value) else rep(NA, length(value))
  text[!is.na(tag)] <- paste0("NA(", tag[!is.na(tag)], ")")
  same <- function(i) {
    label_tag <- if (is.double(labels)) haven::na_tag(labels) else rep(NA, length(labels))
    found <- if (is.nan(value[i])) which(is.nan(labels))
    else if (is.na(tag[i])) which(unclass(labels) == value[i])
    else which(label_tag == tag[i])
    names(labels)[found[1]]
  }
  label <- vapply(seq_along(value), same, "")
  # Values that SPSS counts as missing.
  is_marked <- is.na(x) & !is.na(value)
  text[is_marked] <- paste0(text[is_marked], " (NA)")
  ifelse(is.na(label), text, paste0(text, " [", label, "]"))
}

# What `read` gives for each column of a data frame, where those of a matrix or of
# a data frame that is in it are columns too.
frame_columns <- function(x, read) {
  rows <- nrow(x)
  columns <- lapply(unclass(x), function(column) {
    if (has_class(column, "data.frame")) return(frame_columns(column, read))
    values <- read(column, rows)
    if (length(dim(column)) < 2) return(list(values))
    values <- matrix(unclass(values), rows, prod(dim(column)[-1]))
    lapply(seq_len(ncol(values)), function(j) values[, j])
  })
  unname(unlist(unname(columns), recursive = FALSE))
}

# Where order() finds the rows, both ways. "null" for what the viewer does not sort.
orders_of <- function(x) {
  if (!is.atomic(x) || is.null(x) || is.raw(x)) return("null")
  order <- if (has_class(x, "integer64")) bit64::order else base::order
  if (known_class(x) == "none" || is.character(x)) x <- as.vector(unclass(x))
  if (is.character(x)) {
    x <- enc2utf8(x)
    if (any(Encoding(x) == "bytes") || !all(validUTF8(x))) return("null")
    # As arrange() of dplyr. Without this method, it depends on the computer.
    order <- function(...) base::order(..., method = "radix")
  }
  orders <- lapply(c(FALSE, TRUE), function(is_down) order(x, decreasing = is_down))
  paste0("[", paste(vapply(orders, json_numbers, ""), collapse = ","), "]")
}

# How many elements are missing. "null" for those that the viewer cannot tell.
missing_of <- function(x) {
  is_read <- has_class(x, "POSIXlt") || has_class(x, "numeric_version")
  if (is.raw(x) || !(is.atomic(x) || is_read)) "null" else as.character(sum(is.na(x)))
}

names_or <- function(names, default) if (is.null(names)) default else encodeString(names, na.encode = FALSE)

brackets <- function(n, before = "[", after = "]") {
  if (n == 0) character() else paste0(before, seq_len(n), after)
}

table_of <- function(x) {
  size <- length(attr(x, "dim"))
  if (has_class(x, "data.frame")) {
    names <- colnames(as.matrix(format.data.frame(x, na.encode = FALSE)))
    columns <- frame_columns(x, function(column, rows) {
      if (length(dim(column)) < 2) column_texts(column, rows) else format_column(column, rows)
    })
    stopifnot(length(names) == length(columns))
    list(
      rows = encodeString(row.names(x)), names = names_or(names, character()),
      columns = columns, stored = frame_columns(x, function(column, rows) column)
    )
  } else if (size == 2) {
    plain <- unclass(x)
    attributes(plain) <- list(dim = dim(x))
    list(
      rows = names_or(rownames(x), brackets(nrow(x), after = ",]")),
      names = names_or(colnames(x), brackets(ncol(x), "[,")),
      columns = lapply(seq_len(ncol(x)), function(j) column_texts(plain[, j])),
      stored = lapply(seq_len(ncol(x)), function(j) plain[, j])
    )
  } else if (size < 2 && is_vector(x)) {
    names <- if (size == 1) dimnames(x)[[1]] else if (is.atomic(x)) names(x)
    list(rows = names_or(names, brackets(length(x))), names = "", columns = list(column_texts(x)), stored = list(x))
  }
}

code_of <- function(x) {
  source <- attr(x, "srcref")
  if (!is.null(source)) return(paste(as.character(source), collapse = "\n"))
  if (is.symbol(x)) return(as.character(x))
  # R prints the attributes of functions apart.
  if (is.function(x)) attributes(x) <- NULL
  # Nor does it give the code of what is marked as S4.
  if (isS4(x) && is.language(x)) x <- asS4(x, FALSE)
  if (is.function(x) || is.language(x)) paste(deparse(x), collapse = "\n")
}

# The matrices of an array, with the names that printing it gives them.
slices_of <- function(x) {
  dim <- attr(x, "dim")
  if (length(dim) < 3 || length(x) == 0) return(list())
  size <- dim[1:2]
  slice <- function(k) {
    values <- as.vector(x)[seq_len(prod(size)) + (k - 1) * prod(size)]
    node(array(values, size, dimnames(x)[1:2]))
  }
  slices <- lapply(seq_len(prod(dim[-(1:2)])), slice)
  setNames(slices, grep("^, , ", capture.output(print(x)), value = TRUE))
}

# R stops when one is given to a function.
missing_argument <- "{\"class\":[\"name\"],\"type\":\"symbol\",\"length\":1,\"code\":\"\"}"

# What is under an object, by name. `seen` stops at the environments that are
# around it.
children_of <- function(x, seen) {
  if (is.environment(x)) {
    if (any(vapply(seen, identical, NA, x))) return(NULL)
    if (is_special(x)) return(list())
    seen <- c(seen, x)
    names <- sort(ls(x, all.names = TRUE, sorted = FALSE), method = "radix")
    return(lapply(setNames(names, encodeString(names)), function(name) {
      # Code must not run, and an argument can be missing.
      found <- if (bindingIsActive(name, x)) list() else describe_variable(name, x)
      if (identical(found["value"], list(value = quote(expr = )))) return(missing_argument)
      if (is.null(found$value) || typeof(found$value) == "...") "{}" else node(found$value, seen)
    }))
  }
  items <- list()
  if ((is.list(x) && !is_vector(x)) || is.pairlist(x) || is.expression(x)) {
    items <- if (is.pairlist(x)) as.list(x) else unclass(x)
    names <- names(items)
    empty <- if (is.null(names)) seq_along(items) else which(!is.na(names) & names == "")
    names <- encodeString(if (is.null(names)) character(length(items)) else names, na.encode = FALSE)
    names[empty] <- sprintf("[[%d]]", empty)
    attributes(items) <- NULL
    names(items) <- names
  }
  are_missing <- vapply(items, identical, NA, quote(expr = ))
  items[are_missing] <- missing_argument
  items[!are_missing] <- lapply(items[!are_missing], node, seen)
  inside <- c(items, slices_of(x))
  if (is.function(x) && !is.primitive(x) && !is_special(environment(x))) {
    inside <- c(inside, list(environment = node(environment(x), seen)))
  }
  hidden <- c("names", "class", "dim", "dimnames", "row.names", "srcref")
  others <- if (!is.symbol(x)) attributes(x)
  others <- others[!names(others) %in% hidden]
  if (length(others) > 0) names(others) <- encodeString(names(others))
  c(inside, lapply(others, function(x) node(if (identical(x, NULL_SLOT)) NULL else x, seen)))
}

is_special <- function(env) {
  identical(env, globalenv()) || identical(env, emptyenv()) || identical(env, baseenv()) ||
    isNamespace(env) || !is.null(attr(env, "path"))
}

json_numbers <- function(x) paste0("[", paste(x, collapse = ","), "]")

json_strings <- function(x) {
  paste0("[", paste(ifelse(is.na(x), "null", quoted(enc2utf8(x))), collapse = ","), "]")
}

node <- function(x, seen = list()) {
  size <- if (has_class(x, "data.frame")) dim(x) else if (isS4(x) && !is.atomic(x)) attr(x, "Dim") else attr(x, "dim")
  # S4 classes compute it, and it is not in the file for the environments of R.
  count <- if (isS4(x) || (is.environment(x) && is_special(x))) NULL
  else if (is.environment(x) || has_class(x, "POSIXlt")) length(x)
  else length(unclass(x))
  fields <- list(
    class = json_strings(class(x)),
    type = quoted(typeof(x)),
    dim = if (!is.null(size)) json_numbers(size),
    length = if (!is.null(count)) as.character(count),
    code = if (!is.null(code <- code_of(x))) quoted(if (validUTF8(code)) enc2utf8(code) else encodeString(code))
  )
  table <- table_of(x)
  if (!is.null(table)) {
    columns <- paste(vapply(table$columns, json_strings, ""), collapse = ",")
    fields$table <- paste0(
      "{\"rows\":", json_strings(table$rows), ",\"names\":", json_strings(table$names),
      ",\"columns\":[", columns, "],\"orders\":[", paste(vapply(table$stored, orders_of, ""), collapse = ","),
      "],\"missing\":[", paste(vapply(table$stored, missing_of, ""), collapse = ","), "]}"
    )
  }
  children <- children_of(x, seen)
  if (is.null(children)) fields$children <- "null"
  if (length(children) > 0) {
    inside <- paste0("[", json_names(names(children)), ",", unlist(children), "]", collapse = ",\n")
    fields$children <- paste0("[\n", inside, "]")
  }
  fields <- unlist(fields)
  paste0("{", paste0("\"", names(fields), "\":", fields, collapse = ","), "}")
}

json_names <- function(x) ifelse(is.na(x), "null", quoted(enc2utf8(x)))

if (sys.nframe() == 0) {
  args <- commandArgs(trailingOnly = TRUE)
  # Their classes have their own way to be shown.
  for (package in c("bit64", "data.table", "glue", "haven", "hms", "units", "vctrs", "zoo")) loadNamespace(package)
  # Two classes of cases.R: R only counts the slots of those that it knows.
  setClass("Single", representation(name = "character"), where = globalenv())
  setClass("Person", where = globalenv(), representation(
    name = "character", age = "numeric", note = "ANY"
  ))
  stage <- args[1]
  dir.create(file.path(stage, "texts"), showWarnings = FALSE)
  manifest <- readLines(file.path(stage, "manifest.json"), encoding = "UTF-8")
  rows <- grep("^  \\{\"file\": \"files/", manifest, value = TRUE)
  field <- function(name) sub(paste0(".*\"", name, "\": \"([^\"]*)\".*"), "\\1", rows)
  done <- list()
  for (i in seq_along(rows)) {
    objects <- read_objects(file.path(stage, field("file")[i]))
    names <- if (is.null(names(objects))) "" else encodeString(names(objects))
    nodes <- vapply(objects, node, "")
    text <- "[]\n"
    if (length(nodes) > 0) {
      text <- paste0("[", paste0("[", quoted(names), ",", nodes, "]", collapse = ",\n"), "]\n")
    }
    name <- basename(field("expected")[i])
    if (is.null(done[[name]])) {
      done[[name]] <- text
      write_utf8(text, file.path(stage, "texts", name))
    } else if (done[[name]] != text) {
      stop(field("file")[i], " does not show the same as the others of ", name)
    }
  }
  cat(length(done), "texts\n")
}
