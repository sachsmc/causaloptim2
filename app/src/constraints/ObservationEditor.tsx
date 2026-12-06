import { useState } from 'react';
import type { Observation } from '../model/types';
import { useProject } from '../project/store';
import { validateCobound } from '../project/validate';

/** A deliberately small JSON editor, preserving all observation fields unless applied. */
export function ObservationEditor() {
  const doc = useProject((s) => s.doc);
  const target = useProject((s) => s.target);
  if (!doc) return null;
  const current = JSON.stringify(doc.observation ?? { regime: 'joint' }, null, 2);
  return <Editor key={`${target?.name ?? ''}:${target?.path ?? ''}:${current}`} current={current} />;
}

function Editor({ current }: { current: string }) {
  const doc = useProject((s) => s.doc);
  const [draft, setDraft] = useState(current);
  const [upgrade, setUpgrade] = useState(false);
  const [errors, setErrors] = useState<string[]>([]);

  if (!doc) return null;

  function apply() {
    let observation: Observation;
    try {
      observation = JSON.parse(draft) as Observation;
    } catch (e) {
      setErrors([`Invalid JSON: ${e instanceof Error ? e.message : String(e)}`]);
      return;
    }
    const state = useProject.getState();
    if (!state.doc) return;
    const candidate = {
      ...state.doc,
      ...(upgrade ? { schema_version: '1.1.0' } : {}),
      observation,
    };
    const issues = validateCobound(candidate);
    if (issues.length) {
      setErrors(issues.map((issue) => `${issue.path || '(document)'}: ${issue.message}`));
      return;
    }
    useProject.setState({ doc: candidate, dirty: true, revision: state.revision + 1 });
    setErrors([]);
  }

  return (
    <details>
      <summary>Observation regime: {doc.observation?.regime ?? 'joint'}</summary>
      <p>Edit the observation object as JSON. Opening a project does not change it.</p>
      <label htmlFor="observation-json">Observation JSON</label>
      <textarea
        id="observation-json"
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        rows={8}
        style={{ width: '100%', fontFamily: 'monospace' }}
      />
      {doc.schema_version.startsWith('1.0.') && (
        <label>
          <input type="checkbox" checked={upgrade} onChange={(e) => setUpgrade(e.target.checked)} />{' '}
          Upgrade project format to 1.1.0
        </label>
      )}
      <p>
        <button type="button" onClick={apply}>
          Apply observation
        </button>
      </p>
      {errors.length > 0 && (
        <div role="alert">
          <p>Observation not applied:</p>
          <ul>
            {errors.map((error, i) => (
              <li key={i}>{error}</li>
            ))}
          </ul>
        </div>
      )}
    </details>
  );
}
