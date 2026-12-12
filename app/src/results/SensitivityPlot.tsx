import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { getEngine, type ParameterGridPoint } from '../engine';
import { add, div, formatQ, mul, parseQ, q, toNumber } from '../model/rational';
import type { BoundResult } from '../model/types';
import { defaultProbabilities } from './probs';

const N_POINTS = 11;
const W = 340;
const H = 190;
const PAD = 28;

/** Grid values from `lo` to `hi` inclusive, exact rationals (N_POINTS of them). */
export function gridValues(lo: string, hi: string, n: number = N_POINTS): string[] {
  const a = parseQ(lo);
  const b = parseQ(hi);
  const out: string[] = [];
  for (let i = 0; i < n; i++) {
    const v = add(a, div(mul(q(BigInt(i)), add(b, q(-a.num, a.den))), q(BigInt(n - 1))));
    out.push(formatQ(v));
  }
  return out;
}

function segments(points: ParameterGridPoint[], pick: (p: ParameterGridPoint) => number | null) {
  const runs: { x: number; y: number }[][] = [];
  let cur: { x: number; y: number }[] = [];
  points.forEach((p, i) => {
    const y = pick(p);
    if (y === null) {
      if (cur.length) runs.push(cur);
      cur = [];
    } else cur.push({ x: i, y });
  });
  if (cur.length) runs.push(cur);
  return runs;
}

/**
 * Bounds vs δ (first declared parameter). The plot uses the user's data
 * (entered probabilities, or the CSV/counts empirical distribution reported
 * via `dataProbabilities`) when available — at the uniform default the
 * defiers bound is flat, so only user data shows real δ structure — and
 * falls back to the default probabilities otherwise, labelling which was
 * used. Infeasible grid points are gaps — never interpolated across.
 */
