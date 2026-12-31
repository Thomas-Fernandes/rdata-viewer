/* What R code cannot do: look at variables without running promises, and make a
   weak reference. */

#define ENABLE_LEGACY_NONAPI /* recent versions hide these functions */
#include <Rinternals.h>

SEXP PRVALUE(SEXP); /* no longer declared at all in recent versions */

/* list(value = ) for a value or a promise that has run, with its code. For a
   promise that has not run, list(code = , environment = ). */
static SEXP describe(SEXP x) {
  const char *value[] = {"value", ""};
  const char *run[] = {"code", "value", ""};
  const char *pending[] = {"code", "environment", ""};
  SEXP out;
  if (TYPEOF(x) != PROMSXP) {
    out = PROTECT(Rf_mkNamed(VECSXP, value));
    SET_VECTOR_ELT(out, 0, x);
  } else {
    int has_run = PRVALUE(x) != R_UnboundValue;
    out = PROTECT(Rf_mkNamed(VECSXP, has_run ? run : pending));
    SET_VECTOR_ELT(out, 0, R_PromiseExpr(x));
    SET_VECTOR_ELT(out, 1, has_run ? PRVALUE(x) : PRENV(x));
  }
  UNPROTECT(1);
  return out;
}

SEXP describe_variable(SEXP name, SEXP env) {
  return describe(Rf_findVarInFrame(env, name));
}

/* The elements of a "..." object. */
SEXP describe_dots(SEXP dots) {
  int n = 0, i = 0;
  for (SEXP cell = dots; cell != R_NilValue; cell = CDR(cell)) n++;
  SEXP out = PROTECT(Rf_allocVector(VECSXP, n));
  SEXP names = PROTECT(Rf_allocVector(STRSXP, n));
  for (SEXP cell = dots; cell != R_NilValue; cell = CDR(cell), i++) {
    SET_VECTOR_ELT(out, i, describe(CAR(cell)));
    if (TAG(cell) != R_NilValue) SET_STRING_ELT(names, i, PRINTNAME(TAG(cell)));
  }
  Rf_setAttrib(out, R_NamesSymbol, names);
  UNPROTECT(2);
  return out;
}

SEXP weak_reference(void) {
  return R_MakeWeakRef(R_NilValue, R_NilValue, R_NilValue, FALSE);
}
