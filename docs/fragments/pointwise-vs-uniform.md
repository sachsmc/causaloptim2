With a covariate *S*, a bound is computed in each stratum *S* = *s*. The set of stratum bounds is **pointwise sharp** if each
bound, taken alone, can be reached by some model that fits the data in that stratum. It is **uniformly sharp** if **one** model
reaches all stratum bounds at once.

Uniform sharpness is stronger: it implies pointwise sharpness, not the other way round. It matters because of the following result.
For a finite covariate whose bounds are pointwise valid, the **covariate-averaged bound is sharp if and only if the stratum
bounds are uniformly sharp**. Averaged bounds are always valid when the stratum bounds are, but they may be wider than the bound you
would get by putting the covariate in the graph.

The sharpness audit compares the averaged bound with the covariate-optimal bound and reports the gap, if any.

Sources: [@jonzon2025covariates, Definitions 3 to 5 and Propositions 1 and 2]. Lean: `Covariates.proposition1`,
`Covariates.proposition2`, `Covariates.pointwiseSharp_not_uniformlySharp`.
