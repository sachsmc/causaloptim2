import type { Cobound } from '../model/types';

export interface PlacedNode {
  id: string;
  label: string;
  x: number;
  y: number;
  kind: 'variable' | 'latent';
}

export interface PlacedEdge {
  id: string;
  source: string;
  target: string;
  /** `directed`: a causal edge; `latent`: confounding (dashed). */
  kind: 'directed' | 'latent';
  bidirected?: boolean;
  monotone?: boolean;
}

export const LAYOUT_DX = 170;
export const LAYOUT_DY = 90;

/** Layered layout (longest path from the roots) used when the project has no `layout`. */
export function autoLayoutPositions(doc: Cobound): Map<string, { x: number; y: number }> {
  const depth = new Map<string, number>(doc.variables.map((v) => [v.name, 0]));
  for (let pass = 0; pass < doc.variables.length; pass++) {
    for (const e of doc.edges) {
      const d = (depth.get(e.from) ?? 0) + 1;
      if (depth.has(e.to) && d > (depth.get(e.to) ?? 0) && d <= doc.variables.length)
        depth.set(e.to, d);
    }
  }
  const rows = new Map<number, number>();
  const out = new Map<string, { x: number; y: number }>();
  for (const v of doc.variables) {
    const d = depth.get(v.name) ?? 0;
    const row = rows.get(d) ?? 0;
    rows.set(d, row + 1);
    out.set(v.name, { x: d * LAYOUT_DX, y: row * LAYOUT_DY });
  }
  return out;
}

/** Approximate node footprint, for collision avoidance between a pinned
 *  (dragged) node and an auto-laid-out one. Nodes are ~80×35 px; the layered
 *  grid (170×90) is comfortably larger. */
const NODE_W = 120;
const NODE_H = 60;

/** Nodes and edges of the drawn model: variables, directed edges and latent confounding.
 *
 *  Only *pinned* nodes — ones the user dragged, or a project file saved with a
 *  layout — have a position in `layout.nodes`. Every other variable is placed
 *  by `autoLayoutPositions` on each render, so adding an edge re-layers the
 *  undragged drawing (drawing Z → X after Z exists puts Z left of X instead of
 *  running the edge through Y). An auto position that would land on a pinned
 *  node is shifted down a row until it is clear. */
export function graphOf(doc: Cobound): { nodes: PlacedNode[]; edges: PlacedEdge[] } {
  const auto = autoLayoutPositions(doc);
  const saved = doc.layout?.nodes ?? {};
  // Seed the collision set with *all* pinned positions first: checking only
  // variables placed earlier would let a later pinned node cover a re-layered
  // auto node (e.g. Z pinned right of Y still coincides with a Y that an added
  // Z → X edge re-layers to depth 2).
  const placed = new Map<string, { x: number; y: number }>();
  for (const v of doc.variables) {
    const pinned = saved[v.name];
    if (pinned) placed.set(v.name, pinned);
  }
  const pos = (name: string): { x: number; y: number } => {
    const pinned = saved[name];
    if (pinned) return pinned;
    let p = auto.get(name) ?? { x: 0, y: 0 };
    while (
      [...placed.values()].some((q) => Math.abs(p.x - q.x) < NODE_W && Math.abs(p.y - q.y) < NODE_H)
    ) {
      p = { x: p.x, y: p.y + LAYOUT_DY };
    }
    return p;
  };

  const nodes: PlacedNode[] = doc.variables.map((v) => {
    const p = pos(v.name);
    placed.set(v.name, p);
    return { id: v.name, label: v.name, kind: 'variable' as const, ...p };
  });
  const mono = new Set((doc.monotone_edges ?? []).map((e) => `${e.from}->${e.to}`));
  const edges: PlacedEdge[] = doc.edges.map((e) => ({
    id: `e:${e.from}->${e.to}`,
    source: e.from,
    target: e.to,
    kind: 'directed',
    monotone: mono.has(`${e.from}->${e.to}`),
  }));

  (doc.latent_sets ?? []).forEach((ls, i) => {
    const members = ls.members.filter((m) => doc.variables.some((v) => v.name === m));
    if (members.length === 2) {
      edges.push({
        id: `l:${i}`,
        source: members[0] as string,
        target: members[1] as string,
        kind: 'latent',
        bidirected: true,
      });
    } else if (members.length > 2) {
      const id = `latent:${i}`;
      const pts = members.map((m) => placed.get(m) ?? pos(m));
      nodes.push({
        id,
        label: ls.name ?? `U${i + 1}`,
        kind: 'latent',
        x: pts.reduce((a, p) => a + p.x, 0) / pts.length,
        y: Math.min(...pts.map((p) => p.y)) - LAYOUT_DY,
      });
      for (const m of members) {
        edges.push({ id: `l:${i}:${m}`, source: id, target: m, kind: 'latent' });
      }
    }
  });
  return { nodes, edges };
}
