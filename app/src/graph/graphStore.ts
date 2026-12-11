// Graph editing store (card A2): undo/redo history plus commit wrappers around the
// pure transforms in `./edit`. Every edit goes through `useProject.applyEdit`, so
// the debounced live `compile` runs on change.
//
// History snapshots cover only the graph-owned fields (variables, edges,
// latent_sets, monotone_edges, sides, layout, and the observation, which
// rename/delete rewrite structurally). Query and constraint *text* is never
// snapshotted: undo/redo keep the current text and rewrite it only by the rename
// delta of the edit being undone/redone, so typing a query after a graph edit is
// never silently reverted by Undo.
import { create } from 'zustand';
import { useProject } from '../project/store';
import type { Cobound } from '../model/types';
import {
  addEdge,
  addLatentArc,
  addVariable,
  clearSidesOverride,
  deleteVariable,
  mergeLatentSets,
  removeEdge,
  removeLatentArc,
  removeLatentSet,
  renameManyInText,
  renameVariable,
  setLevels,
  setNodePosition,
  setSidesOverride,
  toggleMonotone,
} from './edit';

const HISTORY_LIMIT = 200;

/** The graph-owned slice of a document that history snapshots and restores. */
export type GraphSnapshot = Pick<
  Cobound,
  'variables' | 'edges' | 'latent_sets' | 'monotone_edges' | 'sides' | 'layout' | 'observation'
>;

function graphSnapshot(doc: Cobound): GraphSnapshot {
  return structuredClone({
    variables: doc.variables,
    edges: doc.edges,
    latent_sets: doc.latent_sets,
    monotone_edges: doc.monotone_edges,
    sides: doc.sides,
    layout: doc.layout,
    observation: doc.observation,
  });
}

/**
 * Rename delta between two graph states, as a map from `fromNames` to `toNames`.
 * A single graph edit renames at most one variable and preserves variable order,
 * so when the counts match, index-wise differences are exactly the renames; an
 * add/delete edit (counts differ) carries no rename delta.
 */
export function renameDelta(fromNames: string[], toNames: string[]): Map<string, string> {
  const out = new Map<string, string>();
  if (fromNames.length !== toNames.length) return out;
  fromNames.forEach((from, i) => {
    const to = toNames[i] as string;
    if (from !== to) out.set(from, to);
  });
  return out;
}

/** Restore the snapshot's graph fields onto `doc`, rewriting its query/constraint
 *  text by the rename delta `textRenames` (current names → restored names). */
function applySnapshot(
  doc: Cobound,
  snap: GraphSnapshot,
  textRenames: Map<string, string>,
): Cobound {
  const next: Cobound = {
    ...doc,
    variables: structuredClone(snap.variables),
    edges: structuredClone(snap.edges),
    latent_sets: structuredClone(snap.latent_sets),
    monotone_edges: structuredClone(snap.monotone_edges),
    sides: structuredClone(snap.sides),
    layout: structuredClone(snap.layout),
    observation: structuredClone(snap.observation),
  };
  if (textRenames.size > 0) {
    if (doc.query !== undefined) next.query = renameManyInText(doc.query, textRenames);
    if (doc.constraints !== undefined)
      next.constraints = doc.constraints.map((c) => renameManyInText(c, textRenames));
  }
  return next;
}

export interface GraphHistoryState {
  past: GraphSnapshot[];
  future: GraphSnapshot[];
  canUndo: boolean;
  canRedo: boolean;
  /** Apply a graph edit, recording the previous graph state for undo. */
  commit(change: (doc: Cobound) => Cobound): void;
  undo(): void;
  redo(): void;
  reset(): void;
  // -- commit wrappers -------------------------------------------------------
  addVariable(name: string, levels?: number): void;
  renameVariable(oldName: string, newName: string): void;
  deleteVariable(name: string): void;
  setLevels(name: string, levels: number): void;
  addEdge(from: string, to: string): void;
  removeEdge(from: string, to: string): void;
  toggleMonotone(from: string, to: string): void;
  addLatentArc(a: string, b: string): void;
  removeLatentArc(a: string, b: string): void;
  removeLatentSet(index: number): void;
  mergeLatentSets(indexes: number[]): void;
  setNodePosition(name: string, x: number, y: number): void;
  setSidesOverride(left: string[], right: string[]): void;
  clearSidesOverride(): void;
  autoLayout(): void;
}

