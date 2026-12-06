import { useAnalysis } from '../analysis/store';
import { DiagnosticList } from '../layout/DiagnosticList';
import { Pane } from '../layout/Pane';
import { useProject } from '../project/store';
import { ObservationEditor } from './ObservationEditor';

/** Constraints, parameters and the engine's live `compile` summary. Editing arrives with A3/A4. */
export function ConstraintsPane() {
  const doc = useProject((s) => s.doc);
  const compile = useAnalysis((s) => s.compile);
  const r = compile.result;

  return (
    <Pane area="constraints" title="Constraints" shortcut="Alt+3">
      {doc ? (
        <>
          <h3 style={{ margin: '0 0 4px', fontSize: 13 }}>Constraints</h3>
          {(doc.constraints ?? []).length === 0 ? (
            <p className="placeholder">No constraints.</p>
          ) : (
            <ul aria-label="Constraints" data-testid="constraint-list">
              {(doc.constraints ?? []).map((c, i) => (
                <li key={`${i}-${c}`}>
                  <code>{c}</code>
                </li>
              ))}
            </ul>
          )}
          {(doc.parameters ?? []).length > 0 && (
            <>
              <h3 style={{ margin: '8px 0 4px', fontSize: 13 }}>Parameters</h3>
              <ul aria-label="Parameters">
                {(doc.parameters ?? []).map((p) => (
                  <li key={p.name}>
                    <code>{p.name}</code> in [{p.lower}, {p.upper}]
                    {p.default !== undefined && <> (default {p.default})</>}
                  </li>
                ))}
              </ul>
            </>
          )}
          <ObservationEditor />
          <h3 style={{ margin: '8px 0 4px', fontSize: 13 }}>Model check</h3>
          {r ? (
            <p data-testid="compile-summary">
              Left side {'{'}
              {r.sides.left.join(', ')}
              {'}'}, right side {'{'}
              {r.sides.right.join(', ')}
              {'}'}; {r.sizes.n_response_types} response types, {r.sizes.n_observables} observables.
            </p>
          ) : (
            <p className="placeholder">{compile.pending ? 'Checking…' : 'No model check yet.'}</p>
          )}
          <DiagnosticList diagnostics={compile.diagnostics} label="Model diagnostics" />
          <p className="placeholder">
            Constraint and parameter editing arrive with cards A3 and A4.
          </p>
        </>
      ) : (
        <p className="placeholder">Constraints and sensitivity parameters appear here.</p>
      )}
    </Pane>
  );
}
