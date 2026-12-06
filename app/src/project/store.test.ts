import { readFileSync } from 'node:fs';
import { beforeEach, describe, expect, it } from 'vitest';
import { EXAMPLES } from '../engine/mock';
import type { FileService, OpenedFile } from './files';
import { addRecent, loadRecent, MAX_RECENT } from './recent';
import { setFileService, useProject } from './store';

const bpText = EXAMPLES.find((e) => e.id === 'balke-pearl')!.text;

function fakeFiles(next: OpenedFile | null = null) {
  const saved: { text: string; name: string; path?: string }[] = [];
  const service: FileService = {
    kind: 'tauri',
    open: () => Promise.resolve(next),
    read: (path) => Promise.resolve(next && { ...next, path }),
    save: (text, suggested, target) => {
      const name = target?.name ?? suggested;
      const path = target?.path ?? `/tmp/${name}`;
      saved.push({ text, name, path });
      return Promise.resolve({ name, path });
    },
  };
  return { service, saved };
}

beforeEach(() => {
  useProject.setState({
    doc: null,
    target: null,
    dirty: false,
    openErrors: null,
    recent: [],
    notice: null,
    revision: 0,
  });
});

describe('project store: open', () => {
  it('opens valid text, tracks the file and adds it to recent projects', () => {
    expect(useProject.getState().openText('bp.cobound', bpText)).toBe(true);
    const s = useProject.getState();
    expect(s.doc?.metadata?.title).toBe('Balke-Pearl instrumental variable');
    expect(s.target?.name).toBe('bp.cobound');
    expect(s.dirty).toBe(false);
    expect(s.recent.map((r) => r.name)).toEqual(['bp.cobound']);
    expect(loadRecent()[0]?.text).toBe(bpText); // web build keeps a snapshot
  });

  it('keeps the old project and reports errors when the file is invalid', () => {
    useProject.getState().openText('bp.cobound', bpText);
    const ok = useProject.getState().openText('bad.cobound', '{"schema_version":"1.0.0"}');
    expect(ok).toBe(false);
    const s = useProject.getState();
    expect(s.openErrors?.length).toBeGreaterThan(0);
    expect(s.openErrorName).toBe('bad.cobound');
    expect(s.doc?.metadata?.title).toBe('Balke-Pearl instrumental variable');
    expect(s.recent.map((r) => r.name)).toEqual(['bp.cobound']);
    s.dismissOpenErrors();
    expect(useProject.getState().openErrors).toBeNull();
  });

  it('opens through the file service dialog', async () => {
    const { service } = fakeFiles({ name: 'bp.cobound', path: '/data/bp.cobound', text: bpText });
    setFileService(service);
    await useProject.getState().openFromDialog();
    expect(useProject.getState().target).toEqual({ name: 'bp.cobound', path: '/data/bp.cobound' });
    expect(useProject.getState().recent[0]?.path).toBe('/data/bp.cobound');
    expect(useProject.getState().recent[0]?.text).toBeUndefined(); // desktop re-reads from disk
  });

  it('opens examples and new projects', () => {
    useProject.getState().openExample('iv-monotone');
    expect(useProject.getState().doc?.constraints).toEqual(['X(Z = 1) >= X(Z = 0)']);
    useProject.getState().newProject();
    expect(useProject.getState().doc?.metadata?.title).toBe('Untitled');
    expect(useProject.getState().dirty).toBe(true);
  });
});

