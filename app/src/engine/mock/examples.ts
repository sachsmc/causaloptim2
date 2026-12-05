import type { BoundResult, Cobound } from '../../model/types';

// The nine example projects and the one full result shipped with the spec (card F2).
// Read at build time from ../spec/examples (see vite.config.ts `server.fs.allow`).
const projectFiles = import.meta.glob('../../../../spec/examples/*.cobound', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const resultFiles = import.meta.glob('../../../../spec/examples/*.bound.json', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

export interface ExampleProject {
  /** File stem, e.g. `balke-pearl`. */
  id: string;
  title: string;
  /** The raw file text, as it would be read from disk. */
  text: string;
  model: Cobound;
  /** The full bound result, when the spec ships one (only Balke-Pearl in v1). */
  result: BoundResult | null;
}

function stem(path: string, ext: string): string {
  return (path.split('/').pop() ?? path).slice(0, -ext.length);
}

const results = new Map<string, BoundResult>();
for (const [path, text] of Object.entries(resultFiles)) {
  results.set(stem(path, '.bound.json'), JSON.parse(text) as BoundResult);
}

export const EXAMPLES: ExampleProject[] = Object.entries(projectFiles)
  .map(([path, text]) => {
    const id = stem(path, '.cobound');
    const model = JSON.parse(text) as Cobound;
    return {
      id,
      title: model.metadata?.title ?? id,
      text,
      model,
      result: results.get(id) ?? null,
    };
  })
  .sort((a, b) => a.id.localeCompare(b.id));

/**
 * Identity of a model for canned-response lookup: the parts of the project that affect
 * results (spec/README.md §4), compared textually. The real engine uses the model hash.
 */
export function modelKey(m: Cobound): string {
  const sortStr = (xs: string[]) => [...xs].sort();
  return JSON.stringify({
    variables: [...m.variables].map((v) => [v.name, v.levels]).sort(),
    edges: m.edges.map((e) => `${e.from}>${e.to}`).sort(),
    latent: (m.latent_sets ?? []).map((l) => sortStr(l.members).join(',')).sort(),
    monotone: (m.monotone_edges ?? []).map((e) => `${e.from}>${e.to}`).sort(),
    sides: m.sides ? [sortStr(m.sides.left), sortStr(m.sides.right)] : null,
    observation: m.observation ? { ...m.observation, description: undefined } : null,
    constraints: sortStr((m.constraints ?? []).map((c) => c.replace(/\s+/g, ''))),
    query: (m.query ?? '').replace(/\s+/g, ''),
  });
}

export function findExample(m: Cobound): ExampleProject | undefined {
  const key = modelKey(m);
  return EXAMPLES.find((e) => modelKey(e.model) === key);
}
