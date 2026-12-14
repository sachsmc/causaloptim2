import { useId, type ReactNode } from 'react';
import { useLayout, type PaneArea } from './store';

interface PaneProps {
  /** Layout slot / CSS modifier: `graph`, `query`, `constraints`, `results`, `explain`. */
  area: PaneArea;
  title: string;
  /** Extra controls shown in the pane header. */
  actions?: ReactNode;
  bodyClassName?: string;
  /** Keyboard shortcut hint, e.g. `Alt+1`. */
  shortcut?: string;
  children: ReactNode;
}

function MaximizeIcon({ restore }: { restore: boolean }) {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true" focusable="false">
      {restore ? (
        <path
          d="M5 1v4H1M9 1v4h4M5 13V9H1M9 13V9h4"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.6"
        />
      ) : (
        <path
          d="M1 5V1h4M13 5V1H9M1 9v4h4M13 9v4H9"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.6"
        />
      )}
    </svg>
  );
}

/**
 * A landmark region. `id="pane-<area>"` and `tabIndex={-1}` let Alt+1..5 move focus into a
 * pane (src/a11y/shortcuts.ts). The header's maximize button lets the pane fill the
 * workspace (see layout/store.ts); the other panes stay mounted, only hidden.
 */
export function Pane({ area, title, actions, bodyClassName, shortcut, children }: PaneProps) {
  const headingId = useId();
  const maximized = useLayout((s) => s.maximized);
  const toggleMaximized = useLayout((s) => s.toggleMaximized);
  const isMax = maximized === area;
  const hidden = maximized !== null && !isMax;
  return (
    <section
      id={`pane-${area}`}
      className={`pane pane-${area}${isMax ? ' pane-maximized' : ''}${hidden ? ' pane-hidden' : ''}`}
      aria-labelledby={headingId}
      tabIndex={-1}
      data-testid={`pane-${area}`}
    >
      <div className="pane-head">
        <h2 id={headingId}>{title}</h2>
        {shortcut && <span className="visually-hidden">Shortcut {shortcut}</span>}
        <span style={{ flex: 1 }} />
        {actions}
        <button
          type="button"
          className="btn btn-icon"
          aria-pressed={isMax}
          aria-label={isMax ? `Restore the ${title} pane` : `Maximize the ${title} pane`}
          title={isMax ? 'Restore the pane layout' : 'Maximize this pane'}
          onClick={() => toggleMaximized(area)}
          data-testid={`maximize-${area}`}
        >
          <MaximizeIcon restore={isMax} />
        </button>
      </div>
      {/* Scrollable content must be keyboard reachable (WCAG 2.1.1, axe scrollable-region-focusable). */}
      {/* eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex */}
      <div className={`body ${bodyClassName ?? ''}`} tabIndex={0}>
        {children}
      </div>
    </section>
  );
}
