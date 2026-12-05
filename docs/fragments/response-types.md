Every observed variable is produced from its parents and from some unmeasured causes. Whatever those causes are, they matter
only through **which function of its parents the variable ends up using**. A variable with *c* levels and parents with *m*
joint configurations can use *c*^*m* such functions. Each one is a **response type**.

Example: a binary treatment *X* whose only parent is a binary instrument *Z* has 4 response types: never-taker (*X* = 0 for
both values of *Z*), complier (*X* = *Z*), defier (*X* = 1 − *Z*) and always-taker (*X* = 1).

The table lists every combination of response types of the variables on the right side of the graph. The unknown probability
of each row is called **q**. Nothing about the unmeasured causes has to be known or assumed, because they enter only
through **q**.

Sources: [@sachs2023jcgs, Proposition 1], proof in [@sachs2023supp, S1]. Lean: `SCM.proposition1`, `RespFun.card`.
