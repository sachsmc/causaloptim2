// Covariate workflow state (V3, proposal §6): the "Add covariate" flow,
// its data CSV, and the last engine result. The result is tagged with the
// model revision it was computed from, so editing the DAG afterwards marks
// it stale instead of presenting it for the new model. `revision` here is
// the project store's edit counter, read through `useProject.getState()`.
import { create } from 'zustand';
import { getEngine, type Diagnostic } from '../engine';
import type { Cobound } from '../model/types';
import { useProject } from '../project/store';
import { parseCsv, type CsvData } from '../results/csv';
import { buildCovariateRequest, roleOf, type CovariateRole } from './model';
import type { CovariateAnalysis } from './types';

export type CovariateStatus = 'idle' | 'running' | 'done' | 'failed';

export interface CovariateState {
  covariate: string;
  /** Levels for an ancillary covariate; for a placed one the DAG's levels rule. */
  levels: number;
  /** Explicit role choice; null = derived from the model. */
  role: CovariateRole | null;
  samples: number;
  seed: number;
  data: CsvData | null;
  dataName: string;
  dataError: string | null;
  status: CovariateStatus;
  result: CovariateAnalysis | null;
  /** Project revision the result belongs to; stale when it differs. */
  resultRevision: number | null;
  diagnostics: Diagnostic[];
  error: string | null;

  setCovariate(name: string): void;
  setLevels(levels: number): void;
  setRole(role: CovariateRole | null): void;
  setSamples(samples: number): void;
  setSeed(seed: number): void;
  setData(data: CsvData | null, name: string): void;
  setDataError(message: string | null): void;
  loadDataCsv(name: string, text: string): void;
  clearData(): void;
  run(): Promise<void>;
  reset(): void;
}

export const useCovariate = create<CovariateState>((set, get) => ({
  covariate: 'S',
  levels: 2,
  role: null,
  samples: 200,
  seed: 1,
  data: null,
  dataName: '',
  dataError: null,
  status: 'idle',
  result: null,
  resultRevision: null,
  diagnostics: [],
  error: null,

  setCovariate: (covariate) => set({ covariate }),
  setLevels: (levels) => set({ levels }),
  setRole: (role) => set({ role }),
  setSamples: (samples) => set({ samples }),
  setSeed: (seed) => set({ seed }),
  setData: (data, name) => set({ data, dataName: name, dataError: null }),
  setDataError: (message) => set({ dataError: message }),

  loadDataCsv(name, text) {
    try {
      const data = parseCsv(text);
      if (!data.variables.includes(get().covariate)) {
        set({
          dataError: `The CSV has no ${get().covariate} column (got: ${data.variables.join(', ')}).`,
        });
        return;
      }
      set({ data, dataName: name, dataError: null });
    } catch (e) {
      set({ data: null, dataName: '', dataError: e instanceof Error ? e.message : String(e) });
    }
  },

  clearData: () => set({ data: null, dataName: '', dataError: null }),

  async run() {
    const doc = useProject.getState().doc;
    if (!doc) return;
    const s = get();
    set({ status: 'running', diagnostics: [], error: null });
    try {
      const role = s.role ?? roleOf(doc, s.covariate);
      const request = buildCovariateRequest(doc, {
        covariate: s.covariate,
        levels: s.levels,
        role,
        data: s.data,
        samples: s.samples,
        seed: s.seed,
      });
      const res = await getEngine().covariates(request);
      if (res.ok && res.result) {
        // Guard against a silent role mismatch: the engine decides the role
        // from the model it received, so a mismatch means the request did
        // not carry the role the user chose.
        if (res.result.role !== role) {
          set({
            status: 'failed',
            result: null,
            resultRevision: null,
            diagnostics: res.diagnostics,
            error: `The engine returned role "${res.result.role}" but "${role}" was chosen.`,
          });
          return;
        }
        set({
          status: 'done',
          result: res.result,
          resultRevision: useProject.getState().revision,
          diagnostics: res.diagnostics,
        });
      } else {
        set({
          status: 'failed',
          result: null,
          resultRevision: null,
          diagnostics: res.diagnostics,
          error: res.diagnostics[0]?.message ?? 'The covariate analysis failed.',
        });
      }
    } catch (e) {
      set({
        status: 'failed',
        result: null,
        resultRevision: null,
        diagnostics: [],
        error: e instanceof Error ? e.message : String(e),
      });
    }
  },

  reset: () =>
    set({
      status: 'idle',
      result: null,
      resultRevision: null,
      diagnostics: [],
      error: null,
    }),
}));

/** Effective role: the explicit choice, or derived from the model. */
export function effectiveRole(doc: Cobound | null, s: CovariateState): CovariateRole | null {
  if (!doc) return s.role;
  return s.role ?? roleOf(doc, s.covariate);
}
