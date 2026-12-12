// The covariate pane against a fake engine: three bounds side by side, the
// co-unavailable reason, and the audit view (V3 acceptance, unit level).
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { setEngine, type Engine } from '../engine';
import { createMockEngine } from '../engine/mock';
import type { Cobound } from '../model/types';
import { useProject } from '../project/store';
import { CovariatePane } from './CovariatePane';
import { useCovariate } from './store';
import type { CovariateAnalysis } from './types';

const DOC: Cobound = {
  schema_version: '1.0.0',
  variables: [
    { name: 'S', levels: 2 },
    { name: 'Z', levels: 2 },
    { name: 'X', levels: 2 },
    { name: 'Y', levels: 2 },
  ],
  edges: [
    { from: 'S', to: 'X' },
    { from: 'S', to: 'Y' },
    { from: 'Z', to: 'X' },
    { from: 'X', to: 'Y' },
  ],
  latent_sets: [{ members: ['S', 'X', 'Y'] }],
  query: 'p{Y(X = 1) = 1} - p{Y(X = 0) = 1}',
};

const FINISHED: CovariateAnalysis = {
  covariate: 'S',
  levels: 2,
  role: 'placed',
  base_derived: true,
  cm: {
    schema_version: '1.0.0',
    query: 'p{Y(X = 1) = 1} - p{Y(X = 0) = 1}',
    lower: { kind: 'max', terms: [{ constant: '0', coefficients: {} }] },
    upper: { kind: 'min', terms: [{ constant: '1', coefficients: {} }] },
    observables: {},
    sharpness: { label: 'sharp', reasons: [] },
    provenance: { engine: 'test', engine_version: '0', model_hash: 'sha256:test' },
  },
  ca: {
    schema_version: '1.1',
    query: 'p{Y(X = 1) = 1} - p{Y(X = 0) = 1}',
    lower: {
      kind: 'average',
      covariate: 'S',
      strata: [
        {
          level: 0,
          weight: 'p_S_0',
          bound: { kind: 'max', terms: [{ constant: '0', coefficients: {} }] },
        },
        {
          level: 1,
          weight: 'p_S_1',
          bound: { kind: 'max', terms: [{ constant: '0', coefficients: {} }] },
        },
      ],
    },
    upper: {
      kind: 'average',
      covariate: 'S',
      strata: [
        {
          level: 0,
          weight: 'p_S_0',
          bound: { kind: 'min', terms: [{ constant: '1', coefficients: {} }] },
        },
        {
          level: 1,
          weight: 'p_S_1',
          bound: { kind: 'min', terms: [{ constant: '1', coefficients: {} }] },
        },
      ],
    },
    observables: {},
    sharpness: { label: 'sharp', reasons: [] },
    provenance: { engine: 'test', engine_version: '0', model_hash: 'sha256:test' },
  },
  co: {
    status: 'available',
    result: {
      schema_version: '1.0.0',
      query: 'p{Y(X = 1) = 1} - p{Y(X = 0) = 1}',
      lower: { kind: 'max', terms: [{ constant: '0', coefficients: {} }] },
      upper: { kind: 'min', terms: [{ constant: '1', coefficients: {} }] },
      observables: {},
      sharpness: { label: 'sharp', reasons: [] },
      provenance: { engine: 'test', engine_version: '0', model_hash: 'sha256:test' },
    },
  },
  co_constraints_checked: true,
  hint: { label: 'hint, not a guarantee', holds: true, checks: [] },
  at_data: {
    cm: ['-425/1404', '451/702'],
    ca: ['-428/1431', '20219/31482'],
    co: ['-19/78', '451/702'],
    gaps: { lower: '1/10', upper: '0' },
    strata: [
      { level: 0, weight: '57/106', bound: ['-1/3', '11/18'] },
      { level: 1, weight: '49/106', bound: ['-7/27', '403/594'] },
    ],
    violations: { cm: [], ca: [], co: [] },
  },
  audit: {
    requested: 20,
    used: 14,
    skipped: 6,
    rejected: 0,
    seed: 1,
    average_matches_numeric: 14,
    validity: {
      strata_checked: 28,
      conditional_violations: 0,
      cm_violations: 0,
      ca_violations: 0,
      co_violations: 0,
      counterexample: null,
    },
    sharpness: {
      gap_draws: 0,
      ca_narrower: 0,
      lower_gaps: 0,
      upper_gaps: 0,
      max_gap_lower: '0',
      max_gap_upper: '0',
      counterexample: null,
      narrower_counterexample: null,
    },
    containment: {
      n: 14,
      co_in_cm: 14,
      co_in_ca: 14,
      ca_in_cm: 14,
      co_eq_ca: 14,
      co_eq_cm: 2,
      ca_eq_cm: 2,
      ca_not_in_cm_example: null,
      mean_width_ratio: { co_cm: 0.98, co_ca: 1, ca_cm: 0.98 },
    },
  },
  verdicts: {
    ordering: 'co ⊆ cm at all; co ⊆ ca at all',
    validity: 'no counterexample',
    sharpness: 'consistent with ca sharp',
  },
  notes: [],
};

