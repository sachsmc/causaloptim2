import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useAnalysis } from '../analysis/store';
import { setEngine } from '../engine';
import { createMockEngine, findExample } from '../engine/mock';
import { useProject } from '../project/store';
import { ResultsPane } from './ResultsPane';

const bp = findExample(
  JSON.parse(
    JSON.stringify({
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
      query: 'p{Y(X = 1) = 1} - p{Y(X = 0) = 1}',
    }),
  ),
);

beforeEach(() => {
  setEngine(createMockEngine({ stepDelayMs: 0 }));
  useProject.setState({ doc: null, target: null, dirty: false, openErrors: null, revision: 0 });
  useAnalysis.getState().resetSolve();
});

describe('ResultsPane', () => {
  it('solves, shows term counts and sharpness, exports LaTeX and evaluates data', async () => {
    if (!bp) throw new Error('missing balke-pearl example');
    const user = userEvent.setup();
    render(<ResultsPane />);
    useProject.setState({ doc: bp.model });
    await user.click(screen.getByTestId('solve'));
    await waitFor(() => expect(screen.getByTestId('sharpness')).toHaveTextContent('sharp'));
    expect(screen.getByTestId('lower-pruned')).toHaveTextContent('pruned');
    expect(screen.getByTestId('upper-pruned')).toHaveTextContent('pruned');
    expect(within(screen.getByTestId('lower-terms')).getAllByRole('listitem')).toHaveLength(8);

    await user.click(screen.getByTestId('export-latex'));
    await waitFor(() => expect(screen.getByTestId('export-output')).toBeInTheDocument());
    const exported = screen.getByTestId('export-output') as HTMLTextAreaElement;
    expect(exported.value).toContain('max');

    // Uniform probabilities: hand-checked lower -1/2, upper 1/2 (see mock tests).
    for (const sym of Object.keys(bp.result?.observables ?? {})) {
      await user.type(screen.getByTestId(`prob-${sym}`), '1/4');
    }
    await user.click(screen.getByTestId('evaluate-data'));
    await waitFor(() => expect(screen.getByTestId('evaluation-result')).toBeInTheDocument());
    expect(screen.getByTestId('eval-lower')).toHaveTextContent('-1/2');
    expect(screen.getByTestId('eval-upper')).toHaveTextContent('1/2');
    expect(screen.getByTestId('evaluation-valid')).toBeInTheDocument();
  });

  it('solves without certificates by default and shows an honest progress line', async () => {
    if (!bp) throw new Error('missing balke-pearl example');
    const user = userEvent.setup();
    const mock = createMockEngine({ stepDelayMs: 0 });
    let release: () => void = () => undefined;
    const seen: unknown[] = [];
    setEngine({
      ...mock,
      // The WASM worker reports only the initial `construct` step at fraction 0.
      async solve(model, options, opts) {
        seen.push(options);
        opts?.onProgress?.({ type: 'progress', phase: 'construct', fraction: 0 });
        await new Promise<void>((r) => (release = r));
        return mock.solve(model, options);
      },
    });
    render(<ResultsPane />);
    useProject.setState({ doc: bp.model });
    expect(screen.getByTestId('certificates-toggle')).not.toBeChecked();
    await user.click(screen.getByTestId('solve'));
    expect(seen[0]).toMatchObject({ certificates: false });
    // No stage name that would stay on screen for the whole solve: "Solving…" + elapsed.
    await waitFor(() => expect(screen.getByTestId('solve-status')).toHaveTextContent('Solving…'));
    expect(screen.getByTestId('solve-status')).not.toHaveTextContent('Constructing');
    expect(screen.getByTestId('solve-elapsed')).toHaveTextContent('0 s');
    expect(screen.getByTestId('solve-progress')).not.toHaveAttribute('value');
    release();
    await waitFor(() => expect(screen.getByTestId('sharpness')).toHaveTextContent('sharp'));
  });

  it('computes certificates on demand for a solved result', async () => {
    if (!bp) throw new Error('missing balke-pearl example');
    const user = userEvent.setup();
    const mock = createMockEngine({ stepDelayMs: 0 });
    let release: () => void = () => undefined;
    const certs = {
      validity: [{ bound: 'lower', term: 0, dual: {} }],
      sharpness: [],
    };
    setEngine({
      ...mock,
      async certificates() {
        await new Promise<void>((r) => (release = r));
        return { api_version: '1', ok: true, result: certs, diagnostics: [] };
      },
    });
    render(<ResultsPane />);
    useProject.setState({ doc: bp.model });
    await user.click(screen.getByTestId('solve'));
    await waitFor(() => expect(screen.getByTestId('compute-certificates')).toBeInTheDocument());
    await user.click(screen.getByTestId('compute-certificates'));
    expect(screen.getByTestId('certificates-pending')).toHaveTextContent('Computing certificates');
    expect(screen.getByTestId('cancel-certificates')).toBeInTheDocument();
    release();
    await waitFor(() => expect(screen.getByTestId('cert-validity-lower-0')).toHaveTextContent('✓'));

    // A new solve gives a new result: the fetched certificates do not carry over.
    await user.click(screen.getByTestId('solve'));
    await waitFor(() => expect(screen.getByTestId('compute-certificates')).toBeInTheDocument());
    expect(screen.queryByTestId('certificates-table')).not.toBeInTheDocument();
  });
});
