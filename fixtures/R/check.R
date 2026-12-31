# Checks the JSON: rebuilds every object from its JSON alone, with a JSON parser
# that is not ours, and compares it with the object R reads from the fixture.
# Usage: Rscript check.R <folder of the fixtures> <folder of the JSON> <index file>...

source("R/to-json.R") # for NULL_SLOT, is_empty_symbol and the internals
source("R/read.R")

args <- commandArgs(trailingOnly = TRUE)

# JSON to R --------------------------------------------------------------------

unhex <- function(text) {
  if (text == "") return(raw())
  starts <- seq(1, nchar(text), by = 2)
  as.raw(strtoi(substring(text, starts, starts + 1), 16L))
}

to_string <- function(value) {
  if (is.null(value)) return(NA_character_)
  if (is.character(value)) return(value)
  text <- rawToChar(unhex(value$bytes))
  Encoding(text) <- value$encoding
  text
}
to_strings <- function(values) vapply(values, to_string, "", USE.NAMES = FALSE)

to_doubles <- function(values, nan_bits = NULL) {
  texts <- as.character(unlist(values))
  special <- c("NA" = NA, "NaN" = NaN, "Inf" = Inf, "-Inf" = -Inf, "-0" = -0)
  out <- unname(special[texts])
  finite <- !texts %in% names(special)
  # as.numeric() can be off by one bit, the parser of jsonlite uses strtod().
  array <- paste0("[", paste(texts[finite], collapse = ","), "]")
  out[finite] <- as.double(jsonlite::fromJSON(array))
  for (index in names(nan_bits)) {
    out[as.integer(index) + 1] <- readBin(unhex(nan_bits[[index]]), "double", endian = "big")
  }
  out
}

to_integer64 <- function(values) {
  values[vapply(values, is.null, NA)] <- NA
  unclass(bit64::as.integer64(as.character(unlist(values))))
}

new_builder <- function() {
  environments <- list()

  build_environment <- function(json) {
    if (!is.null(json$ref)) return(environments[[json$ref]])
    if (!is.null(json$special)) {
      name <- json$special
      return(switch(name,
        global = globalenv(), base = baseenv(), empty = emptyenv(),
        "namespace:base" = .BaseNamespaceEnv,
        if (startsWith(name, "package:")) {
          as.environment(name)
        } else {
          asNamespace(sub("namespace:", "", name))
        }
      ))
    }
    env <- new.env()
    environments[[json$id]] <<- env
    attributes(env) <- build_attributes(json$attributes)
    parent.env(env) <- build(json$enclosure)
    for (variable in json$variables) {
      name <- to_string(variable$name)
      if (isTRUE(variable$active)) {
        makeActiveBinding(name, build(variable$value), env)
      } else {
        assign(name, build(variable$value), envir = env)
      }
      if (isTRUE(variable$locked)) lockBinding(name, env)
    }
    if (isTRUE(json$locked)) lockEnvironment(env)
    env
  }

  build_attributes <- function(json, s4 = FALSE) {
    values <- lapply(json, function(item) {
      value <- build(item$value)
      if (s4 && is.null(value)) NULL_SLOT else value
    })
    names(values) <- to_strings(lapply(json, `[[`, "name"))
    values
  }

  build_elements <- function(json) {
    out <- vector("list", length(json$values))
    for (i in seq_along(out)) out[i] <- list(build(json$values[[i]]))
    if (!is.null(json$tags)) {
      tags <- to_strings(json$tags)
      names(out) <- ifelse(is.na(tags), "", tags)
    }
    out
  }

  # R cannot create these from their parts, so they become lists.
  build_description <- function(json) {
    if (json$type == "...") {
      out <- build_elements(json)
      if (is.null(names(out))) names(out) <- rep("", length(out))
      return(structure(list(out), class = "described dots"))
    }
    parts <- intersect(c("code", "value", "environment"), names(json))
    out <- vector("list", length(parts))
    for (i in seq_along(parts)) out[i] <- list(build(json[[parts[i]]]))
    structure(out, names = parts, class = "described promise")
  }

  build <- function(json) {
    s4 <- isTRUE(json$s4)
    if (json$type == "environment") return(build_environment(json))
    if (json$type == "symbol") {
      name <- to_string(json$name)
      return(if (name == "") quote(expr = ) else as.name(name))
    }
    # Same order as in the JSON: an environment is described where it first appears.
    values <- build_attributes(json$attributes, s4)
    if (json$type %in% c("promise", "...")) return(build_description(json))
    out <- switch(json$type,
      "NULL" = NULL,
      logical = vapply(json$values, function(x) if (is.null(x)) NA else x, NA),
      integer = vapply(json$values, function(x) if (is.null(x)) NA else as.integer(x), 1L),
      double = if (is.null(json$integer64)) {
        to_doubles(json$values, json$nan_bits)
      } else {
        to_integer64(json$integer64)
      },
      complex = complex(
        real = to_doubles(lapply(json$values, `[[`, 1)),
        imaginary = to_doubles(lapply(json$values, `[[`, 2))
      ),
      character = to_strings(json$values),
      raw = unhex(json$values),
      list = build_elements(json),
      expression = as.expression(build_elements(json)),
      pairlist = as.pairlist(build_elements(json)),
      language = as.call(build_elements(json)),
      closure = {
        arguments <- build(json$formals)
        code <- build(json$body)
        eval(call("function", arguments, code), build(json$environment))
      },
      builtin = ,
      special = get(json$name, baseenv()),
      externalptr = empty_pointer(),
      weakref = weak_reference(),
      S4 = ,
      object = {
        x <- getClass("numeric") # any S4 object, emptied
        attributes(x) <- NULL
        x
      }
    )
    if (!is.null(json$length) && length(out) != json$length) stop("wrong length")
    if (length(values)) {
      # The names of pairlists and calls are in `tags`.
      if (json$type %in% c("pairlist", "language")) values$names <- names(out)
      attributes(out) <- values
    }
    asS4(out, s4, complete = FALSE)
  }

  build
}

