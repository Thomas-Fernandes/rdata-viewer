# Writes damaged or abusive files made from valid ones, and records what R does
# with each of them.
# Usage: Rscript hostile.R <output folder> <folder for the JSON>

source("R/to-json.R")

args <- commandArgs(trailingOnly = TRUE)
output <- args[1]
json <- args[2]

# Bytes ------------------------------------------------------------------------

int <- function(...) writeBin(as.integer(c(...)), raw(), endian = "big")

compress <- function(bytes, type) {
  path <- tempfile()
  connection <- switch(type,
    gzip = gzfile(path, "wb"), bzip2 = bzfile(path, "wb"), xz = xzfile(path, "wb"),
    zstd = zstdfile(path, "wb")
  )
  writeBin(bytes, connection)
  close(connection)
  readBin(path, "raw", file.size(path))
}

find <- function(bytes, pattern) {
  starts <- which(bytes == pattern[1])
  starts <- starts[starts + length(pattern) - 1 <= length(bytes)]
  for (i in seq_along(pattern)[-1]) starts <- starts[bytes[starts + i - 1] == pattern[i]]
  if (length(starts) != 1) stop("expected one match, found ", length(starts))
  starts
}

# Replaces the only occurrence of `old` by `new`.
patch <- function(bytes, old, new) {
  start <- find(bytes, old)
  c(head(bytes, start - 1), new, tail(bytes, length(bytes) - start - length(old) + 1))
}

flip <- function(bytes, position) {
  bytes[position] <- xor(bytes[position], as.raw(0x10))
  bytes
}

stream <- function(x) serialize(x, NULL, version = 3)
prefix <- head(stream(NULL), -4) # everything before the first object

# Type codes and flags, as in serialize.c.
SYMBOL <- 1
PAIRLIST <- 2
FUNCTION <- 3
ENVIRONMENT <- 4
CALL <- 6
STRING <- 9
LOGICAL <- 10
INTEGER <- 13
DOUBLE <- 14
STRINGS <- 16
LIST <- 19
EXPRESSION <- 20
BYTECODE <- 21
POINTER <- 22
RAW <- 24
ALTREP <- 238 # a vector in a form of its own
SHARED <- 243 # a part of compiled code that was defined before
DEFINITION <- 244
PERSISTENT <- 247 # what the program that wrote the file kept elsewhere
UNBOUND <- 252
END <- 254 # NULL, which also ends a pairlist
HAS_ATTRIBUTES <- 512
HAS_TAG <- 1024
BYTES <- 8192
LATIN1 <- 16384
UTF8 <- 32768
ASCII <- 262144

string <- function(x) c(int(STRING + ASCII, nchar(x)), charToRaw(x))
symbol <- function(x) c(int(SYMBOL), string(x))
reference <- function(index) int(index * 256 + 255)
double <- function(...) c(int(DOUBLE, ...length()), writeBin(c(...), raw(), endian = "big"))
named <- function(name, value) c(int(PAIRLIST + HAS_TAG), name, value)

numbers <- c(5L, 7L, 9L)
valid <- stream(list(numbers, "text"))
length_of_numbers <- int(INTEGER, 3, numbers)
long <- stream(list(id = (1:2000)^2 %% 977, text = paste("row", (1:300)^2 %% 97)))
half <- function(bytes) head(bytes, length(bytes) %/% 2)

# Files ------------------------------------------------------------------------

files <- list()
add <- function(file, about, bytes) {
  files[[file]] <<- about
  writeBin(bytes, file.path(output, file))
}

