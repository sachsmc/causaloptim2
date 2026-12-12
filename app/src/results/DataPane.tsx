import { useState } from 'react';
import { getEngine, type EvaluateInput, type EvaluateRow } from '../engine';
import type { BoundResult } from '../model/types';
import { symbolText } from './formatTerm';
import { mulberry32, parseCsv, percentile, resampleRows, type CsvData } from './csv';
import { empiricalProbabilities, manualCountsAsCells, manualCountsAsProbabilities } from './probs';

interface Props {
  result: BoundResult;
  /** Reports the last evaluated probabilities (for the certificates witness). */
  onData?: (at: Record<string, string> | null) => void;
}

type EntryMode = 'probabilities' | 'counts';

/** Engine input for a CSV table: counts tables go through `counts`, individual rows through `rows`. */
function csvInput(csv: CsvData): EvaluateInput {
  return csv.counts
    ? { counts: { variables: csv.variables, rows: csv.rows } }
    : { rows: { variables: csv.variables, rows: csv.rows } };
}

/** "Use my data": enter probabilities or counts per cell, or upload a CSV
 *  (columns = variables; a trailing count/n/weight column makes it a counts
 *  table); evaluation, active terms, testable-implication and
 *  standard-probability flags, and optional bootstrap intervals. */
export function DataPane({ result, onData }: Props) {
  const symbols = Object.keys(result.observables).sort();
  const paramNames = Object.keys(result.parameters ?? {});
  const [mode, setMode] = useState<EntryMode>('probabilities');
  const [probs, setProbs] = useState<Record<string, string>>({});
  const [counts, setCounts] = useState<Record<string, string>>({});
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
    if (mode === 'probabilities') {
      const out: Record<string, string> = {};
      for (const sym of symbols) {
        const v = probs[sym]?.trim();
        if (!v) return null;
        out[sym] = v;
      }
      return out;
    }
    // Counts mode: joint cells go through the engine's counts input, and the
    // empirical probabilities are what the witness/plot use. Otherwise the
    // counts are normalised within each stratum into probabilities.
    const cells = manualCountsAsCells(result.observables, counts);
    if (cells) {
      return empiricalProbabilities(result.observables, {
        variables: cells.variables,
        counts: true,
        rows: cells.rows,
      });
    }
    return manualCountsAsProbabilities(result.observables, counts);
  }

  async function evaluate() {
    setError(null);
    setRow(null);
    setBoot(null);
    setBusy(true);
    try {
      if (paramNames.length > 0) {
        // Parameterized results need probabilities + parameter values. For a
        // CSV, derive the empirical probabilities client-side.
        const p = csv ? empiricalProbabilities(result.observables, csv) : collectProbabilities();
        if (!p)
          throw new Error(
            'Enter every probability (or count), or upload a CSV whose empirical distribution can be derived.',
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
        const res = await getEngine().evaluate(result, csvInput(csv), true);
        if (!res.ok || !res.result?.rows[0]) {
          throw new Error(res.diagnostics[0]?.message ?? 'Evaluation failed.');
        }
        setRow(res.result.rows[0]);
        // The witness at the data uses the CSV's empirical probabilities,
        // not the uniform default (the engine JSON has no such call).
        onData?.(empiricalProbabilities(result.observables, csv));
        if (useBootstrap) {
          const B = parseInt(bootB, 10);
          const seed = parseInt(bootSeed, 10);
          if (!Number.isInteger(B) || B < 10 || !Number.isInteger(seed)) {
            throw new Error('Bootstrap needs B ≥ 10 and an integer seed.');
          }
          const rng = mulberry32(seed);
          const lowers: number[] = [];
          const uppers: number[] = [];
          let invalid = 0;
          let failed = 0;
          for (let i = 0; i < B; i++) {
            const sample = resampleRows(csv, rng);
            const r = await getEngine().evaluate(result, csvInput(sample), false);
            const rr = r.result?.rows[0];
            if (rr) {
              if (rr.valid) {
                lowers.push(Number(rr.lower));
                uppers.push(Number(rr.upper));
              } else invalid++;
            } else failed++;
          }
          lowers.sort((a, b) => a - b);
          uppers.sort((a, b) => a - b);
          setBoot(
            `Bootstrap (B=${B}, seed=${seed}): ${lowers.length} succeeded, ` +
              `${invalid} invalid, ${failed} failed; lower ` +
              `[${percentile(lowers, 0.025).toFixed(4)}, ${percentile(lowers, 0.975).toFixed(4)}], ` +
              `upper [${percentile(uppers, 0.025).toFixed(4)}, ${percentile(uppers, 0.975).toFixed(4)}]`,
          );
        }
        return;
      }
      if (mode === 'counts') {
        const cells = manualCountsAsCells(result.observables, counts);
        if (cells) {
          const res = await getEngine().evaluate(
            result,
            { counts: { variables: cells.variables, rows: cells.rows } },
            true,
          );
          if (!res.ok || !res.result?.rows[0])
            throw new Error(res.diagnostics[0]?.message ?? 'Evaluation failed.');
          setRow(res.result.rows[0]);
          onData?.(
            empiricalProbabilities(result.observables, {
              variables: cells.variables,
              counts: true,
              rows: cells.rows,
            }),
          );
          return;
        }
        const p = collectProbabilities();
        if (!p) throw new Error('Enter every count, or upload a CSV.');
        const res = await getEngine().evaluate(result, { probabilities: p }, true);
        if (!res.ok || !res.result?.rows[0])
          throw new Error(res.diagnostics[0]?.message ?? 'Evaluation failed.');
        setRow(res.result.rows[0]);
        onData?.(p);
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
  const probViolations = row?.probability_violations ?? [];
  const entries = mode === 'probabilities' ? probs : counts;
  const setEntry = mode === 'probabilities' ? setProbs : setCounts;

  return (
    <section aria-label="Use my data" data-testid="use-my-data">
      <h3 style={{ margin: '12px 0 4px', fontSize: 13 }}>Use my data</h3>
      <details open>
        <summary>{mode === 'probabilities' ? 'Probabilities' : 'Counts'}</summary>
        <p>
          <label>
            <input
              type="radio"
              name="entry-mode"
              checked={mode === 'probabilities'}
              onChange={() => setMode('probabilities')}
              data-testid="entry-mode-probabilities"
            />{' '}
            Probabilities
          </label>{' '}
          <label>
            <input
              type="radio"
              name="entry-mode"
              checked={mode === 'counts'}
              onChange={() => setMode('counts')}
              data-testid="entry-mode-counts"
            />{' '}
            Counts
          </label>
        </p>
        <table className="data">
          <tbody>
            {symbols.map((sym) => (
              <tr key={sym}>
                <th scope="row">
                  <code>{symbolText(result, sym, 'text')}</code>
                </th>
                <td>
                  <input
                    data-testid={`${mode === 'probabilities' ? 'prob' : 'count'}-${sym}`}
                    value={entries[sym] ?? ''}
                    onChange={(e) => setEntry((s) => ({ ...s, [sym]: e.target.value }))}
                    aria-label={`${mode === 'probabilities' ? 'Probability' : 'Count'} ${sym}`}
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
          {csv.counts ? ', counts table' : ''}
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
          {probViolations.length > 0 ? (
            <div role="alert" data-testid="evaluation-probability-violations">
              <p>
                INVALID distribution: not a probability distribution — the bounds above are not
                meaningful.
              </p>
              <ul>
                {probViolations.map((v, i) => (
                  <li key={i}>{v}</li>
                ))}
              </ul>
            </div>
          ) : row.valid ? (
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
