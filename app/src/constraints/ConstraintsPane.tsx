import { useEffect, useState } from 'react';
import { useAnalysis } from '../analysis/store';
import { getEngine, type Diagnostic } from '../engine';
import { DiagnosticList } from '../layout/DiagnosticList';
import { Pane } from '../layout/Pane';
import { useProject } from '../project/store';
import { CodeEditor } from '../query/CodeEditor';
import { summarizeConstraint } from '../query/summarize';
import { ObservationEditor } from './ObservationEditor';

/** One editable constraint: CodeMirror text, engine diagnostics at their
 *  spans, and a plain-language summary of what it restricts. */
function ConstraintRow({
  index,
  text,
  onChange,
  onRemove,
}: {
  index: number;
  text: string;
  onChange(value: string): void;
  onRemove(): void;
}) {
  const doc = useProject((s) => s.doc);
  const [parsed, setParsed] = useState<{ text: string; diagnostics: Diagnostic[] }>({
    text: '',
    diagnostics: [],
  });
  const diagnostics = parsed.text === text ? parsed.diagnostics : [];

  useEffect(() => {
    if (!doc || text.trim() === '') return;
    let live = true;
    const t = setTimeout(() => {
      void getEngine()
        .parse(text, 'constraint', doc)
        .then((res) => {
          if (live) {
            setParsed({
              text,
              diagnostics: res.ok ? (res.result?.diagnostics ?? []) : res.diagnostics,
            });
          }
        });
    }, 250);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [doc, text]);

  return (
    <li className="constraint-row">
      <CodeEditor
        value={text}
        onChange={onChange}
        ariaLabel={`Constraint ${index + 1}`}
        testId={`constraint-editor-${index}`}
        doc={doc}
        diagnostics={diagnostics}
        kind="constraint"
      />
      <p data-testid={`constraint-summary-${index}`}>{summarizeConstraint(text, doc)}</p>
      <DiagnosticList diagnostics={diagnostics} label={`Constraint ${index + 1} diagnostics`} />
      <button
        type="button"
        className="btn"
        data-testid={`constraint-remove-${index}`}
        onClick={onRemove}
      >
        Remove
      </button>
    </li>
  );
}

/** Constraints, parameters and the engine's live `compile` summary (card A3). */
export function ConstraintsPane() {
  const doc = useProject((s) => s.doc);
  const setConstraints = useProject((s) => s.setConstraints);
  const compile = useAnalysis((s) => s.compile);
  const r = compile.result;
  const constraints = doc?.constraints ?? [];

  const update = (index: number, value: string) =>
    setConstraints(constraints.map((c, i) => (i === index ? value : c)));
  const remove = (index: number) => setConstraints(constraints.filter((_, i) => i !== index));

  return (
    <Pane area="constraints" title="Constraints" shortcut="Alt+3">
      {doc ? (
        <>
          <h3 style={{ margin: '0 0 4px', fontSize: 13 }}>Constraints</h3>
          {constraints.length === 0 ? (
            <p className="placeholder">No constraints.</p>
          ) : (
            <ul aria-label="Constraints" data-testid="constraint-list">
              {constraints.map((c, i) => (
                <ConstraintRow
                  key={i}
                  index={i}
                  text={c}
                  onChange={(value) => update(i, value)}
                  onRemove={() => remove(i)}
                />
              ))}
            </ul>
          )}
          <button
            type="button"
            className="btn"
            data-testid="constraint-add"
            onClick={() => setConstraints([...constraints, ''])}
          >
            Add constraint
          </button>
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
        </>
      ) : (
        <p className="placeholder">Constraints and sensitivity parameters appear here.</p>
      )}
    </Pane>
  );
}
