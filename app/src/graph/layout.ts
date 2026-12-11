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

/** Nodes and edges of the drawn model: variables, directed edges and latent confounding. */
export function graphOf(doc: Cobound): { nodes: PlacedNode[]; edges: PlacedEdge[] } {
  const auto = autoLayoutPositions(doc);
  const saved = doc.layout?.nodes ?? {};
  const pos = (name: string) => saved[name] ?? auto.get(name) ?? { x: 0, y: 0 };

  const nodes: PlacedNode[] = doc.variables.map((v) => ({
    id: v.name,
    label: v.name,
    kind: 'variable',
    ...pos(v.name),
  }));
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
      const pts = members.map(pos);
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
