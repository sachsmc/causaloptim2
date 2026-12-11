import { useEffect } from 'react';
import { useNodes, useReactFlow } from '@xyflow/react';

/**
 * Keeps the drawing fitted to the viewport: re-fits whenever the node set changes
 * (a variable added/removed/renamed, so the new node stays in view) and whenever
 * `target` is resized (e.g. when the explain drawer opens).
 *
 * The node-set fit waits until every node has been measured: fitting earlier
 * computes bounds from a zero width for the new node and leaves it flush with (or
 * beyond) the canvas edge.
 */
export function AutoFit({
  target,
  padding = 0.3,
}: {
  target: { current: HTMLElement | null };
  padding?: number;
}) {
  const { fitView } = useReactFlow();
  const nodes = useNodes();
  const ids = nodes.map((n) => n.id).join('|');
  const measured =
    nodes.length > 0 &&
    nodes.every((n) => n.measured?.width !== undefined && n.measured?.height !== undefined);
  useEffect(() => {
    if (!measured) return;
    void fitView({ padding });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ids, measured, fitView, padding]);
  useEffect(() => {
    const el = target.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    let frame = 0;
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => void fitView({ padding }));
    });
    observer.observe(el);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [fitView, target, padding]);
  return null;
}
