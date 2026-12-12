import fragmentIndexText from '../../../docs/fragments/index.json?raw';

const fragmentIndex = JSON.parse(fragmentIndexText) as { fragments: FragmentEntry[] };

/**
 * The five explain steps (proposal §3.5), wired to the shared documentation
 * fragments of docs/fragments/ (decision D1): the same Markdown the Quarto
 * book renders, imported at build time so the app and the book cannot drift.
 * Citations (paper proposition + Lean theorem) come from the fragments'
 * machine-readable index (docs/fragments/index.json), which is checked
 * against docs/references.bib and the Lean development by
 * docs/tools/check_docs.py — not from the engine's own `citations` list,
 * which only covers the dual-vertex steps.
 */
export interface ExplainStepDef {
  step: number;
  /** e.g. "Response types" */
  label: string;
  /** engine `explain_data` step ids that feed this step */
  apiSteps: string[];
  /** fragment Markdown (Sources paragraph stripped; shown as citations) */
  fragment: string;
  fragmentId: string;
  citations: { proposition: string; theorem: string | null }[];
}

interface FragmentEntry {
  id: string;
  file: string;
  title: string;
  slot: { kind: string; step?: number; label?: string; api_step?: string | string[] };
  citations: { proposition: string; theorem: string | null }[];
}

const fragmentFiles = import.meta.glob('../../../docs/fragments/*.md', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

function fragmentText(file: string): string {
  const path = Object.keys(fragmentFiles).find((p) => p.endsWith(`/${file}`));
  if (!path) throw new Error(`missing doc fragment ${file}`);
  const text = fragmentFiles[path] ?? '';
  // The last paragraph is the Sources: line; the citations block renders it
  // in structured form, so drop it from the prose.
  const paras = text.trim().split(/\n\s*\n/);
  const body = paras.filter((p) => !p.trimStart().startsWith('Sources:'));
  return body.join('\n\n');
}

export const EXPLAIN_STEPS: ExplainStepDef[] = fragmentIndex.fragments
  .filter((f) => f.slot.kind === 'explain_step')
  .sort((a, b) => (a.slot.step ?? 0) - (b.slot.step ?? 0))
  .map((f) => ({
    step: f.slot.step ?? 0,
    label: f.slot.label ?? f.title,
    apiSteps: Array.isArray(f.slot.api_step)
      ? f.slot.api_step
      : f.slot.api_step
        ? [f.slot.api_step]
        : [],
    fragment: fragmentText(f.file),
    fragmentId: f.id,
    citations: f.citations,
  }));
