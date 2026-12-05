/* gmp.h stand-in so unmodified cddlib/lrslib sources compile against mini-gmp + mini-mpq
 * (both shipped in the GMP 6.3.0 tarball under mini-gmp/). */
#ifndef CO_POLY_MINI_GMP_H
#define CO_POLY_MINI_GMP_H
#include <stdio.h> /* mini-mpq declares mpq_out_str only when FILE is visible */
#include "mini-gmp.h"
#include "mini-mpq.h"
#endif
