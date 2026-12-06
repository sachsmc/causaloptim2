# Bounds on `p{Y(X = 1) = 1} - p{Y(X = 0) = 1}`

## Lower bound

`p[S=0] * (max {-p[X=0,Y=0|S=0,Z=0] + p[X=0,Y=0|S=0,Z=1] - 2*p[X=0,Y=1|S=0,Z=0] - 2*p[X=1,Y=0|S=0,Z=0] + p[X=1,Y=0|S=0,Z=1], -p[X=0,Y=0|S=0,Z=0] + p[X=0,Y=0|S=0,Z=1] - p[X=0,Y=1|S=0,Z=0] - p[X=1,Y=0|S=0,Z=0], -p[X=0,Y=0|S=0,Z=0] + p[X=0,Y=0|S=0,Z=1] - p[X=0,Y=1|S=0,Z=1] - p[X=1,Y=0|S=0,Z=0] - p[X=1,Y=0|S=0,Z=1], p[X=0,Y=0|S=0,Z=0] - p[X=0,Y=0|S=0,Z=1] - p[X=0,Y=1|S=0,Z=0] - p[X=1,Y=0|S=0,Z=0] - p[X=1,Y=0|S=0,Z=1], p[X=0,Y=0|S=0,Z=0] - p[X=0,Y=0|S=0,Z=1] - 2*p[X=0,Y=1|S=0,Z=1] + p[X=1,Y=0|S=0,Z=0] - 2*p[X=1,Y=0|S=0,Z=1], p[X=0,Y=0|S=0,Z=0] - p[X=0,Y=0|S=0,Z=1] - p[X=0,Y=1|S=0,Z=1] - p[X=1,Y=0|S=0,Z=1], -p[X=0,Y=1|S=0,Z=0] - p[X=1,Y=0|S=0,Z=0], -p[X=0,Y=1|S=0,Z=1] - p[X=1,Y=0|S=0,Z=1]}) + p[S=1] * (max {-p[X=0,Y=0|S=1,Z=0] + p[X=0,Y=0|S=1,Z=1] - 2*p[X=0,Y=1|S=1,Z=0] - 2*p[X=1,Y=0|S=1,Z=0] + p[X=1,Y=0|S=1,Z=1], -p[X=0,Y=0|S=1,Z=0] + p[X=0,Y=0|S=1,Z=1] - p[X=0,Y=1|S=1,Z=0] - p[X=1,Y=0|S=1,Z=0], -p[X=0,Y=0|S=1,Z=0] + p[X=0,Y=0|S=1,Z=1] - p[X=0,Y=1|S=1,Z=1] - p[X=1,Y=0|S=1,Z=0] - p[X=1,Y=0|S=1,Z=1], p[X=0,Y=0|S=1,Z=0] - p[X=0,Y=0|S=1,Z=1] - p[X=0,Y=1|S=1,Z=0] - p[X=1,Y=0|S=1,Z=0] - p[X=1,Y=0|S=1,Z=1], p[X=0,Y=0|S=1,Z=0] - p[X=0,Y=0|S=1,Z=1] - 2*p[X=0,Y=1|S=1,Z=1] + p[X=1,Y=0|S=1,Z=0] - 2*p[X=1,Y=0|S=1,Z=1], p[X=0,Y=0|S=1,Z=0] - p[X=0,Y=0|S=1,Z=1] - p[X=0,Y=1|S=1,Z=1] - p[X=1,Y=0|S=1,Z=1], -p[X=0,Y=1|S=1,Z=0] - p[X=1,Y=0|S=1,Z=0], -p[X=0,Y=1|S=1,Z=1] - p[X=1,Y=0|S=1,Z=1]})`

## Upper bound

