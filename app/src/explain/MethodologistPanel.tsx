import { useState } from 'react';
import { getEngine, type ExplainData } from '../engine';
import type { BoundResult, Cobound } from '../model/types';
import { alpha, lp, pMatrix, rhsText } from './explainData';
import { zipStore } from './zip';

/**
 * Methodologist panel (proposal §3.5, decision D11): the intermediates
 * (P, α, the LP) as CSV/JSON, the LP as cdd `.ine` / MPS / CPLEX LP through
 * the engine's `export`, and a project + results bundle (zip) with
 * provenance. P/α/LP CSV/JSON are rendered client-side from the engine's
 * `explain_data`; `.ine`/MPS/LP come from the engine so the exported `.ine`
 * is exactly what co-poly would consume.
 */

interface Current {
  name: string;
  text: string;
  mime: string;
  filename: string;
}

function csvCell(v: string): string {
  return /[",\n]/.test(v) ? `"${v.replaceAll('"', '""')}"` : v;
}

export function pToCsv(d: ExplainData): string {
  const p = pMatrix(d);
  if (!p) throw new Error('the engine did not return the P matrix');
  const ones = new Set(p.entries.map(([i, j]) => `${i},${j}`));
  const lines: string[] = [[csvCell(''), ...p.col_names.map(csvCell)].join(',')];
  for (let i = 0; i < p.row_names.length; i++) {
    lines.push(
      [
        csvCell(p.row_names[i] ?? ''),
        ...p.col_names.map((_, j) => (ones.has(`${i},${j}`) ? '1' : '0')),
      ].join(','),
    );
  }
  return lines.join('\n') + '\n';
}

export function alphaToCsv(d: ExplainData): string {
  const a = alpha(d);
  if (!a) throw new Error('the engine did not return α');
  const lines = ['response_type,alpha', `# constant,${a.constant}`];
  a.column_names.forEach((name, i) => lines.push(`${csvCell(name)},${a.alpha[i] ?? ''}`));
  return lines.join('\n') + '\n';
}

export function lpToCsv(d: ExplainData): string {
  const l = lp(d);
  if (!l) throw new Error('the engine did not return the LP');
  const lines: string[] = [
    '# A_eq q = b_eq',
    [csvCell('row'), ...l.variable_names.map(csvCell), csvCell('rhs')].join(','),
  ];
  l.A_eq.forEach((row, i) => {
    lines.push(
      [
        csvCell(l.row_names?.eq[i] ?? String(i)),
        ...row,
        csvCell(rhsText(l.b_eq[i] as string)),
      ].join(','),
    );
  });
  lines.push('# A_ineq q <= b_ineq');
  l.A_ineq.forEach((row, i) => {
    lines.push(
      [
        csvCell(l.row_names?.ineq[i] ?? String(i)),
        ...row,
        csvCell(rhsText(l.b_ineq[i] as string)),
      ].join(','),
    );
  });
  return lines.join('\n') + '\n';
}

function downloadBytes(bytes: Uint8Array, name: string, mime: string) {
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: mime }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.click();
  URL.revokeObjectURL(url);
}

