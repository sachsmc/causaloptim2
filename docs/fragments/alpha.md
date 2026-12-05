The causal query becomes a sum of entries of **q**, written **α**ᵀ**q**. The vector **α** has a 1 for every response type under
which the query event is true, and a 0 otherwise.

To decide whether a counterfactual event such as "*Y* if *X* were set to 1 equals 1" is true for a response type, the engine
evaluates the response functions with *X* forced to 1 on the paths named by the query. A difference of two events, such as a risk
difference, gives **α** with entries +1, −1 and 0. The query text is always shown in its expanded form, so you can see which
variables were forced.

This works only when the event is determined by the response functions of the right side (`OnlyR`). If it is not, the
engine says which part of the query is the problem instead of returning a bound.

Sources: [@sachs2023jcgs, Proposition 3, Corollary 1 and Algorithm 2]. Lean: `Query.AtomicQuery.proposition3`,
`Query.AtomicQuery.OnlyR`, `Query.corollary1`.
