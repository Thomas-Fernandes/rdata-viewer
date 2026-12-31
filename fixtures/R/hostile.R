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
STRING <- 9
INTEGER <- 13
STRINGS <- 16
LIST <- 19
RAW <- 24
END <- 254 # NULL, which also ends a pairlist
HAS_ATTRIBUTES <- 512
HAS_TAG <- 1024
ASCII <- 262144

string <- function(x) c(int(STRING + ASCII, nchar(x)), charToRaw(x))
reference <- function(index) int(index * 256 + 255)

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
add("gzip-trailing-bytes.rds", "Valid file followed by other bytes", c(bytes, charToRaw("extra")))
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

add("unknown-type.rds", "Type code 99 does not exist", c(prefix, int(99, 1, 1)))
add("unknown-reference.rds", "Refers to an object that was never written", c(
  prefix, int(LIST, 1), reference(7)
))
add("unknown-version.rds", "Serialization version 9", c(head(valid, 2), int(9), tail(valid, -6)))
add("unknown-format.rds", "First letter is Q", c(charToRaw("Q"), valid[-1]))
add("unknown-magic.RData", "RData header with version 9", c(charToRaw("RDX9\n"), valid))
add("header-only.RData", "RData header and nothing after", charToRaw("RDX3\n"))
add("not-named.RData", "RData file that holds a list instead of named objects", c(
  charToRaw("RDX3\n"), valid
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
add("huge-sequence.rds", "Valid compact sequence of 10^15 numbers", stream(seq_len(1e15)))
add("huge-zeros.rds", "Valid vector of 10^9 zero bytes in a tiny file", {
  path <- tempfile()
  connection <- bzfile(path, "wb")
  writeBin(c(prefix, int(RAW, 1e9)), connection)
  for (i in 1:100) writeBin(raw(1e7), connection)
  close(connection)
  readBin(path, "raw", file.size(path))
})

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
      if (!grepl("nested|long|huge", "%s")) write_utf8(document(objects), "%s")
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
