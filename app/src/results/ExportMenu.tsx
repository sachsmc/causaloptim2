import { useState } from 'react';
import { getEngine, type ExportFormat } from '../engine';
import type { BoundResult } from '../model/types';

const FORMATS: { format: ExportFormat; label: string }[] = [
  { format: 'latex', label: 'LaTeX' },
  { format: 'markdown', label: 'Markdown' },
  { format: 'text', label: 'Text' },
  { format: 'json', label: 'JSON' },
  { format: 'r', label: 'R' },
  { format: 'python', label: 'Python' },
  { format: 'js', label: 'JavaScript' },
  { format: 'stan', label: 'Stan' },
  { format: 'julia', label: 'Julia' },
];

interface ExportState {
  format: ExportFormat;
  text: string;
  mime: string;
  filename: string;
}

/** Export menu: every B1 format, with copy and download of the engine output. */
export function ExportMenu({ result }: { result: BoundResult }) {
  const [current, setCurrent] = useState<ExportState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  async function run(format: ExportFormat) {
    setError(null);
    setNotice(null);
    const res = await getEngine().export({ bounds: result }, format);
    if (res.ok && res.result) {
      setCurrent({ format, ...res.result });
    } else {
      setCurrent(null);
      setError(res.diagnostics[0]?.message ?? `Export as ${format} failed.`);
    }
  }

  async function copy() {
    if (!current) return;
    try {
      await navigator.clipboard.writeText(current.text);
      setNotice(`${current.format} export copied to the clipboard.`);
    } catch {
      setNotice('The clipboard is not available in this context; select the text to copy it.');
    }
  }

  function download() {
    if (!current) return;
    const url = URL.createObjectURL(new Blob([current.text], { type: current.mime }));
    const a = document.createElement('a');
    a.href = url;
    a.download = current.filename;
    a.click();
    URL.revokeObjectURL(url);
  }

  return (
    <section aria-label="Exports" data-testid="exports">
      <h3 style={{ margin: '12px 0 4px', fontSize: 13 }}>Export</h3>
      <div role="group" aria-label="Export formats">
        {FORMATS.map(({ format, label }) => (
          <button
            key={format}
            type="button"
            className="btn"
            style={{ margin: '2px 4px 2px 0' }}
            onClick={() => void run(format)}
            data-testid={`export-${format}`}
          >
            {label}
          </button>
        ))}
      </div>
      {error && (
        <p role="alert" data-testid="export-error">
          {error}
        </p>
      )}
      {current && (
        <div>
          <p>
            {current.format} · <code>{current.filename}</code>{' '}
            <button
              type="button"
              className="btn"
              onClick={() => void copy()}
              data-testid="export-copy"
            >
              Copy
            </button>{' '}
            <button type="button" className="btn" onClick={download} data-testid="export-download">
              Download
            </button>
          </p>
          <textarea
            data-testid="export-output"
            data-format={current.format}
            readOnly
            value={current.text}
            rows={10}
            style={{ width: '100%' }}
            aria-label={`${current.format} export output`}
          />
          {notice && <p role="status">{notice}</p>}
        </div>
      )}
    </section>
  );
}