add("empty.rds", "No bytes at all", raw())
add("not-r.rds", "A text file with the wrong extension", charToRaw("name,age\nAna,31\n"))
add("truncated-header.rds", "Cut inside the header", head(valid, 10))
add("truncated-values.rds", "Cut inside a vector", head(valid, find(valid, int(7)) + 1))
for (type in c("gzip", "bzip2", "xz", "zstd")) {
  bytes <- compress(long, type)
  add(paste0("truncated-", type, ".rds"), "Second half missing", half(bytes))
  add(
    paste0("corrupted-", type, ".rds"), "One bit changed in the compressed data",
    flip(bytes, length(bytes) %/% 2)
  )
}
bytes <- compress(long, "gzip")
add("gzip-without-trailer.rds", "Checksum and size missing", head(bytes, -8))
add("gzip-wrong-checksum.rds", "Values intact, checksum wrong", flip(bytes, length(bytes) - 6))
skippable <- c(as.raw(c(0x50, 0x2a, 0x4d, 0x18, 5, 0, 0, 0)), charToRaw("notes"))
for (type in c("gzip", "bzip2", "xz", "zstd")) {
  add(
    paste0(type, "-trailing-bytes.rds"), "Valid file followed by other bytes",
    c(compress(long, type), charToRaw("extra"))
  )
  # Like a file that was opened several times to add to it.
  parts <- list(raw(), half(long), raw(), tail(long, -length(half(long))))
  add(
    paste0("streams-", type, ".rds"), "Empty, first half, empty, second half",
    unlist(lapply(parts, compress, type))
  )
}
add("streams-zstd-skippable.rds", "Two halves and between them notes, that zstd allows", c(
  compress(parts[[2]], "zstd"), skippable, compress(parts[[4]], "zstd")
))
# The size of the dictionary is in the header of the first block, after the 12
# bytes of the file header, with a checksum.
xz <- compress(stream(c(5, 7, 9)), "xz")
xz[13:24] <- as.raw(c(2, 0, 0x21, 1, 40, 0, 0, 0, 0xe6, 0xa0, 0x11, 0xb3))
add("huge-dictionary.rds", "xz data that asks for 4 GB of memory", xz)

# What `xz --format=lzma` makes of the numbers 5, 7 and 9.
add("lzma.rds", "The format that came before xz", as.raw(strtoi(substring(
  paste0(
    "5d00008000ffffffffffffffff002c027c19f99ff81d4e85",
    "a8480a04280e0c3df4ef160e2ba67d40ffffed004000"
  ), seq(1, 91, 2), seq(2, 92, 2)
), 16)))
add("trailing-bytes.rds", "Valid uncompressed file followed by other bytes", c(valid, valid))

with_length <- function(...) patch(valid, length_of_numbers, c(int(INTEGER, ...), int(numbers)))
add("length-too-long.rds", "3 integers, length says 2147483647", with_length(2147483647))
add("length-one-more.rds", "3 integers, length says 4", with_length(4))
add("length-negative.rds", "3 integers, length says -5", with_length(-5))
add(
  "length-64-bit.rds", "3 integers, 64-bit length says 2^62",
  with_length(-1, 2^30, 0)
)
text <- c(int(4), charToRaw("text"))
add("string-too-long.rds", "4 bytes of text, length says 2147483647", patch(
  valid, text, c(int(2147483647), charToRaw("text"))
))
add("string-negative-length.rds", "4 bytes of text, length says -2", patch(
  valid, text, c(int(-2), charToRaw("text"))
))

add("string-with-zero.rds", "4 bytes of text, one of them is 0", patch(
  valid, text, c(int(4), as.raw(c(0x74, 0, 0x78, 0x74)))
))

add("string-ascii-mark.rds", "Two bytes marked as ASCII, in a file that says CP1252", c(
  charToRaw("X\n"), int(3, 263682, 197888, 6), charToRaw("CP1252"),
  int(STRINGS, 1, STRING + ASCII, 2), as.raw(c(0xc3, 0xa9))
))

add("string-two-marks.rds", "A string marked as latin1 and as UTF-8", c(
  prefix, int(STRINGS, 1, STRING + LATIN1 + UTF8, 2), as.raw(c(0xc3, 0xa9))
))

