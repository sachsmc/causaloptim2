The method assumes the worst case of confounding among the variables on each side of the graph. If your graph shows *less*
confounding, for example two outcome-side variables that you know have no common cause, the engine does not use that extra
information. It solves the worst-case problem instead.

The result is still **valid**: the models allowed by your graph are among the ones the worst-case problem allows, so the true
value cannot be outside the bounds. It may not be **sharp**: the worst-case problem allows models that your graph excludes, so
the ends of the interval may not be reachable by any model you accept.

The "model used" panel lists what was relaxed, and the bound is labelled **valid; sharpness not guaranteed (Corollary 2)**.
This applies to missing confounding on the right side (Condition 4). Violations of the other conditions are not covered by
this guarantee.

Sources: [@sachs2023jcgs, Corollary 2], proof in [@sachs2023supp, S1]. Lean: `Bound.proposition4_valid`.
