# Writes the fixtures of the running R version, and an index of what was written.
# Usage: Rscript write.R <output folder> <index file> [<session>]

args <- commandArgs(trailingOnly = TRUE)
output <- args[1]
index_path <- args[2]

# Functions must be saved as written, not as compiled by R along the way.
invisible(compiler::enableJIT(0))
options(keep.source = FALSE)

index <- list()
record <- function(file, case, version, encoding, compression, packages = character()) {
  index[[length(index) + 1]] <<- data.frame(
    file = file, case = case, serialization = version, encoding = encoding,
    compression = compression, packages = paste(packages, collapse = ","),
    stringsAsFactors = FALSE
  )
  file.path(output, file)
}
write_index <- function() {
  writeLines(R.version.string, sub("tsv$", "version", index_path))
  write.table(do.call(rbind, index), index_path,
    sep = "\t", quote = FALSE, row.names = FALSE, fileEncoding = "UTF-8"
  )
}

# In a session that is not in UTF-8, text without a mark is in the encoding of the
# session. Version 3 files name this encoding, version 2 files do not.
sessions <- list(
  latin1 = c(0x63, 0x61, 0x66, 0xe9), cp1251 = c(0xe2, 0xe5, 0xf1),
  gbk = c(0xc3, 0xa9) # one Chinese character, but also valid UTF-8
)
if (length(args) == 3) {
  text <- rawToChar(as.raw(sessions[[args[3]]]))
  stopifnot(!l10n_info()[["UTF-8"]], l10n_info()[["MBCS"]] == (args[3] == "gbk"))
  named <- structure(list(as.name(text)), names = text)
  attr(named, text) <- pairlist(1L)
  names(attr(named, text)) <- text
  objects <- list(strings = text, names = named)
  for (name in names(objects)) for (version in 2:3) {
    case <- paste0(name, "-", args[3], "-session-v", version)
    path <- record(paste0(case, ".rds"), case, version, "xdr", "gzip")
    saveRDS(objects[[name]], path, version = version)
  }
  write_index()
  quit()
}

source("R/cases.R")

for (name in names(cases)) {
  case <- cases[[name]]
  path <- record(paste0(name, ".rds"), name, 3, "xdr", "gzip", case$packages)
  withCallingHandlers(
    saveRDS(case$object, path, version = 3),
    warning = function(w) {
      # Expected for environment-special, which holds the environment of a package.
      if (grepl("may not be available when loading", conditionMessage(w))) {
        invokeRestart("muffleWarning")
      }
    }
  )
}

# Containers: every way to write the same objects --------------------------------

numbers <- c(1, 0.1 + 0.2, 1 / 3, NA, NaN, -Inf)
people <- data.frame(
  name = c("Ana", "Zo\u00eb", NA), age = c(31L, NA, 58L), level = factor(c("a", "b", "a")),
  stringsAsFactors = FALSE
)
sample <- list(numbers = numbers, people = people, sequence = 1:20)

compressions <- c(none = FALSE, gzip = "gzip", bzip2 = "bzip2", xz = "xz")
if (getRversion() >= "4.5") compressions <- c(compressions, zstd = "zstd")
encodings <- list(xdr = FALSE, ascii = TRUE, "ascii-hex" = NA)

for (version in 2:3) for (encoding in names(encodings)) for (compression in names(compressions)) {
  ascii <- encodings[[encoding]]
  compress <- compressions[[compression]]
  if (compress == "FALSE") compress <- FALSE
  stem <- paste("v", version, "-", encoding, "-", compression, sep = "")
  # Decimal ASCII keeps 16 significant digits, so some doubles come back changed.
  suffix <- if (encoding == "ascii") "-ascii" else ""

  path <- record(
    paste0("container-", stem, ".rds"), paste0("container-rds", suffix),
    version, encoding, compression
  )
  if (encoding == "ascii-hex") {
    # saveRDS(ascii = NA) is documented but fails in R 4.6. This is what it does.
    connect <- switch(compression, none = file, gzip = gzfile, bzip2 = bzfile, xz = xzfile,
      zstd = zstdfile
    )
    connection <- connect(path, "w")
    serialize(sample, connection, ascii = NA, version = version)
    close(connection)
    if (getRversion() >= "4.6") next # save(ascii = NA) fails as well
  } else {
    saveRDS(sample, path, ascii = ascii, version = version, compress = compress)
  }

  path <- record(
    paste0("container-", stem, ".RData"), paste0("container-rdata", suffix),
    version, encoding, compression
  )
  save(numbers, people, file = path, ascii = ascii, version = version, compress = compress)
}

# serialize() can also write in the byte order of the machine.
for (version in 2:3) {
  path <- record(
    paste0("container-v", version, "-native-none.rds"), "container-rds", version, "native", "none"
  )
  connection <- file(path, "wb")
  serialize(sample, connection, xdr = FALSE, version = version)
  close(connection)
}

# integer64 does not survive decimal ASCII: R itself reads other numbers back.
if ("integer64" %in% names(cases)) {
  path <- record("integer64-ascii.rds", "integer64-ascii", 3, "ascii", "none", "bit64")
  saveRDS(cases[["integer64"]]$object, path, ascii = TRUE, compress = FALSE, version = 3)
}

saveRDS(as.raw(c(0, 10, 255)), ascii = TRUE, compress = FALSE, version = 3, file = record(
  "raw-ascii.rds", "raw-ascii", 3, "ascii", "none"
))

save(list = character(), file = record("rdata-empty.RData", "rdata-empty", 3, "xdr", "gzip"))

assign("my variable", 1L)
assign("caf\u00e9", 2L)
assign(".hidden", 3L)
save(list = c("my variable", "caf\u00e9", ".hidden"), version = 3, file = record(
  "rdata-names.RData", "rdata-names", 3, "xdr", "gzip"
))

one <- environment_of(value = 1L)
two <- list(one)
save(one, two, version = 3, file = record(
  "rdata-shared-environment.RData", "rdata-shared-environment", 3, "xdr", "gzip"
))

write_index()
