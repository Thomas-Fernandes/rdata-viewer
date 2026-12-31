# Loads internals.c, which install.R compiles next to the package library.

internals <- dyn.load(file.path(dirname(.libPaths()[1]), "internals.so"))

describe_variable <- function(name, env) {
  .Call(internals$describe_variable, as.name(name), env)
}
describe_dots <- function(dots) .Call(internals$describe_dots, dots)
weak_reference <- function() .Call(internals$weak_reference)
# R has only one empty pointer: this gives another one, that can change.
empty_pointer <- function() unserialize(serialize(methods::new("externalptr"), NULL))