export function MethodologistPanel({
  doc,
  result,
  dataProbabilities,
}: {
  doc: Cobound;
  result: BoundResult;
  /** Probabilities at the user's data (from DataPane), for numeric MPS/LP export. */
  dataProbabilities: Record<string, string> | null;
}) {
  const [current, setCurrent] = useState<Current | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [side, setSide] = useState<'lower' | 'upper'>('lower');

  async function explain(): Promise<ExplainData | null> {
    const res = await getEngine().explainData(doc, ['p_matrix', 'alpha', 'lp']);
    if (!res.ok || !res.result) {
      setError(res.diagnostics[0]?.message ?? 'explain_data failed.');
      return null;
    }
    return res.result;
  }

  function show(name: string, text: string, mime: string, filename: string) {
    setError(null);
    setNotice(null);
    setCurrent({ name, text, mime, filename });
  }

  async function clientExport(
    kind: 'p-csv' | 'p-json' | 'alpha-csv' | 'alpha-json' | 'lp-csv' | 'lp-json',
  ) {
    setError(null);
    setNotice(null);
    const d = await explain();
    if (!d) return;
    try {
      const p = pMatrix(d);
      const a = alpha(d);
      const l = lp(d);
      if (kind === 'p-csv') show('P (CSV)', pToCsv(d), 'text/csv', 'P.csv');
      else if (kind === 'p-json')
        show('P (JSON)', JSON.stringify(p, null, 2) + '\n', 'application/json', 'P.json');
      else if (kind === 'alpha-csv') show('α (CSV)', alphaToCsv(d), 'text/csv', 'alpha.csv');
      else if (kind === 'alpha-json')
        show('α (JSON)', JSON.stringify(a, null, 2) + '\n', 'application/json', 'alpha.json');
      else if (kind === 'lp-csv') show('LP (CSV)', lpToCsv(d), 'text/csv', 'lp.csv');
      else show('LP (JSON)', JSON.stringify(l, null, 2) + '\n', 'application/json', 'lp.json');
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  async function engineExport(format: 'cdd_ine' | 'mps' | 'lp') {
    setError(null);
    setNotice(null);
    const options: Record<string, unknown> = { side };
    if (format === 'mps' || format === 'lp') {
      if (!dataProbabilities) {
        setError(
          'Numeric MPS/LP export needs probabilities at your data: enter or upload data and evaluate first.',
        );
        return;
      }
      options.at = dataProbabilities;
    }
    const res = await getEngine().export({ model: doc }, format, options);
    if (res.ok && res.result) {
      show(`LP (${format})`, res.result.text, res.result.mime, res.result.filename);
    } else {
      setError(res.diagnostics[0]?.message ?? `LP export as ${format} failed.`);
    }
  }

  async function bundle() {
    setError(null);
    setNotice(null);
    const d = await explain();
    if (!d) return;
    try {
      const files: { name: string; text: string }[] = [
        { name: 'project.cobound', text: JSON.stringify(doc, null, 2) + '\n' },
        { name: 'results.json', text: JSON.stringify(result, null, 2) + '\n' },
        { name: 'P.csv', text: pToCsv(d) },
        { name: 'P.json', text: JSON.stringify(pMatrix(d), null, 2) + '\n' },
        { name: 'alpha.csv', text: alphaToCsv(d) },
        { name: 'alpha.json', text: JSON.stringify(alpha(d), null, 2) + '\n' },
        { name: 'lp.csv', text: lpToCsv(d) },
        { name: 'lp.json', text: JSON.stringify(lp(d), null, 2) + '\n' },
      ];
      // The dual H-representation as cdd .ine (both sides), straight from the engine.
      for (const s of ['lower', 'upper'] as const) {
        const res = await getEngine().export({ model: doc }, 'cdd_ine', { side: s });
        if (res.ok && res.result) files.push({ name: `problem-${s}.ine`, text: res.result.text });
      }
      const versionRes = await getEngine().version();
      const provenance = {
        exported_at: new Date().toISOString(),
        engine: result.provenance.engine,
        engine_version: result.provenance.engine_version,
        running_engine_version: versionRes.ok ? versionRes.result?.engine_version : null,
        model_hash: result.provenance.model_hash,
        query: result.query_expanded ?? result.query,
        constraints: result.constraints ?? [],
        sharpness: result.sharpness.label,
        backend: result.provenance.backend ?? null,
        options: result.provenance.options ?? null,
        files: files.map((f) => f.name),
      };
      files.push({ name: 'provenance.json', text: JSON.stringify(provenance, null, 2) + '\n' });
      const bytes = zipStore(files);
      downloadBytes(bytes, 'causaloptim2-bundle.zip', 'application/zip');
      setNotice(`Bundle downloaded (${files.length} files, with provenance.json).`);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  const btn = (label: string, testId: string, run: () => void) => (
    <button
      key={testId}
      type="button"
      className="btn"
      style={{ margin: '2px 4px 2px 0' }}
      onClick={run}
      data-testid={testId}
    >
      {label}
    </button>
  );

  return (
    <section aria-label="Methodologist panel" data-testid="methodologist">
      <h3 style={{ margin: '12px 0 4px', fontSize: 13 }}>Methodologist panel</h3>
      <p className="placeholder">
        Intermediates for method work: P, α and the LP as CSV/JSON, the LP as cdd <code>.ine</code>
        /MPS/CPLEX LP, and a project + results bundle with provenance.
      </p>
      <div role="group" aria-label="Intermediates">
        {btn('P CSV', 'methodologist-p-csv', () => void clientExport('p-csv'))}
        {btn('P JSON', 'methodologist-p-json', () => void clientExport('p-json'))}
        {btn('α CSV', 'methodologist-alpha-csv', () => void clientExport('alpha-csv'))}
        {btn('α JSON', 'methodologist-alpha-json', () => void clientExport('alpha-json'))}
        {btn('LP CSV', 'methodologist-lp-csv', () => void clientExport('lp-csv'))}
        {btn('LP JSON', 'methodologist-lp-json', () => void clientExport('lp-json'))}
      </div>
      <div role="group" aria-label="LP files">
        <label>
          Side{' '}
          <select
            value={side}
            onChange={(e) => setSide(e.target.value as 'lower' | 'upper')}
            data-testid="methodologist-side"
          >
            <option value="lower">lower</option>
            <option value="upper">upper</option>
          </select>
        </label>{' '}
        {btn('LP .ine', 'methodologist-lp-ine', () => void engineExport('cdd_ine'))}
        {btn('LP MPS', 'methodologist-lp-mps', () => void engineExport('mps'))}
        {btn('LP (CPLEX)', 'methodologist-lp-lp', () => void engineExport('lp'))}
        {btn('Project + results bundle', 'methodologist-bundle', () => void bundle())}
      </div>
      {error && (
        <p role="alert" data-testid="methodologist-error">
          {error}
        </p>
      )}
      {current && (
        <div>
          <p>
            {current.name} · <code>{current.filename}</code>{' '}
            <button
              type="button"
              className="btn"
              onClick={() =>
                downloadBytes(
                  new TextEncoder().encode(current.text),
                  current.filename,
                  current.mime,
                )
              }
              data-testid="methodologist-download"
            >
              Download
            </button>
          </p>
          <textarea
            data-testid="methodologist-output"
            data-format={current.filename}
            readOnly
            value={current.text}
            rows={10}
            style={{ width: '100%' }}
            aria-label={`${current.name} export output`}
          />
        </div>
      )}
      {notice && <p role="status">{notice}</p>}
    </section>
  );
}
