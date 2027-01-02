# The objects written to files/. This source is ASCII only, so that it means the
# same thing in every locale.
#
# It must be sourced in the global environment: formulas and functions created
# here then refer to it, and it is never written to a file.

source("R/internals.R") # for weak_reference and empty_pointer

cases <- list()

# `holds` is a word that must be in the file, for forms R could avoid silently.
add <- function(name, object, packages = character(), since = "3.6", holds = NULL) {
  if (getRversion() < since) return(invisible())
  if (!all(vapply(packages, requireNamespace, NA, quietly = TRUE))) return(invisible())
  if (!is.null(holds)) {
    bytes <- serialize(object, NULL, version = 3)
    text <- rawToChar(bytes[bytes != 0])
    if (!grepl(holds, text, fixed = TRUE, useBytes = TRUE)) stop(name, " has no ", holds)
  }
  cases[[name]] <<- list(object = object, packages = packages)
}

# Atomic vectors ---------------------------------------------------------------

add("null", NULL)
add("logical", c(TRUE, FALSE, NA))
add("integer", c(0L, 1L, -1L, NA, .Machine$integer.max, -.Machine$integer.max))
add("double", c(
  0, -0, 1, -1.5, 0.1, 0.1 + 0.2, 1 / 3, pi, 100000, 123456789.123456789, 1e22, 1e-300,
  2^53 + 2, .Machine$double.xmax, .Machine$double.xmin, 2^-1074, NA, NaN, Inf, -Inf
))
add("double-nan-bits", readBin(
  as.raw(c(
    0x7f, 0xf0, 0, 0, 0, 0, 0x07, 0xa2, # NA
    0x7f, 0xf8, 0, 0, 0, 0, 0x07, 0xa2, # NA after an arithmetic operation
    0x7f, 0xf8, 0, 0, 0, 0, 0, 0, # NaN
    0xff, 0xf8, 0, 0, 0, 0, 0, 0 # NaN produced by 0 / 0 on x86
  )),
  "double", 4, endian = "big"
))
add("complex", c(
  complex(real = 1, imaginary = -2.5), complex(real = 0.1, imaginary = 1 / 3),
  complex(real = -0, imaginary = Inf), complex(real = NaN, imaginary = 0), NA_complex_
))
add("raw", as.raw(0:255))
add("character", c(
  "a", "", NA, "NA", "two words", "quote \" and \\ backslash", "line\nbreak\ttab",
  "\001\037\177", paste(rep("long", 100), collapse = " ")
))
add("empty-vectors", list(
  logical(), integer(), double(), complex(), character(), raw(), list(), expression()
))
add("names", structure(1:4, names = c("a", "", NA, "a")))
add("attributes", structure(
  c(1.5, 2.5),
  unit = "kg", nested = list(a = 1L, b = structure("x", deeper = TRUE))
))

# Strings and their encodings --------------------------------------------------

marked <- function(bytes, encoding) {
  x <- rawToChar(as.raw(bytes))
  Encoding(x) <- encoding
  x
}
add("strings-utf8", c(
  "caf\u00e9", "\u65e5\u672c\u8a9e", "\U0001f600", "e\u0301", "\u00a0", "\ufeffbom"
))
add("strings-latin1", c("ascii", marked(c(0x63, 0x61, 0x66, 0xe9), "latin1")))
# 0x80 is the euro sign in Windows-1252 and a control character in ISO-8859-1.
add("strings-latin1-euro", marked(0x80, "latin1"))
add("strings-bytes", c(marked(c(0x61, 0xff, 0x62, 0xe9), "bytes"), "ascii"))
add("strings-unknown", marked(c(0x63, 0x61, 0x66, 0xc3, 0xa9), "unknown"))
add("strings-invalid-utf8", marked(c(0x61, 0xff, 0x62), "UTF-8"))
add("strings-mixed", structure(
  c("caf\u00e9", marked(c(0x63, 0x61, 0x66, 0xe9), "latin1"), "cafe", NA),
  names = c(marked(0xe9, "latin1"), "\u00e9", "e", "")
))

# Factors, dates and times -----------------------------------------------------

add("factor", factor(c("low", "high", NA, "low"), levels = c("low", "mid", "high")))
add("factor-ordered", factor(c("b", "a"), levels = c("a", "b"), ordered = TRUE))
add("factor-na-level", addNA(factor(c("x", NA, "x"))))
add("factor-empty", factor(character(), levels = "never"))
add("date", as.Date(c("2024-02-29", NA, "1969-12-31", "0001-01-01", "9999-12-31")))
add("date-integer", structure(c(0L, 19782L, NA), class = "Date"))
add("date-fraction", structure(c(0.5, -0.5), class = "Date"))
instants <- c(0, 1711846800, 1711850400.123456, -1.5, NA)
add("posixct", structure(instants, class = c("POSIXct", "POSIXt")))
add("posixct-empty-tz", structure(instants, class = c("POSIXct", "POSIXt"), tzone = ""))
add("posixct-utc", structure(instants, class = c("POSIXct", "POSIXt"), tzone = "UTC"))
# These instants are on both sides of the change to summer time.
add("posixct-paris", structure(
  instants,
  class = c("POSIXct", "POSIXt"), tzone = "Europe/Paris"
))
add("posixct-integer", structure(c(0L, NA), class = c("POSIXct", "POSIXt"), tzone = "UTC"))
add("posixlt-utc", as.POSIXlt(cases[["posixct-utc"]]$object))
add("posixlt-paris", as.POSIXlt(cases[["posixct-paris"]]$object))
add("difftime", list(
  secs = as.difftime(c(1.5, NA), units = "secs"),
  mins = as.difftime(90, units = "mins"),
  hours = as.difftime(-1, units = "hours"),
  days = as.difftime(2L, units = "days"),
  weeks = as.difftime(3, units = "weeks")
))

