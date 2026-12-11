// Graph editing store (card A2): undo/redo history plus commit wrappers around the
// pure transforms in `./edit`. Every edit goes through `useProject.applyEdit`, so
// the debounced live `compile` runs on change.
import { create } from 'zustand';
import { useProject } from '../project/store';
import type { Cobound } from '../model/types';
import { autoLayoutPositions } from './layout';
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
  renameVariable,
  setLevels,
  setNodePosition,
  setSidesOverride,
  toggleMonotone,
} from './edit';

const HISTORY_LIMIT = 200;

export interface GraphHistoryState {
  past: Cobound[];
  future: Cobound[];
  canUndo: boolean;
  canRedo: boolean;
  /** Apply a graph edit, recording the previous document for undo. */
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
      past: [...s.past, structuredClone(doc)].slice(-HISTORY_LIMIT),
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
    set({
      past: past.slice(0, -1),
      future: [structuredClone(doc), ...future].slice(0, HISTORY_LIMIT),
      canUndo: past.length > 1,
      canRedo: true,
    });
    useProject.getState().applyEdit(() => structuredClone(prev));
  },

  redo() {
    const { past, future } = get();
    const next = future[0];
    const doc = useProject.getState().doc;
    if (!next || !doc) return;
    set({
      past: [...past, structuredClone(doc)].slice(-HISTORY_LIMIT),
      future: future.slice(1),
      canUndo: true,
      canRedo: future.length > 1,
    });
    useProject.getState().applyEdit(() => structuredClone(next));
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
      const pos = autoLayoutPositions(d);
      const nodes = Object.fromEntries(pos.entries());
      return {
        ...d,
        layout: { ...(d.layout ?? {}), nodes: { ...(d.layout?.nodes ?? {}), ...nodes } },
      };
    }),
}));
