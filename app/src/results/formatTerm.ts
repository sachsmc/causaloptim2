// Display of bound terms. This is UI-side presentation of a bound-result (the symbolic data
// itself comes from the engine); the mock engine reuses it for its text exports.

import { parseQ, type Q } from '../model/rational';
import type { BoundResult, Term } from '../model/types';

export type Notation = 'latex' | 'text';

export function symbolText(bounds: BoundResult, sym: string, notation: Notation): string {
  const o = bounds.observables[sym];
  if (!o) return sym;
  const entries = (part: Record<string, number>) =>
    Object.entries(part)
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
      .map(([v, l]) => `${v}=${l}`);
  const ev = entries(o.event);
  const gv = entries(o.given);
  const intervention = entries(o.do ?? {});
  if (notation === 'latex') {
    const condition = [
      ...gv,
      ...(intervention.length ? [`\\mathrm{do}(${intervention.join(',')})`] : []),
    ];
    return `P(${ev.join(',')}${condition.length ? ` \\mid ${condition.join(',')}` : ''})`;
  }
  const condition = [...gv, ...(intervention.length ? [`do(${intervention.join(',')})`] : [])];
  return (
    (!intervention.length && o.display) ||
    `p[${ev.join(',')}${condition.length ? `|${condition.join(',')}` : ''}]`
  );
}

function magnitude(a: Q, notation: Notation): string {
  const num = a.num < 0n ? -a.num : a.num;
  if (a.den === 1n) return num.toString();
  return notation === 'latex' ? `\\frac{${num}}{${a.den}}` : `${num}/${a.den}`;
}

/** LaTeX for a parameter name: `delta` renders as δ, others as \mathit{...}. */
export function parameterLatex(name: string): string {
  if (name === 'delta') return '\\delta';
  return `\\mathit{${name}}`;
}

/** One affine term, e.g. `1 - P(X=0,Y=1 \mid Z=0) - P(X=1,Y=0 \mid Z=1)` (LaTeX) or `1 - p[...]`. */
export function formatForm(bounds: BoundResult, f: Term, notation: Notation): string {
  const parts: { neg: boolean; body: string }[] = [];
  const c = parseQ(f.constant);
  if (c.num !== 0n) parts.push({ neg: c.num < 0n, body: magnitude(c, notation) });
  for (const sym of Object.keys(f.coefficients).sort()) {
    const k = parseQ(f.coefficients[sym] as string);
    const mag = magnitude(k, notation);
    const s = symbolText(bounds, sym, notation);
    const times = mag === '1' ? '' : notation === 'latex' ? `${mag}\\,` : `${mag}*`;
    parts.push({ neg: k.num < 0n, body: `${times}${s}` });
  }
  for (const name of Object.keys(f.parameter_coefficients ?? {}).sort()) {
    const k = parseQ((f.parameter_coefficients as Record<string, string>)[name] as string);
    const mag = magnitude(k, notation);
    const s = notation === 'latex' ? parameterLatex(name) : name;
    const times = mag === '1' ? '' : notation === 'latex' ? `${mag}\\,` : `${mag}*`;
    parts.push({ neg: k.num < 0n, body: `${times}${s}` });
  }
  if (parts.length === 0) return '0';
  return parts
    .map((p, i) => (i === 0 ? (p.neg ? `-${p.body}` : p.body) : ` ${p.neg ? '-' : '+'} ${p.body}`))
    .join('');
}