# Matrices and arrays ----------------------------------------------------------

add("matrix", matrix(1:6, 2))
add("matrix-dimnames", matrix(
  c(1.5, NA, 3, 4), 2,
  dimnames = list(row = c("r1", "r2"), col = c("c1", "c2"))
))
add("matrix-column-names", matrix(c("a", "b"), 1, dimnames = list(NULL, c("x", "y"))))
add("matrix-list", matrix(list(1L, "a", NULL, 2:3), 2))
add("matrix-empty", matrix(double(), 0, 3))
add("array", array(1:12, c(2, 3, 2), list(NULL, letters[1:3], c("u", "v"))))
add("array-1d", array(1:2, 2, list(c("a", "b"))))
add("table", table(size = c("s", "l", "s"), ok = c(TRUE, TRUE, FALSE)))
add("time-series", ts(c(1.5, 2.5, 3.5), start = c(2024, 2), frequency = 4))

# Lists ------------------------------------------------------------------------

add("list-nested", list(
  a = 1L, b = list(c = "x", d = list(e = TRUE, NULL)), NULL, list(), 3:1
))
add("list-uneven", list(x = 1:3, y = "one", z = list(1, list(2, list(3)))))
add("pairlist", pairlist(a = 1L, "no tag", b = NULL))

# Data frames ------------------------------------------------------------------

frame <- function(...) data.frame(..., stringsAsFactors = FALSE)
people <- frame(name = c("Ana", "Bo", NA), age = c(31L, NA, 58L), size = c(1.62, 1.8, NA))
add("data-frame", people)
add("data-frame-character-row-names", `rownames<-`(people, c("x", "y", "z")))
add("data-frame-integer-row-names", people[c(3, 1), ])
add("data-frame-zero-rows", people[0, ])
add("data-frame-zero-columns", people[, 0])
add("data-frame-empty", data.frame())
add("data-frame-duplicate-names", `names<-`(people, c("a", "a", "")))
add("data-frame-column-types", {
  x <- frame(
    lgl = c(TRUE, NA), int = c(1L, NA), dbl = c(0.1, NaN), cpl = c(1i, NA), chr = c("a", NA),
    fct = factor(c("u", NA)), day = as.Date(c("2024-01-01", NA)),
    time = structure(c(0, NA), class = c("POSIXct", "POSIXt"), tzone = "UTC"),
    span = as.difftime(c(1, NA), units = "hours")
  )
  x$byte <- as.raw(1:2)
  x
})
add("data-frame-list-column", {
  x <- frame(id = 1:3)
  x$items <- list(1:2, "a", NULL)
  x
})
add("data-frame-matrix-column", {
  x <- frame(id = c(10L, 20L))
  x$m <- matrix(1:4, 2, dimnames = list(NULL, c("p", "q")))
  x
})
add("data-frame-nested", {
  x <- frame(id = c(10L, 20L))
  x$inner <- frame(p = c("a", "b"), q = c(TRUE, FALSE))
  x
})
add("tibble", packages = "tibble", tibble::tibble(
  id = c(10L, 20L), name = c("a", "b"), items = list(1:2, tibble::tibble(z = 1))
))
add("tibble-grouped", packages = "dplyr", dplyr::group_by(
  tibble::tibble(team = c("a", "b", "a"), score = c(1.5, 2, NA)), team
))
add("data-table", packages = "data.table", {
  x <- data.table::data.table(id = c(20L, 10L), name = c("b", "a"))
  data.table::setkeyv(x, "id")
  x
})
add("haven-labelled", packages = "haven", {
  x <- frame(id = 1:3)
  x$sex <- haven::labelled(c(1, 2, NA), c(Male = 1, Female = 2), label = "Sex")
  x$city <- haven::labelled(c("P", "L", "P"), c(Paris = "P", Lyon = "L"))
  # A tagged NA keeps a letter in the bits of the NA.
  x$answer <- haven::labelled(c(1, haven::tagged_na("a"), NA), c(Refused = haven::tagged_na("a")))
  x
})
big <- c("0", "1", "-1", "9007199254740993", "-9007199254740993", "9223372036854775807",
  "-9223372036854775807", NA)
add("integer64", packages = "bit64", bit64::as.integer64(big))
add("integer64-column", packages = "bit64", {
  x <- frame(row = 1:2)
  x$id <- bit64::as.integer64(big[4:5])
  x
})

# What sf::st_sf() makes, by hand because installing sf is heavy.
add("sf", {
  geometry <- function(x, type) structure(x, class = c("XY", type, "sfg"))
  shapes <- structure(
    list(
      geometry(c(2.35, 48.85), "POINT"),
      geometry(list(matrix(c(0, 1, 1, 0, 0, 0, 1, 0), 4)), "POLYGON"),
      geometry(c(NA_real_, NA_real_), "POINT")
    ),
    class = c("sfc_GEOMETRY", "sfc"), precision = 0,
    bbox = structure(c(xmin = 0, ymin = 0, xmax = 2.35, ymax = 48.85), class = "bbox"),
    crs = structure(list(input = NA_character_, wkt = NA_character_), class = "crs"),
    n_empty = 1L, classes = c("POINT", "POLYGON", "POINT")
  )
  x <- frame(name = c("dot", "square", "nowhere"))
  x$geometry <- shapes
  relation <- factor(c(name = NA), levels = c("constant", "aggregate", "identity"))
  structure(x, class = c("sf", "data.frame"), sf_column = "geometry", agr = relation)
})

