// Checks beyond JSON Schema that spec/README.md §5 makes normative for `.cobound`
// (port of the structural part of spec/tools/validate.py:check_cobound). Parsing the query
// and constraint strings belongs to the engine (`check` / `parse`), not to this module.

import type { Cobound } from './types';

export interface ModelIssue {
  /** JSON pointer into the project file. */
  path: string;
  message: string;
}

function gcd(a: bigint, b: bigint): bigint {
  a = a < 0n ? -a : a;
  b = b < 0n ? -b : b;
  while (b) [a, b] = [b, a % b];
  return a;
}

/** Parses the schema's canonical rational ("p/q", q >= 2, reduced, or an integer). */
export function parseRational(s: string): { num: bigint; den: bigint } | null {
  const m = /^(0|-?[1-9][0-9]*)(?:\/([2-9]|[1-9][0-9]+))?$/.exec(s);
  if (!m) return null;
  const num = BigInt(m[1] as string);
  const den = BigInt(m[2] ?? '1');
  if (m[2] !== undefined && gcd(num, den) !== 1n) return null;
  return { num, den };
}

function leq(a: { num: bigint; den: bigint }, b: { num: bigint; den: bigint }): boolean {
  return a.num * b.den <= b.num * a.den;
}

export function checkModelStructure(doc: Cobound): ModelIssue[] {
  const issues: ModelIssue[] = [];
  const add = (path: string, message: string) => issues.push({ path, message });

  const names = doc.variables.map((v) => v.name);
  const levels = new Map<string, number>();
  doc.variables.forEach((v, i) => {
    if (levels.has(v.name)) add(`/variables/${i}/name`, `duplicate variable name ${v.name}`);
    levels.set(v.name, v.levels);
    if (v.labels && v.labels.length !== v.levels) {
      add(`/variables/${i}/labels`, `${v.labels.length} labels for ${v.levels} levels (${v.name})`);
    }
  });

  const parents = new Map<string, Set<string>>(names.map((n) => [n, new Set<string>()]));
  const edgeSet = new Set<string>();
  doc.edges.forEach((e, i) => {
    edgeSet.add(`${e.from}->${e.to}`);
    if (!levels.has(e.from) || !levels.has(e.to)) {
      add(`/edges/${i}`, `edge ${e.from} -> ${e.to} uses an undeclared variable`);
      return;
    }
    if (e.from === e.to) add(`/edges/${i}`, `self-loop on ${e.from}`);
    parents.get(e.to)?.add(e.from);
  });

  // acyclicity (Kahn)
  const indeg = new Map(names.map((n) => [n, parents.get(n)?.size ?? 0]));
  const children = new Map<string, string[]>(names.map((n) => [n, []]));
  for (const [child, ps] of parents) for (const p of ps) children.get(p)?.push(child);
  const queue = names.filter((n) => indeg.get(n) === 0);
  let seen = 0;
  for (let u = queue.pop(); u !== undefined; u = queue.pop()) {
    seen += 1;
    for (const w of children.get(u) ?? []) {
      indeg.set(w, (indeg.get(w) ?? 0) - 1);
      if (indeg.get(w) === 0) queue.push(w);
    }
  }
  if (seen !== new Set(names).size) add('/edges', 'the directed graph has a cycle');

  (doc.monotone_edges ?? []).forEach((e, i) => {
    if (!edgeSet.has(`${e.from}->${e.to}`)) {
      add(`/monotone_edges/${i}`, `monotone edge ${e.from} -> ${e.to} is not an edge`);
    }
  });
  (doc.latent_sets ?? []).forEach((ls, i) => {
    for (const m of ls.members) {
      if (!levels.has(m)) add(`/latent_sets/${i}/members`, `latent set member ${m} is undeclared`);
    }
  });
  if (doc.sides) {
    const left = new Set(doc.sides.left);
    const right = new Set(doc.sides.right);
    const all = new Set([...left, ...right]);
    const overlap = [...left].some((n) => right.has(n));
    if (overlap || all.size !== new Set(names).size || ![...all].every((n) => levels.has(n))) {
      add('/sides', 'sides.left and sides.right must partition the variables');
    }
  }
  // Schema validation checks assignment shape and nonnegative integer levels first.
  const checkAssignment = (
    assignment: Record<string, number>,
    path: string,
    within?: Set<string>,
  ) => {
    for (const [v, lv] of Object.entries(assignment)) {
      const k = levels.get(v);
      if (k === undefined) add(path, `variable ${v} is undeclared`);
      else if (lv >= k) add(path, `${v} = ${lv} is out of range`);
      else if (within && !within.has(v)) add(path, `${v} is not a variable of the table`);
    }
  };
  const obs = doc.observation;
  if (obs?.condition) checkAssignment(obs.condition, '/observation/condition');
  obs?.cells?.forEach((cell, i) => checkAssignment(cell, `/observation/cells/${i}`));
  obs?.tables?.forEach((table, i) => {
    const path = `/observation/tables/${i}`;
    for (const v of table.variables) {
      if (!levels.has(v)) add(`${path}/variables`, `variable ${v} is undeclared`);
    }
    if (table.condition) checkAssignment(table.condition, `${path}/condition`);
    const tableVariables = new Set([...table.variables, ...Object.keys(table.condition ?? {})]);
    table.missing_cells?.forEach((cell, j) =>
      checkAssignment(cell, `${path}/missing_cells/${j}`, tableVariables),
    );
  });
  obs?.arms?.forEach((arm, i) => {
    const path = `/observation/arms/${i}`;
    checkAssignment(arm.do, `${path}/do`);
    for (const v of arm.observe) {
      if (!levels.has(v)) add(`${path}/observe`, `observed variable ${v} is undeclared`);
      else if (Object.hasOwn(arm.do, v)) add(`${path}/observe`, `${v} is both set and observed`);
    }
  });
  const pnames = new Set<string>();
  (doc.parameters ?? []).forEach((p, i) => {
    if (pnames.has(p.name)) add(`/parameters/${i}/name`, `duplicate parameter name ${p.name}`);
    pnames.add(p.name);
    if (levels.has(p.name))
      add(`/parameters/${i}/name`, `parameter ${p.name} clashes with a variable`);
    const lo = parseRational(p.lower);
    const hi = parseRational(p.upper);
    const df = p.default === undefined ? lo : parseRational(p.default);
    if (!lo || !hi || !df) add(`/parameters/${i}`, `parameter ${p.name}: rational is not reduced`);
    else if (!(leq(lo, df) && leq(df, hi))) {
      add(`/parameters/${i}`, `parameter ${p.name}: need lower <= default <= upper`);
    }
  });
  return issues;
}
