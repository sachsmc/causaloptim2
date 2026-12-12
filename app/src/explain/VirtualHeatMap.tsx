import { useRef, useState } from 'react';

/**
 * Virtualised heat-map for the sparse 0/1 matrix P (rows = observables,
 * columns = response types): only the rows intersecting the scroll viewport
 * (plus a small overscan) are mounted, so matrices with thousands of rows
 * stay cheap. Entries are the engine's sparse `[row, column, value]` list.
 */
const ROW_H = 22;
const OVERSCAN = 5;
const MAX_HEIGHT = 320;

export interface HeatMapData {
  row_names: string[];
  col_names: string[];
  entries: [number, number, string][];
}

export function VirtualHeatMap({ data, testId }: { data: HeatMapData; testId: string }) {
  const [scrollTop, setScrollTop] = useState(0);
  const ref = useRef<HTMLDivElement>(null);
  const nRows = data.row_names.length;
  const nCols = data.col_names.length;
  const ones = new Set(data.entries.map(([i, j]) => `${i},${j}`));

  const height = Math.min(MAX_HEIGHT, Math.max(ROW_H * 2, nRows * ROW_H));
  const start = Math.max(0, Math.floor(scrollTop / ROW_H) - OVERSCAN);
  const end = Math.min(nRows, Math.ceil((scrollTop + height) / ROW_H) + OVERSCAN);

  return (
    <div data-testid={testId}>
      <p className="placeholder">
        {nRows} rows × {nCols} columns, {data.entries.length} ones. Showing rows {start + 1}–{end}{' '}
        (virtualised).
      </p>
      <div
        style={{ display: 'flex', marginLeft: 170, fontSize: 10, color: 'var(--muted, #666)' }}
        aria-hidden="true"
      >
        {data.col_names.map((colName, j) => (
          <span
            key={j}
            title={colName}
            style={{ width: 14, margin: 1, flex: 'none', textAlign: 'center', overflow: 'hidden' }}
          >
            {j}
          </span>
        ))}
      </div>
      <div
        ref={ref}
        // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- keyboard-scrollable region (WCAG 2.1.1, as in layout/Pane)
        tabIndex={0}
        role="region"
        aria-label="P matrix heat map"
        data-testid={`${testId}-viewport`}
        style={{ height, overflowY: 'auto', overflowX: 'auto', border: '1px solid var(--border)' }}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
      >
        <div style={{ height: nRows * ROW_H, position: 'relative' }}>
          {data.row_names.slice(start, end).map((rowName, k) => {
            const i = start + k;
            return (
              <div
                key={i}
                style={{
                  position: 'absolute',
                  top: i * ROW_H,
                  left: 0,
                  display: 'flex',
                  height: ROW_H,
                  alignItems: 'center',
                }}
              >
                <span
                  className="heatmap-rowlabel"
                  style={{
                    width: 170,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                  title={rowName}
                >
                  {rowName}
                </span>
                {data.col_names.map((colName, j) => {
                  const on = ones.has(`${i},${j}`);
                  return (
                    <span
                      key={j}
                      data-testid={on ? 'heatmap-one' : undefined}
                      title={`${rowName} × ${colName}: ${on ? '1' : '0'}`}
                      style={{
                        width: 14,
                        height: 14,
                        margin: 1,
                        flex: 'none',
                        background: on ? 'var(--accent)' : 'transparent',
                        border: '1px solid var(--border)',
                      }}
                    />
                  );
                })}
              </div>
            );
          })}
        </div>
      </div>
      <p className="placeholder">
        Filled cells are 1; empty cells are 0. Hover a cell for its row and column.
      </p>
    </div>
  );
}