# Language and functions -------------------------------------------------------

add("symbol", quote(x))
add("call", quote(f(x, n = 1L, "s", m[1, ], -y)))
add("expression", expression(a + b, 1, sym, "s"))
add("formula", y ~ x + log(z))
add("formula-one-sided", ~ a | b)
add("function", eval(quote(function(x, n = 2L, ...) {
  if (is.null(x)) return(NULL)
  x^n
})))
# With its source, as functions saved from an interactive session have.
with_source <- function(code = "function(x) {\n  x + 1 # add one\n}") {
  epoch <- structure(0, class = c("POSIXct", "POSIXt"))
  example <- srcfilecopy("example.R", code, timestamp = epoch)
  example$wd <- "/home/user"
  eval(parse(text = code, srcfile = example, keep.source = TRUE)[[1]], globalenv())
}
add("function-source", with_source())
add("function-source-bytecode", compiler::cmpfun(with_source()))
add("function-bytecode", compiler::cmpfun(eval(quote(function(x, y = 1) {
  for (i in seq_len(x)) y <- y * i
  y
}))))
add("function-bytecode-arguments", compiler::cmpfun(eval(quote(function(x) {
  paste(x, "b", sep = "-", collapse = NULL)
}))))
add("function-closure", local({
  count <- 0L
  function() {
    count <<- count + 1L
    count
  }
}, new.env(parent = globalenv())))
# A function made by a function keeps the arguments of the latter.
rounder <- function(...) function(x) round(x, ...)
add("function-dots", rounder(digits = 1 + 1, "text"))
add("function-dots-empty", rounder())
# A compiled function, as those of packages are, compiles the code of its promises.
add("function-dots-bytecode", compiler::cmpfun(function(k) rounder(digits = k + 1))(1))
add("primitives", list(sum, `if`, `[[`))

# Environments -----------------------------------------------------------------

environment_of <- function(..., parent = emptyenv(), hash = TRUE) {
  env <- new.env(hash = hash, parent = parent)
  values <- list(...)
  for (name in names(values)) assign(name, values[[name]], envir = env)
  env
}
add("environment", environment_of(b = 1L, a = "x", .hidden = NULL))
add("environment-no-hash", environment_of(b = 1L, a = "x", hash = FALSE))
add("environment-parents", environment_of(
  inner = TRUE,
  parent = environment_of(outer = TRUE, parent = globalenv())
))
add("environment-shared", {
  shared <- environment_of(value = 1L)
  list(first = shared, second = shared, copy = environment_of(value = 1L))
})
add("environment-cycle", {
  node <- environment_of(name = "a")
  other <- environment_of(name = "b", back = node)
  node$forward <- other
  node$self <- node
  node
})
add("environment-class", structure(environment_of(x = 1), class = c("Counter", "R6")))
add("environment-locked", {
  env <- environment_of(fixed = 1L, free = 2L)
  lockEnvironment(env)
  lockBinding("fixed", env)
  env
})
add("environment-promise", {
  env <- environment_of(ready = 1L)
  delayedAssign("pending", 40 + 2, eval.env = baseenv(), assign.env = env)
  delayedAssign("pending_constant", "a", eval.env = baseenv(), assign.env = env)
  delayedAssign("run", 40 + 2, eval.env = baseenv(), assign.env = env)
  delayedAssign("run_constant", "a", eval.env = baseenv(), assign.env = env)
  force(env$run)
  force(env$run_constant)
  env
})
add("environment-arguments", (function(given, default = 1 + 1, absent, ...) {
  force(..2)
  environment()
})(10 + 1, , , 20 + 2, n = 30 + 3, "text"))
add("environment-active", since = "4.2", {
  env <- environment_of(plain = 1L)
  makeActiveBinding("active", eval(quote(function() 42)), env)
  env
})
add("environment-special", list(
  globalenv(), baseenv(), emptyenv(), .BaseNamespaceEnv, asNamespace("stats"),
  as.environment("package:stats")
))
add("external-pointer", empty_pointer())

# A file numbers what it can refer to again. If the first object does not count,
# the last two are wrong.
referred_again <- function(x) {
  env <- environment_of(value = 1L)
  list(x, env, x, env)
}
with_described <- function(create) {
  x <- create()
  attributes(x) <- list(class = "handle", note = list("described"))
  list(create(), asS4(x))
}
add("reference-namespace", referred_again(asNamespace("stats")))
add("reference-package", referred_again(as.environment("package:stats")))
add("reference-external-pointer", referred_again(with_described(empty_pointer)))
add("reference-weak-reference", referred_again(with_described(weak_reference)))

# Models -----------------------------------------------------------------------

add("lm", lm(weight ~ height, data = frame(
  height = c(150, 160, 165, 170, 180, 185), weight = c(52, 58, 63, 72, 79, 88)
)))
# A family of our own: those of R would put the code of R in the file.
counting <- function(link = "log") {
  structure(list(
    family = "counting", link = link,
    linkfun = function(mu) log(mu), linkinv = function(eta) exp(eta),
    mu.eta = function(eta) exp(eta), variance = function(mu) mu,
    dev.resids = function(y, mu, wt) 2 * wt * (y * log(y / mu) - y + mu),
    aic = function(y, n, mu, wt, dev) sum(dev),
    initialize = expression(n <- 1, mustart <- y + 0.5)
  ), class = "family")
}
add("glm", glm(count ~ group, family = counting(), data = frame(
  count = c(4, 7, 9, 3, 8, 12), group = gl(3, 1, 6, labels = c("a", "b", "c"))
)))