export function SensitivityPlot({
  result,
  dataProbabilities,
}: {
  result: BoundResult;
  dataProbabilities: Record<string, string> | null;
}) {
  const paramName = Object.keys(result.parameters ?? {})[0];
  const [points, setPoints] = useState<ParameterGridPoint[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [probs, setProbs] = useState<Record<string, string> | null>(null);
  const [probsOrigin, setProbsOrigin] = useState<'data' | 'default'>('default');

  const compute = useCallback(async () => {
    if (!paramName) return;
    const range = result.parameters?.[paramName];
    if (!range) return;
    const p = dataProbabilities ?? defaultProbabilities(result);
    setProbs(p);
    setProbsOrigin(dataProbabilities ? 'data' : 'default');
    setError(null);
    const grid = gridValues(range.lower, range.upper).map((v) => ({ [paramName]: v }));
    const res = await getEngine().evaluateParameterGrid(result, p, grid, true);
    if (res.ok && res.result) setPoints(res.result.points);
    else {
      setPoints(null);
      setError(res.diagnostics[0]?.message ?? 'The sensitivity grid failed.');
    }
  }, [result, paramName, dataProbabilities]);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      if (!paramName) return;
      const range = result.parameters?.[paramName];
      if (!range) return;
      const p = dataProbabilities ?? defaultProbabilities(result);
      const grid = gridValues(range.lower, range.upper).map((v) => ({ [paramName]: v }));
      const res = await getEngine().evaluateParameterGrid(result, p, grid, true);
      if (cancelled) return;
      setProbs(p);
      setProbsOrigin(dataProbabilities ? 'data' : 'default');
      if (res.ok && res.result) setPoints(res.result.points);
      else {
        setPoints(null);
        setError(res.diagnostics[0]?.message ?? 'The sensitivity grid failed.');
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [result, paramName, dataProbabilities]);

  if (!paramName) return null;
  const range = result.parameters?.[paramName];
  const numeric = (x: string | number): number => (typeof x === 'number' ? x : toNumber(parseQ(x)));

  let body: ReactNode = <p>Computing the sensitivity grid…</p>;
  if (error) body = <p role="alert">{error}</p>;
  if (points) {
    const ok = points.filter((p) => p.result);
    const ys = ok.flatMap((p) => [numeric(p.result?.lower ?? 0), numeric(p.result?.upper ?? 0)]);
    const yMin = Math.min(...ys, 0);
    const yMax = Math.max(...ys, 0);
    const span = yMax - yMin || 1;
    const X = (i: number) => PAD + (i / (points.length - 1)) * (W - 2 * PAD);
    const Y = (v: number) => H - PAD - ((v - yMin) / span) * (H - 2 * PAD);
    const lowerRuns = segments(points, (p) => (p.result ? Y(numeric(p.result.lower)) : null));
    const upperRuns = segments(points, (p) => (p.result ? Y(numeric(p.result.upper)) : null));
    const toPath = (run: { x: number; y: number }[]) =>
      run
        .map((pt, i) => `${i === 0 ? 'M' : 'L'} ${X(pt.x).toFixed(1)} ${pt.y.toFixed(1)}`)
        .join(' ');
    body = (
      <svg
        width={W}
        height={H}
        role="img"
        aria-label={`Bounds versus ${paramName}`}
        data-testid="sensitivity-plot"
      >
        {/* gap markers for infeasible points */}
        {points.map(
          (p, i) =>
            !p.result && (
              <text
                key={i}
                x={X(i)}
                y={H - 6}
                textAnchor="middle"
                fontSize={10}
                data-testid={`sensitivity-gap-${i}`}
              >
                ✕
              </text>
            ),
        )}
        {lowerRuns.map((run, i) => (
          <path
            key={`l${i}`}
            d={toPath(run)}
            fill="none"
            stroke="var(--info, #1d4ed8)"
            strokeWidth={2}
            data-testid={i === 0 ? 'sensitivity-lower' : undefined}
          />
        ))}
        {upperRuns.map((run, i) => (
          <path
            key={`u${i}`}
            d={toPath(run)}
            fill="none"
            stroke="var(--danger, #b91c1c)"
            strokeWidth={2}
            data-testid={i === 0 ? 'sensitivity-upper' : undefined}
          />
        ))}
        {points.map(
          (p, i) =>
            p.result && (
              <circle
                key={i}
                cx={X(i)}
                cy={Y(numeric(p.result.lower))}
                r={2.5}
                fill="var(--info, #1d4ed8)"
              />
            ),
        )}
        <text x={W / 2} y={H - 6} textAnchor="middle" fontSize={11}>
          {paramName} ∈ [{range?.lower}, {range?.upper}]
        </text>
        <text x={8} y={14} fontSize={11}>
          {yMax.toFixed(2)}
        </text>
        <text x={8} y={H - PAD + 4} fontSize={11}>
          {yMin.toFixed(2)}
        </text>
      </svg>
    );
  }

  return (
    <section aria-label="Sensitivity" data-testid="sensitivity">
      <h3 style={{ margin: '12px 0 4px', fontSize: 13 }}>
        Sensitivity: bounds vs {paramName}
        <button
          type="button"
          className="btn"
          style={{ marginLeft: 8 }}
          onClick={() => void compute()}
          data-testid="sensitivity-recompute"
        >
          Recompute
        </button>
      </h3>
      {body}
      {points && (
        <table className="data" data-testid="sensitivity-table">
          <thead>
            <tr>
              <th>{paramName}</th>
              <th>Lower</th>
              <th>Upper</th>
            </tr>
          </thead>
          <tbody>
            {points.map((p, i) => (
              <tr key={i}>
                <td>{gridValues(range?.lower ?? '0', range?.upper ?? '1')[i]}</td>
                <td>{p.result ? String(p.result.lower) : `infeasible (${p.error?.code})`}</td>
                <td>{p.result ? String(p.result.upper) : '—'}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {probs && (
        <p className="placeholder" data-testid="sensitivity-probs-origin">
          Probabilities:{' '}
          {probsOrigin === 'data'
            ? 'your data'
            : 'uniform within each conditioning stratum (default)'}
          .
        </p>
      )}
    </section>
  );
}
