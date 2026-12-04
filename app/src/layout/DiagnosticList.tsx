import type { Diagnostic } from '../engine';

const LABEL: Record<Diagnostic['severity'], string> = {
  error: 'Error',
  warning: 'Warning',
  info: 'Note',
};

/** Engine diagnostics (spec/api.md §12), with the severity spelled out for screen readers. */
export function DiagnosticList({
  diagnostics,
  label,
}: {
  diagnostics: Diagnostic[];
  label: string;
}) {
  if (diagnostics.length === 0) return null;
  return (
    <ul className="diagnostics" aria-label={label}>
      {diagnostics.map((d, i) => (
        <li key={`${d.code}-${i}`} className={`sev-${d.severity}`} data-testid="diagnostic">
          <span className="visually-hidden">{LABEL[d.severity]}: </span>
          <code>{d.code}</code> {d.message}
          {d.path && <span className="placeholder"> ({d.path})</span>}
          {d.fix && <div>Fix: {d.fix}</div>}
        </li>
      ))}
    </ul>
  );
}
