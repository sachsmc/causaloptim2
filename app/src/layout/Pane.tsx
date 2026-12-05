import { useId, type ReactNode } from 'react';

interface PaneProps {
  /** Grid area / CSS modifier: `graph`, `query`, `constraints`, `results`, `explain`. */
  area: string;
  title: string;
  /** Extra controls shown in the pane header. */
  actions?: ReactNode;
  bodyClassName?: string;
  /** Keyboard shortcut hint, e.g. `Alt+1`. */
  shortcut?: string;
  children: ReactNode;
}

/**
 * A landmark region. `id="pane-<area>"` and `tabIndex={-1}` let Alt+1..5 move focus into a
 * pane (src/a11y/shortcuts.ts).
 */
export function Pane({ area, title, actions, bodyClassName, shortcut, children }: PaneProps) {
  const headingId = useId();
  return (
    <section
      id={`pane-${area}`}
      className={`pane pane-${area}`}
      aria-labelledby={headingId}
      tabIndex={-1}
      data-testid={`pane-${area}`}
    >
      <div className="pane-head">
        <h2 id={headingId}>{title}</h2>
        {shortcut && <span className="visually-hidden">Shortcut {shortcut}</span>}
        <span style={{ flex: 1 }} />
        {actions}
      </div>
      {/* Scrollable content must be keyboard reachable (WCAG 2.1.1, axe scrollable-region-focusable). */}
      {/* eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex */}
      <div className={`body ${bodyClassName ?? ''}`} tabIndex={0}>
        {children}
      </div>
    </section>
  );
}
