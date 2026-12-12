import type { BoundResult } from '../model/types';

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
