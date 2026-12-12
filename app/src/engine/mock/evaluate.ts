import type { BoundResult, LinearForm, ObservableInfo, Term } from '../../model/types';
import type {
  EvaluateInput,
  EvaluateResult,
  EvaluateRow,
  ParameterEvaluateRow,
  ParameterGridResult,
  Probabilities,
} from '../types';
import { add, cmp, formatQ, mul, parseQ, q, toNumber, type Q } from '../../model/rational';

// This lightweight mock does not implement the shared engine's probability checks.
/** Canonical display spelling, including an optional intervention (spec/observable-naming.md). */
function observableDisplay(o: ObservableInfo): string {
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

/** Term value including the parameter contribution (schema 1.2 terms). */
function evalTerm(term: Term, p: Map<string, Q>, params: Map<string, Q>): Q {
  let v = evalForm(term, p);
  for (const [name, c] of Object.entries(term.parameter_coefficients ?? {})) {
    const x = params.get(name);
    if (x === undefined) throw new Error(`no parameter value given for ${name}`);
    v = add(v, mul(parseQ(c), x));
  }
  return v;
}

function probsMap(bounds: BoundResult, probs: Probabilities): Map<string, Q> {
  const m = new Map<string, Q>();
  for (const [k, v] of Object.entries(probs)) {
    const sym = resolveSymbol(bounds, k);
    if (!sym) throw new Error(`unknown observable ${k}`);
    m.set(sym, parseQ(v));
  }
  return m;
}

/**
 * One parameterized evaluation (spec/api.md §12, X2): every declared parameter
 * must be supplied, defaults are never substituted, and a point outside the
 * ranges or the joint domain is an error, never a bound.
 */
export function evaluateWithParameters(
  bounds: BoundResult,
  probabilities: Probabilities,
  parameters: Probabilities,
  exact: boolean,
): ParameterEvaluateRow {
  const declared = bounds.parameters ?? {};
  const names = Object.keys(declared);
  const given = Object.keys(parameters);
  if (given.length !== names.length || !names.every((n) => n in parameters)) {
    throw new Error('missing or unknown parameter');
  }
  const params = new Map<string, Q>();
  for (const name of names) {
    const v = parseQ(parameters[name] as string);
    const range = declared[name] as { lower: string; upper: string };
    if (cmp(v, parseQ(range.lower)) < 0 || cmp(v, parseQ(range.upper)) > 0) {
      throw new Error('infeasible joint point');
    }
    params.set(name, v);
  }
  const p = probsMap(bounds, probabilities);
  // Joint observable–parameter feasibility domain.
  for (const row of bounds.joint_domain ?? []) {
    let v = parseQ(row.constant);
    for (const [sym, c] of Object.entries(row.coefficients)) {
      const x = p.get(sym);
      if (x === undefined) throw new Error(`no probability given for ${sym}`);
      v = add(v, mul(parseQ(c), x));
    }
    for (const [name, c] of Object.entries(row.parameter_coefficients)) {
      v = add(v, mul(parseQ(c), params.get(name) as Q));
    }
    const order = cmp(v, q(0n));
    const holds = row.relation === '>=' ? order >= 0 : order === 0;
    if (!holds) throw new Error('infeasible joint point');
  }
  const show = (x: Q): number | string => (exact ? formatQ(x) : toNumber(x));
  const argExtremum = (kind: 'max' | 'min', terms: Term[]) => {
    let best = evalTerm(terms[0] as Term, p, params);
    let idx = 0;
    terms.forEach((t, i) => {
      const v = evalTerm(t, p, params);
      if (kind === 'max' ? cmp(v, best) > 0 : cmp(v, best) < 0) {
        best = v;
        idx = i;
      }
    });
    const active = terms
      .map((t, i) => (cmp(evalTerm(t, p, params), best) === 0 ? i : -1))
      .filter((i) => i >= 0);
    return { value: best, idx, active };
  };
  const lo = argExtremum(bounds.lower.kind, bounds.lower.terms);
  const hi = argExtremum(bounds.upper.kind, bounds.upper.terms);
  return {
    lower: show(lo.value),
    upper: show(hi.value),
    lower_term: lo.idx,
    upper_term: hi.idx,
    lower_active: lo.active,
    upper_active: hi.active,
    valid: true,
    violations: [],
    probability_violations: [],
  };
}

export function evaluateParameterGrid(
  bounds: BoundResult,
  probabilities: Probabilities,
  points: Probabilities[],
  exact: boolean,
): ParameterGridResult {
  // Malformed probabilities fail the whole request, not each point (§12).
  probsMap(bounds, probabilities);
  return {
    points: points.map((point, index) => {
      try {
        return {
          index,
          result: evaluateWithParameters(bounds, probabilities, point, exact),
          error: null,
        };
      } catch (e) {
        const message = e instanceof Error ? e.message : String(e);
        return {
          index,
          result: null,
          error: {
            code:
              message === 'infeasible joint point' ? ('infeasible' as const) : ('invalid' as const),
            message,
          },
        };
      }
    }),
  };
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
    if (Object.keys(o.do ?? {}).length > 0) {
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

/** Standard-probability checks, mirroring `co_bounds::eval::probability_violations`:
 *  cells outside [0,1] and same-event/given/intervention strata summing to more
 *  than one. (Normalised groups need the full observable set; the mock skips
 *  those, the real engine does not.) */
function probabilityViolations(bounds: BoundResult, p: Map<string, Q>): string[] {
  const issues: string[] = [];
  for (const [sym, value] of p) {
    if (cmp(value, q(0n)) < 0 || cmp(value, q(1n)) > 0) {
      issues.push(`${sym} is outside [0,1]`);
    }
  }
  const strata = new Map<string, string[]>();
  for (const [sym, o] of Object.entries(bounds.observables)) {
    const key = JSON.stringify([Object.keys(o.event).sort(), o.given, o.do ?? {}]);
    const list = strata.get(key) ?? [];
    list.push(sym);
    strata.set(key, list);
  }
  for (const symbols of strata.values()) {
    let sum = q(0n);
    for (const s of symbols) {
      const v = p.get(s);
      if (v) sum = add(sum, v);
    }
    if (cmp(sum, q(1n)) > 0) {
      issues.push(`observable cells in [${symbols.join(', ')}] sum to more than one`);
    }
  }
  return issues;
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
    const probability_violations = probabilityViolations(bounds, p);
    return {
      lower: show(lo.value),
      upper: show(hi.value),
      lower_term: lo.idx,
      upper_term: hi.idx,
      valid: violations.length === 0 && probability_violations.length === 0,
      violations,
      probability_violations,
    };
  });
  return { rows };
}
