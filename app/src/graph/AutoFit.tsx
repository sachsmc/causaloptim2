import { useEffect } from 'react';
import { useReactFlow } from '@xyflow/react';

/** Re-fits the drawing whenever `target` is resized (e.g. when the explain drawer opens). */
export function AutoFit({
  target,
  padding = 0.3,
}: {
  target: { current: HTMLElement | null };
  padding?: number;
}) {
  const { fitView } = useReactFlow();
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
