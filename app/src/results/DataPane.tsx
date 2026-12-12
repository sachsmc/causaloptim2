import { useState } from 'react';
import { getEngine, type EvaluateRow } from '../engine';
import type { BoundResult } from '../model/types';
import { symbolText } from './formatTerm';
import { mulberry32, parseCsv, percentile, resampleRows, type CsvData } from './csv';

interface Props {
  result: BoundResult;
  /** Reports the last evaluated probabilities (for the certificates witness). */
  onData?: (at: Record<string, string> | null) => void;
}

/** "Use my data": probabilities or counts, or a CSV upload; evaluation, active
 *  terms, testable-implication flags, and optional bootstrap intervals. */
export function DataPane({ result, onData }: Props) {
  const symbols = Object.keys(result.observables).sort();
  const paramNames = Object.keys(result.parameters ?? {});
  const [probs, setProbs] = useState<Record<string, string>>({});
  const [params, setParams] = useState<Record<string, string>>({});
  const [csv, setCsv] = useState<CsvData | null>(null);
  const [csvName, setCsvName] = useState('');
  const [csvError, setCsvError] = useState<string | null>(null);
  const [row, setRow] = useState<EvaluateRow | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [useBootstrap, setUseBootstrap] = useState(false);
  const [bootB, setBootB] = useState('200');
  const [bootSeed, setBootSeed] = useState('1');
  const [boot, setBoot] = useState<string | null>(null);

  async function onFile(file: File | undefined) {
    setCsvError(null);
    setRow(null);
    setBoot(null);
    if (!file) return;
    try {
      const data = parseCsv(await file.text());
      setCsv(data);
      setCsvName(file.name);
    } catch (e) {
      setCsv(null);
      setCsvError(e instanceof Error ? e.message : String(e));
    }
  }

  function collectProbabilities(): Record<string, string> | null {
    if (csv) return null; // rows mode: probabilities are derived by the engine
    const out: Record<string, string> = {};
    for (const sym of symbols) {
      const v = probs[sym]?.trim();
      if (!v) return null;
      out[sym] = v;
    }
    return out;
  }

  async function evaluate() {
    setError(null);
    setRow(null);
    setBoot(null);
    setBusy(true);
    try {
      if (paramNames.length > 0) {
        const p = collectProbabilities();
        if (!p)
          throw new Error(
            'Enter every probability (CSV is not supported for parameterized results).',
          );
        const missing = paramNames.filter((n) => !params[n]?.trim());
        if (missing.length) throw new Error(`Missing parameter value(s): ${missing.join(', ')}`);
        const res = await getEngine().evaluateWithParameters(result, p, params, true);
        if (!res.ok || !res.result)
          throw new Error(res.diagnostics[0]?.message ?? 'Evaluation failed.');
        setRow(res.result);
        onData?.(p);
        return;
      }
      if (csv) {
        const res = await getEngine().evaluate(result, { rows: csv }, true);
        if (!res.ok || !res.result?.rows[0]) {
          throw new Error(res.diagnostics[0]?.message ?? 'Evaluation failed.');
        }
        setRow(res.result.rows[0]);
        onData?.(null);
        if (useBootstrap) {
          const B = parseInt(bootB, 10);
          const seed = parseInt(bootSeed, 10);
          if (!Number.isInteger(B) || B < 10 || !Number.isInteger(seed)) {
            throw new Error('Bootstrap needs B ≥ 10 and an integer seed.');
          }
          const rng = mulberry32(seed);
          const lowers: number[] = [];
          const uppers: number[] = [];
          for (let i = 0; i < B; i++) {
            const sample = resampleRows(csv, rng);
            const r = await getEngine().evaluate(result, { rows: sample }, false);
            const rr = r.result?.rows[0];
            if (rr) {
              lowers.push(Number(rr.lower));
              uppers.push(Number(rr.upper));
            }
          }
          lowers.sort((a, b) => a - b);
          uppers.sort((a, b) => a - b);
          setBoot(
            `Bootstrap (B=${B}, seed=${seed}): lower [${percentile(lowers, 0.025).toFixed(4)}, ` +
              `${percentile(lowers, 0.975).toFixed(4)}], upper [${percentile(uppers, 0.025).toFixed(4)}, ` +
              `${percentile(uppers, 0.975).toFixed(4)}]`,
          );
        }
        return;
      }
      const p = collectProbabilities();
      if (!p) throw new Error('Enter every probability, or upload a CSV.');
      const res = await getEngine().evaluate(result, { probabilities: p }, true);
      if (!res.ok || !res.result?.rows[0]) {
        throw new Error(res.diagnostics[0]?.message ?? 'Evaluation failed.');
      }
      setRow(res.result.rows[0]);
      onData?.(p);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  const active = (rowField: number | string, activeField?: number[]) =>
    activeField && activeField.length ? activeField.join(', ') : String(rowField);

  return (
    <section aria-label="Use my data" data-testid="use-my-data">
      <h3 style={{ margin: '12px 0 4px', fontSize: 13 }}>Use my data</h3>
      <details open>
        <summary>Probabilities</summary>
        <table className="data">
          <tbody>
            {symbols.map((sym) => (
              <tr key={sym}>
                <th scope="row">
                  <code>{symbolText(result, sym, 'text')}</code>
                </th>
                <td>
                  <input
                    data-testid={`prob-${sym}`}
                    value={probs[sym] ?? ''}
                    onChange={(e) => setProbs((s) => ({ ...s, [sym]: e.target.value }))}
                    aria-label={`Probability ${sym}`}
                    size={10}
                  />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {paramNames.map((name) => (
          <p key={name}>
            <label>
              Parameter {name} ∈ [{result.parameters?.[name]?.lower},{' '}
              {result.parameters?.[name]?.upper}]{' '}
              <input
                data-testid={`param-${name}`}
                value={params[name] ?? ''}
                onChange={(e) => setParams((s) => ({ ...s, [name]: e.target.value }))}
                size={8}
              />
            </label>
          </p>
        ))}
      </details>
      <p>
        <label>
          CSV (columns = variables){' '}
          <input
            type="file"
            accept=".csv,text/csv"
            data-testid="csv-upload"
            onChange={(e) => void onFile(e.target.files?.[0])}
          />
        </label>
      </p>
      {csv && (
        <p data-testid="csv-summary">
          {csvName}: {csv.rows.length} rows, variables {csv.variables.join(', ')}
          <button type="button" className="btn" onClick={() => setCsv(null)}>
            Remove CSV
          </button>
        </p>
      )}
      {csvError && (
        <p role="alert" data-testid="csv-error">
          {csvError}
        </p>
      )}
      <p>
        <label>
          <input
            type="checkbox"
            checked={useBootstrap}
            onChange={(e) => setUseBootstrap(e.target.checked)}
            data-testid="bootstrap-toggle"
            disabled={!csv}
          />{' '}
          Bootstrap intervals (CSV only)
        </label>{' '}
        <label>
          B{' '}
          <input
            data-testid="bootstrap-b"
            value={bootB}
            onChange={(e) => setBootB(e.target.value)}
            size={5}
          />
        </label>{' '}
        <label>
          seed{' '}
          <input
            data-testid="bootstrap-seed"
            value={bootSeed}
            onChange={(e) => setBootSeed(e.target.value)}
            size={5}
          />
        </label>
      </p>
      <p>
        <button
          type="button"
          className="btn btn-primary"
          onClick={() => void evaluate()}
          disabled={busy}
          data-testid="evaluate-data"
        >
          Evaluate
        </button>
      </p>
      {error && (
        <p role="alert" data-testid="evaluation-error">
          {error}
        </p>
      )}
      {row && (
        <div data-testid="evaluation-result">
          <p>
            Lower <strong data-testid="eval-lower">{String(row.lower)}</strong> (term{' '}
            {active(row.lower_term, row.lower_active)}), upper{' '}
            <strong data-testid="eval-upper">{String(row.upper)}</strong> (term{' '}
            {active(row.upper_term, row.upper_active)})
          </p>
          {row.valid ? (
            <p data-testid="evaluation-valid">Valid: no testable implication is violated.</p>
          ) : (
            <p role="alert" data-testid="evaluation-invalid">
              INVALID: violates testable implication(s) #{row.violations.join(', #')} of{' '}
              {result.observable_constraints?.length ?? 0}.
            </p>
          )}
          {boot && <p data-testid="bootstrap-interval">{boot}</p>}
        </div>
      )}
    </section>
  );
}
