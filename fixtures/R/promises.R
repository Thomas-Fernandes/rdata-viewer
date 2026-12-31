# Loads promises.c, which install.R compiles next to the package library.

promises <- dyn.load(file.path(dirname(.libPaths()[1]), "promises.so"))

describe_variable <- function(name, env) {
  .Call(promises$describe_variable, as.name(name), env)
}
describe_dots <- function(dots) .Call(promises$describe_dots, dots)
