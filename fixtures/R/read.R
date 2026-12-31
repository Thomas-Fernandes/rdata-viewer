# Reads a fixture and returns its objects as a list, named for an .RData file.

read_objects <- function(path) {
  if (!grepl("\\.RData$", path)) return(list(readRDS(path)))
  env <- new.env()
  # The last object of a name replaces the others.
  names <- unique(load(path, envir = env), fromLast = TRUE)
  objects <- lapply(names, get, envir = env, inherits = FALSE)
  names(objects) <- names
  objects
}

read_index <- function(path) {
  read.delim(path, colClasses = "character", na.strings = character(), encoding = "UTF-8")
}
