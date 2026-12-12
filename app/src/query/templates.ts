// Template gallery for the query editor (card A3, required change 5):
// ATE, CDE, NDE, NIE, PNS and the complier effects, filled in from the
// variables of the current model. A template is only offered when it is
// admissible for the model; the reason is shown on the disabled button.
import type { Cobound } from '../model/types';
import { childrenNamed, parseInput, textOf } from './parse';

export interface Template {
  id: string;
  label: string;
  description: string;
  admissible(doc: Cobound): { ok: true } | { ok: false; reason: string };
  text(doc: Cobound): string;
}

/** Exposure/outcome read off the current query, when it names them.
 *
 * Only a shorthand (`ATE(X -> Y)`) states both roles explicitly, so only
 * it is read. A `p{...}` query is deliberately NOT read: its first
 * counterfactual head need not be the outcome — a complier query
 * (`p{X(Z = 1) = 1; X(Z = 0) = 0}`) names the exposure X as the head and
 * the instrument Z in its arguments, and reading it would flip the
 * gallery to Z -> X and disable the complier templates. Returns null
 * when the query is absent, does not parse, is not a shorthand, or
 * names variables outside the model.
 */
function fromQuery(doc: Cobound): { x: string; y: string } | null {
  const query = doc.query?.trim();
  if (!query) return null;
  const parsed = parseInput(query);
  if (parsed.kind !== 'query' || !parsed.ok) return null;
  const names = new Set(doc.variables.map((v) => v.name));
  const top = parsed.tree.topNode;
  const stack = [top];
  while (stack.length > 0) {
    const node = stack.pop()!;
    if (node.name === 'EffectSpec') {
      const ids = childrenNamed(node, 'Identifier');
      if (ids.length === 2) {
        const x = textOf(ids[0]!, query);
        const y = textOf(ids[1]!, query);
        if (names.has(x) && names.has(y) && x !== y) return { x, y };
      }
      return null;
    }
    for (let c = node.firstChild; c; c = c.nextSibling) stack.push(c);
  }
  return null;
}

/** Variables reachable from `from` following directed edges. */
function reachableFrom(doc: Cobound, from: string): Set<string> {
  const seen = new Set<string>([from]);
  let grew = true;
  while (grew) {
    grew = false;
    for (const e of doc.edges) {
      if (seen.has(e.from) && !seen.has(e.to)) {
        seen.add(e.to);
        grew = true;
      }
    }
  }
  return seen;
}

function inferPair(doc: Cobound): { x: string | null; y: string | null } {
  const names = doc.variables.map((v) => v.name);
  const roleX = doc.variables.find((v) => v.role === 'exposure')?.name;
  const roleY = doc.variables.find((v) => v.role === 'outcome')?.name;
  const fromQ = fromQuery(doc);
  const x = roleX ?? fromQ?.x ?? null;
  const y = roleY ?? fromQ?.y ?? null;
  if (x && y && x !== y) return { x, y };

  // DAG fallback (no roles, no usable query): the outcome is a sink —
  // the one with the most ancestors, ties broken by declaration order —
  // and the exposure is the most upstream parent of the outcome: a
  // parent not reachable from any other parent (declaration order as
  // the tie-break). This picks an ancestor that is not an instrument
  // and not a mediator regardless of declaration order. On
  // rj_med_nde0 (declared M, X, Y; X->M->Y, X->Y) the parents of Y are
  // M and X, M is reachable from X, so the exposure is X, not the
  // first-declared parent M.
  let outcome = y ?? null;
  if (!outcome) {
    // Outcome-dependent sampling (ods_iv, ods_case_control): the variable
    // conditioned on in a `selection` observation is the sampling
    // indicator S, which sits downstream of the outcome (X -> Y -> S), so
    // it is not a candidate outcome and its incoming edges must not stop
    // Y from counting as a sink — otherwise the gallery offers
    // ATE(Y -> S) instead of ATE(X -> Y). If excluding S leaves no sink,
    // fall back to the non-selection variables as candidates.
    const selection = new Set(
      doc.observation?.regime === 'selection' ? Object.keys(doc.observation.condition ?? {}) : [],
    );
    const pool = names.filter((n) => !selection.has(n));
    const sinks = pool.filter((n) => !doc.edges.some((e) => e.from === n && !selection.has(e.to)));
    const candidates = sinks.length > 0 ? sinks : pool.length > 0 ? pool : names;
    outcome =
      candidates
        .map((n) => ({
          n,
          ancestors: names.filter((a) => a !== n && reachableFrom(doc, a).has(n)).length,
          index: names.indexOf(n),
        }))
        .sort((a, b) => b.ancestors - a.ancestors || b.index - a.index)[0]?.n ?? null;
  }
  let exposure = x ?? null;
  if (!exposure && outcome) {
    const parents = names.filter((n) => doc.edges.some((e) => e.from === n && e.to === outcome));
    const upstream = parents.filter(
      (p) => !parents.some((other) => other !== p && reachableFrom(doc, other).has(p)),
    );
    const ancestors = names.filter((n) => n !== outcome && reachableFrom(doc, n).has(outcome));
    exposure =
      upstream[0] ?? parents[0] ?? ancestors[0] ?? names.find((n) => n !== outcome) ?? null;
  }
  if (exposure === outcome) exposure = names.find((n) => n !== outcome) ?? null;
  return { x: exposure, y: outcome };
}

