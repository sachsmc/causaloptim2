// The example gallery: about a dozen published examples from the golden corpus
// (corpus/cases/*.cobound, extracted from causaloptim 1.1.0; see corpus/README.md),
// each loadable in one click. The raw `.cobound` texts are imported at build
// time with `?raw` (via import.meta.glob, as in engine/mock/examples.ts), so
// the bundle carries the same bytes as the corpus files.
//
// The glob patterns are written per curated case, so only these twelve corpus
// files are bundled — not the whole corpus (bare `.cobound?raw` imports do
// not resolve in the build).

// The glob uses a brace alternation over the curated twelve, so
// only those corpus files are bundled (a `*.cobound` glob would pull in the
// whole corpus; bare `.cobound?raw` imports do not resolve).
const CATALOG = import.meta.glob(
  '../../../corpus/cases/{iv_ate,med_cde,med_nde,med_cde_mono,two_ivs,ods_iv,mr_ternary_iv,iv_monotone,med_total,ods_case_control,hyperarc_iv,iv_z4}.cobound',
  { query: '?raw', import: 'default', eager: true },
) as Record<string, string>;

function rawCase(file: string): string {
  const key = Object.keys(CATALOG).find((k) => k.endsWith(`/${file}`));
  if (!key) throw new Error(`gallery: corpus case ${file} not found`);
  return CATALOG[key]!;
}

export interface GalleryEntry {
  /** Corpus case id, e.g. `iv_ate`. */
  id: string;
  /** The corpus `.cobound` title. */
  title: string;
  /** A short published reference or corpus source label. */
  reference: string;
  /** One line: what the query asks and why it is a useful starting point. */
  blurb: string;
  /** The raw file text, as it would be read from disk. */
  text: string;
  /** The query string in the project file. */
  query: string;
}

interface Curated {
  id: string;
  reference: string;
  blurb: string;
  text: string;
}

const TEXTS: Curated[] = [
  {
    id: 'iv_ate',
    reference: 'Balke–Pearl IV, as in Jonzon, Sachs & Gabriel (2023), R Journal §3',
    blurb: 'The classic Balke–Pearl Average Treatment Effect bounds with an instrumental variable.',
    text: rawCase('iv_ate.cobound'),
  },
  {
    id: 'med_cde',
    reference: 'Cai et al. — controlled direct effect (corpus case med_cde)',
    blurb: 'The controlled direct effect of the exposure at Z = 0 in a mediation model.',
    text: rawCase('med_cde.cobound'),
  },
  {
    id: 'med_nde',
    reference: 'Sjölander — natural direct effect (corpus case med_nde)',
    blurb: 'The natural direct effect, with the mediator held at its value under X = 0.',
    text: rawCase('med_nde.cobound'),
  },
  {
    id: 'med_cde_mono',
    reference: 'Monotone mediation (corpus case med_cde_mono)',
    blurb:
      'The controlled direct effect under five monotonicity constraints (fewer, sharper terms).',
    text: rawCase('med_cde_mono.cobound'),
  },
  {
    id: 'two_ivs',
    reference: 'Two instruments Z1, Z2 (corpus case two_ivs)',
    blurb: 'An ATE with two instruments for the exposure — many symbolic terms before pruning.',
    text: rawCase('two_ivs.cobound'),
  },
  {
    id: 'ods_iv',
    reference: 'Outcome-dependent sampling with an IV (corpus case ods_iv)',
    blurb: 'An ATE bounded under outcome-dependent sampling, S = 1.',
    text: rawCase('ods_iv.cobound'),
  },
  {
    id: 'mr_ternary_iv',
    reference: 'Jonzon, Sachs & Gabriel (2023), R Journal §5.2',
    blurb: 'Mendelian randomization with a ternary instrument for binary exposure and outcome.',
    text: rawCase('mr_ternary_iv.cobound'),
  },
  {
    id: 'iv_monotone',
    reference: 'Monotone IV (corpus case iv_monotone)',
    blurb:
      'The Balke–Pearl problem under monotonicity X(Z = 1) ≥ X(Z = 0); the bounds collapse to a single term.',
    text: rawCase('iv_monotone.cobound'),
  },
  {
    id: 'med_total',
    reference: 'Mediation total effect (corpus case med_total)',
    blurb: 'The total effect through the mediator X → Z → Y, point-identified in this model.',
    text: rawCase('med_total.cobound'),
  },
  {
    id: 'ods_case_control',
    reference: 'Case–control sampling (corpus case ods_case_control)',
    blurb: 'An ATE under case–control (X → Y → S, S = 1) outcome-dependent sampling.',
    text: rawCase('ods_case_control.cobound'),
  },
  {
    id: 'hyperarc_iv',
    reference: 'Hyperarc vignette (corpus case hyperarc_iv)',
    blurb: 'X1 → X2 → X3 with X2 and X3 confounded; a single interventional term.',
    text: rawCase('hyperarc_iv.cobound'),
  },
  {
    id: 'iv_z4',
    reference: 'Four-level instrument (corpus case iv_z4)',
    blurb: 'An ATE with a single 4-level instrument — an example with many (112) symbolic terms.',
    text: rawCase('iv_z4.cobound'),
  },
];

function metaOf(text: string): { title: string; query: string } {
  const doc = JSON.parse(text) as { metadata?: { title?: string }; query?: string };
  return { title: doc.metadata?.title ?? 'Example', query: doc.query ?? '' };
}

export const GALLERY: GalleryEntry[] = TEXTS.map((c) => {
  const meta = metaOf(c.text);
  return {
    id: c.id,
    title: meta.title,
    reference: c.reference,
    blurb: c.blurb,
    text: c.text,
    query: meta.query,
  };
});

/** The gallery file name for an entry (`iv_ate.cobound`). */
export function galleryFileName(entry: GalleryEntry): string {
  return `${entry.id}.cobound`;
}

export function findGalleryEntry(id: string): GalleryEntry | undefined {
  return GALLERY.find((e) => e.id === id);
}