`p[S=0] * (min {2 - p[X=0,Y=0|S=0,Z=0] - 2*p[X=0,Y=1|S=0,Z=1] - p[X=1,Y=0|S=0,Z=0] - p[X=1,Y=0|S=0,Z=1], 1 + p[X=0,Y=0|S=0,Z=0] - p[X=0,Y=1|S=0,Z=1] + p[X=1,Y=0|S=0,Z=0] - 2*p[X=1,Y=0|S=0,Z=1], 2 - p[X=0,Y=0|S=0,Z=1] - 2*p[X=0,Y=1|S=0,Z=0] - p[X=1,Y=0|S=0,Z=0] - p[X=1,Y=0|S=0,Z=1], 1 + p[X=0,Y=0|S=0,Z=1] - p[X=0,Y=1|S=0,Z=0] - 2*p[X=1,Y=0|S=0,Z=0] + p[X=1,Y=0|S=0,Z=1], 1 - p[X=0,Y=1|S=0,Z=0] - p[X=1,Y=0|S=0,Z=0], 1 - p[X=0,Y=1|S=0,Z=0] - p[X=1,Y=0|S=0,Z=1], 1 - p[X=0,Y=1|S=0,Z=1] - p[X=1,Y=0|S=0,Z=0], 1 - p[X=0,Y=1|S=0,Z=1] - p[X=1,Y=0|S=0,Z=1]}) + p[S=1] * (min {2 - p[X=0,Y=0|S=1,Z=0] - 2*p[X=0,Y=1|S=1,Z=1] - p[X=1,Y=0|S=1,Z=0] - p[X=1,Y=0|S=1,Z=1], 1 + p[X=0,Y=0|S=1,Z=0] - p[X=0,Y=1|S=1,Z=1] + p[X=1,Y=0|S=1,Z=0] - 2*p[X=1,Y=0|S=1,Z=1], 2 - p[X=0,Y=0|S=1,Z=1] - 2*p[X=0,Y=1|S=1,Z=0] - p[X=1,Y=0|S=1,Z=0] - p[X=1,Y=0|S=1,Z=1], 1 + p[X=0,Y=0|S=1,Z=1] - p[X=0,Y=1|S=1,Z=0] - 2*p[X=1,Y=0|S=1,Z=0] + p[X=1,Y=0|S=1,Z=1], 1 - p[X=0,Y=1|S=1,Z=0] - p[X=1,Y=0|S=1,Z=0], 1 - p[X=0,Y=1|S=1,Z=0] - p[X=1,Y=0|S=1,Z=1], 1 - p[X=0,Y=1|S=1,Z=1] - p[X=1,Y=0|S=1,Z=0], 1 - p[X=0,Y=1|S=1,Z=1] - p[X=1,Y=0|S=1,Z=1]})`

## Testable implications

- `p[X=0,Y=0|S=0,Z=1] + p[X=0,Y=1|S=0,Z=1] - p[X=1,Y=0|S=0,Z=0] + p[X=1,Y=0|S=0,Z=1] >= 0`
- `p[X=0,Y=0|S=0,Z=0] + p[X=0,Y=1|S=0,Z=0] + p[X=1,Y=0|S=0,Z=0] - p[X=1,Y=0|S=0,Z=1] >= 0`
- `1 - p[X=0,Y=0|S=0,Z=0] - p[X=0,Y=1|S=0,Z=1] >= 0`
- `1 - p[X=0,Y=0|S=0,Z=1] - p[X=0,Y=1|S=0,Z=0] >= 0`
- `p[X=0,Y=0|S=1,Z=1] + p[X=0,Y=1|S=1,Z=1] - p[X=1,Y=0|S=1,Z=0] + p[X=1,Y=0|S=1,Z=1] >= 0`
- `p[X=0,Y=0|S=1,Z=0] + p[X=0,Y=1|S=1,Z=0] + p[X=1,Y=0|S=1,Z=0] - p[X=1,Y=0|S=1,Z=1] >= 0`
- `1 - p[X=0,Y=0|S=1,Z=0] - p[X=0,Y=1|S=1,Z=1] >= 0`
- `1 - p[X=0,Y=0|S=1,Z=1] - p[X=0,Y=1|S=1,Z=0] >= 0`

