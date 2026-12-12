import type { ExplainData } from '../engine';
import type { BoundResult, Term } from '../model/types';
import { formatForm } from '../results/formatTerm';

/**
 * Typed, defensive views over the engine's `explain_data` payloads
 * (spec/api.md §12). The engine returns `Record<string, unknown>` for
 * alpha/lp/dual_vertices; these accessors extract the documented fields and
 * return null when absent (e.g. the mock engine, which only ships the
 * response-type table), so the drawer can say so instead of crashing.
 */

export interface ResponseTypesData {
  columns: string[];
  rows: (string | number)[][];
  labels: (string | null)[];
}

export interface AlphaData {
  column_names: string[];
  constant: string;
  alpha: string[];
  terms_full?: { coefficient: string; probability: string; indicator: (string | number)[] }[];
}

export interface LpData {
  A_eq: string[][];
  b_eq: (
    string | { observable?: string; constant?: string; parameters?: Record<string, string> }
  )[];
  A_ineq: string[][];
  b_ineq: (string | { constant?: string; parameters?: Record<string, string> })[];
  objective: AlphaData | null;
  sense: string[];
  variable_names: string[];
  row_names?: { eq: string[]; ineq: string[] };
}

export interface DualSideData {
  coordinates?: string[];
  vertices?: string[][];
  rays?: string[][];
  lines?: string[][];
  hrep?: string[][];
}

export interface DualVerticesData {
  lower?: DualSideData;
  upper?: DualSideData;
}

const asRecord = (v: unknown): Record<string, unknown> | null =>
  typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : null;

const asStrings = (v: unknown): string[] | null =>
  Array.isArray(v) && v.every((x) => typeof x === 'string') ? (v as string[]) : null;

export function responseTypes(d: ExplainData): ResponseTypesData | null {
  const rt = asRecord(d.response_types);
  if (!rt) return null;
  const columns = asStrings(rt.columns);
  const rows = Array.isArray(rt.rows) ? (rt.rows as (string | number)[][]) : null;
  if (!columns || !rows) return null;
  const labels = Array.isArray(rt.labels) ? (rt.labels as (string | null)[]) : [];
  return { columns, rows, labels };
}

export function pMatrix(d: ExplainData): {
  row_names: string[];
  col_names: string[];
  entries: [number, number, string][];
} | null {
  const p = asRecord(d.p_matrix);
  if (!p) return null;
  const row_names = asStrings(p.row_names);
  const col_names = asStrings(p.col_names);
  if (!row_names || !col_names || !Array.isArray(p.entries)) return null;
  return { row_names, col_names, entries: p.entries as [number, number, string][] };
}

export function alpha(d: ExplainData): AlphaData | null {
  const a = asRecord(d.alpha);
  if (!a) return null;
  const column_names = asStrings(a.column_names);
  const alpha = asStrings(a.alpha);
  if (!column_names || !alpha) return null;
  const terms_full = Array.isArray(a.terms_full)
    ? (a.terms_full as AlphaData['terms_full'])
    : undefined;
  return {
    column_names,
    constant: typeof a.constant === 'string' ? a.constant : '0',
    alpha,
    ...(terms_full ? { terms_full } : {}),
  };
}

export function lp(d: ExplainData): LpData | null {
  const l = asRecord(d.lp);
  if (!l) return null;
  if (
    !Array.isArray(l.A_eq) ||
    !Array.isArray(l.b_eq) ||
    !Array.isArray(l.A_ineq) ||
    !Array.isArray(l.b_ineq) ||
    !Array.isArray(l.variable_names)
  ) {
    return null;
  }
  const obj = asRecord(l.objective);
  const objective =
    obj && Array.isArray(obj.alpha) && Array.isArray(obj.column_names)
      ? {
          column_names: obj.column_names as string[],
          constant: typeof obj.constant === 'string' ? obj.constant : '0',
          alpha: obj.alpha as string[],
        }
      : null;
  return {
    A_eq: l.A_eq as string[][],
    b_eq: l.b_eq as LpData['b_eq'],
    A_ineq: l.A_ineq as string[][],
    b_ineq: l.b_ineq as LpData['b_ineq'],
    objective,
    sense: Array.isArray(l.sense) ? (l.sense as string[]) : [],
    variable_names: l.variable_names as string[],
    ...(asRecord(l.row_names)
      ? { row_names: l.row_names as { eq: string[]; ineq: string[] } }
      : {}),
  };
}

export function dualVertices(d: ExplainData): DualVerticesData | null {
  const dv = asRecord(d.dual_vertices);
  if (!dv) return null;
  const side = (v: unknown): DualSideData | undefined => {
    const r = asRecord(v);
    if (!r) return undefined;
    return {
      ...(asStrings(r.coordinates) ? { coordinates: r.coordinates as string[] } : {}),
      ...(Array.isArray(r.vertices) ? { vertices: r.vertices as string[][] } : {}),
      ...(Array.isArray(r.rays) ? { rays: r.rays as string[][] } : {}),
      ...(Array.isArray(r.lines) ? { lines: r.lines as string[][] } : {}),
      ...(Array.isArray(r.hrep) ? { hrep: r.hrep as string[][] } : {}),
    };
  };
  const out: DualVerticesData = {};
  const lower = side(dv.lower);
  const upper = side(dv.upper);
  if (lower) out.lower = lower;
  if (upper) out.upper = upper;
  return Object.keys(out).length ? out : null;
}

export interface TermMapEntry {
  vertex: number;
  bound: 'lower' | 'upper';
  term: number | null;
  constant?: string;
  coefficients?: Record<string, string>;
  parameter_coefficients?: Record<string, string>;
}

export function termMap(d: ExplainData): TermMapEntry[] {
  return Array.isArray(d.term_map) ? d.term_map : [];
}

/** Stub whose observables are unknown, so `formatForm` prints symbols verbatim. */
const NO_OBSERVABLES = { observables: {} } as BoundResult;

/**
 * The bound-term expression a dual vertex yields, in the same text form the
 * results pane uses (`formatTerm`). The engine ships the expression with the
 * `term_map` entry (same default-options solve), so no store result — whose
 * prune option could differ — is ever consulted. Null when the engine did not
 * ship the expression (e.g. the mock) or the vertex's term was pruned.
 */
export function termText(m: TermMapEntry): string | null {
  if (m.constant === undefined || !m.coefficients) return null;
  const term: Term = {
    constant: m.constant,
    coefficients: m.coefficients,
    ...(m.parameter_coefficients ? { parameter_coefficients: m.parameter_coefficients } : {}),
  };
  return formatForm(NO_OBSERVABLES, term, 'text');
}

/** Render an LP right-hand-side entry (`"1"`, `{observable}`, or `{constant, parameters}`). */
export function rhsText(v: LpData['b_eq'][number]): string {
  if (typeof v === 'string') return v;
  if (v.observable) return `p[${v.observable}]`;
  const parts = [v.constant ?? '0'];
  for (const [name, coeff] of Object.entries(v.parameters ?? {})) {
    parts.push(`${coeff}·${name}`);
  }
  return parts.join(' + ');
}
