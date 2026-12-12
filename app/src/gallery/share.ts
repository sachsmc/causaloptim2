// Share links: the compressed `.cobound` document carried in the URL hash.
//
// Format: `#/p/<payload>`, where the payload is the LZ-compressed document
// with the URL-safe alphabet of lz-string's `compressToEncodedURIComponent`
// (no whitespace/`+`/`/`/`=`), so it survives verbatim in a fragment. The
// payload is self-describing, so a link opened later (or in a build with a
// different `base`) still decodes. The hash is path-independent, so links
// work under any sub-path (GitHub Pages) and in the desktop shell.
//
// The format is versioned by the `p` prefix; future versions can add
// `p2`, … without breaking old links.
//
// (An earlier revision gzipped the document with the platform
// CompressionStream; that stream hangs in headless Chromium, so share links
// never materialised there. lz-string is a small, dependency-free LZ77 codec
// and is synchronous, which also keeps the share button off the stream API.)

import { compressToEncodedURIComponent, decompressFromEncodedURIComponent } from 'lz-string';

const PREFIX = '#/p/';

/** Current `base` from the build (Vite `base`, see vite.config.ts). */
export function appBase(): string {
  const base = import.meta.env.BASE_URL as string | undefined;
  return base && base !== '' ? base : '/';
}

/** Encode a `.cobound` document into the hash payload (without `#/p/`). */
export function encodeShare(text: string): string {
  return compressToEncodedURIComponent(text);
}

/** Decode a payload back into the document text, or `null` on failure. */
export function decodeShare(payload: string): string | null {
  return decompressFromEncodedURIComponent(payload);
}

/** The share hash (`#/p/…`) for a document. */
export function shareHash(text: string): string {
  return PREFIX + encodeShare(text);
}

/** Extract the payload from a hash or URL-ish string, or `null`. */
export function sharePayload(hash: string): string | null {
  const i = hash.indexOf(PREFIX);
  if (i < 0) return null;
  const payload = hash.slice(i + PREFIX.length).split(/[?#\s]/)[0];
  return payload ? payload : null;
}

/**
 * Open the document carried by the current URL hash, if there is one.
 * Returns `true` when a share payload was present (even if it did not
 * decode) so the caller can clear it.
 */
export function openSharedProject(
  openText: (name: string, text: string) => boolean,
  hash: string = window.location.hash,
  notice?: (message: string) => void,
): boolean {
  const payload = sharePayload(hash);
  if (payload === null) return false;
  const text = decodeShare(payload);
  if (text === null) {
    notice?.('The shared link is damaged and cannot be decoded.');
  } else if (!openText('shared.cobound', text)) {
    notice?.('The shared link contains a project this version cannot open.');
  }
  return true;
}
