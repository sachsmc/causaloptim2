import { useEffect, useState } from 'react';
import { getEngine, type Diagnostic, type ExplainData } from '../engine';
import { DiagnosticList } from '../layout/DiagnosticList';
import { Pane } from '../layout/Pane';
import { useProject } from '../project/store';
import { useExplain } from './store';

/**
 * Explain drawer: the engine's `explain_data` (response types, P matrix, LP, term map) with
 * citations to the propositions and Lean theorems. The full views arrive with card A5.
 */
export function ExplainDrawer() {
  const setOpen = useExplain((s) => s.setOpen);
  const doc = useProject((s) => s.doc);
  const [data, setData] = useState<ExplainData | null>(null);
  const [diagnostics, setDiagnostics] = useState<Diagnostic[]>([]);

  useEffect(() => {
    if (!doc) return;
    let live = true;
    void getEngine()
      .explainData(doc, ['response_types', 'term_map'], { max_rows: 50, max_cols: 50 })
      .then((res) => {
        if (!live) return;
        setData(res.ok ? (res.result ?? null) : null);
        setDiagnostics(res.diagnostics);
      });
    return () => {
      live = false;
    };
  }, [doc]);

  return (
    <Pane
      area="explain"
      title="Explain"
      shortcut="Alt+5"
      actions={
        <button
          type="button"
          className="btn"
          onClick={() => setOpen(false)}
          data-testid="close-explain"
        >
          Close
        </button>
      }
    >
      {!doc && <p className="placeholder">Open a project to see how its bounds are derived.</p>}
      {doc && (
        <>
          {data?.response_types && (
            <>
              <h3 style={{ margin: '0 0 4px', fontSize: 13 }}>Response types</h3>
              <table className="data" data-testid="response-types">
                <thead>
                  <tr>
                    {data.response_types.columns.map((c) => (
                      <th key={c} scope="col">
                        {c}
                      </th>
                    ))}
                    <th scope="col">label</th>
                  </tr>
                </thead>
                <tbody>
                  {data.response_types.rows.map((row, i) => (
                    <tr key={i}>
                      {row.map((cell, j) => (
                        <td key={j}>{cell}</td>
                      ))}
                      <td>{data.response_types?.labels[i] ?? ''}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          )}
          {data && data.citations.length > 0 && (
            <>
              <h3 style={{ margin: '8px 0 4px', fontSize: 13 }}>Why this is valid</h3>
              <ul aria-label="Citations">
                {data.citations.map((c) => (
                  <li key={`${c.step}-${c.theorem}`}>
                    {c.proposition} (<code>{c.theorem}</code>)
                  </li>
                ))}
              </ul>
            </>
          )}
          <DiagnosticList diagnostics={diagnostics} label="Explain diagnostics" />
          <p className="placeholder">P matrix, LP and dual-vertex views arrive with card A5.</p>
        </>
      )}
    </Pane>
  );
}
