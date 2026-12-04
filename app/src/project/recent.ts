// Recent projects, kept in localStorage. In the Tauri shell an entry has a `path` (re-read
// from disk); in the browser it holds a snapshot of the text, because the web build cannot
// reopen a file without the user picking it again.

export interface RecentEntry {
  id: string;
  name: string;
  title?: string;
  path?: string;
  /** Snapshot of the file (web build only). */
  text?: string;
  openedAt: string;
}

const KEY = 'causaloptim2.recent';
export const MAX_RECENT = 8;

export function loadRecent(): RecentEntry[] {
  try {
    const raw = localStorage.getItem(KEY);
    const list = raw ? (JSON.parse(raw) as unknown) : [];
    return Array.isArray(list)
      ? (list as RecentEntry[]).filter(
          (e) => typeof e?.id === 'string' && typeof e?.name === 'string',
        )
      : [];
  } catch {
    return [];
  }
}

function persist(list: RecentEntry[]): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(list));
  } catch {
    // Quota exceeded or storage unavailable: recents are a convenience only.
  }
}

/** Adds (or moves to the front) an entry; entries with the same path or name are replaced. */
export function addRecent(entry: Omit<RecentEntry, 'id' | 'openedAt'>): RecentEntry[] {
  const id = entry.path ?? `web:${entry.name}`;
  const next: RecentEntry = { ...entry, id, openedAt: new Date().toISOString() };
  const list = [next, ...loadRecent().filter((e) => e.id !== id)].slice(0, MAX_RECENT);
  persist(list);
  return list;
}

export function removeRecent(id: string): RecentEntry[] {
  const list = loadRecent().filter((e) => e.id !== id);
  persist(list);
  return list;
}

export function clearRecent(): RecentEntry[] {
  persist([]);
  return [];
}
