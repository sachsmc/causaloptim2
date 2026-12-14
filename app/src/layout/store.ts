// Workspace layout: pane split fractions, the explain drawer width and the
// maximized pane. Sizes persist in localStorage, so a resized workspace survives
// a reload; a bad or missing entry falls back to the defaults.
import { create } from 'zustand';

export type PaneArea = 'graph' | 'query' | 'constraints' | 'results' | 'explain';

export interface LayoutSizes {
  /** Width of the left column (graph, constraints) as a fraction of both columns. */
  left: number;
  /** Height of the graph pane as a fraction of the left column. */
  leftTop: number;
  /** Height of the query pane as a fraction of the right column. */
  rightTop: number;
  /** Width of the explain drawer in px. */
  explainWidth: number;
  /** Height of the graph canvas as a fraction of the canvas plus the details panel. */
  graphCanvas: number;
}

export const DEFAULT_LAYOUT: LayoutSizes = {
  left: 0.55,
  leftTop: 0.64,
  rightTop: 0.5,
  explainWidth: 420,
  graphCanvas: 0.68,
};

const KEY = 'causaloptim2.layout';

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Keep every stored size in a usable range (a pane can always be dragged back). */
export function sanitizeLayout(raw: unknown): LayoutSizes {
  const out = { ...DEFAULT_LAYOUT };
  if (!raw || typeof raw !== 'object') return out;
  const r = raw as Record<string, unknown>;
  for (const k of ['left', 'leftTop', 'rightTop', 'graphCanvas'] as const) {
    const v = r[k];
    if (typeof v === 'number' && Number.isFinite(v)) out[k] = clamp(v, 0.05, 0.95);
  }
  const w = r.explainWidth;
  if (typeof w === 'number' && Number.isFinite(w)) out.explainWidth = clamp(w, 240, 2000);
  return out;
}

function load(): LayoutSizes {
  try {
    const text = localStorage.getItem(KEY);
    return sanitizeLayout(text ? JSON.parse(text) : null);
  } catch {
    return { ...DEFAULT_LAYOUT };
  }
}

function persist(sizes: LayoutSizes) {
  try {
    localStorage.setItem(KEY, JSON.stringify(sizes));
  } catch {
    // Storage may be unavailable (private mode); the layout then lasts for the session.
  }
}

interface LayoutState {
  sizes: LayoutSizes;
  maximized: PaneArea | null;
  setSize<K extends keyof LayoutSizes>(key: K, value: LayoutSizes[K]): void;
  resetSize(key: keyof LayoutSizes): void;
  resetAll(): void;
  toggleMaximized(area: PaneArea): void;
  setMaximized(area: PaneArea | null): void;
}

export const useLayout = create<LayoutState>((set, get) => ({
  sizes: load(),
  maximized: null,
  setSize(key, value) {
    const sizes = sanitizeLayout({ ...get().sizes, [key]: value });
    persist(sizes);
    set({ sizes });
  },
  resetSize(key) {
    const sizes = { ...get().sizes, [key]: DEFAULT_LAYOUT[key] };
    persist(sizes);
    set({ sizes });
  },
  resetAll() {
    persist(DEFAULT_LAYOUT);
    set({ sizes: { ...DEFAULT_LAYOUT }, maximized: null });
  },
  toggleMaximized(area) {
    set((s) => ({ maximized: s.maximized === area ? null : area }));
  },
  setMaximized(area) {
    set({ maximized: area });
  },
}));
