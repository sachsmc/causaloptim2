import { useEffect } from 'react';
import {
  getViewportForBounds,
  useEdges,
  useNodes,
  useReactFlow,
  type FitViewOptions,
} from '@xyflow/react';
import { drawingBounds } from './edges';

/** Room around the drawing (arcs and bowed edges are part of the fitted bounds). */
export const FIT_PADDING: FitViewOptions['padding'] = {
  top: '16px',
  bottom: '16px',
  left: '56px',
  right: '24px',
};

/** Fit the drawing's own bounds (nodes plus arcs and bowed edges), not just the nodes. */
function fitDrawing(
  el: HTMLElement | null,
  nodes: Parameters<typeof drawingBounds>[0],
  edges: Parameters<typeof drawingBounds>[1],
  setViewport: ReturnType<typeof useReactFlow>['setViewport'],
  maxZoom: number,
  padding: FitViewOptions['padding'],
) {
  const bounds = drawingBounds(nodes, edges);
  if (!el || !bounds || el.clientWidth === 0 || el.clientHeight === 0) return;
  void setViewport(
    getViewportForBounds(bounds, el.clientWidth, el.clientHeight, 0.1, maxZoom, padding),
  );
}

/**
 * Keeps the drawing fitted to the viewport: re-fits whenever the node set or the
 * edge set changes (a variable added/removed/renamed, or an edge that re-layers the
 * auto-laid-out drawing, so every node stays in view), whenever `refit` changes
 * (auto-layout, undo/redo), and whenever `target` is resized (a splitter drag, a
 * maximized pane, the explain drawer). Dragging a node does not refit, so the
 * view does not jump under the pointer.
 *
 * The node-set fit waits until every node has been measured: fitting earlier
 * computes bounds from a zero width for the new node and leaves it flush with (or
 * beyond) the canvas edge.
 */
export function AutoFit({
  target,
  padding = FIT_PADDING,
  maxZoom = 1.4,
  refit = 0,
}: {
  target: { current: HTMLElement | null };
  padding?: FitViewOptions['padding'];
  maxZoom?: number;
  refit?: number;
}) {
  const { setViewport, getNodes, getEdges } = useReactFlow();
  const nodes = useNodes();
  const edges = useEdges();
  const ids = nodes.map((n) => n.id).join('|');
  const edgeIds = edges.map((e) => e.id).join('|');
  const measured =
    nodes.length > 0 &&
    nodes.every((n) => n.measured?.width !== undefined && n.measured?.height !== undefined);

  useEffect(() => {
    if (!measured) return;
    fitDrawing(target.current, getNodes(), getEdges(), setViewport, maxZoom, padding);
  }, [ids, edgeIds, refit, measured, target, getNodes, getEdges, setViewport, maxZoom, padding]);
  useEffect(() => {
    const el = target.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    let frame = 0;
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() =>
        fitDrawing(el, getNodes(), getEdges(), setViewport, maxZoom, padding),
      );
    });
    observer.observe(el);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [target, getNodes, getEdges, setViewport, maxZoom, padding]);
  return null;
}
