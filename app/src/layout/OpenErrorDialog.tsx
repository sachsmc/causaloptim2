import { useEffect, useRef } from 'react';
import { useProject } from '../project/store';

/** Lists why a file could not be opened (JSON syntax, schema or model errors). */
export function OpenErrorDialog() {
  const errors = useProject((s) => s.openErrors);
  const name = useProject((s) => s.openErrorName);
  const dismiss = useProject((s) => s.dismissOpenErrors);

  const closeButton = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!errors) return;
    closeButton.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') dismiss();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [errors, dismiss]);

  if (!errors) return null;
  const shown = errors.slice(0, 20);
  return (
    <div className="dialog-backdrop">
      <div
        className="dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="open-error-title"
        data-testid="open-error"
      >
        <h2 id="open-error-title" style={{ marginTop: 0 }}>
          {name ?? 'The file'} is not a valid causaloptim2 project
        </h2>
        <ul>
          {shown.map((e, i) => (
            <li key={i}>{e.message}</li>
          ))}
        </ul>
        {errors.length > shown.length && <p>…and {errors.length - shown.length} more.</p>}
        <button ref={closeButton} type="button" className="btn btn-primary" onClick={dismiss}>
          Close
        </button>
      </div>
    </div>
  );
}
