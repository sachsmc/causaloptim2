import { LEAN_MODULES } from './leanIndex';

/**
 * Links to the Verso site of the Lean development, built exactly as
 * docs/lean-links.lua builds them: base `lean-site` from docs/_quarto.yml,
 * module from docs/lean-index.lua (generated into leanIndex.ts), anchor
 * `CausalOptim___<declaration with . replaced by ___->`.
 */
export const LEAN_SITE = 'https://sachsmc.github.io/causaloptim-lean/';

/** `theorem` is relative to `CausalOptim` (e.g. `Bound.proposition4_valid`). */
export function leanUrl(theorem: string): string | null {
  const name = theorem.replace(/^CausalOptim\./, '');
  const module = LEAN_MODULES[name];
  if (!module) return null;
  if (name === 'Query.alphaR_mem_binary') {
    return `${LEAN_SITE}CausalOptim/${module}/#CausalOptim___Query___AtomicQuery___alphaR_mem_binary`;
  }
  const anchor = `CausalOptim___${name.replaceAll('.', '___')}`;
  return `${LEAN_SITE}CausalOptim/${module}/#${anchor}`;
}
