# co-poly: IV-ternary H→V benchmark (card E3)

The acceptance criterion is that co-poly's H→V time on the IV-ternary H-representation is ≤ rcdd's `scdd`.

**Input.** Both dual H-representations of "IV ternary Z and X" (`bench/r-baseline/bench2.R`): 216 inequalities in
R^19, with 165 vertices, 108 rays and 3 lines per side. The files are `tests/data/ivtern_{min,max}.ine`, from the F4
dump.

**Timed call.**

* co-poly: the public `h_to_v`, which takes rational strings in, runs cddlib's lexmin double description and returns a
  `VRep`. Every run's output is asserted equal to rcdd's.
* rcdd: `scdd(h)` on the same matrix.
* For both, reading the file is not timed. There is one warm-up run, then the median of 7.

**Reproduce:** `bash crates/co-poly/tools/bench_ivtern.sh 3 7`. It runs 3 interleaved rounds of three configurations:

* co-poly's default build, which links the system `libgmp.so`;
* co-poly with `GMP_PREFIX` pointing at the system `libgmp.a`, the static link that spec/decisions/wasm.md
  recommends for the app and wheels;
* rcdd 1.6.1.

**Run on 2026-12-05.** AMD Ryzen 7 4800H, Ubuntu 22.04, rustc 1.90.0, gcc 11.4.0, system GMP 6.2.1, R 4.5.3, rcdd
1.6.1. Other kanban workers were running on the machine; the two outlier rounds are marked with *.

| configuration | min side, per-round medians (s) | max side, per-round medians (s) | median of rounds: min / max (s) |
|---|---|---|---|
| co-poly, system `libgmp.so` (default) | 0.912, 0.944, 1.137* | 0.491, 0.507, 0.501 | **0.944 / 0.501** |
| co-poly, static `libgmp.a` (`GMP_PREFIX`) | 0.885, 0.872, 0.885 | 0.484, 0.472, 0.475 | **0.885 / 0.475** |
| rcdd 1.6.1 `scdd` | 0.955, 0.949, 0.927 | 0.516, 0.710*, 0.503 | **0.949 / 0.516** |

**Reading.**

* Both sides run the same cddlib algorithm on the same GMP, so the default build essentially ties with rcdd; it comes
  out at or below rcdd's time (−0.5 % min, −3 % max).
* The build flag `-fno-plt` contributes about 2.5 %. It makes GMP calls go through the GOT instead of the PLT.
* Linking GMP statically, which is the redistributable configuration, is clearly faster: −7 % on the min side and
  −8 % on the max side.
* An earlier, quieter session gave 7-run medians of:
  * default build without `-fno-plt`: 0.946–0.956 / 0.511–0.518 s;
  * with `-fno-plt`: 0.929 / 0.506 s;
  * static: 0.883 / 0.475 s;
  * rcdd: 0.948–0.962 / 0.519–0.526 s.

  The F4 spike measured 0.935 / 0.512 s with cddlib and 0.987 / 0.508 s with rcdd.

**Re-run on 2026-12-05 13:17** (same machine and command, load average about 2, before the commit):

| configuration | min side, per-round medians (s) | max side, per-round medians (s) | median of rounds: min / max (s) |
|---|---|---|---|
| co-poly, system `libgmp.so` (default) | 0.944, 0.952, 0.909 | 0.503, 0.513, 0.485 | **0.944 / 0.503** |
| co-poly, static `libgmp.a` (`GMP_PREFIX`) | 0.898, 0.891, 0.896 | 0.495, 0.482, 0.485 | **0.896 / 0.485** |
| rcdd 1.6.1 `scdd` | 0.956, 0.930, 0.940 | 0.511, 0.504, 0.509 | **0.940 / 0.509** |

In this run the default build is +0.4 % on the min side and −1 % on the max side. That is within the round-to-round
spread of either tool (±3 %), so the default build ties with rcdd. The static-GMP build is below rcdd in every round
on both sides (−5 % / −5 %). The criterion "H→V time ≤ rcdd `scdd`" is therefore met by the static build, and by the
default build only up to noise.

**Other timings seen in the tests** (release build, this machine):

* Each exact primal LP for `iv_med_explicit` (|q| = 256, 273 rows) takes 2.65 s in co-poly and 2.6 s in rcdd's
  `lpcdd`.
* V→H of `two_ivs` (276 generators in R^17) takes about 3 minutes per side in co-poly and is similarly slow in rcdd.
