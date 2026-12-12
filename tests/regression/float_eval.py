import warnings
import causaloptim2 as co
warnings.simplefilter("ignore")
for spec in ["X -> Y; X <-> Y", "Z -> X -> Y; X <-> Y"]:
    m = co.model(spec, query="ATE(X -> Y)")
    b = co.solve(m)
    d = co.sample_distribution(m, 50, seed=1)
    ev = co.evaluate(b, probs=d)
    flagged = sum(1 for v in ev.probability_violations if len(v))
    print(spec, "python: draws with probability_violations", flagged, "/ 50; valid", int(sum(ev.valid)))
