Each probability that you can observe is a **sum of entries of q**. The matrix **P** records which ones: the entry in row *b*
and column *γ* is 1 when response type *γ*, applied to the left-side values of row *b*, produces the right-side values of row *b*,
and 0 otherwise. In matrix form, **p = P q**, where **p** holds the observed conditional probabilities of the right-side
variables given the left-side variables.

The heat map shows these 0/1 entries. Each column has exactly one 1 for every combination of left-side values, because a response
type fixes what would be observed there; the number of 1s in a row is the number of response types that produce that
observation.

When the graph satisfies Conditions 1 to 4, these equations are the only restrictions that the graph puts on **q**. In
particular, the observable distributions are exactly the set {**P q**}: data outside it contradict the model, and the
inequalities that describe the set are the model's testable implications.

Sources: [@sachs2023jcgs, Proposition 2 and Algorithm 1]. Lean: `LR.condObs_eq_mulVec`, `LR.condObs_realizable`.
