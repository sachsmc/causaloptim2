// One-click application of the engine's suggested fixes (card A2).
//
// The compile envelope carries the first suggested fix as a one-sentence string
// (`Diagnostic.fix`). The Rust engine's structured `FixAction`s do not cross the
// co-lp boundary, so this module parses that sentence back into an action. The
// sentences are the ones `co-model` builds in `sides.rs` (plus the two other
// graph-fix sentences), e.g. "Move Z to the outcome side (Conditions 1–2 then
// also move W).", "Delete edge M → Z.", "Remove X from latent set U (assume no
// unmeasured confounding between X and Y).".
import type { Diagnostic } from '../engine';
import type { Cobound } from '../model/types';
import {
  clearSidesOverride,
  leftMoveClosure,
  removeEdge,
  rightClosure,
  setSidesOverride,
} from './edit';

export type FixAction =
  | { kind: 'move-right'; variables: string[] }
  | { kind: 'move-left'; variables: string[] }
  | { kind: 'delete-edge'; from: string; to: string }
  | { kind: 'remove-from-latent'; variables: string[] }
  | { kind: 'clear-sides' };

/** Lean theorem cited for condition diagnostics (matching `co-model::diag::theorems`). */
export const THEOREM_BY_CODE: Record<string, string> = {
  M101: 'CausalOptim.LR.parents_left',
  M102: 'CausalOptim.LR.obs_spliceDist_eq_mulVec',
  M103: 'CausalOptim.Query.AtomicQuery.proposition3',
  M104: 'CausalOptim.Query.AtomicQuery.proposition3',
  M110: 'CausalOptim.Bound.proposition4_valid',
  M111: 'CausalOptim.LR.condObs_realizable',
};

function namesIn(text: string, names: string[]): string[] {
  return names
    .map((n) => ({ n, at: text.indexOf(n) }))
    .filter((x) => x.at >= 0)
    .sort((a, b) => a.at - b.at)
    .map((x) => x.n);
}

/** Parse a suggested-fix sentence into a machine-readable action. */
export function parseFix(fix: string | null | undefined, doc: Cobound): FixAction | null {
  if (!fix) return null;
  const names = doc.variables.map((v) => v.name);
  if (/automatic assignment/.test(fix)) return { kind: 'clear-sides' };
  const del = /Delete edge (.+?) → (.+?)\./.exec(fix);
  if (del) return { kind: 'delete-edge', from: del[1] as string, to: del[2] as string };
  if (/Remove .+ from latent set/.test(fix)) {
    const before = (fix.split('from latent set')[0] ?? '') as string;
    return { kind: 'remove-from-latent', variables: namesIn(before, names) };
  }
  if (/to the outcome side/.test(fix))
    return { kind: 'move-right', variables: namesIn(fix, names) };
  if (/to the conditioning side/.test(fix)) {
    return { kind: 'move-left', variables: namesIn(fix, names) };
  }
  return null;
}

/**
 * Apply a diagnostic's suggested fix to the document.
 *
 * `sides` is the partition the diagnostic was computed for (the `compile` result's
 * `sides`, or the document's override). A move to the outcome side also pulls in
 * everything Conditions 1–2 then force (children and shared latents), exactly as
 * the engine's `MoveToRight` closure does.
 */
export function applyFix(
  doc: Cobound,
  diag: Diagnostic,
  sides: { left: string[]; right: string[] } | null,
): Cobound | null {
  const action = parseFix(diag.fix, doc);
  if (!action) return null;
  const effective = sides ?? doc.sides ?? { left: [], right: [] };
  const all = doc.variables.map((v) => v.name);
  switch (action.kind) {
    case 'clear-sides':
      return clearSidesOverride(doc);
    case 'delete-edge':
      return removeEdge(doc, action.from, action.to);
    case 'remove-from-latent': {
      const m = /\/latent_sets\/(\d+)/.exec(diag.path ?? '');
      const index = m ? Number(m[1]) : -1;
      const sets = doc.latent_sets ?? [];
      if (index < 0 || index >= sets.length) return null;
      const set = sets[index] as (typeof sets)[number];
      const members = set.members.filter((v) => !action.variables.includes(v));
      if (members.length < 2) {
        return { ...doc, latent_sets: sets.filter((_, i) => i !== index) };
      }
      return {
        ...doc,
        latent_sets: sets.map((ls, i) => (i === index ? { ...ls, members } : ls)),
      };
    }
    case 'move-right': {
      const seed = new Set([...effective.right, ...action.variables]);
      const right = rightClosure(doc, seed);
      const left = all.filter((n) => !right.has(n));
      return setSidesOverride(doc, left, [...right].sort());
    }
    case 'move-left': {
      const rightSet = new Set(effective.right);
      // The engine's sentence already lists the forced closure; recompute it anyway
      // so the result is admissible even when only the first variable is named.
      const moved = new Set<string>();
      for (const v of action.variables) {
        moved.add(v);
        leftMoveClosure(doc, v, rightSet).forEach((w) => moved.add(w));
      }
      const right = all.filter((n) => rightSet.has(n) && !moved.has(n));
      const left = all.filter((n) => !right.includes(n));
      return setSidesOverride(doc, left, right);
    }
  }
}

/** Offending directed edge for highlighting, from the diagnostic's path or payload. */
export function offendingEdge(doc: Cobound, diag: Diagnostic): { from: string; to: string } | null {
  const m = /\/edges\/(\d+)/.exec(diag.path ?? '');
  if (m) {
    const e = doc.edges[Number(m[1])];
    if (e) return e;
  }
  if (diag.edges && diag.edges.length > 0) return diag.edges[0] as { from: string; to: string };
  return null;
}

/** Index of the offending latent set, from the diagnostic's path or payload. */
export function offendingLatentIndex(diag: Diagnostic): number | null {
  const m = /\/latent_sets\/(\d+)/.exec(diag.path ?? '');
  if (m) return Number(m[1]);
  if (diag.latent_sets && diag.latent_sets.length > 0) return diag.latent_sets[0] as number;
  return null;
}
