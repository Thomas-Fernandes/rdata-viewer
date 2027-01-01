# Installs the packages some fixtures need into the library given as argument.
# The repositories are dated snapshots, so the same versions come back.

args <- commandArgs(trailingOnly = TRUE)
library_dir <- args[1]
cran <- args[2]
bioc <- args[3]

packages <- c("bit64", "data.table", "dplyr", "haven", "jsonlite", "tibble", "zoo")
# SeuratObject and SingleCellExperiment do not exist for R 3.6 in a form that
# could be compared with the current ones.
if (bioc != "-") packages <- c(packages, "SeuratObject", "SingleCellExperiment")

repos <- c(CRAN = cran)
if (bioc != "-") {
  repos <- c(repos, BioC = bioc, Annotation = sub("bioc$", "data/annotation", bioc))
}
.libPaths(c(library_dir, .libPaths()))
options(timeout = 600)

# The images contain zlib but not its headers, and installing them takes root.
zlib_dir <- file.path(dirname(normalizePath(library_dir)), "zlib")
if (!dir.exists(zlib_dir)) {
  archive <- tempfile(fileext = ".tar.gz")
  download.file("https://zlib.net/fossils/zlib-1.2.11.tar.gz", archive, mode = "wb")
  untar(archive, exdir = tempdir())
  dir.create(zlib_dir)
  file.copy(file.path(tempdir(), "zlib-1.2.11", c("zlib.h", "zconf.h")), zlib_dir)
  libz <- Sys.glob(c("/lib/*/libz.so.1", "/usr/lib/*/libz.so.1"))[1]
  file.symlink(libz, file.path(zlib_dir, "libz.so"))
}
Sys.setenv(CPATH = zlib_dir, LIBRARY_PATH = zlib_dir)

# units needs a library of the system, and installing one takes root. This one is
# for the image of R 4.6.
if (grepl("resolute", cran)) {
  packages <- c(packages, "units")
  udunits_dir <- file.path(dirname(normalizePath(library_dir)), "udunits")
  if (!dir.exists(udunits_dir)) {
    files <- c("libudunits2-0_2.2.28-8_amd64.deb", "libudunits2-data_2.2.28-8_all.deb")
    archives <- file.path(tempdir(), files)
    snapshot <- "https://snapshot.ubuntu.com/ubuntu/20261222T000000Z/pool/universe/u/udunits/"
    download.file(paste0(snapshot, files), archives, mode = "wb", method = "libcurl")
    for (archive in archives) system2("dpkg-deb", c("-x", archive, udunits_dir))
  }
}

missing <- setdiff(packages, rownames(installed.packages(library_dir)))
if (length(missing)) {
  install.packages(missing, lib = library_dir, repos = repos, Ncpus = 5L)
}

for (package in packages) {
  if (!requireNamespace(package, lib.loc = c(library_dir, .Library), quietly = TRUE)) {
    stop("Package ", package, " could not be installed", call. = FALSE)
  }
}

source <- file.path(tempdir(), "internals.c")
file.copy("R/internals.c", source)
library <- file.path(dirname(library_dir), "internals.so")
if (system2(file.path(R.home("bin"), "R"), c("CMD", "SHLIB", "-o", library, source)) != 0) {
  stop("internals.c could not be compiled", call. = FALSE)
}
