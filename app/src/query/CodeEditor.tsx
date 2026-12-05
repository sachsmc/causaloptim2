import { useEffect, useRef } from 'react';
import { basicSetup, EditorView } from 'codemirror';
import { EditorState } from '@codemirror/state';

interface CodeEditorProps {
  value: string;
  onChange(value: string): void;
  ariaLabel: string;
  testId?: string;
}

/**
 * A small CodeMirror 6 wrapper: the query editor (A3) and the constraint editor build on it.
 * The accessible name is set on the editable element, not on the wrapper.
 */
export function CodeEditor({ value, onChange, ariaLabel, testId }: CodeEditorProps) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const onChangeRef = useRef(onChange);
  useEffect(() => {
    onChangeRef.current = onChange;
  });

  useEffect(() => {
    if (!host.current) return;
    const v = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: value,
        extensions: [
          basicSetup,
          EditorView.lineWrapping,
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
    // `value` is only the initial content; later changes arrive through the effect below.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ariaLabel, testId]);

  useEffect(() => {
    const v = view.current;
    if (v && v.state.doc.toString() !== value) {
      v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: value } });
    }
  }, [value]);

  return <div ref={host} className="editor-host" />;
}
