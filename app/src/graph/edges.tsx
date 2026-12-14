import { BaseEdge, getBezierPath, type EdgeProps } from '@xyflow/react';

/** Approximate rendered node size (flow units), for routing around nodes. */
const NODE_W = 60;
const NODE_H = 40;

type Pt = { x: number; y: number };

/** Distance from `p` to the segment a–b, and where along it (0..1) the foot falls. */
function segmentDistance(p: Pt, a: Pt, b: Pt): { d: number; t: number } {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const len2 = dx * dx + dy * dy;
  if (len2 === 0) return { d: Math.hypot(p.x - a.x, p.y - a.y), t: 0 };
  const t = Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / len2));
  return { d: Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy)), t };
}

/**
 * Bend (px, perpendicular to the edge) that keeps a straight causal edge from
 * running through another node: 0 when the straight line is clear. Positions are
 * node top-left corners, as in `graphOf`.
 */
export function bendFor(source: Pt, target: Pt, others: Pt[]): number {
  const c = (p: Pt) => ({ x: p.x + NODE_W / 2, y: p.y + NODE_H / 2 });
  const a = c(source);
  const b = c(target);
  const blocked = others.some((o) => {
    const { d, t } = segmentDistance(c(o), a, b);
    return t > 0.05 && t < 0.95 && d < NODE_H;
  });
  return blocked ? 46 : 0;
}

/** How far a confounding arc rises above (or bulges beside) its endpoints. */
export function arcHeight(dist: number): number {
  return Math.max(22, Math.min(140, 0.22 * dist + 14));
}

interface BoxNode {
  id: string;
  position: Pt;
  measured?: { width?: number; height?: number };
}
interface RoutedEdge {
  source: string;
  target: string;
  type?: string;
  data?: Record<string, unknown>;
}

/**
 * Bounding box of the whole drawing: the nodes plus the arcs and bowed edges that
 * reach beyond them (React Flow's own fitView sees only nodes, which clips arcs
 * rising above a row of variables). Handle points are the node side midpoints.
 */
export function drawingBounds(
  nodes: BoxNode[],
  edges: RoutedEdge[],
): { x: number; y: number; width: number; height: number } | null {
  if (nodes.length === 0) return null;
  const size = (n: BoxNode) => ({
    w: n.measured?.width ?? NODE_W,
    h: n.measured?.height ?? NODE_H,
  });
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  const add = (x: number, y: number) => {
    x0 = Math.min(x0, x);
    y0 = Math.min(y0, y);
    x1 = Math.max(x1, x);
    y1 = Math.max(y1, y);
  };
  const byId = new Map(nodes.map((n) => [n.id, n]));
  for (const n of nodes) {
    const { w, h } = size(n);
    add(n.position.x, n.position.y);
    add(n.position.x + w, n.position.y + h);
  }
  for (const e of edges) {
    const a = byId.get(e.source);
    const b = byId.get(e.target);
    if (!a || !b) continue;
    const sa = size(a);
    const sb = size(b);
    if (e.type === 'arc') {
      if (e.data?.dir === 'left') {
        const p = { x: a.position.x, y: a.position.y + sa.h / 2 };
        const q = { x: b.position.x, y: b.position.y + sb.h / 2 };
        add(Math.min(p.x, q.x) - arcHeight(Math.hypot(q.x - p.x, q.y - p.y)), (p.y + q.y) / 2);
      } else {
        const p = { x: a.position.x + sa.w / 2, y: a.position.y };
        const q = { x: b.position.x + sb.w / 2, y: b.position.y };
        add((p.x + q.x) / 2, Math.min(p.y, q.y) - arcHeight(Math.hypot(q.x - p.x, q.y - p.y)));
      }
    } else if (e.type === 'causal' && Number(e.data?.bend ?? 0)) {
      const s = { x: a.position.x + sa.w, y: a.position.y + sa.h / 2 };
      const t = { x: b.position.x, y: b.position.y + sb.h / 2 };
      const { apex } = bowedPath(s, t, Number(e.data?.bend));
      add(apex.x, apex.y);
    }
  }
  return { x: x0, y: y0, width: Math.max(1, x1 - x0), height: Math.max(1, y1 - y0) };
}