describe('project store: save', () => {
  it.each(['iv_bivariate', 'iv_experimental_arm', 'iv_missing_cell', 'iv_missing_x1_z1'])(
    'opens, saves and reopens X1 corpus project %s preserving its fields',
    async (id) => {
      const text = readFileSync(`../corpus/cases/${id}.cobound`, 'utf8');
      const original = JSON.parse(text);
      const { service, saved } = fakeFiles();
      setFileService(service);
      expect(useProject.getState().openText(`${id}.cobound`, text)).toBe(true);
      await useProject.getState().save();
      expect(saved).toHaveLength(1);
      const result = JSON.parse(saved[0]!.text);
      expect(result).toEqual({
        ...original,
        metadata: { ...original.metadata, modified: expect.any(String) },
      });
      expect(useProject.getState().openText('reopened.cobound', saved[0]!.text)).toBe(true);
      expect(useProject.getState().doc).toEqual(result);
    },
  );

  it('keeps edits made while a save is in flight dirty', async () => {
    const { service } = fakeFiles();
    let finish!: (value: { name: string; path: string }) => void;
    service.save = () =>
      new Promise((resolve) => {
        finish = resolve;
      });
    setFileService(service);
    useProject.getState().openText('bp.cobound', bpText);
    const pending = useProject.getState().save();
    useProject.getState().setQuery('ATE(X -> Y)');
    finish({ name: 'bp.cobound', path: '/data/bp.cobound' });
    await pending;
    expect(useProject.getState().dirty).toBe(true);
    expect(useProject.getState().doc?.query).toBe('ATE(X -> Y)');
    expect(useProject.getState().target?.path).toBe('/data/bp.cobound');
  });

  it('does not attach a completed save to a newly opened project', async () => {
    const { service } = fakeFiles();
    let finish!: (value: { name: string; path: string }) => void;
    service.save = () =>
      new Promise((resolve) => {
        finish = resolve;
      });
    setFileService(service);
    useProject.getState().openText('bp.cobound', bpText);
    const pending = useProject.getState().save();
    useProject.getState().newProject();
    finish({ name: 'bp.cobound', path: '/data/bp.cobound' });
    await pending;
    expect(useProject.getState().target).toBeNull();
    expect(useProject.getState().dirty).toBe(true);
    expect(useProject.getState().doc?.metadata?.title).toBe('Untitled');
  });

  it('saves valid JSON that re-opens identically, clears dirty and updates recent', async () => {
    const { service, saved } = fakeFiles();
    setFileService(service);
    useProject.getState().openText('bp.cobound', bpText, '/data/bp.cobound');
    useProject.getState().setQuery('ATE(X -> Y)');
    expect(useProject.getState().dirty).toBe(true);
    await useProject.getState().save();
    expect(saved).toHaveLength(1);
    expect(saved[0]?.path).toBe('/data/bp.cobound');
    expect(useProject.getState().dirty).toBe(false);

    const reopened = useProject.getState();
    expect(reopened.openText('again.cobound', saved[0]!.text)).toBe(true);
    expect(useProject.getState().doc?.query).toBe('ATE(X -> Y)');
    expect(typeof useProject.getState().doc?.metadata?.modified).toBe('string');
  });

  it('Save as asks for a new location even when the project has one', async () => {
    const { service, saved } = fakeFiles();
    setFileService(service);
    useProject.getState().openText('bp.cobound', bpText, '/data/bp.cobound');
    await useProject.getState().saveAs();
    expect(saved[0]?.name).toBe('balke-pearl-instrumental-variable.cobound');
  });

  it('removing the query deletes the field (drafts may have none)', () => {
    useProject.getState().openText('bp.cobound', bpText);
    useProject.getState().setQuery('   ');
    expect(useProject.getState().doc).not.toHaveProperty('query');
  });
});

describe('recent projects', () => {
  it('moves re-opened entries to the front without duplicates and caps the list', () => {
    for (let i = 0; i < MAX_RECENT + 3; i++) addRecent({ name: `p${i}.cobound`, text: '{}' });
    addRecent({ name: 'p5.cobound', text: '{}' });
    const list = loadRecent();
    expect(list).toHaveLength(MAX_RECENT);
    expect(list[0]?.name).toBe('p5.cobound');
    expect(new Set(list.map((r) => r.id)).size).toBe(MAX_RECENT);
  });

  it('re-opens a web snapshot and drops entries that vanished', async () => {
    useProject.getState().openText('bp.cobound', bpText);
    const entry = useProject.getState().recent[0]!;
    useProject.setState({ doc: null });
    await useProject.getState().openRecent(entry);
    expect(useProject.getState().doc).not.toBeNull();

    const { service } = fakeFiles(null);
    setFileService(service);
    const gone = { id: '/gone.cobound', name: 'gone.cobound', path: '/gone.cobound', openedAt: '' };
    await useProject.getState().openRecent(gone);
    expect(useProject.getState().notice).toMatch(/no longer available/);
  });

  it('tolerates corrupt storage', () => {
    localStorage.setItem('causaloptim2.recent', '{not json');
    expect(loadRecent()).toEqual([]);
  });
});