# A number with one attribute, of which only the name changes.
with_name <- function(mark, bytes) c(
  prefix, int(INTEGER + HAS_ATTRIBUTES, 1, 7, PAIRLIST + HAS_TAG),
  int(SYMBOL, STRING + mark, length(bytes)), as.raw(bytes), int(INTEGER, 1, 5, END)
)
cafe <- c(0x63, 0x61, 0x66, 0xe9)
add("name-invalid.rds", "Attribute whose name is not valid UTF-8", with_name(0, cafe))
add("name-invalid-utf8.rds", "The same name, marked as UTF-8", with_name(UTF8, cafe))
add("name-latin1.rds", "The same name, marked as latin1", with_name(LATIN1, c(cafe, 0x80, 0x81)))
add("name-bytes.rds", "The same name, marked as bytes", with_name(BYTES, cafe))
add("name-longest.rds", "Attribute with a name of 10,000 bytes", with_name(ASCII, rep(0x61, 1e4)))
add("name-too-long.rds", "Attribute with a name of 10,001 bytes", with_name(ASCII, rep(0x61, 10001)))
add("name-empty.rds", "Attribute with an empty name", with_name(ASCII, raw()))
add("name-na.rds", "Attribute whose name is NA", c(
  prefix, int(INTEGER + HAS_ATTRIBUTES, 1, 7, PAIRLIST + HAS_TAG),
  int(SYMBOL, STRING, -1, INTEGER, 1, 5, END)
))
add("same-attributes.rds", "Two attributes of the same name", c(
  prefix, int(INTEGER + HAS_ATTRIBUTES, 1, 7), named(symbol("a"), int(INTEGER, 1, 1)),
  named(reference(1), int(INTEGER, 1, 2)), int(END)
))
add("tag-null.rds", "Pairlist whose tag is NULL", c(
  prefix, int(PAIRLIST + HAS_TAG, END, INTEGER, 1, 5, END)
))
add("tag-string.rds", "Pairlist whose tag is not a symbol", c(
  prefix, named(string("a"), int(END)), int(END)
))

add("unknown-type.rds", "Type code 99 does not exist", c(prefix, int(99, 1, 1)))
add("unknown-reference.rds", "Refers to an object that was never written", c(
  prefix, int(LIST, 1), reference(7)
))
add("reference-long.rds", "A reference whose number comes after the flags and not in them", c(
  prefix, int(LIST, 2), symbol("a"), int(255, 1)
))
# The first element holds 70,000 names that R does not show.
add("reference-large.rds", "A reference to object number 70,002", compress(c(
  prefix, int(LIST, 3, POINTER, END, LIST, 70000), rep(symbol("a"), 70000), symbol("b"),
  reference(70002)
), "xz"))
# For R, this is the base environment around a function, and the empty one around an
# environment.
add("null-environment.rds", "NULL instead of the environment around two functions and another", c(
  prefix, int(LIST, 3), int(FUNCTION + HAS_TAG, END, END, END), int(FUNCTION, END, END),
  int(ENVIRONMENT, 0, END, END, END, END)
))
add("persistent-reference.rds", "An object that is not in the file", c(
  prefix, int(PERSISTENT, 0, 1), string("elsewhere")
))
add("unknown-version.rds", "Serialization version 9", c(head(valid, 2), int(9), tail(valid, -6)))
add("unknown-format.rds", "First letter is Q", c(charToRaw("Q"), valid[-1]))
add("unknown-magic.RData", "RData header with version 9", c(charToRaw("RDX9\n"), valid))
add("header-only.RData", "RData header and nothing after", charToRaw("RDX3\n"))
rdata <- function(...) c(charToRaw("RDX3\n"), prefix, ...)
value <- function(x) int(INTEGER, 1, x)
add("not-named.RData", "RData file that holds a list instead of named objects", c(
  charToRaw("RDX3\n"), valid
))
add("named-list.RData", "RData file that holds a list with names", c(
  charToRaw("RDX3\n"), stream(list(a = 1L, b = 2L))
))
add("call.RData", "RData file that holds a call", rdata(
  int(CALL + HAS_TAG), symbol("a"), value(1), int(END)
))
add("unnamed-object.RData", "Two objects, the second one without a name", rdata(
  named(symbol("a"), value(1)), int(PAIRLIST), value(2), int(END)
))
add("unbound-object.RData", "An object without a value", rdata(
  named(symbol("a"), int(UNBOUND)), int(END)
))
add("same-names.RData", "a, b, then another a", rdata(
  named(symbol("a"), value(1)), named(symbol("b"), value(2)), named(reference(1), value(3)),
  int(END)
))

