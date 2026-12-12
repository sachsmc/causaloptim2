// Plain-language summaries of constraints (card A3, required change 7) and
// the OnlyR explanation shown next to the badge. Built from the Lezer
// parse tree, so summaries update as the user types.
import type { SyntaxNode } from '@lezer/common';
import type { Cobound } from '../model/types';
import { childNamed, parseInput, textOf } from './parse';

const REL_TEX: Record<string, string> = {
  '>=': '≥',
  '<=': '≤',
  '==': '=',
  '=': '=',
  '>': '>',
  '<': '<',
  '≥': '≥',
  '≤': '≤',
};

/** `V(W = a)` head of an RtTerm: outcome, argument variable and level. */
function rtHead(
  node: SyntaxNode,
  text: string,
): { outcome: string; argVar: string; argLevel: string } | null {
  const outcome = childNamed(node, 'Identifier');
  const firstArg = node; // RtArg children follow the identifier
  if (!outcome) return null;
  for (let child = firstArg.firstChild; child; child = child.nextSibling) {
    if (child.name !== 'RtArg') continue;
    const set = childNamed(child, 'SetArg');
    if (set) {
      return {
        outcome: textOf(outcome, text),
        argVar: textOf(childNamed(set, 'Identifier')!, text),
        argLevel: textOf(childNamed(set, 'Level')!, text),
      };
    }
    return null;
  }
  return null;
}

export function summarizeConstraint(text: string, doc: Cobound | null): string {
  const trimmed = text.trim();
  if (trimmed === '') return 'Empty constraint.';
  const parsed = parseInput(trimmed);
  if (parsed.kind !== 'constraint' || !parsed.ok) {
    return 'Does not parse yet — see the diagnostics.';
  }
  const constraint = childNamed(parsed.tree.topNode, 'Constraint');
  if (!constraint) return 'Does not parse yet — see the diagnostics.';

  const rt = childNamed(constraint, 'RtConstraint');
  if (rt) {
    const lhs = childNamed(rt, 'RtTerm');
    const rel = childNamed(rt, 'Rel');
    const rhsNode = childNamed(rt, 'RtRhs');
    const relText = rel ? (REL_TEX[textOf(rel, trimmed)] ?? textOf(rel, trimmed)) : '?';
    const lhsText = lhs ? textOf(lhs, trimmed) : '?';
    const rhsText = rhsNode ? textOf(rhsNode, trimmed) : '?';

    // Monotonicity `V(W = a) >= V(W = b)` with a > b removes the defiers:
    // response profiles whose V goes down when W goes up.
    const rhsTerm = rhsNode ? childNamed(rhsNode, 'RtTerm') : null;
    if (lhs && rhsTerm && rel && ['>=', '≥'].includes(textOf(rel, trimmed))) {
      const l = rtHead(lhs, trimmed);
      const r = rtHead(rhsTerm, trimmed);
      if (
        l &&
        r &&
        l.outcome === r.outcome &&
        l.argVar === r.argVar &&
        Number(l.argLevel) > Number(r.argLevel)
      ) {
        return `Response-type restriction: removes defiers — every response-type profile in which ${l.outcome} at ${l.argVar} = ${l.argLevel} is below ${l.outcome} at ${l.argVar} = ${r.argLevel} is removed.`;
      }
    }
    return `Response-type restriction: removes every response-type profile for which ${lhsText} ${relText} ${rhsText} fails.`;
  }

  const prob = childNamed(constraint, 'ProbConstraint');
  if (prob) {
    const parameters = (doc?.parameters ?? [])
      .map((p) => p.name)
      .filter((name) => new RegExp(`(?<![A-Za-z0-9_])${name}(?![A-Za-z0-9_])`).test(trimmed));
    const withParams =
      parameters.length > 0
        ? ` (with parameter${parameters.length > 1 ? 's' : ''} ${parameters.join(', ')})`
        : '';
    return `Linear restriction on counterfactual probabilities: ${trimmed}${withParams}.`;
  }
  return 'Does not parse yet — see the diagnostics.';
}

export const ONLY_R_EXPLANATION =
  'OnlyR: every event in the query depends only on response functions on the right side of the partition. Then the query is a linear functional of q, the distribution over the right-side response types (Sachs et al. 2023, Proposition 3) — not of the observable distribution; linearity in the observables would mean point identification. The resulting bounds are sharp only when the conditions of Proposition 4 hold. When OnlyR fails for the drawn partition, the engine either enlarges the right side — a valid relaxation whose sharpness is not guaranteed (Corollary 2) — or reports Q120 and gives no bounds.';
