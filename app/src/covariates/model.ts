// Request building for the covariate workflow (V3, proposal §6).
//
// `covariates` (spec/api.md §12) takes the S-augmented model when the
// covariate is placed in the DAG, or the base model plus `levels` when it is
// ancillary; the base model for a placed covariate is derived here by
// deleting S (the engine would do the same by default, but sending it
// explicitly keeps cm independent of the augmented model's `query` side
// assignment). Data go through as the engine's `counts` / `rows` inputs over
// the observed variables including S (the same shape DataPane sends to
// `evaluate`); the CSV parser is reused from results/csv.ts.
import { deleteVariable } from '../graph/edit';
import type { Cobound } from '../model/types';
import type { CsvData } from '../results/csv';
import type { CovariateRequest } from './types';

export type CovariateRole = 'ancillary' | 'placed';

/** A covariate is placed when the open model contains it, ancillary otherwise. */
export function roleOf(doc: Cobound, covariate: string): CovariateRole {
  return doc.variables.some((v) => v.name === covariate) ? 'placed' : 'ancillary';
}

/** The base model behind a placed covariate: S deleted (edges, latent sets, sides, layout). */
export function baseOf(doc: Cobound, covariate: string): Cobound {
  return deleteVariable(doc, covariate);
}

/** Engine data input for a parsed CSV table (counts tables vs individual rows). */
export function covariateData(
  csv: CsvData,
):
  | { counts: { variables: string[]; rows: number[][] } }
  | { rows: { variables: string[]; rows: number[][] } } {
  return csv.counts
    ? { counts: { variables: csv.variables, rows: csv.rows } }
    : { rows: { variables: csv.variables, rows: csv.rows } };
}

export interface CovariateOptions {
  covariate: string;
  /** Levels of an ancillary covariate (ignored when the role is placed). */
  levels?: number;
  role?: CovariateRole;
  /** Parsed CSV data with an S column; its variables must include the covariate. */
  data?: CsvData | null;
  samples?: number;
  seed?: number;
}

/**
 * Build the `covariates` request. The role is forced when `options.role` is
 * given and derived from the model otherwise; a placed role with the
 * covariate absent from the model is an error (the user must first add it to
 * the DAG), as is a CSV without an S column.
 *
 * For the ancillary role with S in the DAG the model sent is the base model
 * (S deleted): sending the augmented model would make the engine treat the
 * covariate as placed and return the placed analysis instead. The resolved
 * level count (options.levels, else the DAG's levels for S) is sent.
 */
export function buildCovariateRequest(doc: Cobound, options: CovariateOptions): CovariateRequest {
  const { covariate } = options;
  if (!/^[A-Za-z][A-Za-z0-9]*$/.test(covariate))
    throw new Error(`Covariate name '${covariate}' is not a valid variable name.`);
  const role = options.role ?? roleOf(doc, covariate);
  if (role === 'placed' && !doc.variables.some((v) => v.name === covariate))
    throw new Error(
      `${covariate} is not in the DAG yet: add it to the graph first, or choose the ancillary role.`,
    );
  let levels: number | undefined;
  if (role === 'ancillary') {
    levels = options.levels ?? doc.variables.find((v) => v.name === covariate)?.levels;
    if (!levels || levels < 2) throw new Error('An ancillary covariate needs at least 2 levels.');
  }
  const data = options.data ?? null;
  if (data && !data.variables.includes(covariate))
    throw new Error(`The data CSV has no ${covariate} column.`);
  const base = baseOf(doc, covariate);
  const request: CovariateRequest = {
    model: role === 'placed' ? doc : base,
    covariate,
    ...(role === 'placed' ? { base } : { levels }),
    ...(data ? { data: covariateData(data) } : {}),
    samples: options.samples ?? 200,
    seed: options.seed ?? 1,
    exact: true,
  };
  return request;
}
