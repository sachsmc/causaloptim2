/* C shim between co-poly (Rust) and the vendored lrslib 7.3a (card P2).
 *
 * This file is compiled once per lrs arithmetic, exactly like lrslib's own hybrid `lrs`
 * binary compiles lrslib.c (makefile target `lrs`): with `MA` defined, plus
 *   - LRSLONG + SAFE          64-bit integers with overflow checks   (symbols `*_1`)
 *   - LRSLONG + SAFE + B128   128-bit integers with overflow checks  (symbols `*_2`)
 *   - GMP                     arbitrary precision                    (symbols `*_gmp`)
 * lrslib's headers rename every lrs function with `suf()`, so the three copies link side by
 * side. The shim `#include`s lrslib.c rather than compiling it separately so that it can read
 * and reset lrslib's file-static `overflow_detected` flag.
 *
 * Interface (0-based; rationals as decimal strings "p" or "p/q", q > 0, as co-poly prints them):
 *   co_lrs_run_<suf>(m, n, hull, cells, eq, emit, ctx)
 *     m rows of n rationals (row-major `cells`, m*n strings). hull = 0: H-representation, row
 *     [b, a_1..a_d] meaning b + a.x >= 0 (= 0 if eq[i]); hull = 1: V-representation, row
 *     [t, x_1..x_d] with t = 1 for a point and t = 0 for a ray (a line if eq[i]).
 *     For every output row, emit(ctx, kind, n, values) is called with n decimal integers:
 *       kind 0: a row of lrs's linearity matrix `Lin` (a line for hull = 0, an equation of
 *               the affine hull for hull = 1);
 *       kind 1: a reverse-search output row (hull = 0: vertex if values[0] != 0, vertex =
 *               values[1..]/values[0]; ray if values[0] == 0. hull = 1: a facet row
 *               [b, a_1..a_d]).
 *     Returns 0 on success, 1 on arithmetic overflow (retry with a wider arithmetic; rows
 *     already emitted must be discarded), 2 if lrs found no starting basis (an empty
 *     polyhedron, or a failure: the caller decides), 3 on allocation failure or bad input.
 *
 * Nothing here is thread-safe (lrslib has globals); the Rust side holds a global mutex.
 * lrslib writes warnings to `lrs_ofp`; co_lrs_init() points it at a null device so nothing
 * reaches the host's stdout.
 *
 * GPL-2.0-or-later (links lrslib). */
#include "lrslib.c"

#define CO_CAT2(a, b) a##b
#define CO_CAT(a, b) CO_CAT2(a, b)
#ifdef GMP
#define CO_SUF(f) CO_CAT(f, _gmp)
#elif defined(B128)
#define CO_SUF(f) CO_CAT(f, _2)
#else
#define CO_SUF(f) CO_CAT(f, _1)
#endif

typedef void (*co_lrs_emit_fn)(void *ctx, int kind, long n, const char *const *values);

static FILE *co_null_stream(void) {
  static FILE *null_fp = NULL;
  if (null_fp == NULL) {
#ifdef _WIN32
    null_fp = fopen("NUL", "w");
#else
    null_fp = fopen("/dev/null", "w");
#endif
    if (null_fp == NULL) null_fp = stderr;
  }
  return null_fp;
}

/* Emit one lrs_mp_vector of length n. Returns 0, or 3 on allocation failure. */
static int co_emit_vec(co_lrs_emit_fn emit, void *ctx, int kind, long n, lrs_mp_vector v) {
  char **s = (char **)calloc((size_t)n, sizeof(char *));
  long j;
  int rc = 0;
  if (s == NULL) return 3;
  for (j = 0; j < n; j++) {
    s[j] = mpgetstr10(NULL, v[j]);
    if (s[j] == NULL) { rc = 3; break; }
  }
  if (rc == 0) emit(ctx, kind, n, (const char *const *)s);
  for (j = 0; j < n; j++) free(s[j]);
  free(s);
  return rc;
}

/* Parse an exact rational "p", "-p" or "p/q" (as co-poly's Rational prints it) into num/den. */
static int co_set_rat(const char *s, lrs_mp num, lrs_mp den) {
  const char *slash = strchr(s, '/');
  if (slash == NULL) {
    atomp(s, num);
    itomp(ONE, den);
    return 0;
  }
  {
    size_t k = (size_t)(slash - s);
    char *buf = (char *)malloc(k + 1);
    if (buf == NULL) return 3;
    memcpy(buf, s, k);
    buf[k] = '\0';
    atomp(buf, num);
    free(buf);
    atomp(slash + 1, den);
  }
  return 0;
}

