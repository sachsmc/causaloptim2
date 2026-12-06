// TypeScript view of spec/cobound.schema.json (schema_version 1.x) and
// spec/bound-result.schema.json. Hand-written for A1; B2's generated types replace them
// behind the same names.

export interface Variable {
  name: string;
  levels: number;
  labels?: string[];
  description?: string;
  role?: 'exposure' | 'outcome';
}

export interface Edge {
  from: string;
  to: string;
}

export interface MonotoneEdge extends Edge {
  direction?: 'increasing';
}

export interface LatentSet {
  members: string[];
  name?: string;
  description?: string;
}

export interface Parameter {
  name: string;
  lower: string;
  upper: string;
  default?: string;
  description?: string;
}

export type Assignment = Record<string, number>;

export interface ObservedTable {
  variables: string[];
  condition?: Assignment;
  missing_cells?: Assignment[];
  description?: string;
}

export interface ExperimentalArm {
  do: Assignment;
  observe: string[];
  description?: string;
}

export interface Observation {
  regime: string;
  description?: string;
  condition?: Assignment;
  tables?: ObservedTable[];
  cells?: Assignment[];
  arms?: ExperimentalArm[];
  [key: string]: unknown;
}

export interface Metadata {
  title?: string;
  description?: string;
  citation?: string;
  doi?: string;
  url?: string;
  authors?: string[];
  keywords?: string[];
  created?: string;
  modified?: string;
  [key: string]: unknown;
}

export interface Layout {
  nodes?: Record<string, { x: number; y: number }>;
  [key: string]: unknown;
}

/** A `.cobound` project (one bounding problem). */
export interface Cobound {
  $schema?: string;
  schema_version: string;
  metadata?: Metadata;
  variables: Variable[];
  edges: Edge[];
  latent_sets?: LatentSet[];
  sides?: { left: string[]; right: string[] };
  monotone_edges?: MonotoneEdge[];
  observation?: Observation;
  constraints?: string[];
  query?: string;
  parameters?: Parameter[];
  layout?: Layout;
  extensions?: Record<string, unknown>;
}

export interface LinearForm {
  constant: string;
  coefficients: Record<string, string>;
}

export interface Term extends LinearForm {
  label?: string;
  active?: Record<string, unknown>;
}

export interface AffineExtremum {
  kind: 'max' | 'min';
  terms: Term[];
}

export interface ObservableInfo {
  event: Record<string, number>;
  given: Record<string, number>;
  do?: Record<string, number>;
  display?: string;
}

export interface ObservableConstraint {
  relation: '>=' | '==';
  constant: string;
  coefficients: Record<string, string>;
  label?: string;
}

export interface SharpnessReason {
  code: string;
  message: string;
  theorem?: string;
}

export interface BoundResult {
  $schema?: string;
  schema_version: string;
  query: string;
  query_expanded?: string;
  constraints?: string[];
  lower: AffineExtremum;
  upper: AffineExtremum;
  observables: Record<string, ObservableInfo>;
  observable_constraints?: ObservableConstraint[];
  sharpness: { label: string; reasons: SharpnessReason[] };
  model_used?: {
    sides?: { left: string[]; right: string[] };
    latent_sets_used?: string[][];
    latent_sets_added?: { side: 'left' | 'right'; members: string[] }[];
    n_response_types?: number;
    n_observables?: number;
  };
  certificates?: unknown;
  provenance: {
    engine: string;
    engine_version: string;
    model_hash: string;
    backend?: string;
    options?: Record<string, unknown>;
    note?: string;
  };
  extensions?: Record<string, unknown>;
}