unreadable <- as.raw(c(0x61, 0xe9))
add("same-unreadable-names.RData", "A name that is not valid UTF-8, b, then the name marked as UTF-8", rdata(
  named(c(int(SYMBOL, STRING, 2), unreadable), value(1)), named(symbol("b"), value(2)),
  named(c(int(SYMBOL, STRING + UTF8, 2), unreadable), value(3)), int(END)
))
add("same-bytes.RData", "Two names of the same bytes, in GBK then in UTF-8", c(
  charToRaw("RDX3\nX\n"), int(3, 263682, 197888, 3), charToRaw("GBK"),
  named(c(int(SYMBOL, STRING, 2), as.raw(c(0xc3, 0xa9))), value(1)),
  named(c(int(SYMBOL, STRING + UTF8, 2), as.raw(c(0xc3, 0xa9))), value(2)), int(END)
))
long_name <- function(end) named(symbol(paste0(strrep("x", 9999), end)), int(END))
again <- rep(named(reference(1), int(END)), 1e6)
again[12 * which((1:1e6)^2 %% 977 %% 2 == 1) - 5] <- as.raw(2) # reference(2)
add("same-names-long.RData", "Two names of 10,000 letters, a million times", compress(
  rdata(long_name("a"), long_name("b"), again, int(END)), "xz"
))

# R never writes these, but reads them without complaint.
add("inconsistent-dim.rds", "3 values, dim says 10 x 10", patch(
  stream(matrix(numbers, 3, 1)), int(INTEGER, 2, 3, 1), int(INTEGER, 2, 10, 10)
))
add("inconsistent-names.rds", "3 values, 2 names", patch(
  stream(structure(numbers, names = c("a", "b", "c"))),
  c(int(STRINGS, 3), string("a"), string("b"), string("c")),
  c(int(STRINGS, 2), string("a"), string("b"))
))
add("inconsistent-columns.rds", "Data frame with columns of 3 and 2 values", patch(
  stream(data.frame(a = numbers, b = c(11L, 12L, 13L))),
  int(INTEGER, 3, 11, 12, 13), int(INTEGER, 2, 11, 12)
))
add("inconsistent-factor.rds", "Factor with code 99 and 2 levels", patch(
  stream(factor(c("u", "v", "v"))), int(3, 1, 2, 2), int(3, 1, 99, 2)
))

# Vectors in a form of their own ------------------------------------------------

altrep <- function(class, state, package = "base", type = INTEGER) c(
  int(ALTREP, PAIRLIST), symbol(class), int(PAIRLIST), symbol(package),
  int(PAIRLIST, INTEGER, 1, type, END), state, int(END)
)
integers <- function(...) altrep("compact_intseq", double(...))
pair <- function(first, second) c(int(PAIRLIST), first, second)
wrapped <- function(class, x) altrep(class, pair(x, int(INTEGER, 2, 0, 0)))
as_strings <- function(numbers, scipen) {
  altrep("deferred_string", pair(numbers, int(INTEGER, 1, scipen)), type = STRINGS)
}

