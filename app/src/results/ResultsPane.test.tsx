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
    expect(screen.getByTestId('lower-count')).toHaveTextContent('8 shown');
    expect(screen.getByTestId('upper-count')).toHaveTextContent('8 shown');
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
});
