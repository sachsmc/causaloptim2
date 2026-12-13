A bound is **valid** if the true value of the query is never outside it, for every model your assumptions allow.

A valid bound is **sharp** (also called *tight*) if it cannot be improved: for every observed distribution that your assumptions
allow, some model that fits it reaches the bound.

Sharpness is relative to the assumptions. The bound is the narrowest possible given *all and only* the assumptions in your graph
and constraints. It says nothing about assumptions you did not state, and it is about the true probabilities, not about sampling
error.

The app shows one of two labels: **sharp** (Proposition 4 applies to the model as drawn) or **valid; sharpness not
guaranteed (Corollary 2)** (the engine solved a relaxation of the model; see the explanation of the relaxation).

Sources: [@jonzon2025covariates, Definitions 1 and 2], [@sachs2023jcgs, Proposition 4]. Lean: `Bound.proposition4_valid`,
`Bound.proposition4_tight`.
