import { useRef, type KeyboardEvent, type PointerEvent } from 'react';

interface SplitterProps {
  /** `vertical`: a vertical bar between side-by-side panes (drag left/right).
   *  `horizontal`: a horizontal bar between stacked panes (drag up/down). */
  orientation: 'vertical' | 'horizontal';
  /** Accessible name, e.g. "Resize the graph and constraints panes". */
  label: string;
  /** Share of the previous sibling in the pair, 0..1 (for `aria-valuenow`). */
  value: number;
  /** New sizes (px) of the previous and next sibling after a drag or key press. */
  onResize(prev: number, next: number): void;
  /** Double-click resets to the default split. */
  onReset?(): void;
  /** Smallest size (px) either neighbour may be dragged to. */
  minPrev?: number;
  minNext?: number;
  testId?: string;
}

const KEY_STEP = 24;
const KEY_STEP_LARGE = 96;

/**
 * A draggable, keyboard-operable divider between two sibling panes (WAI-ARIA window
 * splitter: role="separator", arrow keys resize, Home/End collapse to a minimum).
 * It measures its previous and next element siblings when a drag starts and reports
 * their new sizes; the parent turns them into a fraction or a width.
 */
export function Splitter({
  orientation,
  label,
  value,
  onResize,
  onReset,
  minPrev = 48,
  minNext = 48,
  testId,
}: SplitterProps) {
  const ref = useRef<HTMLDivElement>(null);
  const drag = useRef<{ start: number; prev: number; next: number } | null>(null);
  const horizontalDrag = orientation === 'vertical';

  const measure = (): { prev: number; next: number } | null => {
    const el = ref.current;
    const prev = el?.previousElementSibling;
    const next = el?.nextElementSibling;
    if (!prev || !next) return null;
    const size = (e: Element) => {
      const r = e.getBoundingClientRect();
      return horizontalDrag ? r.width : r.height;
    };
    return { prev: size(prev), next: size(next) };
  };

  const apply = (prev0: number, next0: number, delta: number) => {
    const total = prev0 + next0;
    if (total <= 0) return;
    const lo = Math.min(minPrev, total / 2);
    const hi = total - Math.min(minNext, total / 2);
    const prev = Math.min(hi, Math.max(lo, prev0 + delta));
    onResize(prev, total - prev);
  };

  const coord = (e: PointerEvent) => (horizontalDrag ? e.clientX : e.clientY);

  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const sizes = measure();
    if (!sizes) return;
    e.preventDefault();
    drag.current = { start: coord(e), ...sizes };
    e.currentTarget.setPointerCapture?.(e.pointerId);
    document.body.classList.add(horizontalDrag ? 'resizing-x' : 'resizing-y');
  };
  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d) return;
    apply(d.prev, d.next, coord(e) - d.start);
  };
  const end = (e: PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    drag.current = null;
    e.currentTarget.releasePointerCapture?.(e.pointerId);
    document.body.classList.remove('resizing-x', 'resizing-y');
  };

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? KEY_STEP_LARGE : KEY_STEP;
    const back = horizontalDrag ? 'ArrowLeft' : 'ArrowUp';
    const fwd = horizontalDrag ? 'ArrowRight' : 'ArrowDown';
    let delta: number | null = null;
    if (e.key === back) delta = -step;
    else if (e.key === fwd) delta = step;
    else if (e.key === 'Home') delta = -Infinity;
    else if (e.key === 'End') delta = Infinity;
    else if (e.key === 'Enter' && onReset) {
      e.preventDefault();
      onReset();
      return;
    }
    if (delta === null) return;
    e.preventDefault();
    const sizes = measure();
    if (!sizes) return;
    const total = sizes.prev + sizes.next;
    apply(sizes.prev, sizes.next, Math.max(-total, Math.min(total, delta)));
  };

  // A focusable separator is an interactive widget (WAI-ARIA 1.2 window splitter),
  // which jsx-a11y does not model.
  /* eslint-disable jsx-a11y/no-noninteractive-tabindex, jsx-a11y/no-noninteractive-element-interactions */
  return (
    <div
      ref={ref}
      role="separator"
      aria-orientation={orientation}
      aria-label={label}
      aria-valuenow={Math.round(Math.min(1, Math.max(0, value)) * 100)}
      aria-valuemin={0}
      aria-valuemax={100}
      tabIndex={0}
      title={`${label}: drag, or use the arrow keys. Double-click to reset.`}
      className={`splitter splitter-${orientation}`}
      data-testid={testId}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={end}
      onPointerCancel={end}
      onDoubleClick={onReset}
      onKeyDown={onKeyDown}
    />
  );
  /* eslint-enable jsx-a11y/no-noninteractive-tabindex, jsx-a11y/no-noninteractive-element-interactions */
}
