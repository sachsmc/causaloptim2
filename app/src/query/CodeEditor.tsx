import { useEffect, useRef } from 'react';
import { autocompletion } from '@codemirror/autocomplete';
import { linter, lintGutter, type Diagnostic as LintDiagnostic } from '@codemirror/lint';
import { Compartment, EditorState } from '@codemirror/state';
import { basicSetup, EditorView } from 'codemirror';
import type { Diagnostic } from '../engine';
import type { Cobound } from '../model/types';
import { queryCompletionSource } from './complete';
import { queryLanguageExtensions } from './language';

interface CodeEditorProps {
  value: string;
  onChange(value: string): void;
  ariaLabel: string;
  testId?: string;
  /** Current project, for autocomplete (variable names, levels, parameters). */
  doc?: Cobound | null;
  /** Engine diagnostics for this text; shown inline at their spans. */
  diagnostics?: Diagnostic[];
  /** `query` (default) or `constraint`: the quantifier form is constraint-only. */
  kind?: 'query' | 'constraint';
}

/** Map an engine diagnostic (UTF-16 spans, spec/api.md §12) to a lint marker. */
export function toLintDiagnostics(diagnostics: Diagnostic[], docLength: number): LintDiagnostic[] {
  return diagnostics
    .filter((d) => d.span !== null)
    .map((d) => {
      const from = Math.max(0, Math.min(d.span!.start, docLength));
      const to = Math.max(from, Math.min(d.span!.end, docLength));
      return {
        from,
        to,
        severity: d.severity,
        message: `${d.code}: ${d.message}`,
        source: 'engine',
      };
    });
}

/**
 * A CodeMirror 6 editor for query/constraint text (card A3): the Lezer
 * language (highlighting, bracket matching), model-aware autocomplete and
 * inline diagnostics at the engine's spans. The accessible name is set on
 * the editable element, not on the wrapper.
 */
export function CodeEditor({
  value,
  onChange,
  ariaLabel,
  testId,
  doc = null,
  diagnostics = [],
  kind = 'query',
}: CodeEditorProps) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const onChangeRef = useRef(onChange);
  const langCompartment = useRef(new Compartment());
  const diagnosticsRef = useRef(diagnostics);
  useEffect(() => {
    onChangeRef.current = onChange;
  });
  useEffect(() => {
    diagnosticsRef.current = diagnostics;
  }, [diagnostics]);

  useEffect(() => {
    if (!host.current) return;
    const v = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: value,
        extensions: [
          basicSetup,
          EditorView.lineWrapping,
          langCompartment.current.of([
            ...queryLanguageExtensions,
            autocompletion({ override: [queryCompletionSource(doc, kind)] }),
            linter((view) => toLintDiagnostics(diagnosticsRef.current, view.state.doc.length)),
            lintGutter(),
          ]),
          EditorView.contentAttributes.of({
            'aria-label': ariaLabel,
            'aria-multiline': 'true',
            spellcheck: 'false',
            ...(testId ? { 'data-testid': testId } : {}),
          }),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) onChangeRef.current(u.state.doc.toString());
          }),
        ],
      }),
    });
    view.current = v;
    return () => {
      v.destroy();
      view.current = null;
    };
    // `value`, `doc` and `diagnostics` are applied through the effects below;
    // the view itself is created once per accessible name.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ariaLabel, testId]);

  // Reconfigure language/completions/lint when the model or diagnostics change.
  useEffect(() => {
    const v = view.current;
    if (!v) return;
    v.dispatch({
      effects: langCompartment.current.reconfigure([
        ...queryLanguageExtensions,
        autocompletion({ override: [queryCompletionSource(doc, kind)] }),
        linter((view) => toLintDiagnostics(diagnosticsRef.current, view.state.doc.length)),
        lintGutter(),
      ]),
    });
  }, [doc, diagnostics, kind]);

  useEffect(() => {
    const v = view.current;
    if (v && v.state.doc.toString() !== value) {
      v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: value } });
    }
  }, [value]);

  return <div ref={host} className="editor-host" />;
}