add("sequences.rds", "States that R rounds, or of which it ignores a part", c(
  prefix, int(LIST, 6), integers(3.9, 1.5, 1.5), integers(3, 5.5, -1.9), integers(3, 1, 1, 99),
  altrep("compact_intseq", int(INTEGER, 3, 3, 8, -1)),
  altrep("compact_realseq", double(3.9, 0.5, 1), type = DOUBLE),
  altrep("compact_realseq", double(3, 0.5, -1), type = DOUBLE)
))
add("sequence-step.rds", "Integers, step 0.5", c(prefix, integers(3, 1, 0.5)))
add("sequence-double-step.rds", "Doubles, step 1.5", c(
  prefix, altrep("compact_realseq", double(3, 1, 1.5), type = DOUBLE)
))
add("sequence-double-state.rds", "Doubles, state of integers", c(
  prefix, altrep("compact_realseq", int(INTEGER, 3, 3, 1, 1), type = DOUBLE)
))
add("sequence-short-state.rds", "Integers, no step", c(prefix, integers(3, 1)))
add("sequence-too-large.rds", "Integers that go past the largest one", c(
  prefix, integers(3, 2147483646, 1)
))
add("class-of-package.rds", "Sequence of a package that is not installed", c(
  prefix, altrep("compact_intseq", double(3, 1, 1), package = "elsewhere")
))
add("class-unknown.rds", "Class that starts like those of R", c(
  prefix, wrapped("wrap_anything", length_of_numbers)
))
add("wrapped-double.rds", "Class for integers around doubles", c(
  prefix, wrapped("wrap_integer", double(1.5, NA))
))
add("wrapped-expression.rds", "Class for lists around an expression", c(
  prefix, wrapped("wrap_list", c(int(EXPRESSION, 1), symbol("a")))
))
large <- double(1e5, 123456, 0, 1e-20)
add("strings-scipen.rds", "Numbers as text, with a scipen of NA or so large that R overflows", c(
  prefix, int(LIST, 4), as_strings(large, NA), as_strings(large, 2147483647),
  as_strings(large, 2147483642), as_strings(large, 100000)
))
add("strings-from-logical.rds", "Strings made from TRUE", c(
  prefix, as_strings(int(LOGICAL, 1, 1), 0)
))
add("strings-from-strings.rds", "Strings made from strings that are made from numbers", c(
  prefix, as_strings(as_strings(large, 0), 0)
))

# Deep or large ------------------------------------------------------------------