## Observables

| display | identifier (code) | meaning |
|---|---|---|
| `p[S=0]` | `p_S_0` | P(S = 0) |
| `p[X=0,Y=0\|S=0,Z=0]` | `p_X_0_Y_0__S_0_Z_0` | P(X = 0, Y = 0 \| S = 0, Z = 0) |
| `p[X=1,Y=0\|S=0,Z=0]` | `p_X_1_Y_0__S_0_Z_0` | P(X = 1, Y = 0 \| S = 0, Z = 0) |
| `p[X=0,Y=1\|S=0,Z=0]` | `p_X_0_Y_1__S_0_Z_0` | P(X = 0, Y = 1 \| S = 0, Z = 0) |
| `p[X=1,Y=1\|S=0,Z=0]` | `p_X_1_Y_1__S_0_Z_0` | P(X = 1, Y = 1 \| S = 0, Z = 0) |
| `p[X=0,Y=0\|S=0,Z=1]` | `p_X_0_Y_0__S_0_Z_1` | P(X = 0, Y = 0 \| S = 0, Z = 1) |
| `p[X=1,Y=0\|S=0,Z=1]` | `p_X_1_Y_0__S_0_Z_1` | P(X = 1, Y = 0 \| S = 0, Z = 1) |
| `p[X=0,Y=1\|S=0,Z=1]` | `p_X_0_Y_1__S_0_Z_1` | P(X = 0, Y = 1 \| S = 0, Z = 1) |
| `p[X=1,Y=1\|S=0,Z=1]` | `p_X_1_Y_1__S_0_Z_1` | P(X = 1, Y = 1 \| S = 0, Z = 1) |
| `p[S=1]` | `p_S_1` | P(S = 1) |
| `p[X=0,Y=0\|S=1,Z=0]` | `p_X_0_Y_0__S_1_Z_0` | P(X = 0, Y = 0 \| S = 1, Z = 0) |
| `p[X=1,Y=0\|S=1,Z=0]` | `p_X_1_Y_0__S_1_Z_0` | P(X = 1, Y = 0 \| S = 1, Z = 0) |
| `p[X=0,Y=1\|S=1,Z=0]` | `p_X_0_Y_1__S_1_Z_0` | P(X = 0, Y = 1 \| S = 1, Z = 0) |
| `p[X=1,Y=1\|S=1,Z=0]` | `p_X_1_Y_1__S_1_Z_0` | P(X = 1, Y = 1 \| S = 1, Z = 0) |
| `p[X=0,Y=0\|S=1,Z=1]` | `p_X_0_Y_0__S_1_Z_1` | P(X = 0, Y = 0 \| S = 1, Z = 1) |
| `p[X=1,Y=0\|S=1,Z=1]` | `p_X_1_Y_0__S_1_Z_1` | P(X = 1, Y = 0 \| S = 1, Z = 1) |
| `p[X=0,Y=1\|S=1,Z=1]` | `p_X_0_Y_1__S_1_Z_1` | P(X = 0, Y = 1 \| S = 1, Z = 1) |
| `p[X=1,Y=1\|S=1,Z=1]` | `p_X_1_Y_1__S_1_Z_1` | P(X = 1, Y = 1 \| S = 1, Z = 1) |

## Provenance

- Sharpness: valid, sharpness not guaranteed
  - `covariate_average_valid`: Covariate-averaged bound over S: valid if the S-conditional bounds are pointwise valid, i.e. if the base model (sharp without S) holds conditional on every level of S (Jonzon et al. 2025, Proposition 1).
  - `covariate_average_sharp_iff_uniform`: Sharp if and only if the S-conditional bounds are uniformly sharp (Jonzon et al. 2025, Proposition 2; finite S, pointwise validity, S observed). Pointwise sharpness is not enough; the covariate sharpness audit compares this bound with the covariate-optimal one.
- Provenance: model hash sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8
- Solved by: causaloptim2 0.1.0 (backend cddlib)
