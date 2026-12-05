/* C shim between co-poly (Rust) and the vendored cddlib (GMPRATIONAL build).
 *
 * Design (spec/decisions/wasm.md, F4):
 *  - Rationals cross the boundary as decimal strings "p/q" / "p" (mpq_set_str +
 *    mpq_canonicalize on the way in, mpq_get_str on the way out). Rust never sees mpq_t, so
 *    the same Rust code works with full GMP, mini-gmp and every wasm ABI.
 *  - cddlib objects (dd_MatrixPtr, dd_LPPtr) are opaque pointers on the Rust side.
 *  - Indices are 0-based here; cddlib's 1-based row sets are translated in this file.
 *  - None of these functions is thread-safe: cddlib keeps global constants and statistics
 *    counters. The Rust side serialises every call behind one global mutex.
 *
 * GPL-2.0-or-later (links cddlib). */
#include <stdlib.h>
#include <string.h>
#include "setoper.h"
#include "cdd.h"

int cop_init(void) {
  dd_set_global_constants();
  return 0;
}

const char *cop_arith(void) { return dd_ARITHMETIC; }

/* m rows, d columns in cdd layout: an H-row is [b | -A] (b - A x >= 0), a V-row is
 * [t | x] with t = 1 for a point and t = 0 for a ray (a line if the row is a linearity).
 * rep: 1 = H (inequalities), 2 = V (generators), as dd_RepresentationType. */
void *cop_mat_new(long m, long d, int rep) {
  dd_MatrixPtr M = dd_CreateMatrix(m, d);
  if (M == NULL) return NULL;
  M->representation = (rep == 2) ? dd_Generator : dd_Inequality;
  M->numbtype = dd_Rational;
  return M;
}

void cop_mat_free(void *mp) {
  if (mp != NULL) dd_FreeMatrix((dd_MatrixPtr)mp);
}

static int set_q(mytype x, const char *q) {
  if (mpq_set_str(x, q, 10) != 0) return -1;
  if (mpz_sgn(mpq_denref(x)) == 0) return -1;
  mpq_canonicalize(x);
  return 0;
}

int cop_mat_set(void *mp, long i, long j, const char *q) {
  return set_q(((dd_MatrixPtr)mp)->matrix[i][j], q);
}

void cop_mat_set_lin(void *mp, long i) { set_addelem(((dd_MatrixPtr)mp)->linset, i + 1); }

/* LP objective row (length d): maximise/minimise rowvec[0] + rowvec[1..] . x.
 * sense: 1 = maximise, 2 = minimise (dd_LPObjectiveType). */
int cop_mat_set_obj(void *mp, long j, const char *q) {
  return set_q(((dd_MatrixPtr)mp)->rowvec[j], q);
}

void cop_mat_set_sense(void *mp, int sense) {
  ((dd_MatrixPtr)mp)->objective = (sense == 2) ? dd_LPmin : dd_LPmax;
}

long cop_mat_rows(void *mp) { return ((dd_MatrixPtr)mp)->rowsize; }
long cop_mat_cols(void *mp) { return ((dd_MatrixPtr)mp)->colsize; }
int cop_mat_rep(void *mp) { return (int)((dd_MatrixPtr)mp)->representation; }

int cop_mat_is_lin(void *mp, long i) {
  return set_member(i + 1, ((dd_MatrixPtr)mp)->linset) ? 1 : 0;
}

/* Returns a malloc'd string; free it with cop_free_str. */
char *cop_mat_get(void *mp, long i, long j) {
  return mpq_get_str(NULL, 10, ((dd_MatrixPtr)mp)->matrix[i][j]);
}

void cop_free_str(char *s) { free(s); }

/* Double description conversion with the lexmin row order (rcdd::scdd's default, needed to
 * reproduce rcdd bit for bit). An H-matrix yields its generators (V), a V-matrix its
 * inequalities (H). Returns a new matrix or NULL; *err gets the dd_ErrorType, *empty is set
 * to 1 when cddlib found the region empty. */
void *cop_dd(void *mp, int *err, int *empty) {
  dd_MatrixPtr M = (dd_MatrixPtr)mp;
  dd_ErrorType e = dd_NoError;
  *empty = 0;
  dd_PolyhedraPtr P = dd_DDMatrix2Poly2(M, dd_LexMin, &e);
  *err = (int)e;
  if (e != dd_NoError || P == NULL) {
    if (P != NULL) dd_FreePolyhedra(P);
    return NULL;
  }
  if (P->IsEmpty == dd_TRUE) *empty = 1;
  dd_MatrixPtr G = (M->representation == dd_Generator) ? dd_CopyInequalities(P) : dd_CopyGenerators(P);
  dd_FreePolyhedra(P);
  return G;
}

