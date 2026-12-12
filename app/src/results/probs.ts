import type { BoundResult, ObservableInfo } from '../model/types';
import { formatQ, q } from '../model/rational';
import type { CsvData } from './csv';

/**
 * A valid default distribution over the observables: uniform within each
 * conditioning stratum (same `given` + intervention). Used for the δ plot
 * and for witnesses when the user has not entered data yet.
 */
export function defaultProbabilities(bounds: BoundResult): Record<string, string> {
  const groups = new Map<string, string[]>();
  for (const [sym, o] of Object.entries(bounds.observables)) {
    const key = JSON.stringify([o.given, o.do ?? {}]);
    const list = groups.get(key) ?? [];
    list.push(sym);
    groups.set(key, list);
  }
  const out: Record<string, string> = {};
  for (const list of groups.values()) {
    for (const sym of list) out[sym] = `1/${list.length}`;
  }
  return out;
}

/**
 * Observable probabilities from a cell table (individual rows or counts):
 * n(event and given) / n(given), in exact rationals. This mirrors the mock
 * engine's `probsFromCounts` and the engine's `probabilities_from_counts`:
 * the engine JSON has no "observable probabilities from a CSV" call, so the
 * client derives them for the certificates witness and the δ plot. Returns
 * null for interventional observables (`do(...)`), which observational
 * counts cannot estimate.
 */
export function empiricalProbabilities(
  observables: Record<string, ObservableInfo>,
  table: CsvData,
): Record<string, string> | null {
  for (const o of Object.values(observables)) {
    if (Object.keys(o.do ?? {}).length > 0) return null;
  }
  const n = table.variables.length;
  const total = (cond: Record<string, number>): bigint => {
    let t = 0n;
    for (const row of table.rows) {
      if (Object.entries(cond).every(([v, lv]) => row[table.variables.indexOf(v)] === lv)) {
        t += BigInt(table.counts ? (row[n] as number) : 1);
      }
    }
    return t;
  };
  const out: Record<string, string> = {};
  for (const [sym, o] of Object.entries(observables)) {
    const denom = total(o.given);
    if (denom === 0n) return null;
    out[sym] = formatQ(q(total({ ...o.given, ...o.event }), denom));
  }
  return out;
}

/** A manual counts entry, as the engine's `counts` input (joint cells). */
export interface ManualCounts {
  variables: string[];
  rows: number[][];
}

/**
 * Builds the engine `counts` input from per-observable counts, when the
 * observables are exactly the joint cells: every observable's event ∪ given
 * covers the same variable set and there is no intervention. Returns null
 * when the observables are not joint cells (then counts are normalised
 * within each stratum client-side and sent as probabilities instead).
 */
export function manualCountsAsCells(
  observables: Record<string, ObservableInfo>,
  counts: Record<string, string>,
): ManualCounts | null {
  const entries = Object.entries(observables);
  const varSet = new Set<string>();
  for (const [, o] of entries) {
    if (Object.keys(o.do ?? {}).length > 0) return null;
    for (const v of [...Object.keys(o.event), ...Object.keys(o.given)]) varSet.add(v);
    if (Object.keys(o.event).length === 0) return null;
  }
  const variables = [...varSet].sort();
  const rows: number[][] = [];
  for (const [sym, o] of entries) {
    const cell: Record<string, number> = { ...o.given, ...o.event };
    if (Object.keys(cell).length !== variables.length) return null;
    const raw = counts[sym]?.trim();
    if (!raw || !/^\d+$/.test(raw)) return null;
    rows.push([...variables.map((v) => cell[v] as number), parseInt(raw, 10)]);
  }
  return { variables, rows };
}

/**
 * Normalises per-observable counts within each conditioning stratum
 * (same `given` + intervention) into probabilities, for observables that are
 * not joint cells. Counts are non-negative integers; a zero stratum total
 * gives probability `0` for its cells.
 */
export function manualCountsAsProbabilities(
  observables: Record<string, ObservableInfo>,
  counts: Record<string, string>,
): Record<string, string> | null {
  const groups = new Map<string, { sym: string; value: bigint }[]>();
  for (const [sym, o] of Object.entries(observables)) {
    const raw = counts[sym]?.trim();
    if (!raw || !/^\d+$/.test(raw)) return null;
    const key = JSON.stringify([o.given, o.do ?? {}]);
    const list = groups.get(key) ?? [];
    list.push({ sym, value: BigInt(raw) });
    groups.set(key, list);
  }
  const out: Record<string, string> = {};
  for (const list of groups.values()) {
    const total = list.reduce((s, e) => s + e.value, 0n);
    for (const e of list) {
      out[e.sym] = formatQ(total === 0n ? q(0n) : q(e.value, total));
    }
  }
  return out;
}
