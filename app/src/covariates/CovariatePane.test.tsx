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
    sharpness: {
      label: 'sharp',
      reasons: [
        {
          code: 'l_confounding_added',
          message: 'The per-side merge adds left-side confounding.',
          theorem: 'CausalOptim.LR.condObs_realizable',
        },
      ],
    },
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
    sharpness: {
      label: 'valid_not_guaranteed_sharp',
      reasons: [
        {
          code: 'covariate_average_valid',
          message: 'Valid if the S-conditional bounds are pointwise valid (Proposition 1).',
          theorem: 'CausalOptim.Covariates.proposition1',
        },
        {
          code: 'covariate_average_sharp_iff_uniform',
          message: 'Sharp iff the S-conditional bounds are uniformly sharp (Proposition 2).',
          theorem: 'CausalOptim.Covariates.proposition2',
        },
      ],
    },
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
    gaps: { lower: '2065/37206', upper: '-43/204633' },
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

const ANCILLARY: CovariateAnalysis = {
  ...FINISHED,
  role: 'ancillary',
  co: { status: 'not_applicable' },
  at_data: {
    cm: ['-425/1404', '451/702'],
    ca: ['-428/1431', '20219/31482'],
    co: null,
    gaps: null,
    strata: FINISHED.at_data!.strata,
    violations: { cm: [], ca: [], co: [] },
  },
  verdicts: {
    ordering: 'at the data: ca ⊊ cm',
    validity: 'role ancillary: ca is valid if the base model holds conditional on every level of S',
    sharpness: 'not auditable: role ancillary (no S-augmented model)',
  },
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
    // Guarantee labels and engine reasons for all three bounds.
    expect(screen.getByTestId('cov-ca-sharpness')).toHaveTextContent('valid_not_guaranteed_sharp');
    expect(screen.getByTestId('cov-cm-sharpness')).toHaveTextContent('sharp');
    expect(screen.getByTestId('cov-co-sharpness')).toHaveTextContent('sharp');
    expect(screen.getByTestId('cov-ca-guarantee')).toHaveTextContent('proposition1');
    expect(screen.getByTestId('cov-ca-guarantee')).toHaveTextContent('proposition2');
    expect(screen.getByTestId('cov-cm-reasons')).toHaveTextContent('l_confounding_added');
    expect(screen.getByTestId('cov-cm-reasons')).toHaveTextContent('condObs_realizable');
    // Signed gaps use the engine convention (lower = co.lower − ca.lower,
    // upper = ca.upper − co.upper), stated with the sign meaning.
    expect(screen.getByTestId('cov-gaps')).toHaveTextContent('lower 2065/37206');
    expect(screen.getByTestId('cov-gaps')).toHaveTextContent('upper -43/204633');
    expect(screen.getByTestId('cov-gaps')).toHaveTextContent(
      'positive means ca is wider, negative means ca is narrower',
    );
    expect(screen.getByTestId('cov-hint')).toHaveTextContent('hint, not a guarantee');
    expect(screen.getByTestId('cov-validity-ok')).toBeInTheDocument();
    expect(screen.getByTestId('cov-sharpness-ok')).toBeInTheDocument();
    // The D1 fragment is shown with the sharpness audit.
    expect(screen.getByTestId('cov-sharpness-fragment')).toHaveTextContent('pointwise sharp');
    expect(screen.getByTestId('cov-sharpness-fragment')).toHaveTextContent('uniformly sharp');
  });

  it('flags at-data bounds whose data violate their constraints and withholds the gaps', async () => {
    setEngine(
      fakeEngine({
        ...FINISHED,
        at_data: {
          ...FINISHED.at_data!,
          violations: { cm: [], ca: [], co: [8] },
        },
      }),
    );
    const user = userEvent.setup();
    render(<CovariatePane />);
    await user.click(screen.getByTestId('cov-run'));
    await waitFor(() => expect(screen.getByTestId('cov-co-atdata')).toBeInTheDocument());
    expect(screen.getByTestId('cov-co-violations')).toHaveTextContent('not meaningful');
    expect(screen.getByTestId('cov-co-violations-alert')).toHaveTextContent('violate 1');
    expect(screen.queryByTestId('cov-gaps')).toBeNull();
    expect(screen.getByTestId('cov-gaps-withheld')).toHaveTextContent('withheld');
    expect(screen.queryByTestId('cov-cm-violations')).toBeNull();
    expect(screen.queryByTestId('cov-ca-violations')).toBeNull();
  });

  it('renders the validity counterexample as bound vs truth with witness details', async () => {
    setEngine(
      fakeEngine({
        ...FINISHED,
        audit: {
          ...FINISHED.audit!,
          validity: {
            ...FINISHED.audit!.validity,
            counterexample: {
              bound: 'cm_upper',
              draw: 0,
              level: null,
              value: '623/12087',
              truth: '34/553',
              observed: { variables: ['S', 'Z', 'X', 'Y'], rows: [[0, 0, 0, 0, '13/395']] },
              response_types: { 'S:0 Z:0 X:complier Y:0000': '1/474' },
            },
          },
        },
      }),
    );
    const user = userEvent.setup();
    render(<CovariatePane />);
    await user.click(screen.getByTestId('cov-run'));
    await waitFor(() =>
      expect(screen.getByTestId('cov-validity-counterexample')).toBeInTheDocument(),
    );
    const cex = screen.getByTestId('cov-validity-counterexample');
    expect(cex).toHaveTextContent('cm_upper');
    expect(cex).toHaveTextContent('623/12087');
    expect(cex).toHaveTextContent('34/553');
    expect(screen.queryByTestId('cov-validity-ok')).toBeNull();
  });

  it('runs the ancillary role with S in the DAG and shows co as not applicable', async () => {
    setEngine(fakeEngine(ANCILLARY));
    const user = userEvent.setup();
    render(<CovariatePane />);
    await user.click(screen.getByTestId('cov-role-ancillary'));
    await user.click(screen.getByTestId('cov-run'));
    await waitFor(() => expect(screen.getByTestId('cov-cm-atdata')).toBeInTheDocument());
    expect(screen.getByTestId('cov-cm-atdata')).toHaveTextContent('[-425/1404, 451/702]');
    expect(screen.getByTestId('cov-ca-atdata')).toHaveTextContent('[-428/1431, 20219/31482]');
    expect(screen.getByTestId('cov-co-not-applicable')).toHaveTextContent('not applicable');
    expect(screen.queryByTestId('cov-co-atdata')).toBeNull();
  });

  it('fails loudly when the engine returns a different role than chosen', async () => {
    setEngine(fakeEngine(FINISHED)); // engine says placed…
    const user = userEvent.setup();
    render(<CovariatePane />);
    await user.click(screen.getByTestId('cov-role-ancillary')); // …user chose ancillary
    await user.click(screen.getByTestId('cov-run'));
    await waitFor(() => expect(screen.getByTestId('cov-error')).toBeInTheDocument());
    expect(screen.getByTestId('cov-error')).toHaveTextContent('placed');
    expect(screen.queryByTestId('covariate-results')).toBeNull();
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
