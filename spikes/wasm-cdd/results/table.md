| option | build | min-case s | max-case s | wasm size (gzip) | vertices / rays / lines | = rcdd exactly |
|---|---|---:|---:|---:|---|---|
| rcdd 1.6 (R, cddlib + GMP) | native x86_64 | 0.987 | 0.508 | | 165 / 108 / 3 | reference |
| cddlib + full GMP (native: system; wasm: 6.3.0 generic C) | native x86_64 | 0.935 | 0.512 |  | 165 / 108 / 3 | yes |
| cddlib + full GMP (native: system; wasm: 6.3.0 generic C) | wasm32-wasip1, Node 24 WASI | 1.170 | 0.638 | 440 KiB (161 KiB) | 165 / 108 / 3 | yes |
| cddlib + full GMP (native: system; wasm: 6.3.0 generic C) | wasm32-unknown-unknown + wasm-bindgen, Node 24 | 1.165 | 0.633 | 340 KiB (133 KiB) | 165 / 108 / 3 | yes |
| cddlib + mini-gmp 6.3.0 | native x86_64 | 7.706 | 3.978 |  | 165 / 108 / 3 | yes |
| cddlib + mini-gmp 6.3.0 | wasm32-wasip1, Node 24 WASI | 9.448 | 5.047 | 277 KiB (102 KiB) | 165 / 108 / 3 | yes |
| cddlib + mini-gmp 6.3.0 | wasm32-unknown-unknown + wasm-bindgen, Node 24 | 14.517 | 7.522 | 183 KiB (72 KiB) | 165 / 108 / 3 | yes |
| lrslib 7.3a hybrid (64/128-bit, GMP fallback) | native x86_64 | 15.938 | 16.611 |  | 165 / 108 / 3 | yes (after dropping 2352 duplicate rays) |
| lrslib 7.3a hybrid (64/128-bit, GMP fallback) | wasm32-wasip1, Node 24 WASI | 19.039 | 24.341 | 651 KiB (243 KiB) | 165 / 108 / 3 | yes (after dropping 2352 duplicate rays) |
| lrslib 7.3a hybrid (64/128-bit, mini-gmp fallback) | native x86_64 | 15.188 | 15.781 |  | 165 / 108 / 3 | yes (after dropping 2352 duplicate rays) |
| lrslib 7.3a hybrid (64/128-bit, mini-gmp fallback) | wasm32-wasip1, Node 24 WASI | 22.343 | 20.321 | 509 KiB (189 KiB) | 165 / 108 / 3 | yes (after dropping 2352 duplicate rays) |
