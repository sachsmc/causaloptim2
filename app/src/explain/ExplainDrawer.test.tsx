import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { setEngine, type Engine } from '../engine';
import { useProject } from '../project/store';
import { ExplainDrawer } from './ExplainDrawer';
import { EXPLAIN_STEPS } from './fragments';
import { leanUrl } from './lean';

const BP = {
  schema_version: '1.0.0',
  variables: [
    { name: 'Z', levels: 2 },
    { name: 'X', levels: 2 },
    { name: 'Y', levels: 2 },
  ],
  edges: [
    { from: 'Z', to: 'X' },
    { from: 'X', to: 'Y' },
  ],
  latent_sets: [{ members: ['X', 'Y'] }],
  query: 'ATE(X -> Y)',
};

/** A fake engine returning well-formed explain_data for the requested steps. */
function fakeEngine(opts: { noQuery?: boolean } = {}): Engine {
  const ok = <T,>(result: T) => ({ api_version: '1' as const, ok: true, result, diagnostics: [] });
  const full = {
    response_types: {
      columns: ['q', 'X: (X(Z=0), X(Z=1))'],
      rows: [
        [0, '(0, 0)'],
        [1, '(0, 1)'],
      ],
      labels: ['X: never-taker', 'X: complier'],
    },
    p_matrix: {
      row_names: ['p_X_0_Y_0__Z_0', 'p_X_1_Y_0__Z_0'],
      col_names: ['q0', 'q1'],
      entries: [
        [0, 0, '1'],
        [1, 1, '1'],
      ] as [number, number, string][],
    },
    alpha: { column_names: ['q0', 'q1'], constant: '0', alpha: ['-1', '1'] },
    lp: {
      A_eq: [['1', '1']],
      b_eq: ['1'],
      A_ineq: [],
      b_ineq: [],
      objective: { column_names: ['q0', 'q1'], constant: '0', alpha: ['-1', '1'] },
      sense: ['min', 'max'],
      variable_names: ['q0', 'q1'],
      row_names: { eq: ['normalization'], ineq: [] },
    },
    dual_vertices: {
      lower: {
        coordinates: ['1', 'p_X_0_Y_0__Z_0'],
        vertices: [
          ['0', '1'],
          ['0', '-1'],
        ],
      },
      upper: { coordinates: ['1', 'p_X_0_Y_0__Z_0'], vertices: [['1', '-1']] },
    },
    term_map: [
      {
        vertex: 0,
        bound: 'lower' as const,
        term: 5,
        constant: '0',
        coefficients: { p_X_0_Y_0__Z_0: '1' },
      },
      {
        vertex: 1,
        bound: 'lower' as const,
        term: 3,
        constant: '0',
        coefficients: { p_X_0_Y_0__Z_0: '-1' },
      },
      {
        vertex: 0,
        bound: 'upper' as const,
        term: 0,
        constant: '1',
        coefficients: { p_X_0_Y_0__Z_0: '-1' },
      },
    ],
    citations: [],
  };
  const base = {
    kind: 'mock' as const,
    version: () =>
      Promise.resolve(
        ok({
          engine_version: 'fake',
          schema_versions: { cobound: '1', bound_result: '1' },
          backends: [],
          api_version: '1' as const,
        }),
      ),
    check: () => Promise.resolve(ok({ diagnostics: [] })),
    parse: () => Promise.resolve(ok({ canonical: '', ast: null, diagnostics: [] })),
    compile: () =>
      Promise.resolve(
        ok({
          model_hash: 'h',
          query_expanded: null,
          constraints_canonical: [],
          sides: { left: [], right: [] },
          alternatives: [],
          model_used: {
            sides: { left: [], right: [] },
            latent_sets_used: [],
            latent_sets_added: [],
            n_response_types: 0,
            n_observables: 0,
          },
          sizes: { n_response_types: 0, n_observables: 0 },
          only_r: [],
          sharpness_preview: null,
        }),
      ),
    solve: () =>
      Promise.resolve({ api_version: '1' as const, ok: false as const, diagnostics: [] }),
    evaluate: () => Promise.resolve(ok({ rows: [] })),
    evaluateWithParameters: () =>
      Promise.resolve(
        ok({
          lower: 0,
          upper: 1,
          lower_term: 0,
          upper_term: 0,
          lower_active: [],
          upper_active: [],
          valid: true,
          violations: [],
        }),
      ),
    evaluateParameterGrid: () => Promise.resolve(ok({ points: [] })),
    export: () =>
      Promise.resolve(
        ok({ text: 'H-representation\n', mime: 'text/plain', filename: 'problem.ine' }),
      ),
    certificates: () => Promise.resolve(ok({})),
    covariates: () =>
      Promise.resolve({
        api_version: '1' as const,
        ok: false,
        diagnostics: [
          {
            code: 'X999',
            severity: 'error' as const,
            message: 'unused',
            span: null,
            path: null,
            fix: null,
            theorem: null,
          },
        ],
      }),
  } satisfies Partial<Engine>;
  return {
    ...base,
    explainData: (_model: unknown, steps: string[]) => {
      if (opts.noQuery && steps.some((s) => s === 'alpha' || s === 'lp')) {
        return Promise.resolve({
          api_version: '1' as const,
          ok: false as const,
          diagnostics: [
            {
              code: 'B303',
              severity: 'error' as const,
              message: 'the model has no query',
              span: null,
              path: '/query',
              fix: null,
              theorem: null,
            },
          ],
        });
      }
      const picked: Record<string, unknown> = { citations: [] };
      for (const s of steps) {
        if (s in full) picked[s] = (full as Record<string, unknown>)[s];
      }
      return Promise.resolve(ok(picked));
    },
  } as Engine;
}