# Comparison -------------------------------------------------------------------

# identical() compares environments by address, so this one walks into them. For
# everything else it relies on identical(), bit by bit for doubles.
new_comparer <- function() {
  pairs <- list()

  # What a variable holds, in a list, in the form of build_description().
  content <- function(x) {
    if ("code" %in% names(x)) return(list(structure(x, class = "described promise")))
    if (typeof(x[["value"]]) != "...") return(unname(x))
    values <- describe_dots(x[["value"]])
    out <- unlist(lapply(unname(values), content), recursive = FALSE)
    list(structure(list(structure(out, names = names(values))), class = "described dots"))
  }

  same_environment <- function(a, b) {
    if (identical(a, b)) return(TRUE)
    for (pair in pairs) {
      if (identical(pair[[1]], a) || identical(pair[[2]], b)) {
        return(identical(pair[[1]], a) && identical(pair[[2]], b))
      }
    }
    pairs[[length(pairs) + 1]] <<- list(a, b)
    names <- sort(ls(a, all.names = TRUE))
    identical(names, sort(ls(b, all.names = TRUE))) &&
      environmentIsLocked(a) == environmentIsLocked(b) &&
      same(attributes(a), attributes(b)) &&
      same(parent.env(a), parent.env(b)) &&
      all(vapply(names, function(name) {
        active <- bindingIsActive(as.name(name), a)
        bindingIsLocked(name, a) == bindingIsLocked(name, b) &&
          active == bindingIsActive(as.name(name), b) &&
          if (active) {
            same(activeBindingFunction(as.name(name), a), activeBindingFunction(as.name(name), b))
          } else {
            same(content(describe_variable(name, a)), content(describe_variable(name, b)))
          }
      }, NA))
  }

  same_attributes <- function(a, b) {
    # attributes() hides how row names are stored.
    if (!identical(.row_names_info(a, 0L), .row_names_info(b, 0L))) return(FALSE)
    a <- attributes(a)
    b <- attributes(b)
    length(a) == length(b) && setequal(names(a), names(b)) &&
      all(vapply(names(a), function(name) same(a[[name]], b[[name]]), NA))
  }

  same <- function(a, b) {
    if (is_empty_symbol(a) || is_empty_symbol(b)) return(is_empty_symbol(a) && is_empty_symbol(b))
    if (typeof(a) != typeof(b) || isS4(a) != isS4(b)) return(FALSE)
    if (typeof(a) == "environment") return(same_environment(a, b))
    if (!same_attributes(a, b)) return(FALSE)
    switch(typeof(a),
      closure = return(
        same(formals(a), formals(b)) && same(body(a), body(b)) &&
          same(environment(a), environment(b))
      ),
      externalptr = ,
      weakref = return(TRUE),
      S4 = ,
      object = return(TRUE) # nothing but attributes
    )
    attributes(a) <- NULL
    attributes(b) <- NULL
    if (typeof(a) %in% c("list", "expression", "pairlist", "language")) {
      a <- as.list(a)
      b <- as.list(b)
      return(length(a) == length(b) && identical(names(a), names(b)) &&
        all(vapply(seq_along(a), function(i) same(a[[i]], b[[i]]), NA)))
    }
    if (typeof(a) == "character" && !identical(Encoding(a), Encoding(b))) return(FALSE)
    identical(a, b, num.eq = FALSE, single.NA = FALSE)
  }

  same
}

# ------------------------------------------------------------------------------

failures <- 0
checked <- 0
for (index_path in args[-(1:2)]) {
  index <- read_index(index_path)
  for (i in seq_len(nrow(index))) {
    file <- index$file[i]
    lapply(strsplit(index$packages[i], ",")[[1]], loadNamespace)
    json_path <- file.path(args[2], paste0(file, ".json"))
    json <- jsonlite::fromJSON(json_path, simplifyVector = FALSE)$objects
    objects <- read_objects(file.path(args[1], file))
    problem <- tryCatch({
      build <- new_builder()
      same <- new_comparer()
      names <- if (!is.null(names(objects))) to_strings(lapply(json, `[[`, "name"))
      if (!identical(names, names(objects))) stop("the object names differ")
      for (j in seq_along(objects)) {
        if (!same(build(json[[j]]$value), objects[[j]])) stop("object ", j, " differs")
      }
      NULL
    }, error = conditionMessage)
    checked <- checked + 1
    if (!is.null(problem)) {
      failures <- failures + 1
      cat(file, ": ", problem, "\n", sep = "")
    }
  }
}
cat(
  R.version.string, ": ", checked - failures, " of ", checked, " files match their JSON\n",
  sep = ""
)
if (failures > 0) quit(status = 1)
