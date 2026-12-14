import { useState } from 'react';
import { useAnalysis } from '../analysis/store';
import { MethodologistPanel } from '../explain/MethodologistPanel';
import type { Phase } from '../engine';
import type { BoundResult } from '../model/types';
import { DiagnosticList } from '../layout/DiagnosticList';
import { Pane } from '../layout/Pane';
import { useProject } from '../project/store';
import { CertificatesView } from './CertificatesView';
import { DataPane } from './DataPane';
import { ExportMenu } from './ExportMenu';
import { formatForm } from './formatTerm';
import { SensitivityPlot } from './SensitivityPlot';
import { Tex } from './Tex';
import { useElapsed } from './useElapsed';
import { CovariatePane } from '../covariates/CovariatePane';

const PHASE_LABEL = {
  construct: 'Constructing the problem',
  enumerate: 'Enumerating vertices',
  prune: 'Pruning redundant terms',
  certify: 'Computing certificates',
} as const;

function formatElapsed(ms: number): string {
  const s = Math.floor(ms / 1000);
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${String(s % 60).padStart(2, '0')} s`;
}

/**
 * Progress of a running solve. The engines cannot report intermediate stages: the
 * WASM worker blocks inside one synchronous call, and the desktop commands have no
 * progress channel. So unless an engine reports real progress (a stage with a
 * fraction above 0), show an indeterminate bar with the elapsed time instead of a
 * stage name that would stay on screen for the whole solve.
 */
function SolveProgress({
  phase,
  fraction,
  startedAt,
  withCertificates,
}: {
  phase: Phase | null;
  fraction: number;
  startedAt: number | null;
  withCertificates: boolean;
}) {
  const elapsed = useElapsed(startedAt);
  const staged = phase !== null && fraction > 0;
  return (
    <div className="solve-progress" data-testid="solve-status">
      <label htmlFor="solve-progress">
        {staged ? PHASE_LABEL[phase] : withCertificates ? 'Solving (with certificates)' : 'Solving'}
        … <span data-testid="solve-elapsed">{formatElapsed(elapsed)}</span>
      </label>
      {staged ? (
        <progress id="solve-progress" max={1} value={fraction} data-testid="solve-progress" />
      ) : (
        <progress id="solve-progress" data-testid="solve-progress" />
      )}
      {elapsed >= 5000 && (
        <p className="placeholder" data-testid="solve-slow-hint">
          Large models can take a while; Cancel stops the solve.
          {withCertificates &&
            ' Certificates take most of the time: solve without them and compute them afterwards if needed.'}
        </p>
      )}
    </div>
  );
}

/** Solve button, progress and cancellation, and the symbolic bounds. */
export function ResultsPane() {
  const doc = useProject((s) => s.doc);
  const solve = useAnalysis((s) => s.solve);
  const startSolve = useAnalysis((s) => s.startSolve);
  const cancelSolve = useAnalysis((s) => s.cancelSolve);
  const [prune, setPrune] = useState(true);
  // Certificates are off by default: they cost several times the solve itself (two_ivs:
  // 0.8 s to solve, 3.5 s more for certificates in WASM). The Certificates section of a
  // result computes them on demand.
  const [certificates, setCertificates] = useState(false);
  // The user's data is tagged with the result it was evaluated against, so
  // a new solve (or model) cannot reuse another result's probabilities.
  const [dataAt, setDataAt] = useState<{
    for: BoundResult;
    probs: Record<string, string> | null;
  } | null>(null);
  const result = solve.result;
  const dataProbabilities = dataAt?.for === result ? dataAt.probs : null;
  // co-cert rejects parameterized results (C401), so never ask for certificates there.
  const hasParameters = (doc?.parameters?.length ?? 0) > 0;
  const effectiveCertificates = certificates && !hasParameters;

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
            onClick={() => void startSolve({ prune, certificates: effectiveCertificates })}
            data-testid="solve"
          >
            Solve
          </button>
        )
      }
    >
      <p>
        <label>
          <input
            type="checkbox"
            checked={prune}
            onChange={(e) => setPrune(e.target.checked)}
            data-testid="prune-toggle"
          />{' '}
          Prune redundant terms
        </label>{' '}
        <label>
          <input
            type="checkbox"
            checked={effectiveCertificates}
            onChange={(e) => setCertificates(e.target.checked)}
            disabled={hasParameters}
            title={
              hasParameters
                ? 'Certificates are not available for parameterized results'
                : 'Exact validity and sharpness certificates. They can take several times longer than the bounds; you can also compute them after solving.'
            }
            data-testid="certificates-toggle"
          />{' '}
          Certificates <span className="placeholder">(slower)</span>
        </label>
      </p>
      {!doc && (
        <p className="placeholder">Bounds, sharpness and observable constraints appear here.</p>
      )}
      {doc && solve.status === 'idle' && (
        <p className="placeholder">Press Solve to compute the bounds for the open project.</p>
      )}
      {running && (
        <SolveProgress
          phase={solve.phase}
          fraction={solve.fraction}
          startedAt={solve.startedAt}
          withCertificates={solve.withCertificates}
        />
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
          {result.relaxation?.summary && (
            <p data-testid="relaxation">{String(result.relaxation.summary)}</p>
          )}
          {result.sharpness.reasons.length > 0 && (
            <details>
              <summary>Why this label</summary>
              <ul>
                {result.sharpness.reasons.map((r, i) => (
                  <li key={i}>
                    <code>{r.code}</code> — {r.message}
                    {r.theorem ? (
                      <>
                        {' '}
                        (<code>{r.theorem}</code>)
                      </>
                    ) : null}
                  </li>
                ))}
              </ul>
            </details>
          )}
          <h3 style={{ margin: '8px 0 0', fontSize: 13 }}>
            Lower bound: maximum of {result.lower.terms.length} terms
            <span data-testid="lower-pruned">
              {' '}
              ({result.provenance.options?.prune === false ? 'unpruned' : 'pruned'})
            </span>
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
            <span data-testid="upper-pruned">
              {' '}
              ({result.provenance.options?.prune === false ? 'unpruned' : 'pruned'})
            </span>
          </h3>
          <ul className="bound-list" aria-label="Upper bound terms" data-testid="upper-terms">
            {result.upper.terms.map((t, i) => (
              <li key={i}>
                <Tex tex={formatForm(result, t, 'latex')} />
              </li>
            ))}
          </ul>
          <p>{result.observable_constraints?.length ?? 0} testable observable constraints.</p>
          <ExportMenu result={result} />
          {doc && (
            <MethodologistPanel doc={doc} result={result} dataProbabilities={dataProbabilities} />
          )}
          <DataPane result={result} onData={(probs) => setDataAt({ for: result, probs })} />
          {Object.keys(result.parameters ?? {}).length > 0 && (
            <SensitivityPlot result={result} dataProbabilities={dataProbabilities} />
          )}
          <CertificatesView result={result} dataProbabilities={dataProbabilities} />
        </div>
      )}
      <CovariatePane />
    </Pane>
  );
}