# S4 objects -------------------------------------------------------------------

setClassUnion("textOrNull", c("character", "NULL"))
setClass("Person", representation(name = "character", age = "numeric", note = "textOrNull"))
setClass("Single", representation(name = "character"))
setClass("Employee", contains = "Person", representation(boss = "Person"))
setClass("Celsius", contains = "numeric", representation(place = "character"))
add("s4", new("Person", name = "Ana", age = 31, note = NULL))
add("s4-nested", new(
  "Employee",
  name = "Bo", age = 40, note = "x", boss = new("Person", name = "Ana", age = 31)
))
add("s4-mark-language", list(asS4(quote(f(x))), asS4(pairlist(a = 1L))))
add("s4-contains-numeric", new("Celsius", c(20.5, NA), place = "Paris"))
# What S7 0.2.0 and S7 1.0.1 make, by hand: S7 itself would put its own code in
# the file. The first keeps the class of an object as a function, the second in
# an environment.
own <- eval(quote(function(...) NULL))
s7_class <- function(name, ..., constructor = own) structure(
  own,
  class = c("S7_class", "S7_object"), name = name, abstract = FALSE,
  constructor = constructor, ...
)
s7_properties <- list(name = structure(
  list(
    name = "name",
    class = structure(
      list(
        class = "character", constructor_name = "character", constructor = own, validator = own
      ),
      class = "S7_base_class"
    ),
    getter = NULL, setter = NULL, validator = NULL, default = NULL
  ),
  class = "S7_property"
))
s7_object <- function(...) {
  x <- getClass("numeric")
  attributes(x) <- NULL
  attributes(x) <- list(class = c("Dog", "S7_object"), ..., name = "Rex")
  asS4(x, FALSE)
}
add("s7-0.2.0", since = "4.4", s7_object(S7_class = s7_class(
  "Dog",
  parent = s7_class("S7_object", properties = list(), validator = own),
  properties = s7_properties
)))
add("s7-1.0.1", since = "4.4", s7_object("_S7_version" = 1L, "_S7_class" = structure(
  environment_of(class = s7_class(
    "Dog",
    parent = s7_class(
      "S7_object",
      properties = list(), validator = own,
      S7_class_name = "S7_object", S7_dispatch = "S7_object", S7_version = 1L
    ),
    properties = s7_properties, constructor = structure(own, class = "S7_constructor"),
    S7_class_name = "Dog", S7_dispatch = c("Dog", "S7_object"), S7_version = 1L
  )),
  class = "S7_class_ref"
)))

cells <- Matrix::sparseMatrix(
  i = c(1, 3, 2, 3), j = c(1, 1, 3, 4), x = c(1.5, 2, NA, -4), dims = c(3, 4),
  dimnames = list(c("g1", "g2", "g3"), NULL)
)
add("sparse-column", packages = "Matrix", cells)
add("sparse-row", packages = "Matrix", as(cells, "RsparseMatrix"))
add("sparse-triplet", packages = "Matrix", as(cells, "TsparseMatrix"))
add("sparse-pattern", packages = "Matrix", as(cells, "nMatrix"))
add("sparse-logical", packages = "Matrix", as(cells, "lMatrix"))
add("sparse-symmetric", packages = "Matrix", Matrix::forceSymmetric(
  Matrix::sparseMatrix(i = c(1, 1, 2), j = c(1, 2, 2), x = c(2, 1, 3))
))
add("sparse-diagonal", packages = "Matrix", Matrix::Diagonal(3))
add("sparse-empty", packages = "Matrix", Matrix::sparseMatrix(
  i = integer(), j = integer(), x = double(), dims = c(2, 0)
))
add("dense-s4-matrix", packages = "Matrix", as(cells, "unpackedMatrix"), since = "4.4")

seurat <- function(assay_version) {
  options(Seurat.object.assay.version = assay_version)
  cell_names <- paste0("cell", 1:4)
  counts <- Matrix::sparseMatrix(
    i = c(1, 3, 2, 3, 5, 4), j = c(1, 1, 2, 3, 3, 4), x = c(1, 2, 5, 4, 1, 3), dims = c(5, 4),
    dimnames = list(paste0("gene", 1:5), cell_names)
  )
  x <- SeuratObject::CreateSeuratObject(counts, project = "example", meta.data = data.frame(
    cluster = factor(c("a", "b", "a", "b")), score = c(0.5, NA, 1.5, 2), row.names = cell_names
  ))
  x <- SeuratObject::SetAssayData(x, layer = "data", new.data = log1p(counts))
  SeuratObject::VariableFeatures(x) <- c("gene3", "gene1")
  x[["umap"]] <- SeuratObject::CreateDimReducObject(
    matrix(c(0.5, 1.5, -1, 2, 3, 1, 0, -2), 4,
      dimnames = list(cell_names, c("umap_1", "umap_2"))
    ),
    key = "umap_", assay = "RNA"
  )
  x
}
add("seurat-assay", packages = "SeuratObject", seurat("v3"))
add("seurat-assay5", packages = "SeuratObject", seurat("v5"))
add("single-cell-experiment", packages = "SingleCellExperiment", {
  counts <- as(Matrix::sparseMatrix(
    i = c(1, 3, 2, 3), j = c(1, 1, 3, 4), x = c(1, 2, 5, 4), dims = c(3, 4),
    dimnames = list(paste0("gene", 1:3), paste0("cell", 1:4))
  ), "CsparseMatrix")
  SingleCellExperiment::SingleCellExperiment(
    assays = list(counts = counts, logcounts = log1p(counts)),
    colData = S4Vectors::DataFrame(
      cluster = factor(c("a", "b", "a", "b")), depth = c(3, 0, 5, 4),
      row.names = paste0("cell", 1:4)
    ),
    rowData = S4Vectors::DataFrame(symbol = c("A", "B", "C")),
    reducedDims = list(UMAP = matrix(c(0.5, 1.5, -1, 2, 3, 1, 0, -2), 4,
      dimnames = list(paste0("cell", 1:4), c("UMAP1", "UMAP2"))
    )),
    metadata = list(study = "example")
  )
})