nested <- function(depth) c(prefix, rep(int(LIST, 1), depth), int(END))
add("nested-1000.rds", "Lists nested 1,000 times", compress(nested(1000), "gzip"))
add("nested-1000000.rds", "Lists nested 1,000,000 times", compress(nested(1e6), "bzip2"))
with_attribute <- int(INTEGER + HAS_ATTRIBUTES, 0, PAIRLIST + HAS_TAG)
add("nested-attributes.rds", "Attributes of attributes, 100,000 times", compress(c(
  prefix, with_attribute, int(SYMBOL), string("a"),
  rep(c(with_attribute, reference(1)), 1e5 - 1), int(END), rep(int(END), 1e5)
), "bzip2"))
add("long-pairlist.rds", "Valid pairlist of 200,000 elements", compress(c(
  prefix, rep(int(PAIRLIST, END), 2e5), int(END)
), "bzip2"))
# A call made of the call before, twice: written once, then referred to. Or a
# pairlist, and the first one holds `value`.
shared <- function(depth, type = CALL, value = int(END)) {
  if (depth == 0) return(c(int(DEFINITION, 0, type, END, 0), value, int(0, END)))
  end <- int(PAIRLIST, END, SHARED, depth - 1, 0, END)
  c(int(DEFINITION, depth, type, END), shared(depth - 1, type, value), end)
}
# Each constant is a call of the constant before, so the last one is deep.
chain <- lapply(1:49999, function(i) int(DEFINITION, i, CALL, END, SHARED, i - 1, 0, END))
add("nested-shared-code.rds", "Compiled calls nested 50,000 times, which share their parts", compress(c(
  prefix, int(BYTECODE, 5e4, INTEGER, 0, 5e4, DEFINITION, 0, CALL, END, 0, END, 0, END),
  unlist(chain)
), "xz"))
pointer <- function(tag, value) c(
  int(POINTER + HAS_ATTRIBUTES, END, END, PAIRLIST + HAS_TAG), tag, value, int(END)
)
# The symbol is number 2, and the pointer in its attribute has the number before.
chain <- lapply(3:1e4, function(i) pointer(reference(2), reference(if (i == 3) 1 else i - 1)))
add("nested-pointers.rds", "Pointers nested 10,000 times, each in an attribute of the next", compress(c(
  prefix, int(LIST, 9999), pointer(symbol("a"), int(END)), unlist(chain)
), "xz"))
add("nested-in-itself.rds", "A pointer that is in its own attribute", c(
  prefix, pointer(symbol("a"), reference(1))
))
add("huge-shared-code.rds", "Compiled call of 2^50 parts, which share their memory", c(
  prefix, int(BYTECODE, 51, INTEGER, 1, 0, 1), shared(50)
))
add("huge-shared-list.rds", "List of 2^50 empty lists, which share their memory", c(
  prefix, int(LIST, 1, BYTECODE, 51, INTEGER, 1, 0, 1), shared(50, PAIRLIST, int(LIST, 0))
))
add("huge-sequence.rds", "Valid compact sequence of 10^15 numbers", stream(seq_len(1e15)))
# `start`, then 100 times `part`.
repeated <- function(start, part) {
  path <- tempfile()
  connection <- bzfile(path, "wb")
  writeBin(start, connection)
  for (i in 1:100) writeBin(part, connection)
  close(connection)
  readBin(path, "raw", file.size(path))
}
add("huge-zeros.rds", "Valid vector of 10^9 zero bytes in a tiny file", repeated(
  c(prefix, int(RAW, 1e9)), raw(1e7)
))
add("huge-pairlist.rds", "Pairlist of 3 * 10^7 elements, not finished", repeated(
  prefix, rep(int(PAIRLIST, END), 3e5)
))
add("huge-symbols.rds", "List of 3 * 10^7 symbols", repeated(
  c(prefix, int(LIST, 3e7)), rep(symbol("a"), 3e5)
))
add("huge-number.rds", "Number of 10^8 digits, in decimal", repeated(
  charToRaw("A\n2\n263682\n131840\n13\n1\n"), rep(charToRaw("1"), 1e6)
))
add("huge-encoding.rds", "Name of 10^8 bytes for the encoding", repeated(
  c(charToRaw("X\n"), int(3, 263682, 197888, 1e8)), rep(charToRaw("a"), 1e6)
))

# What R does ------------------------------------------------------------------

# Each file is opened in its own process, which it may crash or fill.
probe <- function(file) {
  result <- tempfile()
  path <- file.path(output, file)
  code <- sprintf('
    source("R/to-json.R"); source("R/read.R")
    say <- function(...) cat(..., file = "%s", sep = "")
    tryCatch({
      objects <- read_objects("%s")
      say("opens")
      if (!grepl("nested|long-|huge", "%s")) write_utf8(document(objects), "%s")
    }, error = function(e) say(conditionMessage(e)))
  ', result, path, file, file.path(json, paste0(file, ".json")))
  script <- tempfile(fileext = ".R")
  writeLines(code, script)
  log <- tempfile()
  # The limit protects the computer. It is above what any of these files asks for,
  # so the error is R's own.
  status <- system(paste("ulimit -v 16000000; timeout 100 Rscript", script, ">", log, "2>&1"))
  if (file.exists(result)) return(readLines(result, warn = FALSE)[1])
  # Some errors stop R before it can handle them.
  errors <- sub("^Error: *", "", grep("^Error", readLines(log), value = TRUE))
  c(errors, paste("exits with", status))[1]
}

outcomes <- unlist(parallel::mclapply(names(files), probe, mc.cores = 8, mc.preschedule = FALSE))
write.table(
  data.frame(file = names(files), about = unlist(files), r = outcomes),
  file.path(json, "hostile.tsv"),
  sep = "\t", quote = FALSE, row.names = FALSE
)
