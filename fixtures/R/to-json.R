# Turns R objects into the JSON described in README.md. It uses no package, so
# that the same code runs in every version.

source("R/internals.R")

NULL_SLOT <- as.name("\001NULL\001") # how R stores a slot that holds NULL

hex <- function(bytes) paste(as.character(bytes), collapse = "")

quoted <- function(x) {
  x <- gsub("\\", "\\\\", x, fixed = TRUE, useBytes = TRUE)
  x <- gsub("\"", "\\\"", x, fixed = TRUE, useBytes = TRUE)
  for (code in c(1:31, 127)) {
    x <- gsub(rawToChar(as.raw(code)), sprintf("\\u%04x", code), x, fixed = TRUE, useBytes = TRUE)
  }
  paste0("\"", x, "\"")
}

strings_to_json <- function(x) {
  encoding <- Encoding(x)
  ascii <- !grepl("[^\\x01-\\x7f]", x, perl = TRUE, useBytes = TRUE)
  plain <- ascii | (encoding == "UTF-8" & validUTF8(x))
  out <- character(length(x))
  out[plain] <- quoted(x[plain])
  for (i in which(!plain)) {
    fields <- c(encoding = quoted(encoding[i]), bytes = quoted(hex(charToRaw(x[i]))))
    if (encoding[i] == "latin1" || (encoding[i] == "unknown" && validUTF8(x[i]))) {
      fields["text"] <- quoted(enc2utf8(x[i]))
    }
    out[i] <- paste0("{", paste0("\"", names(fields), "\":", fields, collapse = ","), "}")
  }
  out[is.na(x)] <- "null"
  out
}

doubles_to_json <- function(x) sprintf("\"%.17g\"", x)

complexes_to_json <- function(x) {
  if (length(x) == 0) return(character())
  paste0("[", doubles_to_json(Re(x)), ",", doubles_to_json(Im(x)), "]")
}

double_bits <- function(x) {
  bytes <- matrix(as.character(writeBin(x, raw(), endian = "big")), nrow = 8)
  apply(bytes, 2, paste, collapse = "")
}

# integer64 keeps 64-bit integers in the bits of doubles.
integer64_to_json <- function(x) {
  if (length(x) == 0) return(character())
  words <- matrix(readBin(writeBin(x, raw(), endian = "little"), "integer", 2 * length(x),
    endian = "little"
  ), nrow = 2)
  # R reads the bit pattern of -2^31 as NA.
  unsigned <- function(word) {
    word <- ifelse(is.na(word), -2^31, word)
    ifelse(word < 0, word + 2^32, word)
  }
  low <- unsigned(words[1, ])
  high <- unsigned(words[2, ])
  missing <- high == 2^31 & low == 0
  negative <- high >= 2^31
  high <- ifelse(negative, 2^32 - 1 - high + (low == 0), high)
  low <- ifelse(negative & low > 0, 2^32 - low, low)
  # 2^32 is 4294 * 1e6 + 967296, so every step stays below 2^53 and is exact.
  tail <- high * 967296 + low
  head <- high * 4294 + tail %/% 1e6
  digits <- ifelse(head > 0,
    paste0(sprintf("%.0f", head), sprintf("%06.0f", tail %% 1e6)),
    sprintf("%.0f", tail %% 1e6)
  )
  ifelse(missing, "null", paste0("\"", ifelse(negative, "-", ""), digits, "\""))
}

object <- function(fields, pad) {
  fields <- paste0("\"", names(fields), "\": ", fields)
  one_line <- !any(grepl("\n", fields, fixed = TRUE, useBytes = TRUE))
  if (one_line && sum(nchar(fields, "bytes")) < 90) {
    return(paste0("{", paste(fields, collapse = ", "), "}"))
  }
  paste0("{\n", paste0(pad, " ", fields, collapse = ",\n"), "\n", pad, "}")
}

# Items are written one per line, two levels below `pad`.
nodes <- function(items, pad) {
  if (length(items) == 0) return("[]")
  paste0("[\n", paste0(pad, "  ", items, collapse = ",\n"), "\n", pad, " ]")
}

scalars <- function(items) paste0("[", paste(items, collapse = ","), "]")

is_empty_symbol <- function(x) identical(x, quote(expr = ))