# ALTREP: vectors R stores in a compact or lazy form -----------------------------

add("altrep-integer-sequence", 1:1000, holds = "compact_intseq")
add("altrep-decreasing-sequence", 5:-5, holds = "compact_intseq")
add("altrep-double-sequence", as.numeric(1:1000), holds = "compact_realseq")
add("altrep-long-double-sequence", 2147483648:2147483657, holds = "compact_realseq")
add("altrep-sorted-integers", sort(c(5L, 3L, 9L, 1L)), holds = "wrap_integer")
add("altrep-sorted-doubles", sort(c(2.5, 1 / 3, -1)), holds = "wrap_real")
add("altrep-in-data-frame", frame(id = 1:5, label = as.character(1:5)), holds = "deferred_string")
add("altrep-strings-from-integers", as.character(c(3L, NA, -2L, 100000L)), holds = "deferred_string")
# The file holds the numbers, so a reader has to write them as R does. `scipen`
# is in the file too: it is how much R prefers 100000 to 1e+05.
to_format <- c(
  1e5, 1 / 3, 123456, 100000.5, 1e15, 1e-4, 1e-5, 0.1 + 0.2, 2 / 3 * 1e10, 1e300, 2^-1074,
  -0, -1.5, NA, NaN, Inf, -Inf
)
add("altrep-strings-from-doubles", as.character(to_format), holds = "deferred_string")
with_scipen <- function(scipen, numbers) {
  options(scipen = scipen)
  on.exit(options(scipen = 0))
  as.character(numbers)
}
add("altrep-strings-from-doubles-fixed", with_scipen(20, to_format), holds = "deferred_string")
add(
  "altrep-strings-from-doubles-scientific", with_scipen(-9, to_format),
  holds = "deferred_string"
)
# R does not round these like the exact numbers, and writes a space before 1e24.
doubtful <- c(0x1.3a5825d249053p+16, 0x1.864566f037515p+20, 0x1.841c3171c8f3bp-29, 1e24)
add("altrep-strings-from-doubles-doubtful", with_scipen(20, doubtful), holds = "deferred_string")

# How R shows values -------------------------------------------------------------

