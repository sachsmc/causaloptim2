// Context-aware autocomplete for the query and constraint editors:
// variable names and levels from the current model, the shorthand names,
// shorthand option names, and (in constraints) declared parameters.
// Levels are offered after `V =`, variable names elsewhere (spec §3.2).
import type { Completion, CompletionContext, CompletionSource } from '@codemirror/autocomplete';
import type { Cobound } from '../model/types';

const SHORTHANDS = ['ATE', 'CDE', 'NDE', 'NIE', 'PNS'];
const OPTION_NAMES = ['treat', 'control', 'level', 'level0', 'ref'];

export function queryCompletionSource(
  doc: Cobound | null,
  kind: 'query' | 'constraint' = 'query',
): CompletionSource {
  return (context: CompletionContext) => {
    const before = context.state.doc.slice(0, context.pos).toString();
    const word = context.matchBefore(/[A-Za-z][A-Za-z0-9]*|[0-9]+/);
    const from = word?.from ?? context.pos;
    const variables = doc?.variables ?? [];

    // After `V =`, offer the levels of V. The level-quantifier form
    // `V = W` (forall_arg) is valid only in a constraint, so it is
    // offered only in the constraint editor. This must be checked before
    // the `p{...}` branch below, which also matches after `X = `.
    const afterEquals = before.match(/([A-Za-z][A-Za-z0-9]*)\s*=\s*$/);
    if (afterEquals) {
      const variable = variables.find((v) => v.name === afterEquals[1]);
      const options: Completion[] = [];
      if (variable) {
        for (let level = 0; level < variable.levels; level++) {
          options.push({
            label: String(level),
            type: 'constant',
            detail: `level of ${variable.name}`,
          });
        }
      }
      if (kind === 'constraint') {
        for (const v of variables) {
          options.push({ label: v.name, type: 'variable', detail: 'quantify over levels of' });
        }
      }
      return { from, options, validFor: /^\d*$/ };
    }

    // Inside `p{...}`, only event heads are valid: offer variables only
    // (no `p`, `via` or shorthand keywords).
    if (before.match(/\bp\s*\{[^}]*$/)) {
      return {
        from,
        options: variables.map((v) => ({
          label: v.name,
          type: 'variable' as const,
          detail: `variable, ${v.levels} levels`,
        })),
        validFor: /^[A-Za-z][A-Za-z0-9]*$/,
      };
    }

    // Inside the option list of a shorthand, offer the option names.
    if (before.match(/(ATE|CDE|NDE|NIE|PNS)\([^)]*;\s*$/)) {
      return {
        from,
        options: OPTION_NAMES.map((label) => ({ label, type: 'property' as const })),
        validFor: /^[A-Za-z][A-Za-z0-9]*$/,
      };
    }

    const options: Completion[] = [
      ...variables.map((v) => ({
        label: v.name,
        type: 'variable' as const,
        detail: `variable, ${v.levels} levels`,
      })),
      ...SHORTHANDS.map((label) => ({
        label,
        type: 'keyword' as const,
        detail: 'shorthand effect',
      })),
      { label: 'p', type: 'keyword' as const, detail: 'probability of an event' },
      { label: 'via', type: 'keyword' as const, detail: 'mediators (NDE/NIE)' },
      ...(doc?.parameters ?? []).map((p) => ({
        label: p.name,
        type: 'parameter' as const,
        detail: `parameter in [${p.lower}, ${p.upper}]`,
      })),
    ];
    return { from, options, validFor: /^[A-Za-z][A-Za-z0-9]*$/ };
  };
}