function exposure(doc: Cobound): string | null {
  return inferPair(doc).x;
}

function outcome(doc: Cobound): string | null {
  return inferPair(doc).y;
}

/** A mediator: a variable other than X/Y on a directed path from X to Y. */
function mediator(doc: Cobound, x: string, y: string): string | null {
  const reachable = reachableFrom(doc, x);
  // Nodes that can reach Y, found by walking edges backwards from Y.
  const canReach = new Set<string>([y]);
  let grew = true;
  while (grew) {
    grew = false;
    for (const e of doc.edges) {
      if (canReach.has(e.to) && !canReach.has(e.from)) {
        canReach.add(e.from);
        grew = true;
      }
    }
  }
  return (
    doc.variables
      .map((v) => v.name)
      .find((n) => n !== x && n !== y && reachable.has(n) && canReach.has(n)) ?? null
  );
}

/** An instrument-like variable: a parent of the exposure. */
function instrument(doc: Cobound, x: string): string | null {
  return doc.edges.find((e) => e.to === x && e.from !== x)?.from ?? null;
}

function needTwo(doc: Cobound): { ok: true } | { ok: false; reason: string } {
  const { x, y } = inferPair(doc);
  if (!x || !y || x === y) {
    return { ok: false, reason: 'Needs an exposure and a different outcome variable.' };
  }
  return { ok: true };
}

function needMediator(doc: Cobound): { ok: true; m: string } | { ok: false; reason: string } {
  const two = needTwo(doc);
  if (!two.ok) return two;
  const x = exposure(doc)!;
  const y = outcome(doc)!;
  const m = mediator(doc, x, y);
  if (!m) {
    return {
      ok: false,
      reason: `Needs a mediator: a variable other than ${x} and ${y} on a path between them.`,
    };
  }
  return { ok: true, m };
}

function needInstrument(doc: Cobound): { ok: true; z: string } | { ok: false; reason: string } {
  const two = needTwo(doc);
  if (!two.ok) return two;
  const x = exposure(doc)!;
  const z = instrument(doc, x)!;
  if (!z) {
    return {
      ok: false,
      reason: `Needs an instrument: a variable with an edge into ${x}.`,
    };
  }
  return { ok: true, z };
}

export const TEMPLATES: Template[] = [
  {
    id: 'ate',
    label: 'ATE',
    description:
      'Average treatment effect: the difference in the outcome probability between setting the exposure to 1 and to 0.',
    admissible: needTwo,
    text: (doc) => `ATE(${exposure(doc)} -> ${outcome(doc)})`,
  },
  {
    id: 'cde',
    label: 'CDE',
    description:
      'Controlled direct effect: the effect of the exposure with the mediator fixed at a level.',
    admissible: (doc) => needMediator(doc),
    text: (doc) => {
      const m = needMediator(doc);
      return `CDE(${exposure(doc)} -> ${outcome(doc)} | ${m.ok ? m.m : 'M'} = 0)`;
    },
  },
  {
    id: 'nde',
    label: 'NDE',
    description:
      'Natural direct effect: the effect of the exposure not mediated by the mediator, with the mediator at its natural value under the reference level.',
    admissible: (doc) => needMediator(doc),
    text: (doc) => {
      const m = needMediator(doc);
      return `NDE(${exposure(doc)} -> ${outcome(doc)} via ${m.ok ? m.m : 'M'})`;
    },
  },
  {
    id: 'nie',
    label: 'NIE',
    description:
      'Natural indirect effect: the effect of the exposure transmitted through the mediator.',
    admissible: (doc) => needMediator(doc),
    text: (doc) => {
      const m = needMediator(doc);
      return `NIE(${exposure(doc)} -> ${outcome(doc)} via ${m.ok ? m.m : 'M'})`;
    },
  },
  {
    id: 'pns',
    label: 'PNS',
    description:
      'Probability of necessity and sufficiency: the proportion for whom the outcome occurs under treatment but not under control.',
    admissible: needTwo,
    text: (doc) => `PNS(${exposure(doc)} -> ${outcome(doc)})`,
  },
  {
    id: 'complier',
    label: 'Compliers',
    description:
      'Compliers: the proportion whose exposure follows the instrument (needs an instrument, a parent of the exposure).',
    admissible: (doc) => needInstrument(doc),
    text: (doc) => {
      const x = exposure(doc)!;
      const z = instrument(doc, x)!;
      return `p{${x}(${z} = 1) = 1; ${x}(${z} = 0) = 0}`;
    },
  },
  {
    id: 'complier-defier',
    label: 'Compliers − defiers',
    description:
      'Compliers minus defiers: the complier proportion minus the defier proportion (needs an instrument, a parent of the exposure).',
    admissible: (doc) => needInstrument(doc),
    text: (doc) => {
      const x = exposure(doc)!;
      const z = instrument(doc, x)!;
      return `p{${x}(${z} = 1) = 1; ${x}(${z} = 0) = 0} - p{${x}(${z} = 1) = 0; ${x}(${z} = 0) = 1}`;
    },
  },
];
