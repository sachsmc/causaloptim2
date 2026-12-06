// Driver for the generated JavaScript code (crates/co-bounds/tests/export.rs).
// Usage: node driver.js DIR CASE...
// For each CASE: require DIR/CASE.js, read DIR/CASE.csv (one column per observable), call the
// wrapper CASE(rows) on an array of row objects and write DIR/CASE.js.out (lower,upper,valid
// per row). The column form CASE({col: [...]}) and the scalar CASE_lower(p) are checked against it.
"use strict";
const fs = require("fs");
const path = require("path");
const assert = require("assert");

const [dir, ...cases] = process.argv.slice(2);
for (const c of cases) {
  const mod = require(path.resolve(dir, c + ".js"));
  const lines = fs.readFileSync(path.join(dir, c + ".csv"), "utf8").trim().split("\n");
  const header = lines[0].split(",");
  const rows = lines.slice(1).map((l) => {
    const v = l.split(",").map(Number);
    const o = {};
    header.forEach((h, i) => (o[h] = v[i]));
    return o;
  });
  const res = mod[c](rows);
  const cols = {};
  header.forEach((h) => (cols[h] = rows.map((r) => r[h])));
  const byCol = mod[c](cols);
  assert.deepStrictEqual(byCol.lower, res.map((r) => r.lower));
  assert.deepStrictEqual(byCol.upper, res.map((r) => r.upper));
  assert.strictEqual(mod[c + "_lower"](rows[0]), res[0].lower);
  assert.throws(() => mod[c + "_lower"]({}), TypeError);
  const out = res.map((r) => `${r.lower},${r.upper},${r.valid ? 1 : 0}`).join("\n") + "\n";
  fs.writeFileSync(path.join(dir, c + ".js.out"), out);
}