/** Quadratic curve from s to t whose midpoint sits `offset` px to the right of travel. */
function bowedPath(s: Pt, t: Pt, offset: number): { path: string; apex: Pt } {
  const dx = t.x - s.x;
  const dy = t.y - s.y;
  const len = Math.hypot(dx, dy) || 1;
  const nx = -dy / len;
  const ny = dx / len;
  const mx = (s.x + t.x) / 2;
  const my = (s.y + t.y) / 2;
  // A quadratic Bézier's midpoint is halfway to its control point.
  const cx = mx + nx * offset * 2;
  const cy = my + ny * offset * 2;
  return {
    path: `M ${s.x},${s.y} Q ${cx},${cy} ${t.x},${t.y}`,
    apex: { x: mx + nx * offset, y: my + ny * offset },
  };
}

/** A causal edge: the usual bezier, or a bowed curve when `data.bend` is set. */
export function CausalEdge(props: EdgeProps) {
  const {
    id,
    sourceX,
    sourceY,
    targetX,
    targetY,
    sourcePosition,
    targetPosition,
    data,
    label,
    style,
    markerEnd,
    markerStart,
    interactionWidth,
  } = props;
  const bend = Number(data?.bend ?? 0);
  if (!bend) {
    const [path, labelX, labelY] = getBezierPath({
      sourceX,
      sourceY,
      targetX,
      targetY,
      sourcePosition,
      targetPosition,
    });
    return (
      <BaseEdge
        id={id}
        path={path}
        label={label}
        labelX={labelX}
        labelY={labelY}
        style={style}
        markerEnd={markerEnd}
        markerStart={markerStart}
        interactionWidth={interactionWidth}
      />
    );
  }
  const { path, apex } = bowedPath({ x: sourceX, y: sourceY }, { x: targetX, y: targetY }, bend);
  return (
    <BaseEdge
      id={id}
      path={path}
      label={label}
      labelX={apex.x}
      labelY={apex.y}
      style={style}
      markerEnd={markerEnd}
      markerStart={markerStart}
      interactionWidth={interactionWidth}
    />
  );
}

/**
 * Unmeasured confounding X ↔ Y: an arc that bows away from the causal edges,
 * upward between the top handles (`data.dir` = 'up') or leftward between the left
 * handles ('left', for vertically stacked variables). Longer arcs rise higher, so
 * arcs over a row of variables nest instead of overlapping.
 */
export function LatentArc(props: EdgeProps) {
  const {
    id,
    sourceX,
    sourceY,
    targetX,
    targetY,
    data,
    style,
    markerEnd,
    markerStart,
    interactionWidth,
  } = props;
  const h = arcHeight(Math.hypot(targetX - sourceX, targetY - sourceY));
  let path: string;
  if (data?.dir === 'left') {
    const xa = Math.min(sourceX, targetX) - h;
    const cx = (4 * xa - sourceX - targetX) / 2;
    path = `M ${sourceX},${sourceY} Q ${cx},${(sourceY + targetY) / 2} ${targetX},${targetY}`;
  } else {
    const ya = Math.min(sourceY, targetY) - h;
    const cy = (4 * ya - sourceY - targetY) / 2;
    path = `M ${sourceX},${sourceY} Q ${(sourceX + targetX) / 2},${cy} ${targetX},${targetY}`;
  }
  return (
    <BaseEdge
      id={id}
      path={path}
      style={style}
      markerEnd={markerEnd}
      markerStart={markerStart}
      interactionWidth={interactionWidth}
    />
  );
}

export const edgeTypes = { causal: CausalEdge, arc: LatentArc };
