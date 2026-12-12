import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { setEngine, type Engine } from '../engine';
import { MethodologistPanel } from './MethodologistPanel';
import { crc32, zipStore } from './zip';

const DOC = {
  schema_version: '1.0.0',
  variables: [{ name: 'X', levels: 2 }],
  edges: [],
  query: 'ATE(X -> Y)',
} as never;

const RESULT = {
  schema_version: '1.0.0',
  query: 'ATE(X -> Y)',
  lower: { kind: 'max', terms: [] },
  upper: { kind: 'min', terms: [] },
  observables: {},
  sharpness: { label: 'sharp', reasons: [] },
  provenance: { engine: 'co-engine', engine_version: '0.1.0', model_hash: 'sha256:abc' },
} as never;

function fakeEngine(): Engine {
  const ok = <T,>(result: T) => ({ api_version: '1' as const, ok: true, result, diagnostics: [] });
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
    explainData: () =>
      Promise.resolve(
        ok({
          p_matrix: {
            row_names: ['p_X_0', 'p_X_1'],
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
            objective: null,
            sense: ['min', 'max'],
            variable_names: ['q0', 'q1'],
          },
          citations: [],
        }),
      ),
    export: (_source: unknown, format: string) =>
      Promise.resolve(
        ok({
          text:
            format === 'cdd_ine' ? 'H-representation\nbegin\n1 2 rational\n1 0\nend\n' : 'mps text',
          mime: 'text/plain',
          filename: format === 'cdd_ine' ? 'problem.ine' : 'problem.mps',
        }),
      ),
  } as Engine;
}

describe('MethodologistPanel', () => {
  it('exports P/alpha/LP as CSV and JSON, the LP as .ine via the engine, and needs data for MPS', async () => {
    setEngine(fakeEngine());
    const user = userEvent.setup();
    render(<MethodologistPanel doc={DOC} result={RESULT} dataProbabilities={null} />);

    await user.click(screen.getByTestId('methodologist-p-csv'));
    await waitFor(() => expect(screen.getByTestId('methodologist-output')).toBeInTheDocument());
    expect((screen.getByTestId('methodologist-output') as HTMLTextAreaElement).value).toContain(
      'p_X_0',
    );

    await user.click(screen.getByTestId('methodologist-alpha-json'));
    await waitFor(() =>
      expect((screen.getByTestId('methodologist-output') as HTMLTextAreaElement).value).toContain(
        '"alpha"',
      ),
    );
    await user.click(screen.getByTestId('methodologist-lp-csv'));
    await waitFor(() =>
      expect((screen.getByTestId('methodologist-output') as HTMLTextAreaElement).value).toContain(
        'A_eq',
      ),
    );

    // .ine comes from the engine export (model source, cdd_ine format).
    await user.click(screen.getByTestId('methodologist-lp-ine'));
    await waitFor(() =>
      expect((screen.getByTestId('methodologist-output') as HTMLTextAreaElement).value).toContain(
        'H-representation',
      ),
    );

    // MPS without data probabilities is refused with an explanation, not a bogus file.
    await user.click(screen.getByTestId('methodologist-lp-mps'));
    await waitFor(() => expect(screen.getByTestId('methodologist-error')).toBeInTheDocument());
  });

  it('zipStore writes a readable stored zip (round-trips through a parser)', () => {
    const bytes = zipStore([
      { name: 'a.txt', text: 'hello' },
      { name: 'b.txt', text: 'world!' },
    ]);
    const view = new DataView(bytes.buffer);
    // End of central directory at the tail.
    expect(view.getUint32(bytes.length - 22, true)).toBe(0x06054b50);
    expect(view.getUint16(bytes.length - 22 + 10, true)).toBe(2);
    // First local header.
    expect(view.getUint32(0, true)).toBe(0x04034b50);
    const nameLen = view.getUint16(26, true);
    const dataLen = view.getUint32(18, true);
    const name = new TextDecoder().decode(bytes.slice(30, 30 + nameLen));
    const data = new TextDecoder().decode(bytes.slice(30 + nameLen, 30 + nameLen + dataLen));
    expect(name).toBe('a.txt');
    expect(data).toBe('hello');
    expect(crc32(new TextEncoder().encode('hello'))).toBe(view.getUint32(14, true));
  });
});