/* Canonical form (rcdd::redundant): find all implicit linearities and remove all redundant
 * rows, on a copy of the input. For each input row i (0-based):
 *   implied[i] = 1 if the row is an implicit linearity (inequality that holds with equality),
 *   redundant[i] = 1 if the row was removed as redundant,
 *   newpos[i]  = new 0-based row index + 1 if kept, 0 if removed as redundant, and -(k + 1)
 *                if removed as a duplicate of input row k (cddlib's convention, shifted).
 * Returns the canonical matrix or NULL; *err gets the dd_ErrorType. */
void *cop_canonicalize(void *mp, int *err, int *implied, int *redundant, long *newpos) {
  dd_MatrixPtr M = dd_CopyMatrix((dd_MatrixPtr)mp);
  dd_rowrange m = ((dd_MatrixPtr)mp)->rowsize;
  dd_rowset impl = NULL, red = NULL;
  dd_rowindex pos = NULL;
  dd_ErrorType e = dd_NoError;
  if (M == NULL) {
    *err = (int)dd_EmptyRepresentation;
    return NULL;
  }
  dd_boolean ok = dd_MatrixCanonicalize(&M, &impl, &red, &pos, &e);
  *err = (int)e;
  if (!ok || e != dd_NoError) {
    if (*err == (int)dd_NoError) *err = (int)dd_NumericallyInconsistent;
    dd_FreeMatrix(M);
    M = NULL;
  } else {
    for (dd_rowrange i = 0; i < m; i++) {
      implied[i] = (impl != NULL && set_member(i + 1, impl)) ? 1 : 0;
      redundant[i] = (red != NULL && set_member(i + 1, red)) ? 1 : 0;
      long k = pos[i + 1];
      newpos[i] = (k > 0) ? k : (k < 0 ? k : 0);
    }
  }
  if (impl != NULL) set_free(impl);
  if (red != NULL) set_free(red);
  if (pos != NULL) free(pos);
  return M;
}

/* Exact LP (rcdd::lpcdd): the matrix is an H-representation; its rowvec/objective hold the
 * objective. solver: 0 = criss-cross, 1 = dual simplex (dd_LPSolverType). Returns the solved
 * dd_LPPtr or NULL; *err gets the dd_ErrorType. */
void *cop_lp_solve(void *mp, int solver, int *err) {
  dd_ErrorType e = dd_NoError;
  dd_LPPtr lp = dd_Matrix2LP((dd_MatrixPtr)mp, &e);
  *err = (int)e;
  if (e != dd_NoError || lp == NULL) {
    if (lp != NULL) dd_FreeLPData(lp);
    return NULL;
  }
  dd_LPSolve(lp, solver == 0 ? dd_CrissCross : dd_DualSimplex, &e);
  *err = (int)e;
  if (e != dd_NoError) {
    dd_FreeLPData(lp);
    return NULL;
  }
  return lp;
}

void cop_lp_free(void *lpp) {
  if (lpp != NULL) dd_FreeLPData((dd_LPPtr)lpp);
}

int cop_lp_status(void *lpp) { return (int)((dd_LPPtr)lpp)->LPS; }
long cop_lp_d(void *lpp) { return ((dd_LPPtr)lpp)->d; }
long cop_lp_m(void *lpp) { return ((dd_LPPtr)lpp)->m; }
/* 1-based LP row that certifies inconsistency (dd_Inconsistent). */
long cop_lp_re(void *lpp) { return ((dd_LPPtr)lpp)->re; }
/* nbindex has d + 1 entries; entry j (1..d) is the LP row of nonbasic column j, or <= 0.
 * As in rcdd's lpcdd.c, the dual value of nbindex[j + 1] is dsol[j] for j in 1..d-1. */
long cop_lp_nbindex(void *lpp, long j) { return ((dd_LPPtr)lpp)->nbindex[j]; }
char *cop_lp_sol(void *lpp, long j) { return mpq_get_str(NULL, 10, ((dd_LPPtr)lpp)->sol[j]); }
char *cop_lp_dsol(void *lpp, long j) { return mpq_get_str(NULL, 10, ((dd_LPPtr)lpp)->dsol[j]); }
char *cop_lp_optvalue(void *lpp) { return mpq_get_str(NULL, 10, ((dd_LPPtr)lpp)->optvalue); }
