import { useEffect, useMemo, useState } from 'react';
import { useAnalysis } from '../analysis/store';
import { getEngine, type Diagnostic } from '../engine';
import { DiagnosticList } from '../layout/DiagnosticList';
import { Pane } from '../layout/Pane';
import { useProject } from '../project/store';
import { Tex } from '../results/Tex';
import { CodeEditor } from './CodeEditor';
import { queryToEnglish, queryToTex } from './preview';
import { ONLY_R_EXPLANATION } from './summarize';
import { TEMPLATES } from './templates';

/**
 * Query editor (card A3): Lezer-highlighted CodeMirror text with model-aware
 * autocomplete, inline diagnostics at the engine's spans, a KaTeX preview
 * with a plain-English reading, the template gallery and the OnlyR badge.
 */
export function QueryPane() {
  const doc = useProject((s) => s.doc);
  const setQuery = useProject((s) => s.setQuery);
  const compile = useAnalysis((s) => s.compile);
  const expanded = compile.result?.query_expanded;
  // Diagnostics belong to the query text they were computed for; stale ones are not shown.
  const [parsed, setParsed] = useState<{ query: string; diagnostics: Diagnostic[] }>({
    query: '',
    diagnostics: [],
  });
  const query = doc?.query ?? '';
  const diagnostics = parsed.query === query ? parsed.diagnostics : [];

  // Debounced `parse` through the engine interface (names resolved against the model).
  useEffect(() => {
    if (!doc || query.trim() === '') return;
    let live = true;
    const t = setTimeout(() => {
      void getEngine()
        .parse(query, 'query', doc)
        .then((res) => {
          if (live) {
            setParsed({
              query,
              diagnostics: res.ok ? (res.result?.diagnostics ?? []) : res.diagnostics,
            });
          }
        });
    }, 250);
    return () => {
      live = false;
      clearTimeout(t);
    };
    // `doc` changes whenever `revision` does; depend on the strings that matter.
  }, [doc, query]);

  const tex = useMemo(() => queryToTex(query), [query]);
  const english = useMemo(() => queryToEnglish(query), [query]);
  const onlyR = compile.result?.only_r ?? null;
  // `compile` fails as a whole with Q120 when OnlyR fails for the drawn
  // partition, so `only_r` is then empty and the verdict lives in the
  // compile diagnostics (the message names the offending probability).
  const q120 = compile.diagnostics.filter((d) => d.code === 'Q120');
  const onlyROffenders =
    onlyR !== null && onlyR.length > 0
      ? onlyR.filter((t) => !t.holds).map((t) => t.term)
      : q120.map((d) => d.message.split(' is not determined')[0] ?? d.message);

  return (
    <Pane area="query" title="Query" shortcut="Alt+2">
      {doc ? (
        <>
          <CodeEditor
            value={query}
            onChange={setQuery}
            ariaLabel="Query"
            testId="query-editor"
            doc={doc}
            diagnostics={diagnostics}
          />
          <DiagnosticList diagnostics={diagnostics} label="Query diagnostics" />
          {tex && english && (
            <div
              className="query-preview"
              data-testid="query-preview"
              // Positive engine-parse signal: the exact query text the
              // engine's `parse` last returned for ('' until it does).
              data-parsed-text={parsed.query === query ? parsed.query : ''}
            >
              <h3 style={{ margin: '8px 0 4px', fontSize: 13 }}>Preview</h3>
              <Tex tex={tex} display />
              <p data-testid="query-english">{english}</p>
            </div>
          )}
          {expanded && expanded !== query && (
            <p>
              Expanded: <code>{expanded}</code>
            </p>
          )}
          <div className="only-r" data-testid="only-r">
            {onlyR && onlyR.length > 0 ? (
              <>
                <span
                  className={`chip ${onlyR.every((t) => t.holds) ? 'chip-sharp' : ''}`}
                  data-testid="only-r-badge"
                  title={ONLY_R_EXPLANATION}
                >
                  {onlyR.every((t) => t.holds) ? 'OnlyR holds' : 'OnlyR fails'}
                </span>
                <details>
                  <summary>What is OnlyR?</summary>
                  <p>{ONLY_R_EXPLANATION}</p>
                  <ul>
                    {onlyR.map((t) => (
                      <li key={t.term}>
                        <code>{t.term}</code>: {t.holds ? 'holds' : 'fails'}
                      </li>
                    ))}
                  </ul>
                </details>
              </>
            ) : q120.length > 0 ? (
              <>
                <span className="chip" data-testid="only-r-badge" title={ONLY_R_EXPLANATION}>
                  OnlyR fails
                </span>
                <details>
                  <summary>What is OnlyR?</summary>
                  <p>{ONLY_R_EXPLANATION}</p>
                  <ul>
                    {onlyROffenders.map((term, i) => (
                      <li key={i}>
                        <code>{term}</code>: fails (Q120)
                      </li>
                    ))}
                  </ul>
                </details>
              </>
            ) : (
              <span className="chip" data-testid="only-r-badge" title={ONLY_R_EXPLANATION}>
                OnlyR: not checked yet
              </span>
            )}
          </div>
          <h3 style={{ margin: '8px 0 4px', fontSize: 13 }}>Templates</h3>
          <ul className="templates" aria-label="Query templates">
            {TEMPLATES.map((template) => {
              const admissible = template.admissible(doc);
              return (
                <li key={template.id}>
                  <button
                    type="button"
                    className="btn"
                    data-testid={`template-${template.id}`}
                    disabled={!admissible.ok}
                    title={admissible.ok ? template.description : admissible.reason}
                    onClick={() => setQuery(template.text(doc))}
                  >
                    {template.label}
                  </button>
                  <span className="placeholder">
                    {admissible.ok ? template.description : admissible.reason}
                  </span>
                </li>
              );
            })}
          </ul>
        </>
      ) : (
        <p className="placeholder">The query of the open project is edited here.</p>
      )}
    </Pane>
  );
}
