import type { AffineExtremum, BoundResult } from '../../model/types';
import { formatForm } from '../../results/formatTerm';

function extremumLatex(bounds: BoundResult, name: string, e: AffineExtremum): string {
  const op = e.kind === 'max' ? '\\max' : '\\min';
  const terms = e.terms.map((t) => `\\;${formatForm(bounds, t, 'latex')}`).join(',\\\\\n');
  return `\\text{${name}} &= ${op}\\left\\{\\begin{array}{l}\n${terms}\n\\end{array}\\right\\}`;
}

export function boundsLatex(bounds: BoundResult): string {
  return `\\begin{aligned}\n${extremumLatex(bounds, 'lower', bounds.lower)} \\\\[1em]\n${extremumLatex(bounds, 'upper', bounds.upper)}\n\\end{aligned}`;
}

function extremumText(bounds: BoundResult, name: string, e: AffineExtremum): string {
  const items = e.terms.map((t) => `  ${formatForm(bounds, t, 'text')}`).join(',\n');
  return `${name} = ${e.kind}(\n${items}\n)`;
}

export function boundsText(bounds: BoundResult): string {
  return [
    `query: ${bounds.query_expanded ?? bounds.query}`,
    extremumText(bounds, 'lower', bounds.lower),
    extremumText(bounds, 'upper', bounds.upper),
    `sharpness: ${bounds.sharpness.label}`,
  ].join('\n');
}

export function boundsMarkdown(bounds: BoundResult): string {
  const bullet = (e: AffineExtremum) =>
    e.terms.map((t) => `- $${formatForm(bounds, t, 'latex')}$`).join('\n');
  return [
    `**Query:** \`${bounds.query_expanded ?? bounds.query}\``,
    '',
    '**Lower bound** (maximum of):',
    bullet(bounds.lower),
    '',
    '**Upper bound** (minimum of):',
    bullet(bounds.upper),
    '',
    `**Sharpness:** ${bounds.sharpness.label}`,
    '',
  ].join('\n');
}
