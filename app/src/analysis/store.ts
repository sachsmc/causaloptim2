import { create } from 'zustand';
import { getEngine, type CompileResult, type Diagnostic, type Phase } from '../engine';
import type { BoundResult } from '../model/types';
import { useProject } from '../project/store';

export type SolveStatus = 'idle' | 'running' | 'done' | 'failed' | 'cancelled';

export interface AnalysisState {
  /** `compile` (cheap, runs on every edit): sides, sizes, live diagnostics. */
  compile: { result: CompileResult | null; diagnostics: Diagnostic[]; pending: boolean };
  solve: {
    status: SolveStatus;
    /** `Date.now()` when the running solve started (for the elapsed-time display). */
    startedAt: number | null;
    /** Whether the running solve also computes certificates. */
    withCertificates: boolean;
    phase: Phase | null;
    fraction: number;
    result: BoundResult | null;
    diagnostics: Diagnostic[];
  };
  refreshCompile(): Promise<void>;
  startSolve(options?: { prune?: boolean; certificates?: boolean }): Promise<void>;
  cancelSolve(): void;
  resetSolve(): void;
}

let compileSeq = 0;
let solveController: AbortController | null = null;

const idleSolve: AnalysisState['solve'] = {
  status: 'idle',
  startedAt: null,
  withCertificates: false,
  phase: null,
  fraction: 0,
  result: null,
  diagnostics: [],
};

export const useAnalysis = create<AnalysisState>((set) => ({
  compile: { result: null, diagnostics: [], pending: false },
  solve: idleSolve,

  async refreshCompile() {
    const doc = useProject.getState().doc;
    const seq = ++compileSeq;
    if (!doc) {
      set({ compile: { result: null, diagnostics: [], pending: false } });
      return;
    }
    set((s) => ({ compile: { ...s.compile, pending: true } }));
    const res = await getEngine().compile(doc);
    if (seq !== compileSeq) return; // a newer request superseded this one
    set({
      compile: {
        result: res.ok ? (res.result ?? null) : null,
        diagnostics: res.diagnostics,
        pending: false,
      },
    });
  },

  async startSolve(solveOptions?: { prune?: boolean; certificates?: boolean }) {
    const doc = useProject.getState().doc;
    if (!doc) return;
    solveController?.abort();
    const controller = new AbortController();
    solveController = controller;
    set({
      solve: {
        ...idleSolve,
        status: 'running',
        startedAt: Date.now(),
        withCertificates: solveOptions?.certificates ?? false,
      },
    });
    const res = await getEngine().solve(
      doc,
      {
        prune: solveOptions?.prune ?? true,
        certificates: solveOptions?.certificates ?? false,
      },
      {
        signal: controller.signal,
        onProgress: (p) => {
          if (solveController === controller) {
            set((s) => ({ solve: { ...s.solve, phase: p.phase, fraction: p.fraction } }));
          }
        },
      },
    );
    if (solveController !== controller) return;
    solveController = null;
    if (controller.signal.aborted) {
      set({ solve: { ...idleSolve, status: 'cancelled', diagnostics: res.diagnostics } });
    } else if (res.ok && res.result) {
      set({
        solve: {
          ...idleSolve,
          status: 'done',
          fraction: 1,
          result: res.result,
          diagnostics: res.diagnostics,
        },
      });
    } else {
      set({ solve: { ...idleSolve, status: 'failed', diagnostics: res.diagnostics } });
    }
  },

  cancelSolve() {
    solveController?.abort();
  },

  resetSolve() {
    solveController?.abort();
    solveController = null;
    set({ solve: idleSolve });
  },
}));
