/* Minimal mkstemp for wasi-libc (which lacks it); lrslib uses it for stdin copies and
 * overflow-restart files. Replaces the trailing XXXXXX with a counter and opens with
 * O_CREAT|O_EXCL. Requires a preopened directory containing the template's path. */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>

int mkstemp(char *tmpl) {
  static unsigned counter = 0;
  size_t n = strlen(tmpl);
  if (n < 6 || strcmp(tmpl + n - 6, "XXXXXX") != 0) { errno = EINVAL; return -1; }
  for (int tries = 0; tries < 1000; tries++) {
    snprintf(tmpl + n - 6, 7, "%06u", (counter++) % 1000000u);
    int fd = open(tmpl, O_RDWR | O_CREAT | O_EXCL, 0600);
    if (fd >= 0 || errno != EEXIST) return fd;
  }
  return -1;
}
