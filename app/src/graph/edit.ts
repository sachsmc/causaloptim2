// Pure document transforms for graph editing (card A2). Every function returns a new
// `Cobound` (or the input document unchanged when the edit is invalid), so the
// history store can push the previous document and `useProject.applyEdit` can bump
// the revision for the live `compile`.
import type { Cobound } from '../model/types';
import { graphOf, LAYOUT_DX } from './layout';

export const NAME_PATTERN = /^[A-Za-z][A-Za-z0-9]*$/;

export function isValidVariableName(name: string, doc: Cobound): boolean {
  return (
    NAME_PATTERN.test(name) && name.length <= 64 && !doc.variables.some((v) => v.name === name)
  );
}

export function addVariable(doc: Cobound, name: string, levels = 2): Cobound {
  if (!isValidVariableName(name, doc)) return doc;
  // Materialise the currently drawn positions (saved or auto-laid-out) so the new
  // node can be placed clear of every existing node: the old `n * 170, 0` slot
  // collided with auto-layout positions (e.g. Z landed exactly on Y in Balke–Pearl).
  const drawn = graphOf(doc);
  const nodes: Record<string, { x: number; y: number }> = {};
  let maxX = -LAYOUT_DX;
  for (const n of drawn.nodes) {
    if (n.kind !== 'variable') continue;
    nodes[n.id] = { x: n.x, y: n.y };
    maxX = Math.max(maxX, n.x);
  }
  nodes[name] = { x: maxX + LAYOUT_DX, y: 0 };
  const layout = doc.layout ?? {};
  return {
    ...doc,
    variables: [...doc.variables, { name, levels: Math.max(2, levels) }],
    // A fresh variable joins the left side of an existing override, so adding one
    // does not immediately raise M051 ("on neither side").
    sides: doc.sides ? { ...doc.sides, left: [...doc.sides.left, name] } : doc.sides,
    layout: { ...layout, nodes },
  };
}

/** Identifiers the expression grammar reserves; a variable with one of these names
 *  cannot be distinguished from the keyword in query/constraint text. */
const RESERVED_IDENTIFIERS = new Set(['p', 'ATE', 'NDE', 'NIE']);

/**
 * Rewrite whole-identifier references to `oldName` in query/constraint text.
 * Token-boundary matching never touches longer identifiers that merely contain the
 * name (e.g. renaming `X` leaves `XB` alone), and reserved grammar names (`p`,
 * `ATE`, …) are never rewritten.
 */
export function renameInText(text: string, oldName: string, newName: string): string {
  if (oldName === newName || RESERVED_IDENTIFIERS.has(oldName)) return text;
  const escaped = oldName.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return text.replace(new RegExp(`(?<![A-Za-z0-9_])${escaped}(?![A-Za-z0-9_])`, 'g'), newName);
}

/** Rewrite several identifiers at once in a single pass (for undo/redo rename
 *  deltas), so chained names cannot cascade into each other. */
