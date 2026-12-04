// File access behind one interface: the browser (file input, File System Access API or a
// download) and the Tauri shell (native dialogs plus the `read_project_file` /
// `write_project_file` commands of src-tauri/src/lib.rs).

export interface OpenedFile {
  name: string;
  /** Absolute path (Tauri only). */
  path?: string;
  text: string;
}

export interface SavedFile {
  handle?: unknown;
  name: string;
  path?: string;
}

/** Where a project lives, as far as the file service can tell. */
export interface FileTarget {
  name: string;
  path?: string;
  handle?: unknown;
}

export interface FileService {
  readonly kind: 'web' | 'tauri';
  /** Shows an open dialog; `null` when the user cancels. */
  open(): Promise<OpenedFile | null>;
  /** Re-reads a file by path (Tauri). The web build cannot, and returns `null`. */
  read(path: string): Promise<OpenedFile | null>;
  /** Saves; asks for a location when `target` is not given. `null` when cancelled. */
  save(text: string, suggestedName: string, target?: FileTarget): Promise<SavedFile | null>;
}

export const COBOUND_EXTENSION = 'cobound';

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

// ---- web ------------------------------------------------------------------------------

interface PickerWindow {
  showSaveFilePicker?: (options: unknown) => Promise<{
    name: string;
    createWritable: () => Promise<{
      write: (s: string) => Promise<void>;
      close: () => Promise<void>;
    }>;
  }>;
}

function pickWithInput(): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = `.${COBOUND_EXTENSION},.json,application/json`;
    input.hidden = true;
    input.setAttribute('data-testid', 'open-file-input');
    input.addEventListener('change', () => resolve(input.files?.[0] ?? null), { once: true });
    input.addEventListener('cancel', () => resolve(null), { once: true });
    document.body.appendChild(input);
    input.click();
    // The element must stay in the DOM until the picker closes; remove it afterwards.
    const done = () => input.remove();
    input.addEventListener('change', done, { once: true });
    input.addEventListener('cancel', done, { once: true });
  });
}

function download(text: string, name: string): void {
  const url = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function createWebFileService(): FileService {
  return {
    kind: 'web',
    async open() {
      const file = await pickWithInput();
      return file ? { name: file.name, text: await file.text() } : null;
    },
    read() {
      return Promise.resolve(null);
    },
    async save(text, suggestedName, target) {
      const w = window as unknown as PickerWindow;
      const name = target?.name ?? suggestedName;
      const handle = target?.handle as
        | {
            name: string;
            createWritable: () => Promise<{
              write: (s: string) => Promise<void>;
              close: () => Promise<void>;
            }>;
          }
        | undefined;
      try {
        if (handle) {
          const writable = await handle.createWritable();
          await writable.write(text);
          await writable.close();
          return { name: handle.name, handle };
        }
        if (w.showSaveFilePicker) {
          const picked = await w.showSaveFilePicker({
            suggestedName: name,
            types: [
              {
                description: 'causaloptim2 project',
                accept: { 'application/json': [`.${COBOUND_EXTENSION}`] },
              },
            ],
          });
          const writable = await picked.createWritable();
          await writable.write(text);
          await writable.close();
          return { name: picked.name, handle: picked };
        }
      } catch (e) {
        if (e instanceof DOMException && e.name === 'AbortError') return null;
        throw e;
      }
      download(text, name);
      return { name };
    },
  };
}

// ---- Tauri ----------------------------------------------------------------------------

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

export function createTauriFileService(): FileService {
  const filters = [{ name: 'causaloptim2 project', extensions: [COBOUND_EXTENSION, 'json'] }];
  return {
    kind: 'tauri',
    async open() {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const picked = await open({ multiple: false, directory: false, filters });
      if (typeof picked !== 'string') return null;
      return this.read(picked);
    },
    async read(path) {
      const { invoke } = await import('@tauri-apps/api/core');
      const text = await invoke<string>('read_project_file', { path });
      return { name: baseName(path), path, text };
    },
    async save(text, suggestedName, target) {
      const { invoke } = await import('@tauri-apps/api/core');
      let path = target?.path;
      if (!path) {
        const { save } = await import('@tauri-apps/plugin-dialog');
        const picked = await save({ defaultPath: suggestedName, filters });
        if (!picked) return null;
        path = picked;
      }
      await invoke('write_project_file', { path, contents: text });
      return { name: baseName(path), path };
    },
  };
}

export function createFileService(): FileService {
  return isTauri() ? createTauriFileService() : createWebFileService();
}
