// Types for the covariate workflow (V3, proposal §6): the `covariates`
// engine call of spec/api.md §12 (`co_cov::CovariateAnalysis::to_json`) as
// the app renders it. Fields below mirror the engine JSON verified against
// `causaloptim2 covariates ... --format json --exact` on the Jonzon et al.
// fixtures (crates/co-cov/tests/data/jonzon_{e,c,fig4}.cobound); only the
// fields the UI reads are modelled, the engine may add more.
import type { AffineExtremum, BoundResult } from '../model/types';

/** Averaged bound-expr node (bound-result schema 1.1): `L̄ = Σ_s p(s)·L_s`. */
export interface AverageBound {
  kind: 'average';
  covariate: string;
  strata: { level: number; weight: string; bound: AffineExtremum }[];
}
export type BoundExpr = AffineExtremum | AverageBound;

/** The `ca` member: an averaged bound result (schema 1.1). */
export type AnyBoundResult = Omit<BoundResult, 'lower' | 'upper'> & {
  lower: BoundExpr;
  upper: BoundExpr;
};

export interface CoDiagnostic {
  code: string;
  severity: 'error' | 'warning' | 'info';
  message: string;
  fix?: string | null;
  theorem?: string | null;
}

export type CoStatus =
  | { status: 'available'; result: BoundResult; label?: string }
  | { status: 'unavailable'; reason: string; diagnostics: CoDiagnostic[] }
  | { status: 'not_applicable' };

export interface HintCheck {
  code: string;
  holds: boolean;
  message: string;
}
export interface Hint {
  label: string;
  holds: boolean;
  checks: HintCheck[];
}

export interface AtData {
  cm: [string, string] | null;
  ca: [string, string] | null;
  co: [string, string] | null;
  gaps: { lower: string; upper: string } | null;
  strata: { level: number; weight: string; bound: [string, string] }[];
  violations: { cm: number[]; ca: number[]; co: number[] };
}

/** A sampled observed distribution: covariate levels then a probability. */
export interface ObservedDistribution {
  variables: string[];
  rows: (number | string)[][];
}

/**
 * The validity counterexample of the audit: the bound that failed
 * (`bound` like `cm_upper`), the sampled distribution (`draw`),
 * `value` (the bound) vs `truth` (the true value from the witness
 * response types), `level` for a conditional bound, and the witness
 * (`observed` P, `response_types` q).
 */
export interface ValidityCounterexample {
  bound: string;
  draw: number;
  level: number | null;
  value: string;
  truth: string;
  observed: ObservedDistribution;
  response_types: Record<string, string>;
}
export interface ValidityAudit {
  strata_checked: number;
  conditional_violations: number;
  cm_violations: number;
  ca_violations: number;
  co_violations: number;
  counterexample: ValidityCounterexample | null;
}
export interface GapDraw {
  draw?: number;
  ca: [string, string];
  co: [string, string];
  gap_lower: string;
  gap_upper: string;
  observed: ObservedDistribution;
  response_types: Record<string, string>;
  co_attained: {
    side: 'lower' | 'upper';
    value: string;
    co_response_types: Record<string, string>;
  } | null;
}
export interface SharpnessAudit {
  gap_draws: number;
  ca_narrower: number;
  lower_gaps: number;
  upper_gaps: number;
  max_gap_lower: string;
  max_gap_upper: string;
  counterexample: GapDraw | null;
  narrower_counterexample: GapDraw | null;
}
export interface Audit {
  requested: number;
  used: number;
  skipped: number;
  rejected: number;
  seed: number;
  average_matches_numeric: number;
  validity: ValidityAudit;
  sharpness: SharpnessAudit | null;
  containment: {
    n: number;
    co_in_cm: number;
    co_in_ca: number;
    ca_in_cm: number;
    co_eq_ca: number;
    co_eq_cm: number;
    ca_eq_cm: number;
    ca_not_in_cm_example: unknown;
    mean_width_ratio: { co_cm: number | null; co_ca: number | null; ca_cm: number | null };
  };
}

export interface Verdicts {
  ordering: string;
  validity: string;
  sharpness: string;
}

/** The full `covariates` engine result. */
export interface CovariateAnalysis {
  covariate: string;
  levels: number;
  role: 'placed' | 'ancillary' | string;
  base_derived: boolean;
  cm: BoundResult;
  ca: AnyBoundResult;
  co: CoStatus;
  co_constraints_checked: boolean;
  hint: Hint | null;
  at_data: AtData | null;
  audit: Audit | null;
  verdicts: Verdicts;
  notes: string[];
}

/** Request to the `covariates` engine call (spec/api.md §12). */
export interface CovariateRequest {
  model: unknown;
  base?: unknown;
  covariate: string;
  levels?: number;
  data?: unknown;
  samples?: number;
  seed?: number;
  exact?: boolean;
}
