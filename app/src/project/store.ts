import { create } from 'zustand';
import { EXAMPLES } from '../engine/mock';
import type { Cobound } from '../model/types';
import { createFileService, type FileService, type FileTarget } from './files';
import { addRecent, clearRecent, loadRecent, removeRecent, type RecentEntry } from './recent';
import { parseCobound, serializeCobound, type ProjectError } from './validate';

let fileService: FileService | null = null;

function files(): FileService {
  fileService ??= createFileService();
  return fileService;
}

/** Tests inject a fake; B2/A-cards never need this. */
export function setFileService(service: FileService | null): void {
  fileService = service;
}

export const EMPTY_PROJECT: Cobound = {
  schema_version: '1.0.0',
  metadata: { title: 'Untitled' },
  variables: [
    { name: 'X', levels: 2, role: 'exposure' },
    { name: 'Y', levels: 2, role: 'outcome' },
  ],
  edges: [{ from: 'X', to: 'Y' }],
  latent_sets: [{ members: ['X', 'Y'] }],
  query: 'ATE(X -> Y)',
};

function slug(s: string): string {
  return (
    s
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'untitled'
  );
}

export interface ProjectState {
  doc: Cobound | null;
  /** Bumped on every change to `doc`, so effects can depend on it cheaply. */
  revision: number;
  /** Changes only when a project is successfully loaded, not on edits or saves. */
  loadGeneration: number;
  target: FileTarget | null;
  dirty: boolean;
  /** Validation problems of the last file that failed to open. */
  openErrors: ProjectError[] | null;
  openErrorName: string | null;
  recent: RecentEntry[];
  notice: string | null;

  newProject(): void;
  openFromDialog(): Promise<void>;
  openText(name: string, text: string, path?: string): boolean;
  openExample(id: string): void;
  openRecent(entry: RecentEntry): Promise<void>;
  save(): Promise<void>;
  saveAs(): Promise<void>;
  /**
   * Replace the document (graph editing, card A2). Marks the project dirty and bumps the
   * revision, so the debounced live `compile` in App.tsx runs. Returns false when no
   * project is open.
   */
  applyEdit(change: (doc: Cobound) => Cobound): boolean;
  setQuery(query: string): void;
  setConstraints(constraints: string[]): void;
  forgetRecent(id: string): void;
  clearRecent(): void;
  dismissOpenErrors(): void;
  /** Show a status-bar notice without touching the project (e.g. a damaged share link). */
  setNotice(message: string): void;
}

export const useProject = create<ProjectState>((set, get) => {
  let projectGeneration = 0;
  const load = (doc: Cobound, target: FileTarget | null, dirty: boolean) => {
    projectGeneration++;
    set((s) => ({
      doc,
      target,
      dirty,
      revision: s.revision + 1,
      loadGeneration: s.loadGeneration + 1,
      openErrors: null,
      openErrorName: null,
      notice: null,
    }));
  };

  const edit = (change: (doc: Cobound) => Cobound) =>
    set((s) => (s.doc ? { doc: change(s.doc), dirty: true, revision: s.revision + 1 } : s));

  async function doSave(asNew: boolean) {
    const { doc, target, revision } = get();
    if (!doc) return;
    const generation = projectGeneration;
    const text = serializeCobound({
      ...doc,
      metadata: { ...doc.metadata, modified: new Date().toISOString() },
    });
    const suggested = `${slug(doc.metadata?.title ?? target?.name.replace(/\.cobound$/, '') ?? 'untitled')}.cobound`;
    try {
      const saved = await files().save(text, suggested, asNew ? undefined : (target ?? undefined));
      if (!saved) return;
      set((current) => ({
        ...(generation === projectGeneration
          ? {
              target: { name: saved.name, path: saved.path, handle: saved.handle },
              dirty: current.revision !== revision,
            }
          : {}),
        recent: addRecent({
          name: saved.name,
          title: doc.metadata?.title,
          path: saved.path,
          text: saved.path ? undefined : text,
        }),
        notice: `Saved ${saved.name}`,
      }));
    } catch (e) {
      set({ notice: `Could not save: ${e instanceof Error ? e.message : String(e)}` });
    }
  }

  return {
    doc: null,
    revision: 0,
    loadGeneration: 0,
    target: null,
    dirty: false,
    openErrors: null,
    openErrorName: null,
    recent: loadRecent(),
    notice: null,

    newProject: () => load(structuredClone(EMPTY_PROJECT), null, true),

    openText(name, text, path) {
      const outcome = parseCobound(text);
      if (!outcome.ok) {
        set({ openErrors: outcome.errors, openErrorName: name, notice: null });
        return false;
      }
      load(outcome.doc, { name, path }, false);
      set({
        recent: addRecent({
          name,
          title: outcome.doc.metadata?.title,
          path,
          text: path ? undefined : text,
        }),
      });
      return true;
    },

    async openFromDialog() {
      try {
        const file = await files().open();
        if (file) get().openText(file.name, file.text, file.path);
      } catch (e) {
        set({ notice: `Could not open the file: ${e instanceof Error ? e.message : String(e)}` });
      }
    },

    openExample(id) {
      const ex = EXAMPLES.find((e) => e.id === id);
      if (!ex) return;
      // Examples open as untitled copies, so Save asks where to put them.
      const outcome = parseCobound(ex.text);
      if (outcome.ok) load(outcome.doc, { name: `${id}.cobound` }, false);
    },

    async openRecent(entry) {
      try {
        if (entry.path) {
          const file = await files().read(entry.path);
          if (file) {
            get().openText(file.name, file.text, file.path);
            return;
          }
        }
        if (entry.text !== undefined) {
          get().openText(entry.name, entry.text);
          return;
        }
        set({ notice: `${entry.name} is no longer available.`, recent: removeRecent(entry.id) });
      } catch (e) {
        set({
          notice: `Could not open ${entry.name}: ${e instanceof Error ? e.message : String(e)}`,
          recent: removeRecent(entry.id),
        });
      }
    },

    save: () => doSave(false),
    saveAs: () => doSave(true),

    applyEdit: (change: (doc: Cobound) => Cobound) => {
      const doc = get().doc;
      if (!doc) return false;
      const next = change(doc);
      if (next === doc) return false;
      set({ doc: next, dirty: true, revision: get().revision + 1 });
      return true;
    },

    setQuery: (query) =>
      edit((d) => {
        const next = { ...d };
        if (query.trim() === '') delete next.query;
        else next.query = query;
        return next;
      }),
    setConstraints: (constraints) =>
      edit((d) => {
        const next = { ...d };
        if (constraints.length === 0) delete next.constraints;
        else next.constraints = constraints;
        return next;
      }),

    forgetRecent: (id) => set({ recent: removeRecent(id) }),
    clearRecent: () => set({ recent: clearRecent() }),
    dismissOpenErrors: () => set({ openErrors: null, openErrorName: null }),
    setNotice: (message) => set({ notice: message }),
  };
});
