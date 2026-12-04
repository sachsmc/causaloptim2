/* Thin, arithmetic-agnostic C shim over cddlib for the F4 spike.
 * Rational entries cross the FFI boundary as decimal strings ("p/q"), so the Rust
 * side never sees mpq_t and the same Rust code links against GMP or mini-gmp.
 * GPL-2.0-or-later (links cddlib). */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "setoper.h"
#include "cdd.h"

int shim_cdd_init(void) {
  dd_set_global_constants();
  return 0;
}

const char *shim_cdd_arith(void) { return dd_ARITHMETIC; }

/* m rows, d columns (d = 1 + dimension, cdd convention [b | -A]). */
void *shim_cdd_hnew(long m, long d) {
  dd_MatrixPtr M = dd_CreateMatrix(m, d);
  M->representation = dd_Inequality;
  M->numbtype = dd_Rational;
  return M;
}

int shim_cdd_set(void *mp, long i, long j, const char *q) {
  dd_MatrixPtr M = (dd_MatrixPtr)mp;
  if (mpq_set_str(M->matrix[i][j], q, 10) != 0) return -1;
  mpq_canonicalize(M->matrix[i][j]);
  return 0;
}

void shim_cdd_set_lin(void *mp, long i) { set_addelem(((dd_MatrixPtr)mp)->linset, i + 1); }

/* Double description with the lexmin row order (rcdd::scdd's default).
 * Returns the generator matrix (V-representation) or NULL; *err gets dd_ErrorType. */
void *shim_cdd_dd(void *mp, int *err) {
  dd_ErrorType e = dd_NoError;
  dd_PolyhedraPtr P = dd_DDMatrix2Poly2((dd_MatrixPtr)mp, dd_LexMin, &e);
  *err = (int)e;
  if (e != dd_NoError || P == NULL) return NULL;
  dd_MatrixPtr G = dd_CopyGenerators(P);
  dd_FreePolyhedra(P);
  return G;
}

long shim_cdd_rows(void *mp) { return ((dd_MatrixPtr)mp)->rowsize; }
long shim_cdd_cols(void *mp) { return ((dd_MatrixPtr)mp)->colsize; }
int shim_cdd_is_lin(void *mp, long i) { return set_member(i + 1, ((dd_MatrixPtr)mp)->linset) ? 1 : 0; }

/* Returns a malloc'd string; free with shim_cdd_free_str. */
char *shim_cdd_get(void *mp, long i, long j) {
  return mpq_get_str(NULL, 10, ((dd_MatrixPtr)mp)->matrix[i][j]);
}

void shim_cdd_free_str(char *s) { free(s); }
void shim_cdd_free_matrix(void *mp) { dd_FreeMatrix((dd_MatrixPtr)mp); }
