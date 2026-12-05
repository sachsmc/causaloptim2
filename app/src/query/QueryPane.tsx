import { useEffect, useState } from 'react';
import { useAnalysis } from '../analysis/store';
import { getEngine, type Diagnostic } from '../engine';
import { DiagnosticList } from '../layout/DiagnosticList';
import { Pane } from '../layout/Pane';
import { useProject } from '../project/store';
import { CodeEditor } from './CodeEditor';

/** Query editor. Shorthand help, completions and live spans arrive with card A3. */
export function QueryPane() {
  const doc = useProject((s) => s.doc);
  const setQuery = useProject((s) => s.setQuery);
  const expanded = useAnalysis((s) => s.compile.result?.query_expanded);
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

  return (
    <Pane area="query" title="Query" shortcut="Alt+2">
      {doc ? (
        <>
          <CodeEditor value={query} onChange={setQuery} ariaLabel="Query" testId="query-editor" />
          {expanded && expanded !== query && (
            <p>
              Expanded: <code>{expanded}</code>
            </p>
          )}
          <DiagnosticList diagnostics={diagnostics} label="Query diagnostics" />
          <p className="placeholder">
            Query builder, shorthand help and inline error spans arrive with card A3.
          </p>
        </>
      ) : (
        <p className="placeholder">The query of the open project is edited here.</p>
      )}
    </Pane>
  );
}
