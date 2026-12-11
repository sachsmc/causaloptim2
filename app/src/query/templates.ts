// Template gallery for the query editor (card A3, required change 5):
// ATE, CDE, NDE, NIE, PNS and the complier proportion, filled in from the
// variables of the current model. A template is only offered when it is
// admissible for the model; the reason is shown on the disabled button.
import type { Cobound } from '../model/types';

export interface Template {
  id: string;
  label: string;
  description: string;
  admissible(doc: Cobound): { ok: true } | { ok: false; reason: string };
  text(doc: Cobound): string;
}

function exposure(doc: Cobound): string | null {
  return doc.variables.find((v) => v.role === 'exposure')?.name ?? doc.variables[0]?.name ?? null;
}

function outcome(doc: Cobound): string | null {
  return (
    doc.variables.find((v) => v.role === 'outcome')?.name ??
    doc.variables[doc.variables.length - 1]?.name ??
    null
  );
}

/** A mediator: a variable other than X/Y on a directed path from X to Y. */
function mediator(doc: Cobound, x: string, y: string): string | null {
  const reachable = new Set<string>([x]);
  let grew = true;
  while (grew) {
    grew = false;
    for (const e of doc.edges) {
      if (reachable.has(e.from) && !reachable.has(e.to)) {
        reachable.add(e.to);
        grew = true;
      }
    }
  }
  // Nodes that can reach Y, found by walking edges backwards from Y.
  const canReach = new Set<string>([y]);
  grew = true;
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
  const x = exposure(doc);
  const y = outcome(doc);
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
    label: 'Complier proportion',
    description:
      'Compliers minus defiers: the proportion whose exposure follows the instrument (needs an instrument, a parent of the exposure).',
    admissible: (doc) => {
      const two = needTwo(doc);
      if (!two.ok) return two;
      const z = instrument(doc, exposure(doc)!);
      if (!z) {
        return {
          ok: false,
          reason: `Needs an instrument: a variable with an edge into ${exposure(doc)}.`,
        };
      }
      return { ok: true };
    },
    text: (doc) => {
      const x = exposure(doc)!;
      const z = instrument(doc, x)!;
      return `p{${x}(${z} = 1) = 1; ${x}(${z} = 0) = 0} - p{${x}(${z} = 1) = 0; ${x}(${z} = 0) = 1}`;
    },
  },
];