# One version is enough: these test the text, not the file.
add_shown <- function(name, object, packages = character()) {
  add(paste0("shown-", name), object, packages, since = "4.6")
}
mixed <- c(1.5, NA, NaN, Inf, -Inf, 0, -0)
add_shown("numbers", list(
  magnitudes = 10^(-20:20), small = 10^(-7:0), large = 10^(0:6), fixed = c(1e5, 1.5, 123456),
  scientific = c(1e5, 1), digits = c(pi * 1e5, 1 / 3), long = pi * 10^(-3:9),
  rounded = c(0.1 + 0.2, 2 / 3, 0.99999999), missing = mixed, all_missing = c(NA_real_, NaN),
  extremes = c(.Machine$double.xmax, .Machine$double.xmin, 2^-1074),
  halves = c(0.5, 2.5, 1234567.5, 0.00012345675), integers = c(100000L, NA, -1L),
  large_integers = c(1e15, 123456789012, 2^53)
))
add_shown("number-columns", {
  x <- frame(
    plain = c(1, 2.25, NA), wide = c(1e10, 0.001, 1), tiny = c(1e-12, 0, 5), whole = c(1e5, 2e5, 3e5)
  )
  x$matrix <- matrix(c(1.5, 2, 3, 1000, 0.001, NA), 3)
  x
})
add_shown("complex", list(
  c(1.5 - 2i, NA, 1e5 + 1e-5i), complex(real = mixed, imaginary = rev(mixed)),
  complex(real = c(1, 10), imaginary = c(5.25, -10.5))
))
add_shown("dates", structure(
  c(-719529, -719162, -25568, -1, 0.9, 2932897, 1e8, -1e8, 1e15, NaN, Inf, -Inf, NA),
  class = "Date"
))
# Around the changes to summer time of 2024, before the zones, and far away.
# Countries can still change their future: only UTC has one here.
add_shown("date-times", {
  hours <- 1711843200 + 3600 * c(-540:-538, 0:4, 5160:5162)
  past <- c(hours, -3e9, -2208988800, -1e11, NA)
  future <- c(4102444800, 1e10, 2e10, 1e11, 1e17, mixed)
  zones <- c(
    "Europe/Paris", "Europe/Dublin", "America/New_York", "America/St_Johns", "Asia/Kolkata",
    "Australia/Lord_Howe", "Africa/Casablanca", "Pacific/Apia", "Etc/GMT+5"
  )
  times <- lapply(zones, function(zone) .POSIXct(past, zone))
  names(times) <- zones
  times$UTC <- .POSIXct(c(past, future), "UTC")
  c(times, list(none = .POSIXct(c(past, future), ""), midnights = .POSIXct(86400 * c(0, 19000) - 3600, "Europe/Paris")))
})
# The seconds around each change, in years when clocks did unusual things.
add_shown("zone-changes", {
  changes <- function(times, zone) {
    parts <- as.POSIXlt(.POSIXct(times, zone))
    which(diff(parts$gmtoff) != 0 | head(parts$zone, -1) != tail(parts$zone, -1))
  }
  hours <- lapply(c(1927, 1945, 1982, 1988, 1999, 2024, 2025), function(year) {
    start <- as.numeric(ISOdate(year, 1, 1, 0, tz = "UTC"))
    seq(start, by = 3600, length.out = 366 * 24)
  })
  around <- function(hours, zone) {
    lapply(hours[changes(hours, zone)], function(hour) {
      seconds <- hour + 0:3600
      seconds[changes(seconds, zone) + 0:1]
    })
  }
  zones <- c(
    "Europe/Paris", "Europe/Dublin", "Europe/Moscow", "America/New_York", "America/St_Johns",
    "America/Santiago", "Africa/Casablanca", "Asia/Anadyr", "Asia/Tehran", "Australia/Lord_Howe",
    "Australia/Sydney", "Antarctica/Troll"
  )
  times <- lapply(zones, function(zone) {
    .POSIXct(unlist(lapply(hours, around, zone)), zone)
  })
  setNames(times, zones)
})
add_shown("date-times-unknown-zone", .POSIXct(c(0, 3600), "Nowhere/City"))
add_shown("date-time-parts", {
  x <- as.POSIXlt("2024-01-31 10:00:00", tz = "UTC")
  x$mon <- x$mon + 13L
  x$sec <- 75.5
  # Fields can be set to anything.
  broken <- as.POSIXlt(.POSIXct(rep(0, 7), "UTC"))
  broken$year <- c(NaN, 70, 124.9, NaN, 124, 1e300, 124)
  broken$mon <- c(0, NaN, 1.9, 0, 0, 0, 3e9)
  broken$mday <- c(1, 1, 40.7, 1, 1, 1, 1)
  broken$hour <- c(0, 0, 25.5, 0, -1.5, 0, 0)
  broken$sec <- c(0, 0, 1.5, Inf, 0, 0, 0)
  leap <- as.POSIXlt(c("2016-12-31 23:59:60", "2016-12-31 12:00:00"), tz = "UTC")
  infinite <- as.POSIXlt(.POSIXct(c(Inf, NaN, NA, 0), "UTC"))
  list(moved = x, infinite = infinite, broken = broken, leap = leap)
})
add_shown("durations", packages = c("hms", "data.table"), list(
  difftime = as.difftime(mixed, units = "days"),
  hms = hms::hms(c(1.5, NA, -5, 360000.25)), whole = hms::hms(c(0, 86399)),
  itime = data.table::as.ITime(c(0L, 100000L, NA))
))
add_shown("months", packages = "zoo", list(
  month = zoo::as.yearmon(c(2024 + 0:11 / 12, 1899.5, 1, NA, NaN)),
  quarter = zoo::as.yearqtr(c(2024 + 0:3 / 4, 1899.75, -3, 12345, NA, NaN)),
  between = structure(c(2024 + c(0.498, 1.4995, 11.99) / 12, NaN), class = "yearmon"),
  between_quarters = structure(c(2024 + c(0.498, 1.4995, 3.6, 3.997) / 4, NaN), class = "yearqtr")
))
add_shown("units", packages = "units", {
  with <- function(x, above, below = character()) {
    unit <- structure(list(numerator = above, denominator = below), class = "symbolic_units")
    structure(x, units = unit, class = "units")
  }
  x <- frame(id = 1:3)
  x$length <- units::set_units(c(1.5, NA, 20), "km")
  x$speed <- units::set_units(1:3, "km/h")
  x$energy <- units::set_units(c(1e10, 1e-5, NaN), "kg*m^2/s^2")
  x$none <- units::set_units(1:3, 1)
  x$rate <- with(1:3, character(), c("s", "m", "s"))
  x$one <- with(1:3, c("1", "m", "s", "m"), "1")
  x$kidney <- units::set_units(1:3, "mL/min/1.73m^2", mode = "standard")
  x$car <- units::set_units(1:3, "L/100km", mode = "standard")
  x$digits <- with(1:3, c("10", "m", "10", "2b", "s"), c("s", "10"))
  x$cell <- list(x$length, list(x$length, 1), with(2, "m", "s"))
  x
})
add_shown("strings", c(
  "tab\tline\nreturn\r", "quotes \" ' `", "back\\slash", "\001\033\177", "\u0080\u009f",
  "zero\u200bwidth", "\u2028\u2029", "  spaces  ", "\U0001f468\u200d\U0001f469", "NA", "<NA>", NA
))
add_shown("versions", numeric_version(c("1.2.3", "10.0", "4.6.2")))
add_shown("haven-missing", packages = "haven", list(
  haven::labelled_spss(
    c(1, 2.5, 9, 98, NA), c(Yes = 1, Refused = 9),
    na_values = 9, na_range = c(90, 99)
  ),
  haven::labelled(
    c(1, haven::tagged_na("a", "b", "c"), NA, NaN),
    c(Refused = haven::tagged_na("b"), Unknown = haven::tagged_na("a"), None = NaN)
  ),
  haven::labelled(c("a", NA, "b"), c(Yes = "a"))
))
add_shown("list-cells", packages = "haven", {
  x <- frame(id = 1:47)
  x$cell <- list(
    c(1, 2.5), c("a", NA, "long text"), list(1, "a", TRUE), list(1L, list(2.5, NULL)), list(),
    character(), factor("u"), list(factor("u"), factor("v")), as.Date("2024-01-01"),
    list(as.Date("2024-01-01")), .POSIXct(0, "UTC"), quote(f(x)), y ~ x, quote(name),
    eval(quote(function(x, y = 2) {
      x + y
    })), sum, globalenv(), list(c(1i, NA), raw(1), 1 / 3),
    c(1 + 10i, 1.5 + 2i), list(factor("u"), NULL), new("Person", name = "Ana", age = 31),
    new("Single", name = "Bo"), list(100000L, 1L), frame(n = c(100000L, 7L)), list(TRUE, 100000L),
    haven::labelled(c(1, 200), c(Yes = 1)), haven::labelled(c(1L, 200L), c(Yes = 1L)), numeric_version("1.2.3.4.5.6.7.8.9.10.11.12"),
    new("externalptr"), list(new("externalptr"), 1),
    list(expression(a), 2), expression(a), list(expression(a, b + 1), TRUE), list(TRUE, expression(1)),
    list(1.5, expression()), list(as.expression(list(1:2, list("b"))), 1 / 3), pairlist(a = 1, b = "x"),
    pairlist(a = NULL), pairlist(factor("u"), factor("v")), list(pairlist(factor("u")), factor("v")),
    list(as.expression(list(factor("u"))), factor("v")), as.pairlist(alist(a = , b = f(x))),
    as.expression(list(factor(c("u", NA)))), as.expression(list(factor("u"), 1)), quote(f("a\\b\n")),
    list(1.5, 2, quote(a)), list(1:12 / 2, quote(a))
  )
  x
})
# Each value comes several times, far from the others.
add_shown("sorted", packages = c("bit64", "haven", "hms", "zoo"), {
  again <- function(x) rep_len(x, 61)
  numbers <- again(c(2, NaN, 1, NA, -0, 0, Inf, -1.5, -Inf, 1 + 2^-52, 5e-324, -5e-324, 1e300))
  days <- again(c(19783.5, NA, -3, 19783, 0))
  x <- frame(
    numbers, whole = again(c(3L, NA, -1L, .Machine$integer.max, 0L, -.Machine$integer.max)),
    logical = again(c(TRUE, NA, FALSE)),
    factor = addNA(factor(again(c("lo", "hi", NA)), c("lo", "hi"))),
    ordered = factor(again(c("b", NA, "a", "c")), c("c", "a", "b"), ordered = TRUE),
    complex = complex(real = again(c(1, 1, 0, -2, NA, 1, NaN)), imaginary = again(c(2, -2, 5, NA, -0, 0))),
    date = as.Date(days), time = .POSIXct(days * 1e5, "Europe/Paris"),
    duration = as.difftime(numbers, units = "mins"), clock = hms::hms(days),
    month = zoo::as.yearmon(2024 + again(c(5, NA, 0, 1, 5)) / 12)
  )
  x$large <- bit64::as.integer64(again(c("3", "-5", NA, "9223372036854775807", "-9223372036854775807", "0")))
  x$labelled <- haven::labelled_spss(again(c(3, 99, 1, NA, 2)), c(No = 1, Refused = 99), na_values = 99)
  x$tagged <- haven::labelled(again(c(3, haven::tagged_na("a"), 1)), c(Unknown = haven::tagged_na("a")))
  x$unknown <- structure(numbers, class = "unknown")
  x$text <- again(c("b", "", NA, "a", "B", "é", marked(0xe9, "latin1"), marked(0x80, "latin1"), "\U1F600", "NA", "a b"))
  # The same in their first 8 bytes, or 16.
  x$long <- again(c("patient 12", "patient", "patient ", NA, "patient number 12", "patient number 1", "patient number 102"))
  x$answer <- haven::labelled(again(c("y", NA, "n")), c(Yes = "y"))
  x
})
add_shown("nested-columns", {
  x <- frame(id = 1:2)
  x$bare <- matrix(1:4, 2)
  x$one <- matrix(1:2, 2, dimnames = list(NULL, "p"))
  x$partly <- matrix(1:4, 2, dimnames = list(NULL, c("p", "")))
  x$frame <- frame(a = 1:2)
  x$deep <- frame(a = 1:2)
  x$deep$deeper <- frame(b = 1:2, c = 3:4)
  x$unnamed <- structure(frame(a = 1:2, b = 3:4), names = c("", "b"))
  x$nothing <- matrix(integer(), 2, 0)
  x$cube <- array(1:8, c(2, 2, 2))
  x$blank <- matrix(1:4, 2)
  names(x)[names(x) == "blank"] <- ""
  x
})
add_shown("array-names", list(
  array(1:16, c(2, 2, 2, 2), list(NULL, side = c("l", "r"), third = c("u", NA), NULL)),
  array(integer(), c(0, 2, 2)), table(c("a", "b"), c("a", "b"), c("u", "v")),
  array(1:2, c(1, 1, 2), structure(list(NULL, NULL, c("u", "v")), names = c("a", "b", NA))),
  tapply(1:6, rep(c("a", "b", "c"), each = 2), range)
))
# R writes the first one like a date, but another package could not.
add_shown("classes", packages = c("haven", "vctrs"), {
  x <- frame(id = 1:2)
  x$unknown <- structure(c(19000, 19100), class = c("unknown", "IDate", "Date"))
  x$IDate <- structure(c(19000L, 19100L), class = c("IDate", "Date"))
  x$ordered <- factor(c("b", "a"), ordered = TRUE)
  x$version <- package_version(c("1.0", "2.1"))
  x$system <- R_system_version(c("4.6.2", "4.10.0"))
  x$protected <- I(c("u", "v"))
  x$numbers <- I(c(1.5, 2))
  x$quiet <- noquote(c("u", NA))
  x$glue <- structure(c("u", "v"), class = c("glue", "character"))
  x$table <- table(c("a", "b"))
  x$series <- ts(c(1.5, 2))
  x$several <- ts(matrix(c(1.5, 2:4), 2))
  x$logical <- vctrs::new_vctr(c(TRUE, NA), inherit_base_type = TRUE)
  x$integer <- vctrs::new_vctr(1:2, inherit_base_type = TRUE)
  x$double <- vctrs::new_vctr(c(1.5, 2), inherit_base_type = TRUE)
  x$list <- vctrs::list_of(1:2, 3L)
  x$spss <- haven::labelled_spss(c(1, 2), c(Yes = 1))
  x
})
# All its variables are in the last part of its table.
add_shown("environment", local({
  x <- new.env(size = 1L, parent = globalenv())
  x$b <- 1
  x$a <- 2
  x
}))
# Written as rules, and not as places.
add_shown("zones-as-rules", lapply(
  c("GMT+1", "UTC-5:30", "<+03>-3", "CET-1CEST,M3.5.0,M10.5.0/3", "EET-2EEST,J60/0,300/1:30", "NZST-12NZDT,M9.5.0,M4.1.0/3"),
  function(zone) .POSIXct(c(0, 1704067200, 1711846799, 1711846800, 1730000000, 2e9, 1e10), zone)
))
add_shown("dots", (function(...) function(x) x)(1, x = "a", 2))
add_shown("code", c(
  call("-", quote(a), quote(b - c)), call("^", quote(a^b), quote(c)), call("==", quote(a == b), 1),
  call("*", quote(a + b), quote(-c)), call("+", as.name("\u00e9t\u00e9"), 1), expression(
  (a + b) * c - -d^-2, a %in% b:c, !(a && b) || c, (a <- b)(1), -(1:3)[2], (if (a) b) + 1,
  if (a) b else c, { if (a) b else if (c) d else { e }; c(if (a) b else c); f(if (a) b else c) },
  { for (i in a) { while (b) { repeat { if (c) { { d } } } } } },
  for (i in 1:10) next, while (TRUE) break, repeat { x }, function(x, `a b` = 2, ...) x + `a b`,
  f(x, , drop = FALSE)[1, ][[2]]$name@slot$"two words", a::b(c)(d), f(g = (h = 1)), ~ a | b, a ~ b,
  "a \"string\"\n", 1e5, 1L, 0.1, 1e-20, TRUE, NULL, NA_character_, -1, 2i,
  a_rather_long_name + another_rather_long_name * a_third_rather_long_name / the_last_long_name,
  a_rather_long_name(first_argument, second = second_argument, third_argument, fourth = 4, fifth)
)))
add_shown("missing-argument", as.list(quote(x[1, ])))
add_shown("function-with-attributes", local({
  count <- 1
  structure(function() count, class = "counter", note = "x")
}))
# A function written in the middle of a line.
add_shown("code-source", with_source("(function(x) x + 1) # why"))
add_shown("code-with-data", as.call(list(
  quote(f), 1:3, c(1, 2, 3), c(a = 1, b = NA), c("x", NA), factor("u"), frame(x = 1:3), list(1, b = 2),
  as.raw(1:2), c(TRUE, NA), 1:2 + 0.5, c(NA, 1L), c(0L, NA), character(), as.Date("2024-01-01"), globalenv(), sum,
  5:1, c(2L, 1L, 3L), table(c("a", "b")), array(list(1, 2), 2, list(c("a", NA))), new("externalptr"),
  weak_reference(), structure(1:2 / 2, names = c("use.names", "b")),
  as.expression(list(factor("u"), c(a = 1, b = 2), structure(1:2, names = c("a", "b")))),
  as.pairlist(list(`a b` = 1:3, c(1, 2, 3), "a long text", c = "another long text", "and the last one", 2)),
  complex(real = c(1, NA, NaN, Inf, NA), imaginary = c(-Inf, NA, 1, 2, 0)), rep(NA_complex_, 2), structure(1:3, names = c("a", "b", "c"), note = list(d = 1)), array(4, 1, list("a")), c(a = 1:10, 12L),
  list(recursive = 1), structure(1:2 / 2, names = c("recursive", "b")), c("line\nbreak\\" = 1, b = 2)
)))
add_shown("function-with-data", eval(call("function", NULL, call(
  "f", table(c("a", "b")), array(1:2, 2, list(c("a", "b"))), array(c(1.5, 2), 2, list(c("a", NA))),
  c(a = 1.5, b = 2), structure(c(1.5, 2), names = c("a", NA)), structure(4, names = ""), c(a = 4),
  c("line\nbreak\\" = 1, recursive = 2)
))))
