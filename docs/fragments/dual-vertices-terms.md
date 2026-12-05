The data **p** appear in the LP only on the right-hand side of **P q = p**. In the dual problem they therefore appear only in
the objective, and **linearly**, while the set of feasible dual solutions does not depend on **p** at all.

The best value of a linear objective over such a set is reached at one of its **vertices**. So the lower bound is the
**largest** of a finite list of expressions in **p**, one per vertex, and the upper bound is the **smallest** of such a list.
The vertices are enumerated once, with exact rational arithmetic, and then reused for any data.

The term map shows, for each vertex, the expression it gives. For given data, the term that attains the maximum (or minimum) is the
*active* term. Each term is a valid bound on its own, whatever the data (weak duality), and the engine can show the dual vector
that proves it.

Sources: [@sachs2023jcgs, Section 5]. Lean: `Bound.dual_certificate_le_lowerBound`, `Bound.upperBound_le_dual_certificate`.