# Numbers environments in the order in which they appear in the JSON.
new_exporter <- function() {
  seen <- list()

  special_environment <- function(env) {
    if (identical(env, globalenv())) return("global")
    if (identical(env, baseenv())) return("base")
    if (identical(env, emptyenv())) return("empty")
    if (isNamespace(env)) return(paste0("namespace:", getNamespaceName(env)))
    if (grepl("^package:", environmentName(env))) return(environmentName(env))
    NULL
  }

  binding <- function(name, env, pad) {
    fields <- c(name = strings_to_json(name))
    if (bindingIsLocked(name, env)) fields["locked"] <- "true"
    if (bindingIsActive(as.name(name), env)) {
      value <- activeBindingFunction(as.name(name), env)
      return(object(c(fields, active = "true", value = node(value, paste0(pad, " "))), pad))
    }
    value <- described(describe_variable(name, env), paste0(pad, " "))
    object(c(fields, value = value), pad)
  }

  # `x` comes from describe_variable() or describe_dots().
  described <- function(x, pad) {
    if (!"code" %in% names(x)) return(node(x[["value"]], pad))
    fields <- c(type = quoted("promise"), code = node(x[["code"]], paste0(pad, " ")))
    rest <- setdiff(names(x), "code")
    fields[rest] <- node(x[[rest]], paste0(pad, " "))
    object(fields, pad)
  }

  environment_fields <- function(env, pad) {
    special <- special_environment(env)
    if (!is.null(special)) return(c(special = quoted(special)))
    for (id in seq_along(seen)) {
      if (identical(seen[[id]], env)) return(c(ref = as.character(id)))
    }
    seen[[length(seen) + 1]] <<- env
    fields <- c(id = as.character(length(seen)))
    if (environmentIsLocked(env)) fields["locked"] <- "true"
    fields["attributes"] <- attributes_to_json(attributes(env), pad)
    fields["enclosure"] <- node(parent.env(env), paste0(pad, " "))
    names <- sort(ls(env, all.names = TRUE, sorted = FALSE), method = "radix")
    items <- vapply(names, binding, "", env, paste0(pad, "  "))
    fields["variables"] <- nodes(items, pad)
    fields[fields != ""]
  }

  attributes_to_json <- function(values, pad) {
    if (length(values) == 0) return("")
    # R gives no meaning to their order, and it changes between versions.
    bytes <- vapply(names(values), function(name) hex(charToRaw(name)), "")
    values <- values[order(bytes, method = "radix")]
    items <- vapply(seq_along(values), function(i) {
      value <- values[[i]]
      if (identical(value, NULL_SLOT)) value <- NULL
      object(c(
        name = strings_to_json(names(values)[i]), value = node(value, paste0(pad, "   "))
      ), paste0(pad, "  "))
    }, "")
    nodes(items, pad)
  }

  tags_to_json <- function(tags) scalars(ifelse(tags == "", "null", strings_to_json(tags)))

  elements <- function(x, pad) {
    nodes(vapply(seq_along(x), function(i) node(x[[i]], paste0(pad, "  ")), ""), pad)
  }

  # `pad` is the indentation of the line on which the node starts.
  node <- function(x, pad) {
    if (is_empty_symbol(x)) return("{\"type\": \"symbol\", \"name\": \"\"}")
    type <- typeof(x)
    fields <- c(type = quoted(type))
    if (isS4(x)) fields["s4"] <- "true"
    if (type == "environment") {
      return(object(c(fields, environment_fields(x, pad)), pad))
    }

    values <- attributes(x)
    if (!is.null(values$row.names)) {
      # attributes() expands the compact form of automatic row names.
      values$row.names <- .row_names_info(x, 0L)
    }
    if (type %in% c("pairlist", "language")) {
      tags <- names(x)
      values$names <- NULL
      if (!is.null(tags)) {
        fields["tags"] <- tags_to_json(tags)
      }
    }
    fields["attributes"] <- attributes_to_json(values, pad)

    if (type %in% c("logical", "integer", "double", "complex", "character", "raw", "list",
      "expression")) {
      is_integer64 <- type == "double" && inherits(x, "integer64")
      attributes(x) <- NULL
      fields["length"] <- sprintf("%.0f", length(x))
    }
    switch(type,
      "NULL" = NULL,
      logical = {
        fields["values"] <- scalars(ifelse(is.na(x), "null", ifelse(x, "true", "false")))
      },
      integer = {
        fields["values"] <- scalars(ifelse(is.na(x), "null", sprintf("%d", x)))
      },
      double = if (is_integer64) {
        fields["integer64"] <- scalars(integer64_to_json(x))
      } else {
        fields["values"] <- scalars(doubles_to_json(x))
        unusual <- which(is.na(x))
        bits <- if (length(unusual)) double_bits(x[unusual])
        keep <- !bits %in% c("7ff00000000007a2", "7ff8000000000000")
        if (any(keep)) {
          fields["nan_bits"] <- paste0("{", paste0(
            "\"", unusual[keep] - 1, "\":\"", bits[keep], "\"",
            collapse = ","
          ), "}")
        }
      },
      complex = fields["values"] <- scalars(complexes_to_json(x)),
      character = fields["values"] <- scalars(strings_to_json(x)),
      raw = fields["values"] <- quoted(hex(x)),
      list = ,
      expression = fields["values"] <- elements(x, pad),
      pairlist = ,
      language = {
        attributes(x) <- NULL
        fields["values"] <- elements(as.list(x), pad)
      },
      "..." = {
        x <- describe_dots(x)
        if (any(names(x) != "")) fields["tags"] <- tags_to_json(names(x))
        fields["values"] <- nodes(
          vapply(unname(x), described, "", paste0(pad, "  "), USE.NAMES = FALSE), pad
        )
      },
      symbol = fields["name"] <- strings_to_json(as.character(x)),
      closure = {
        fields["formals"] <- node(formals(x), paste0(pad, " "))
        fields["body"] <- node(body(x), paste0(pad, " "))
        fields["environment"] <- node(environment(x), paste0(pad, " "))
      },
      builtin = ,
      special = {
        fields["name"] <- quoted(sub(".*\\.Primitive\\(\"(.*)\"\\).*", "\\1", deparse(x)))
      },
      S4 = ,
      object = ,
      externalptr = ,
      weakref = NULL,
      stop("No JSON form for an object of type ", type, call. = FALSE)
    )
    object(fields[fields != ""], pad)
  }

  node
}

# `objects` is a list. Its names are the names in an .RData file, or NULL.
document <- function(objects) {
  node <- new_exporter()
  items <- vapply(seq_along(objects), function(i) {
    x <- objects[[i]]
    fields <- c(
      name = if (is.null(names(objects))) "null" else strings_to_json(names(objects)[i]),
      class = scalars(strings_to_json(as.vector(class(x)))),
      dim = if (is.null(dim(x))) "null" else scalars(sprintf("%.0f", dim(x))),
      length = sprintf("%.0f", length(x)),
      value = node(x, "   ")
    )
    object(fields, "  ")
  }, "")
  paste0("{\n \"objects\": ", nodes(items, ""), "\n}\n")
}

write_utf8 <- function(text, path) writeBin(charToRaw(text), path)
