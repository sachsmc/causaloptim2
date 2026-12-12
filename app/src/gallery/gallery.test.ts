import { describe, expect, it } from 'vitest';
import { GALLERY, findGalleryEntry, galleryFileName } from './gallery';
import { decodeShare, encodeShare, openSharedProject, shareHash, sharePayload } from './share';

describe('share links', () => {
  it('round-trips a document through the compressed hash payload', () => {
    const text = '{"schema_version":"1.0.0","query":"π"}\n';
    const payload = encodeShare(text);
    expect(payload).not.toContain(' ');
    expect(payload).not.toContain('+');
    expect(payload).not.toContain('/');
    expect(payload).not.toContain('=');
    expect(decodeShare(payload)).toBe(text);
  });

  it('produces a `#/p/…` hash that sharePayload extracts', () => {
    const hash = shareHash('hello');
    expect(hash.startsWith('#/p/')).toBe(true);
    expect(decodeShare(sharePayload(hash) ?? '')).toBe('hello');
  });

  it('extracts the payload from a full URL and rejects non-share hashes', () => {
    expect(sharePayload('http://host/causaloptim2/#/p/abc123?x=1')).toBe('abc123');
    expect(sharePayload('#/p/')).toBeNull();
    expect(sharePayload('#pane-graph')).toBeNull();
    expect(sharePayload('')).toBeNull();
  });

  it('returns null for a damaged payload', () => {
    expect(decodeShare('%%%not compressed%%%')).toBeNull();
  });

  it('opens the shared project through openText', () => {
    const hash = shareHash('{"schema_version":"1.0.0"}');
    const opened: string[] = [];
    const had = openSharedProject((name, text) => {
      opened.push(`${name}:${text}`);
      return true;
    }, hash);
    expect(had).toBe(true);
    expect(opened).toEqual(['shared.cobound:{"schema_version":"1.0.0"}']);
  });
});

describe('example gallery', () => {
  it('carries the named published examples', () => {
    const ids = GALLERY.map((e) => e.id);
    for (const required of [
      'iv_ate',
      'med_cde',
      'med_nde',
      'med_cde_mono',
      'two_ivs',
      'ods_iv',
      'mr_ternary_iv',
    ]) {
      expect(ids).toContain(required);
    }
    expect(ids.length).toBeGreaterThanOrEqual(12);
  });

  it('has unique ids, valid JSON and a query per entry', () => {
    const unique = new Set(GALLERY.map((e) => e.id));
    expect(unique.size).toBe(GALLERY.length);
    for (const entry of GALLERY) {
      const doc = JSON.parse(entry.text) as { query?: string };
      expect(doc.query).toBe(entry.query);
      expect(entry.query.length).toBeGreaterThan(0);
      expect(findGalleryEntry(entry.id)).toBe(entry);
      expect(galleryFileName(entry)).toBe(`${entry.id}.cobound`);
    }
  });

  it('finds nothing for an unknown id', () => {
    expect(findGalleryEntry('no-such-case')).toBeUndefined();
  });
});