function fakeEngine(result: CovariateAnalysis): Engine {
  return {
    ...createMockEngine({ stepDelayMs: 0 }),
    covariates: async () => ({ api_version: '1', ok: true, result, diagnostics: [] }),
  } as unknown as Engine;
}

beforeEach(() => {
  setEngine(fakeEngine(FINISHED));
  useProject.setState({ doc: DOC, target: null, dirty: false, openErrors: null, revision: 1 });
  useCovariate.getState().reset();
  useCovariate.setState({
    covariate: 'S',
    levels: 2,
    role: null,
    samples: 20,
    seed: 1,
    data: null,
    dataName: '',
    dataError: null,
  });
});

describe('CovariatePane', () => {
  it('runs the placed analysis and shows cm/ca/co plus the audits', async () => {
    const user = userEvent.setup();
    render(<CovariatePane />);
    expect(screen.getByTestId('cov-role-placed')).toBeChecked(); // S is in the DAG
    await user.click(screen.getByTestId('cov-run'));
    await waitFor(() => expect(screen.getByTestId('cov-cm-atdata')).toBeInTheDocument());
    expect(screen.getByTestId('cov-cm-atdata')).toHaveTextContent('[-425/1404, 451/702]');
    expect(screen.getByTestId('cov-ca-atdata')).toHaveTextContent('[-428/1431, 20219/31482]');
    expect(screen.getByTestId('cov-co-atdata')).toHaveTextContent('[-19/78, 451/702]');
    expect(screen.getByTestId('cov-ca-guarantee')).toHaveTextContent('proposition1');
    expect(screen.getByTestId('cov-hint')).toHaveTextContent('hint, not a guarantee');
    expect(screen.getByTestId('cov-validity-ok')).toBeInTheDocument();
    expect(screen.getByTestId('cov-sharpness-ok')).toBeInTheDocument();
  });

  it('shows the co-unavailable reason', async () => {
    setEngine(
      fakeEngine({
        ...FINISHED,
        co: {
          status: 'unavailable',
          reason: 'co unavailable in 2.0: OnlyR fails (Q120).',
          diagnostics: [
            { code: 'Q120', severity: 'error', message: 'OnlyR fails for the partition.' },
          ],
        },
        audit: { ...FINISHED.audit!, sharpness: null },
        verdicts: { ...FINISHED.verdicts, sharpness: 'not auditable: co unavailable in 2.0' },
      }),
    );
    const user = userEvent.setup();
    render(<CovariatePane />);
    await user.click(screen.getByTestId('cov-run'));
    await waitFor(() => expect(screen.getByTestId('cov-co-unavailable')).toBeInTheDocument());
    expect(screen.getByTestId('cov-co-reason')).toHaveTextContent('Q120');
    expect(screen.getByTestId('cov-sharpness-na')).toBeInTheDocument();
  });

  it('rejects a CSV without an S column and accepts one with it', () => {
    useCovariate.getState().loadDataCsv('bad.csv', 'Z,X,Y\n0,0,0\n');
    expect(useCovariate.getState().dataError).toContain('no S column');
    useCovariate.getState().loadDataCsv('good.csv', 'S,Z,X,Y,count\n0,0,0,0,10\n');
    expect(useCovariate.getState().dataError).toBeNull();
    expect(useCovariate.getState().data?.counts).toBe(true);
  });
});