int CO_SUF(co_lrs_run)(long m, long n, int hull, const char *const *cells, const int *eq,
                       co_lrs_emit_fn emit, void *ctx) {
  lrs_dic *P;
  lrs_dat *Q;
  lrs_mp_matrix Lin = NULL;
  lrs_mp_vector num, den;
  long i, j, col, startcol = 0;
  long prune = FALSE;
  int rc = 0;
  int all_points = 1;

  if (m < 1 || n < 2) return 3;
  if (!lrs_init("co-poly")) return 3;
  lrs_ofp = co_null_stream();
  overflow_detected = 0;
  /* lrslib counts the dictionaries of its cache in a file-static counter that lrs_free_dic
   * never decrements (the lrs binary does one run per process). Without this reset the cache
   * stops growing after a few calls in one process: slower runs, and more backtracking by
   * pivoting. */
  dict_count = 1;
  cache_tries = 0;
  cache_misses = 0;

  Q = lrs_alloc_dat("co-poly");
  if (Q == NULL) return 3;
  Q->m = m;
  Q->n = n;
  Q->hull = hull ? TRUE : FALSE;
  Q->messages = FALSE;
  Q->verbose = FALSE;
  if (hull) {
    for (i = 0; i < m; i++)
      if (eq[i] || strcmp(cells[i * n], "1") != 0) all_points = 0;
    Q->polytope = all_points ? TRUE : FALSE;
  }

  P = lrs_alloc_dic(Q);
  if (P == NULL) {
    lrs_free_dat(Q);
    return 3;
  }
  num = lrs_alloc_mp_vector(n);
  den = lrs_alloc_mp_vector(n);
  for (i = 0; i < m && rc == 0; i++) {
    for (j = 0; j < n && rc == 0; j++) rc = co_set_rat(cells[i * n + j], num[j], den[j]);
    if (rc == 0) lrs_set_row_mp(P, Q, i + 1, num, den, eq[i] ? EQ : GE);
  }
  lrs_clear_mp_vector(num, n);
  lrs_clear_mp_vector(den, n);
  if (rc != 0 || overflow_detected) {
    lrs_free_dic(Q->Qhead, Q);
    lrs_free_dat(Q);
    return rc != 0 ? rc : 1;
  }

  /* From here on this mirrors lrs_run() in lrslib.c, with lrs_printoutput replaced by emit.
   * Dictionaries are freed from Q->Qhead, as lrslib's own cleanup does: lrs_free_dic frees
   * the cache ring from its argument up to Q->Qhead, and the current dictionary need not be
   * the head of the ring. */
  if (lrs_getfirstbasis(&P, Q, &Lin, TRUE) == 0 || overflow_detected) {
    rc = overflow_detected ? 1 : 2;
    /* A failed feasibility pivot can leave the linearity matrix allocated. Upstream clears
     * it on a different failure path; our patch there sets Lin to NULL to avoid a double free. */
    if (Lin != NULL) lrs_clear_mp_matrix(Lin, Q->nredundcol, Q->n);
    lrs_free_dic(Q->Qhead, Q);
    lrs_free_dat(Q);
    return rc;
  }
  if (Q->homogeneous && Q->hull) startcol++; /* col zero not treated as redundant */
  for (col = startcol; col < Q->nredundcol && rc == 0; col++)
    rc = co_emit_vec(emit, ctx, 0, Q->n, Lin[col]);
  if (Q->nredundcol > 0) lrs_clear_mp_matrix(Lin, Q->nredundcol, Q->n);

  do {
    if (rc != 0) break;
    prune = lrs_checkbound(P, Q);
    if (!prune)
      for (col = 0; col <= P->d && rc == 0; col++)
        if (lrs_getsolution(P, Q, Q->output, col))
          rc = co_emit_vec(emit, ctx, 1, Q->n, Q->output);
    save_basis(P, Q);
    if (overflow_detected) break;
  } while (lrs_getnextbasis(&P, Q, prune));

  /* overflow (possibly inside lrs_getnextbasis, which the co-poly patch in lrslib.c makes
   * stop): the caller discards the rows emitted so far and restarts in wider arithmetic */
  if (overflow_detected) rc = 1;
  Q->m = P->m;
  lrs_free_dic(Q->Qhead, Q);
  lrs_free_dat(Q);
  return rc;
}
