import type { BoundResult, LinearForm, ObservableInfo } from '../../model/types';
import type { EvaluateInput, EvaluateResult, EvaluateRow, Probabilities } from '../types';
import { add, cmp, formatQ, mul, parseQ, q, toNumber, type Q } from '../../model/rational';

// Keep this local until ObservableInfo gains the schema 1.1 optional intervention field.
type InterventionalObservable = ObservableInfo & { do?: Record<string, number> };

/** Canonical display spelling, including an optional intervention (spec/observable-naming.md). */
function observableDisplay(o: InterventionalObservable): string {
  const items = (part: Record<string, number>) =>
    Object.keys(part)
      .sort()
      .map((name) => `${name}=${part[name]}`)
      .join(',');
  const given = items(o.given);
  const intervention = items(o.do ?? {});
  const condition = [given, intervention ? `do(${intervention})` : ''].filter(Boolean).join(',');
  return `p[${items(o.event)}${condition ? `|${condition}` : ''}]`;
}

/** Resolves a user key (identifier or display form) to the identifier of an observable. */
function resolveSymbol(bounds: BoundResult, key: string): string | undefined {
  if (key in bounds.observables) return key;
  const compact = key.replace(/\s+/g, '');
  for (const [sym, info] of Object.entries(bounds.observables)) {
    if (observableDisplay(info) === compact || info.display?.replace(/\s+/g, '') === compact)
      return sym;
  }
  return undefined;
}

function evalForm(form: LinearForm, p: Map<string, Q>): Q {
  let v = parseQ(form.constant);
  for (const [sym, c] of Object.entries(form.coefficients)) {
    const x = p.get(sym);
    if (x === undefined) throw new Error(`no probability given for ${sym}`);
    v = add(v, mul(parseQ(c), x));
  }
  return v;
}

/** Observable probabilities from cell counts: n(event and given) / n(given). */
function probsFromCounts(
  observables: Record<string, ObservableInfo>,
  variables: string[],
  rows: number[][],
): Map<string, Q> {
  // A single table has no arm assignment: conditioning on X=x is not do(X=x).
  // Refuse to derive experimental probabilities from observational rows or counts.
  for (const [sym, o] of Object.entries(observables)) {
    if (Object.keys((o as InterventionalObservable).do ?? {}).length > 0) {
      throw new Error(
        `cannot evaluate interventional observable ${sym} from counts or rows; provide probabilities by arm`,
      );
    }
  }
  const total = (cond: Record<string, number>): bigint => {
    let n = 0n;
    for (const row of rows) {
      const count = row[variables.length] ?? 1;
      if (Object.entries(cond).every(([v, lv]) => row[variables.indexOf(v)] === lv)) {
        n += BigInt(Math.round(count));
      }
    }
    return n;
  };
  const out = new Map<string, Q>();
  for (const [sym, o] of Object.entries(observables)) {
    const denom = total(o.given);
    if (denom === 0n) throw new Error(`no observations for the conditioning event of ${sym}`);
    out.set(sym, q(total({ ...o.given, ...o.event }), denom));
  }
  return out;
}

export function evaluateBounds(
  bounds: BoundResult,
  input: EvaluateInput,
  exact: boolean,
): EvaluateResult {
  const scenarios: Map<string, Q>[] = [];
  if ('probabilities' in input) {
    const list: Probabilities[] = Array.isArray(input.probabilities)
      ? input.probabilities
      : [input.probabilities];
    for (const probs of list) {
      const m = new Map<string, Q>();
      for (const [k, v] of Object.entries(probs)) {
        const sym = resolveSymbol(bounds, k);
        if (!sym) throw new Error(`unknown observable ${k}`);
        m.set(sym, parseQ(v));
      }
      scenarios.push(m);
    }
  } else if ('counts' in input) {
    scenarios.push(probsFromCounts(bounds.observables, input.counts.variables, input.counts.rows));
  } else {
    const { variables, rows } = input.rows;
    scenarios.push(probsFromCounts(bounds.observables, variables, rows));
  }

  const show = (x: Q): number | string => (exact ? formatQ(x) : toNumber(x));
  const rows: EvaluateRow[] = scenarios.map((p) => {
    const argExtremum = (kind: 'max' | 'min', terms: LinearForm[]) => {
      let best = evalForm(terms[0] as LinearForm, p);
      let idx = 0;
      terms.forEach((t, i) => {
        const v = evalForm(t, p);
        if (kind === 'max' ? cmp(v, best) > 0 : cmp(v, best) < 0) {
          best = v;
          idx = i;
        }
      });
      return { value: best, idx };
    };
    const lo = argExtremum(bounds.lower.kind, bounds.lower.terms);
    const hi = argExtremum(bounds.upper.kind, bounds.upper.terms);
    const violations: number[] = [];
    (bounds.observable_constraints ?? []).forEach((c, i) => {
      // constant + sum(coefficient * p) >= 0, or == 0 (bound-result.schema.json)
      const value = evalForm(c, p);
      const order = cmp(value, q(0n));
      const ok = c.relation === '>=' ? order >= 0 : order === 0;
      if (!ok) violations.push(i);
    });
    return {
      lower: show(lo.value),
      upper: show(hi.value),
      lower_term: lo.idx,
      upper_term: hi.idx,
      valid: violations.length === 0,
      violations,
    };
  });
  return { rows };
}
