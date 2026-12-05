The lower bound is the smallest value of **α**ᵀ**q** over all probability vectors **q** (**q** ≥ 0, sum 1) that reproduce the
observed data (**P q = p**) and satisfy any extra constraints you added (**B q ≥ d**). The upper bound is the largest value.

Why this is the right interval:

* **Valid.** The true **q** is one of the vectors that satisfy the constraints, so the true value of the query lies between the
  smallest and the largest.
* **Sharp.** Every vector that satisfies the constraints is produced by some model that obeys your graph, so both ends of
  the interval are attained by a model that fits the data.

Both statements need Conditions 1 to 4 and a query that satisfies `OnlyR` (the app checks them). If the data violate **P q = p** for every **q**, no model of this
graph can have produced them.

Sources: [@sachs2023jcgs, Section 5 and Proposition 4]. Lean: `Bound.proposition4_valid`, `Bound.proposition4_tight`.
