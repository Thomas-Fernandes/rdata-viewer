# Reads each fixture back and writes what R sees in it as JSON.
# Usage: Rscript export.R <folder of the fixtures> <folder for the JSON> <index file>...

source("R/to-json.R")
source("R/read.R")

args <- commandArgs(trailingOnly = TRUE)
for (index_path in args[-(1:2)]) {
  index <- read_index(index_path)
  for (i in seq_len(nrow(index))) {
    packages <- strsplit(index$packages[i], ",")[[1]]
    lapply(packages, loadNamespace)
    objects <- read_objects(file.path(args[1], index$file[i]))
    write_utf8(document(objects), file.path(args[2], paste0(index$file[i], ".json")))
  }
}
