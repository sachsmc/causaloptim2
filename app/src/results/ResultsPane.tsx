import { useState } from 'react';
import { useAnalysis } from '../analysis/store';
import { getEngine } from '../engine';
import { DiagnosticList } from '../layout/DiagnosticList';
import { Pane } from '../layout/Pane';
import { useProject } from '../project/store';
import { formatForm } from './formatTerm';
import { Tex } from './Tex';

const PHASE_LABEL = {
  construct: 'Constructing the problem',
  enumerate: 'Enumerating vertices',
  prune: 'Pruning redundant terms',
  certify: 'Computing certificates',
} as const;

/** Solve button, progress and cancellation, and the symbolic bounds. */
export function ResultsPane() {
  const doc = useProject((s) => s.doc);
  const solve = useAnalysis((s) => s.solve);
  const startSolve = useAnalysis((s) => s.startSolve);
  const cancelSolve = useAnalysis((s) => s.cancelSolve);
  const [copied, setCopied] = useState<string | null>(null);
  const result = solve.result;

  async function copyLatex() {
    if (!result) return;
    const res = await getEngine().export({ bounds: result }, 'latex');
    if (res.ok && res.result) {
      try {
        await navigator.clipboard.writeText(res.result.text);
        setCopied('LaTeX copied to the clipboard.');
      } catch {
        setCopied('The clipboard is not available in this context.');
      }
    }
  }

  const running = solve.status === 'running';
  return (
    <Pane
      area="results"
      title="Results"
      shortcut="Alt+4"
      actions={
        running ? (
          <button type="button" className="btn" onClick={cancelSolve} data-testid="cancel-solve">
            Cancel
          </button>
        ) : (
          <button
            type="button"
            className="btn btn-primary"
            disabled={!doc}
            onClick={() => void startSolve()}
            data-testid="solve"
          >
            Solve
          </button>
        )
      }
    >
      {!doc && (
        <p className="placeholder">Bounds, sharpness and observable constraints appear here.</p>
      )}
      {doc && solve.status === 'idle' && (
        <p className="placeholder">Press Solve to compute the bounds for the open project.</p>
      )}
      {running && (
        <div>
          <label htmlFor="solve-progress">
            {solve.phase ? PHASE_LABEL[solve.phase] : 'Starting'}…
          </label>
          <progress
            id="solve-progress"
            max={1}
            value={solve.fraction}
            data-testid="solve-progress"
          />
        </div>
      )}
      {solve.status === 'cancelled' && <p role="status">Solve cancelled.</p>}
      {solve.status === 'failed' && <p role="alert">The solve failed.</p>}
      <DiagnosticList diagnostics={solve.diagnostics} label="Solve diagnostics" />
      {result && (
        <div data-testid="bounds">
          <p>
            Query: <code>{result.query_expanded ?? result.query}</code>{' '}
            <span
              className={`chip ${result.sharpness.label === 'sharp' ? 'chip-sharp' : ''}`}
              data-testid="sharpness"
            >
              {result.sharpness.label}
            </span>
          </p>
          <h3 style={{ margin: '8px 0 0', fontSize: 13 }}>
            Lower bound: maximum of {result.lower.terms.length} terms
          </h3>
          <ul className="bound-list" aria-label="Lower bound terms" data-testid="lower-terms">
            {result.lower.terms.map((t, i) => (
              <li key={i}>
                <Tex tex={formatForm(result, t, 'latex')} />
              </li>
            ))}
          </ul>
          <h3 style={{ margin: '8px 0 0', fontSize: 13 }}>
            Upper bound: minimum of {result.upper.terms.length} terms
          </h3>
          <ul className="bound-list" aria-label="Upper bound terms" data-testid="upper-terms">
            {result.upper.terms.map((t, i) => (
              <li key={i}>
                <Tex tex={formatForm(result, t, 'latex')} />
              </li>
            ))}
          </ul>
          <p>
            {result.observable_constraints?.length ?? 0} testable observable constraints.{' '}
            <button type="button" className="btn" onClick={() => void copyLatex()}>
              Copy LaTeX
            </button>
          </p>
          {copied && <p role="status">{copied}</p>}
        </div>
      )}
    </Pane>
  );
}
