"""Exercise exported models with HiGHS, including their embedded objective sense."""
import sys
import json

try:
    import highspy
except ImportError:
    sys.exit(77)

if len(sys.argv) == 2 and sys.argv[1] == "--probe":
    sys.exit(0)

path, expected, sense = sys.argv[1:]
h = highspy.Highs()
h.setOptionValue("output_flag", False)
assert h.readModel(path) == highspy.HighsStatus.kOk, path
expected_sense = highspy.ObjSense.kMinimize if sense == "lower" else highspy.ObjSense.kMaximize
assert h.getObjectiveSense()[1] == expected_sense, (path, h.getObjectiveSense())
assert h.run() == highspy.HighsStatus.kOk, path
if expected == "infeasible":
    assert h.getModelStatus() == highspy.HighsModelStatus.kInfeasible, (path, h.modelStatusToString(h.getModelStatus()))
    print(json.dumps({"status": "infeasible"}))
    sys.exit(0)
assert h.getModelStatus() == highspy.HighsModelStatus.kOptimal, (path, h.modelStatusToString(h.getModelStatus()))
actual = h.getObjectiveValue()
assert abs(actual - float(expected)) < 1e-7, (path, actual, expected)
print(json.dumps({"objective": actual, "variables": dict(zip(h.getLp().col_names_, h.getSolution().col_value))}))