beforeEach(() => {
  setEngine(fakeEngine());
  useProject.setState({
    doc: BP as never,
    target: null,
    dirty: false,
    openErrors: null,
    revision: 0,
  });
});

describe('ExplainDrawer', () => {
  it('walks all five steps, each with a proposition citation and a Lean link', async () => {
    expect(EXPLAIN_STEPS).toHaveLength(5);
    const user = userEvent.setup();
    render(<ExplainDrawer />);

    const seen: string[] = [];
    for (let step = 1; step <= 5; step++) {
      await user.click(screen.getByTestId(`explain-step-${step}`));
      await waitFor(() => expect(screen.getByTestId(`explain-panel-${step}`)).toBeInTheDocument());
      await waitFor(() =>
        expect(screen.getByTestId(`explain-citations-${step}`)).toBeInTheDocument(),
      );
      const panel = screen.getByTestId(`explain-panel-${step}`);
      const citations = within(screen.getByTestId(`explain-citations-${step}`));
      // A paper proposition is named for every step…
      const items = citations.getAllByRole('listitem');
      expect(items.map((li) => li.textContent).join(' ')).toMatch(/Proposition|Section|Corollary/);
      // …and every Lean theorem links to the Verso site, built via lean-index.
      const links = citations.getAllByRole('link');
      expect(links.length).toBeGreaterThan(0);
      for (const link of links) {
        const href = link.getAttribute('href') ?? '';
        expect(href).toContain('https://sachsmc.github.io/causaloptim-lean/CausalOptim/');
        expect(href).toContain('#CausalOptim___');
      }
      seen.push(panel.textContent ?? '');
    }

    // Step-specific data:
    await user.click(screen.getByTestId('explain-step-1'));
    await waitFor(() => expect(screen.getByTestId('response-types')).toBeInTheDocument());
    expect(screen.getAllByTestId('response-type-label')[1]).toHaveTextContent('complier');

    await user.click(screen.getByTestId('explain-step-2'));
    await waitFor(() => expect(screen.getByTestId('p-heatmap')).toBeInTheDocument());
    expect(screen.getAllByTestId('heatmap-one')).toHaveLength(2);

    await user.click(screen.getByTestId('explain-step-3'));
    await waitFor(() => expect(screen.getByTestId('alpha-table')).toBeInTheDocument());

    await user.click(screen.getByTestId('explain-step-4'));
    await waitFor(() => expect(screen.getByTestId('lp')).toBeInTheDocument());

    await user.click(screen.getByTestId('explain-step-5'));
    await waitFor(() => expect(screen.getByTestId('dual-vertices-lower')).toBeInTheDocument());
    await waitFor(() => expect(screen.getByTestId('dual-vertices-upper')).toBeInTheDocument());
    // Every row pairs the dual vertex vector (against its coordinates) with
    // the bound-term expression it yields.
    const rows = screen.getAllByTestId('dual-vertex-row');
    expect(rows).toHaveLength(3);
    const rowTexts = rows.map((r) => r.textContent ?? '');
    expect(rowTexts[0]).toContain('(0, 1)');
    expect(rowTexts[0]).toContain('p_X_0_Y_0__Z_0');
    expect(rowTexts[1]).toContain('(0, -1)');
    expect(rowTexts[1]).toContain('-p_X_0_Y_0__Z_0');
    expect(rowTexts[2]).toContain('(1, -1)');
    expect(rowTexts[2]).toContain('1 - p_X_0_Y_0__Z_0');
    // The coordinate names label the vector components.
    expect(screen.getByTestId('dual-vertices-lower').textContent).toContain('p_X_0_Y_0__Z_0');

    // The fragment prose differs per step (no placeholder repetition).
    expect(new Set(seen).size).toBe(5);
  });

  it('a no-query model still shows steps 1-2 and the B303 reason on step 3', async () => {
    setEngine(fakeEngine({ noQuery: true }));
    const user = userEvent.setup();
    render(<ExplainDrawer />);

    await user.click(screen.getByTestId('explain-step-1'));
    await waitFor(() => expect(screen.getByTestId('response-types')).toBeInTheDocument());

    await user.click(screen.getByTestId('explain-step-2'));
    await waitFor(() => expect(screen.getByTestId('p-heatmap')).toBeInTheDocument());

    await user.click(screen.getByTestId('explain-step-3'));
    await waitFor(() =>
      expect(screen.getByTestId('explain-missing').textContent).toContain('B303'),
    );
    const missing = screen.getByTestId('explain-missing');
    expect(missing.textContent).toContain('the model has no query');
    expect(screen.queryByTestId('alpha-table')).not.toBeInTheDocument();

    // Steps 1-2 data survives the step-3 failure.
    await user.click(screen.getByTestId('explain-step-1'));
    await waitFor(() => expect(screen.getByTestId('response-types')).toBeInTheDocument());
    await user.click(screen.getByTestId('explain-step-2'));
    await waitFor(() => expect(screen.getByTestId('p-heatmap')).toBeInTheDocument());
  });

  it('step 1 fragment names the IV familiar types and leanUrl resolves fragment theorems', () => {
    expect(EXPLAIN_STEPS[0]?.fragment).toContain('never-taker');
    expect(leanUrl('SCM.proposition1')).toBe(
      'https://sachsmc.github.io/causaloptim-lean/CausalOptim/SCM/ResponseFunction/#CausalOptim___SCM___proposition1',
    );
    expect(leanUrl('Bound.proposition4_valid')).toContain('CausalOptim/Bounds/');
    expect(leanUrl('No.Such.Theorem')).toBeNull();
  });
});
