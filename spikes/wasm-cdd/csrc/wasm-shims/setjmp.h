/* Empty stand-in for wasi-libc's <setjmp.h> (which #errors without wasm exception
 * handling). lrslib includes <setjmp.h> in lrs.c/lrslib.c/lrsdriver.c but never calls
 * setjmp/longjmp in the objects the spike builds (only lrsarith's colllib/hybridlib do). */
#ifndef SPIKE_SETJMP_SHIM_H
#define SPIKE_SETJMP_SHIM_H
#endif