export function renameManyInText(text: string, renames: Map<string, string>): string {
  const entries = [...renames.entries()].filter(
    ([oldName, newName]) => oldName !== newName && !RESERVED_IDENTIFIERS.has(oldName),
  );
  if (entries.length === 0) return text;
  const pattern = entries
    .map(([oldName]) => oldName.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
    .sort((a, b) => b.length - a.length)
    .join('|');
  const lookup = new Map(entries);
  return text.replace(
    new RegExp(`(?<![A-Za-z0-9_])(${pattern})(?![A-Za-z0-9_])`, 'g'),
    (m) => lookup.get(m) ?? m,
  );
}

function renameKey(
  assignment: Record<string, number>,
  oldName: string,
  newName: string,
): Record<string, number> {
  if (!Object.hasOwn(assignment, oldName)) return assignment;
  const out: Record<string, number> = {};
  for (const [k, v] of Object.entries(assignment)) out[k === oldName ? newName : k] = v;
  return out;
}

export function renameVariable(doc: Cobound, oldName: string, newName: string): Cobound {
  const target = doc.variables.find((v) => v.name === oldName);
  if (!target) return doc;
  if (newName === oldName) return doc;
  if (!isValidVariableName(newName, doc)) return doc;
  const ren = (n: string) => (n === oldName ? newName : n);
  const nodes = doc.layout?.nodes ?? {};
  const newNodes: typeof nodes = {};
  for (const [k, v] of Object.entries(nodes)) newNodes[ren(k)] = v;
  let observation = doc.observation;
  if (observation) {
    observation = {
      ...observation,
      condition: observation.condition
        ? renameKey(observation.condition, oldName, newName)
        : undefined,
      cells: observation.cells?.map((c) => renameKey(c, oldName, newName)),
      tables: observation.tables?.map((t) => ({
        ...t,
        variables: t.variables.map(ren),
        condition: t.condition ? renameKey(t.condition, oldName, newName) : undefined,
        missing_cells: t.missing_cells?.map((c) => renameKey(c, oldName, newName)),
      })),
      arms: observation.arms?.map((arm) => ({
        ...arm,
        do: renameKey(arm.do, oldName, newName),
        observe: arm.observe.map(ren),
      })),
    };
  }
  return {
    ...doc,
    variables: doc.variables.map((v) => (v.name === oldName ? { ...v, name: newName } : v)),
    edges: doc.edges.map((e) => ({ from: ren(e.from), to: ren(e.to) })),
    latent_sets: doc.latent_sets?.map((ls) => ({ ...ls, members: ls.members.map(ren) })),
    monotone_edges: doc.monotone_edges?.map((e) => ({ from: ren(e.from), to: ren(e.to) })),
    sides: doc.sides
      ? { left: doc.sides.left.map(ren), right: doc.sides.right.map(ren) }
      : undefined,
    layout: doc.layout ? { ...doc.layout, nodes: newNodes } : doc.layout,
    observation,
    // Query and constraint text reference variables by name; rewrite the
    // whole-identifier occurrences so a rename never leaves dangling references.
    query: doc.query === undefined ? undefined : renameInText(doc.query, oldName, newName),
    constraints: doc.constraints?.map((c) => renameInText(c, oldName, newName)),
  };
}

function scrubAssignment(assignment: Record<string, number>, name: string): Record<string, number> {
  if (!Object.hasOwn(assignment, name)) return assignment;
  const out = { ...assignment };
  delete out[name];
  return out;
}

export function deleteVariable(doc: Cobound, name: string): Cobound {
  if (!doc.variables.some((v) => v.name === name)) return doc;
  let observation = doc.observation;
  if (observation) {
    observation = {
      ...observation,
      condition: observation.condition ? scrubAssignment(observation.condition, name) : undefined,
      cells: observation.cells?.map((c) => scrubAssignment(c, name)),
      tables: observation.tables?.map((t) => ({
        ...t,
        variables: t.variables.filter((v) => v !== name),
        condition: t.condition ? scrubAssignment(t.condition, name) : undefined,
        missing_cells: t.missing_cells?.map((c) => scrubAssignment(c, name)),
      })),
      arms: observation.arms?.map((arm) => ({
        ...arm,
        do: scrubAssignment(arm.do, name),
        observe: arm.observe.filter((v) => v !== name),
      })),
    };
  }
  const nodes = { ...(doc.layout?.nodes ?? {}) };
  delete nodes[name];
  return {
    ...doc,
    variables: doc.variables.filter((v) => v.name !== name),
    edges: doc.edges.filter((e) => e.from !== name && e.to !== name),
    monotone_edges: doc.monotone_edges?.filter((e) => e.from !== name && e.to !== name),
    latent_sets: doc.latent_sets
      ?.map((ls) => ({ ...ls, members: ls.members.filter((m) => m !== name) }))
      .filter((ls) => ls.members.length >= 2),
    sides: doc.sides
      ? {
          left: doc.sides.left.filter((v) => v !== name),
          right: doc.sides.right.filter((v) => v !== name),
        }
      : undefined,
    layout: doc.layout ? { ...doc.layout, nodes } : doc.layout,
    observation,
  };
}

/** Set levels (2–k). Labels are dropped when they no longer match the level count. */
export function setLevels(doc: Cobound, name: string, levels: number): Cobound {
  const k = Math.floor(levels);
  if (!Number.isFinite(k) || k < 2) return doc;
  const v = doc.variables.find((x) => x.name === name);
  if (!v || v.levels === k) return doc;
  return {
    ...doc,
    variables: doc.variables.map((x) =>
      x.name === name
        ? { ...x, levels: k, labels: x.labels && x.labels.length === k ? x.labels : undefined }
        : x,
    ),
  };
}

export function addEdge(doc: Cobound, from: string, to: string): Cobound {
  if (from === to) return doc;
  const names = new Set(doc.variables.map((v) => v.name));
  if (!names.has(from) || !names.has(to)) return doc;
  if (doc.edges.some((e) => e.from === from && e.to === to)) return doc;
  return { ...doc, edges: [...doc.edges, { from, to }] };
}

export function removeEdge(doc: Cobound, from: string, to: string): Cobound {
  if (!doc.edges.some((e) => e.from === from && e.to === to)) return doc;
  return {
    ...doc,
    edges: doc.edges.filter((e) => !(e.from === from && e.to === to)),
    monotone_edges: doc.monotone_edges?.filter((e) => !(e.from === from && e.to === to)),
  };
}

export function toggleMonotone(doc: Cobound, from: string, to: string): Cobound {
  if (!doc.edges.some((e) => e.from === from && e.to === to)) return doc;
  const mono = doc.monotone_edges ?? [];
  if (mono.some((e) => e.from === from && e.to === to)) {
    return {
      ...doc,
      monotone_edges: mono.filter((e) => !(e.from === from && e.to === to)),
    };
  }
  return { ...doc, monotone_edges: [...mono, { from, to, direction: 'increasing' as const }] };
}

/**
 * Add a bidirected (confounding) arc between two variables: one latent set of size 2.
 * Keeping two independent arcs as two sets is the forward-compatible Bellot storage;
 * `mergeLatentSets` groups arcs into one shared latent when the user wants that.
 */
export function addLatentArc(doc: Cobound, a: string, b: string): Cobound {
  if (a === b) return doc;
  const names = new Set(doc.variables.map((v) => v.name));
  if (!names.has(a) || !names.has(b)) return doc;
  if ((doc.latent_sets ?? []).some((ls) => ls.members.includes(a) && ls.members.includes(b)))
    return doc;
  return { ...doc, latent_sets: [...(doc.latent_sets ?? []), { members: [a, b] }] };
}

/** Remove the bidirected arc `a ↔ b` (a latent set of exactly {a, b}). */
export function removeLatentArc(doc: Cobound, a: string, b: string): Cobound {
  const sets = doc.latent_sets ?? [];
  const isArc = (ls: { members: string[] }) =>
    ls.members.length === 2 && ls.members.includes(a) && ls.members.includes(b);
  if (!sets.some(isArc)) return doc;
  return { ...doc, latent_sets: sets.filter((ls) => !isArc(ls)) };
}

export function removeLatentSet(doc: Cobound, index: number): Cobound {
  const sets = doc.latent_sets ?? [];
  if (index < 0 || index >= sets.length) return doc;
  return { ...doc, latent_sets: sets.filter((_, i) => i !== index) };
}

/** Merge several latent sets (arcs) into one shared latent set. */
export function mergeLatentSets(doc: Cobound, indexes: number[]): Cobound {
  const sets = doc.latent_sets ?? [];
  const unique = [...new Set(indexes)]
    .filter((i) => i >= 0 && i < sets.length)
    .sort((x, y) => x - y);
  if (unique.length < 2) return doc;
  const first = sets[unique[0] as number];
  const members = [...new Set(unique.flatMap((i) => sets[i]?.members ?? []))];
  const merged = { ...first, members };
  const rest = sets.filter((_, i) => !unique.includes(i));
  // Keep the merged set at the position of the first merged set.
  const out = [...rest];
  out.splice(unique[0] as number, 0, merged);
  return { ...doc, latent_sets: out };
}

export function setNodePosition(doc: Cobound, name: string, x: number, y: number): Cobound {
  const layout = doc.layout ?? {};
  const nodes = { ...(layout.nodes ?? {}) };
  const cur = nodes[name];
  if (cur && cur.x === x && cur.y === y) return doc;
  nodes[name] = { x, y };
  return { ...doc, layout: { ...layout, nodes } };
}

/**
 * Set the sides override. `null` values (or a partition that does not cover every
 * variable exactly once) are rejected by leaving the document unchanged; the UI
 * only ever builds partitions from the variable list.
 */
export function setSidesOverride(doc: Cobound, left: string[], right: string[]): Cobound {
  const names = doc.variables.map((v) => v.name);
  const all = new Set([...left, ...right]);
  if (all.size !== names.length || ![...all].every((n) => names.includes(n))) return doc;
  if (left.some((n) => right.includes(n))) return doc;
  return { ...doc, sides: { left: [...left], right: [...right] } };
}

export function clearSidesOverride(doc: Cobound): Cobound {
  if (!doc.sides) return doc;
  const next = { ...doc };
  delete next.sides;
  return next;
}

/** Smallest set containing `seed` closed under children and shared latent sets. */
export function rightClosure(doc: Cobound, seed: Set<string>): Set<string> {
  const out = new Set(seed);
  let grew = true;
  while (grew) {
    grew = false;
    for (const e of doc.edges) {
      if (out.has(e.from) && !out.has(e.to)) {
        out.add(e.to);
        grew = true;
      }
    }
    for (const ls of doc.latent_sets ?? []) {
      if (ls.members.some((m) => out.has(m))) {
        for (const m of ls.members) {
          if (!out.has(m)) {
            out.add(m);
            grew = true;
          }
        }
      }
    }
  }
  return out;
}

/** Smallest set containing `seed` closed under parents and shared latent sets. */
export function leftMoveClosure(doc: Cobound, seed: string, withinRight: Set<string>): Set<string> {
  const out = new Set([seed]);
  const stack = [seed];
  while (stack.length) {
    const v = stack.pop() as string;
    const next = new Set<string>();
    for (const e of doc.edges) if (e.to === v) next.add(e.from);
    for (const ls of doc.latent_sets ?? [])
      if (ls.members.includes(v)) ls.members.forEach((m) => next.add(m));
    for (const w of next) {
      if (withinRight.has(w) && !out.has(w)) {
        out.add(w);
        stack.push(w);
      }
    }
  }
  return out;
}
