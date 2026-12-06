# Bounds on `p{Y(X = 1) = 1} - p{Y(X = 0) = 1}`

## Lower bound

$$
\max \left\{ \begin{array}{l}
  -P(X = 0, Y = 0 \mid Z = 0) + P(X = 0, Y = 0 \mid Z = 1) - 2\,P(X = 0, Y = 1 \mid Z = 0) - 2\,P(X = 1, Y = 0 \mid Z = 0) + P(X = 1, Y = 0 \mid Z = 1), \\
  -P(X = 0, Y = 0 \mid Z = 0) + P(X = 0, Y = 0 \mid Z = 1) - P(X = 0, Y = 1 \mid Z = 0) - P(X = 1, Y = 0 \mid Z = 0), \\
  -P(X = 0, Y = 0 \mid Z = 0) + P(X = 0, Y = 0 \mid Z = 1) - P(X = 0, Y = 1 \mid Z = 1) - P(X = 1, Y = 0 \mid Z = 0) - P(X = 1, Y = 0 \mid Z = 1), \\
  P(X = 0, Y = 0 \mid Z = 0) - P(X = 0, Y = 0 \mid Z = 1) - P(X = 0, Y = 1 \mid Z = 0) - P(X = 1, Y = 0 \mid Z = 0) - P(X = 1, Y = 0 \mid Z = 1), \\
  P(X = 0, Y = 0 \mid Z = 0) - P(X = 0, Y = 0 \mid Z = 1) - 2\,P(X = 0, Y = 1 \mid Z = 1) + P(X = 1, Y = 0 \mid Z = 0) - 2\,P(X = 1, Y = 0 \mid Z = 1), \\
  P(X = 0, Y = 0 \mid Z = 0) - P(X = 0, Y = 0 \mid Z = 1) - P(X = 0, Y = 1 \mid Z = 1) - P(X = 1, Y = 0 \mid Z = 1), \\
  -P(X = 0, Y = 1 \mid Z = 0) - P(X = 1, Y = 0 \mid Z = 0), \\
  -P(X = 0, Y = 1 \mid Z = 1) - P(X = 1, Y = 0 \mid Z = 1)
\end{array} \right\}
$$

## Upper bound

$$
\min \left\{ \begin{array}{l}
  2 - P(X = 0, Y = 0 \mid Z = 0) - 2\,P(X = 0, Y = 1 \mid Z = 1) - P(X = 1, Y = 0 \mid Z = 0) - P(X = 1, Y = 0 \mid Z = 1), \\
  1 + P(X = 0, Y = 0 \mid Z = 0) - P(X = 0, Y = 1 \mid Z = 1) + P(X = 1, Y = 0 \mid Z = 0) - 2\,P(X = 1, Y = 0 \mid Z = 1), \\
  2 - P(X = 0, Y = 0 \mid Z = 1) - 2\,P(X = 0, Y = 1 \mid Z = 0) - P(X = 1, Y = 0 \mid Z = 0) - P(X = 1, Y = 0 \mid Z = 1), \\
  1 + P(X = 0, Y = 0 \mid Z = 1) - P(X = 0, Y = 1 \mid Z = 0) - 2\,P(X = 1, Y = 0 \mid Z = 0) + P(X = 1, Y = 0 \mid Z = 1), \\
  1 - P(X = 0, Y = 1 \mid Z = 0) - P(X = 1, Y = 0 \mid Z = 0), \\
  1 - P(X = 0, Y = 1 \mid Z = 0) - P(X = 1, Y = 0 \mid Z = 1), \\
  1 - P(X = 0, Y = 1 \mid Z = 1) - P(X = 1, Y = 0 \mid Z = 0), \\
  1 - P(X = 0, Y = 1 \mid Z = 1) - P(X = 1, Y = 0 \mid Z = 1)
\end{array} \right\}
$$

## Testable implications

- `p[X=0,Y=0|Z=1] + p[X=0,Y=1|Z=1] - p[X=1,Y=0|Z=0] + p[X=1,Y=0|Z=1] >= 0`
- `p[X=0,Y=0|Z=0] + p[X=0,Y=1|Z=0] + p[X=1,Y=0|Z=0] - p[X=1,Y=0|Z=1] >= 0`
- `1 - p[X=0,Y=0|Z=0] - p[X=0,Y=1|Z=1] >= 0`
- `1 - p[X=0,Y=0|Z=1] - p[X=0,Y=1|Z=0] >= 0`

## Observables

| display | identifier (code) | meaning |
|---|---|---|
| `p[X=0,Y=0\|Z=0]` | `p_X_0_Y_0__Z_0` | P(X = 0, Y = 0 \| Z = 0) |
| `p[X=1,Y=0\|Z=0]` | `p_X_1_Y_0__Z_0` | P(X = 1, Y = 0 \| Z = 0) |
| `p[X=0,Y=1\|Z=0]` | `p_X_0_Y_1__Z_0` | P(X = 0, Y = 1 \| Z = 0) |
| `p[X=1,Y=1\|Z=0]` | `p_X_1_Y_1__Z_0` | P(X = 1, Y = 1 \| Z = 0) |
| `p[X=0,Y=0\|Z=1]` | `p_X_0_Y_0__Z_1` | P(X = 0, Y = 0 \| Z = 1) |
| `p[X=1,Y=0\|Z=1]` | `p_X_1_Y_0__Z_1` | P(X = 1, Y = 0 \| Z = 1) |
| `p[X=0,Y=1\|Z=1]` | `p_X_0_Y_1__Z_1` | P(X = 0, Y = 1 \| Z = 1) |
| `p[X=1,Y=1\|Z=1]` | `p_X_1_Y_1__Z_1` | P(X = 1, Y = 1 \| Z = 1) |

## Provenance

- Sharpness: sharp
  - `conditions_hold`: Left side {Z}, right side {X, Y}. Conditions 1-4 hold for the drawn model: no edge from the right side to the left side, no latent set spans both sides, and the per-side merge of the latent sets adds no confounding.
  - `only_r_holds`: Every probability in the query depends only on the right-side response functions (Conditions 5-6 hold syntactically; checked exactly by enumeration).
- Provenance: model hash sha256:594cab0cda49b19c319ef1588ca32b7c52047d5f9c2ddc65b68177b4a244f193
- Solved by: causaloptim2 0.1.0 (backend cddlib)
