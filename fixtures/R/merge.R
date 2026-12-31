# Puts the output of every R version together: one JSON per distinct answer, and
# manifest.json, which says which JSON goes with which file.
# Usage: Rscript merge.R <stage folder> <version label>...

source("R/to-json.R") # for quoted
source("R/read.R")

args <- commandArgs(trailingOnly = TRUE)
stage <- args[1]
labels <- args[-1]

read_text <- function(path) readChar(path, file.size(path), useBytes = TRUE)
line <- function(fields) {
  paste0("{", paste0("\"", names(fields), "\": ", fields, collapse = ", "), "}")
}

indexes <- lapply(labels, function(label) {
  parts <- Sys.glob(file.path(stage, "index", paste0(label, "*.tsv")))
  index <- do.call(rbind, lapply(parts, read_index))
  index$label <- label
  index$json <- vapply(
    file.path(stage, "json", label, paste0(index$file, ".json")), read_text, ""
  )
  index
})
index <- do.call(rbind, indexes)
index$expected <- ""

for (case in unique(index$case)) {
  rows <- which(index$case == case)
  answers <- unique(index$json[rows])
  for (answer in answers) {
    same <- rows[index$json[rows] == answer]
    # Where versions disagree, each JSON is named after the first that gives it.
    suffix <- if (length(answers) > 1) paste0(".", index$label[same[1]]) else ""
    name <- paste0(case, suffix, ".json")
    if (name %in% basename(index$expected)) {
      stop(case, " gives several answers in ", index$label[same[1]])
    }
    index$expected[same] <- file.path("expected", name)
    write_utf8(answer, file.path(stage, "expected", name))
  }
}

versions <- vapply(labels, function(label) {
  readLines(file.path(stage, "index", paste0(label, ".version")))
}, "")
files <- vapply(seq_len(nrow(index)), function(i) {
  row <- index[i, ]
  line(c(
    file = quoted(file.path("files", row$label, row$file)),
    expected = quoted(row$expected),
    writer = quoted(row$label),
    serialization = row$serialization,
    encoding = quoted(row$encoding),
    compression = quoted(row$compression)
  ))
}, "")

hostile <- read.delim(file.path(stage, "json", "hostile", "hostile.tsv"),
  quote = "", colClasses = "character"
)
hostile_files <- vapply(seq_len(nrow(hostile)), function(i) {
  row <- hostile[i, ]
  json <- file.path(stage, "json", "hostile", paste0(row$file, ".json"))
  expected <- "null"
  if (file.exists(json)) {
    name <- paste0("hostile-", sub("\\.[^.]*$", ".json", row$file))
    file.copy(json, file.path(stage, "expected", name))
    expected <- quoted(file.path("expected", name))
  }
  line(c(
    file = quoted(file.path("hostile", row$file)), about = quoted(row$about),
    r = quoted(row$r), expected = expected
  ))
}, "")

write_utf8(paste0(
  "{\n",
  " \"writers\": {\n",
  paste0("  ", quoted(labels), ": ", quoted(versions), collapse = ",\n"), "\n },\n",
  " \"files\": [\n", paste0("  ", files, collapse = ",\n"), "\n ],\n",
  " \"hostile\": [\n", paste0("  ", hostile_files, collapse = ",\n"), "\n ]\n",
  "}\n"
), file.path(stage, "manifest.json"))

differ <- tapply(index$expected, index$case, function(x) length(unique(x)) > 1)
cat(nrow(index), " files, ", length(unique(index$expected)), " JSON. Versions disagree on: ",
  paste(names(which(differ)), collapse = ", "), "\n",
  sep = ""
)