export const useGraphHistory = create<GraphHistoryState>((set, get) => ({
  past: [],
  future: [],
  canUndo: false,
  canRedo: false,

  commit(change) {
    const doc = useProject.getState().doc;
    if (!doc) return;
    const next = change(doc);
    if (next === doc) return;
    set((s) => ({
      past: [...s.past, graphSnapshot(doc)].slice(-HISTORY_LIMIT),
      future: [],
      canUndo: true,
      canRedo: false,
    }));
    useProject.getState().applyEdit(() => next);
  },

  undo() {
    const { past, future } = get();
    const prev = past[past.length - 1];
    const doc = useProject.getState().doc;
    if (!prev || !doc) return;
    // Current text is kept; only the rename delta of this edit is rewritten back.
    const textRenames = renameDelta(
      doc.variables.map((v) => v.name),
      prev.variables.map((v) => v.name),
    );
    set({
      past: past.slice(0, -1),
      future: [graphSnapshot(doc), ...future].slice(0, HISTORY_LIMIT),
      canUndo: past.length > 1,
      canRedo: true,
    });
    useProject.getState().applyEdit(() => applySnapshot(doc, prev, textRenames));
  },

  redo() {
    const { past, future } = get();
    const next = future[0];
    const doc = useProject.getState().doc;
    if (!next || !doc) return;
    const textRenames = renameDelta(
      doc.variables.map((v) => v.name),
      next.variables.map((v) => v.name),
    );
    set({
      past: [...past, graphSnapshot(doc)].slice(-HISTORY_LIMIT),
      future: future.slice(1),
      canUndo: true,
      canRedo: future.length > 1,
    });
    useProject.getState().applyEdit(() => applySnapshot(doc, next, textRenames));
  },

  reset() {
    set({ past: [], future: [], canUndo: false, canRedo: false });
  },

  addVariable: (name, levels) => get().commit((d) => addVariable(d, name, levels ?? 2)),
  renameVariable: (oldName, newName) => get().commit((d) => renameVariable(d, oldName, newName)),
  deleteVariable: (name) => get().commit((d) => deleteVariable(d, name)),
  setLevels: (name, levels) => get().commit((d) => setLevels(d, name, levels)),
  addEdge: (from, to) => get().commit((d) => addEdge(d, from, to)),
  removeEdge: (from, to) => get().commit((d) => removeEdge(d, from, to)),
  toggleMonotone: (from, to) => get().commit((d) => toggleMonotone(d, from, to)),
  addLatentArc: (a, b) => get().commit((d) => addLatentArc(d, a, b)),
  removeLatentArc: (a, b) => get().commit((d) => removeLatentArc(d, a, b)),
  removeLatentSet: (index) => get().commit((d) => removeLatentSet(d, index)),
  mergeLatentSets: (indexes) => get().commit((d) => mergeLatentSets(d, indexes)),
  setNodePosition: (name, x, y) => get().commit((d) => setNodePosition(d, name, x, y)),
  setSidesOverride: (left, right) => get().commit((d) => setSidesOverride(d, left, right)),
  clearSidesOverride: () => get().commit((d) => clearSidesOverride(d)),
  autoLayout: () =>
    get().commit((d) => {
      // Re-layer by unpinning: with no saved positions `graphOf` places every
      // node by auto-layout, and later edge edits keep re-layering the undragged
      // drawing instead of freezing it in this snapshot. Always recorded, so
      // Undo returns to the previous (possibly pinned) layout.
      return { ...d, layout: { ...(d.layout ?? {}), nodes: {} } };
    }),
}));
