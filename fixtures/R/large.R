# Writes the large files and, for each, a summary that identifies every value.
# Usage: Rscript large.R <output folder>

source("R/to-json.R")

output <- commandArgs(trailingOnly = TRUE)[1]

md5 <- function(x) {
  path <- tempfile()
  on.exit(unlink(path))
  connection <- file(path, "wb")
  if (is.character(x)) {
    writeLines(x, connection, sep = "\n", useBytes = TRUE)
  } else {
    writeBin(as.vector(unclass(x)), connection, endian = "little")
  }
  close(connection)
  unname(tools::md5sum(path))
}

write_large <- function(name, object, vectors) {
  saveRDS(object, file.path(output, paste0(name, ".rds")), version = 3)
  node <- new_exporter()
  items <- vapply(names(vectors), function(path) {
    x <- vectors[[path]]
    object(c(
      path = quoted(path),
      md5 = quoted(md5(x)),
      length = sprintf("%.0f", length(x)),
      first = node(head(x, 5), "   "),
      last = node(tail(x, 5), "   ")
    ), "  ")
  }, "")
  write_utf8(paste0(
    "{\n \"class\": ", scalars(quoted(as.vector(class(object)))),
    ",\n \"dim\": ", scalars(sprintf("%.0f", dim(object))),
    ",\n \"vectors\": ", nodes(items, ""), "\n}\n"
  ), file.path(output, paste0(name, ".json")))
}

rows <- 1e6
n <- seq_len(rows)
table <- data.frame(
  id = as.integer((n * 7919) %% 1000003),
  value = sqrt(n) * ifelse(n %% 2 == 0, 1, -1),
  name = paste0("item-", (n * 31) %% 50021),
  group = factor(c("north", "south", "east", "west")[n %% 4 + 1]),
  stringsAsFactors = FALSE
)
table$value[n %% 100 == 0] <- NA
write_large("table-1000000x4", table, as.list(table))

# 300 values in each of 100,000 columns.
genes <- 30000L
cells <- 100000L
per_cell <- 300L
k <- rep(seq_len(per_cell) - 1L, cells)
cell <- rep(seq_len(cells), each = per_cell)
matrix <- Matrix::sparseMatrix(
  i = k * 100L + (cell * 13L + k * 31L) %% 100L,
  p = seq(0L, by = per_cell, length.out = cells + 1L),
  x = log1p((cell * 7L + k * k) %% 1009L),
  dims = c(genes, cells), index1 = FALSE,
  dimnames = list(paste0("gene", seq_len(genes)), paste0("cell", seq_len(cells)))
)
stopifnot(length(matrix@x) == 3e7)
write_large("sparse-30000000", matrix, list(i = matrix@i, p = matrix@p, x = matrix@x))
