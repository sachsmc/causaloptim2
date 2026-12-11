import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { App } from '../App';
import { useAnalysis } from '../analysis/store';
import { setEngine } from '../engine';
import { createMockEngine } from '../engine/mock';
import { useExplain } from '../explain/store';
import { useProject } from '../project/store';

beforeEach(() => {
  setEngine(createMockEngine({ stepDelayMs: 0 }));
  useProject.setState({ doc: null, target: null, dirty: false, openErrors: null, revision: 0 });
  useAnalysis.getState().resetSolve();
  useExplain.getState().setOpen(false);
});

async function openBalkePearl() {
  const user = userEvent.setup();
  render(<App />);
  await user.click(screen.getByText('Examples'));
  await user.click(screen.getByTestId('example-balke-pearl'));
  return user;
}

describe('QueryPane (A3)', () => {
  it('renders the KaTeX preview, plain English, templates and the OnlyR badge', async () => {
    await openBalkePearl();

    const preview = await screen.findByTestId('query-preview');
    expect(within(preview).getByTestId('query-english')).toHaveTextContent(
      'the probability that Y when X is set to 1 equals 1',
    );
    expect(preview.querySelector('.katex')).not.toBeNull();

    // ATE and the complier proportion are admissible for Balke-Pearl;
    // CDE/NDE/NIE need a mediator and are disabled with a reason.
    expect(screen.getByTestId('template-ate')).toBeEnabled();
    expect(screen.getByTestId('template-complier')).toBeEnabled();
    expect(screen.getByTestId('template-cde')).toBeDisabled();
    expect(screen.getByTestId('template-cde')).toHaveAttribute(
      'title',
      expect.stringContaining('mediator'),
    );

    await waitFor(() =>
      expect(screen.getByTestId('only-r-badge')).toHaveTextContent('OnlyR holds'),
    );
    expect(screen.getByTestId('only-r-badge')).toHaveAttribute(
      'title',
      expect.stringContaining('Proposition 3'),
    );
  });

  it('applies a template to the query editor', async () => {
    const user = await openBalkePearl();
    await user.click(screen.getByTestId('template-complier'));
    await waitFor(() =>
      expect(screen.getByTestId('query-editor')).toHaveTextContent('p{X(Z = 1) = 1; X(Z = 0) = 0}'),
    );
    expect(screen.getByTestId('status-file')).toHaveTextContent('unsaved changes');
  });
});

describe('ConstraintsPane (A3)', () => {
  it('adds an editable constraint with a summary', async () => {
    const user = await openBalkePearl();
    await user.click(screen.getByTestId('constraint-add'));
    expect(screen.getByTestId('constraint-editor-0')).toBeInTheDocument();
    expect(screen.getByTestId('constraint-summary-0')).toHaveTextContent('Empty constraint.');

    const editor = screen.getByTestId('constraint-editor-0');
    await user.click(editor);
    await user.keyboard('X(Z = 1) >= X(Z = 0)');
    await waitFor(() =>
      expect(screen.getByTestId('constraint-summary-0')).toHaveTextContent('removes defiers'),
    );
    expect(useProject.getState().doc?.constraints).toEqual(['X(Z = 1) >= X(Z = 0)']);
  });

  it('removes a constraint', async () => {
    const user = await openBalkePearl();
    await user.click(screen.getByTestId('constraint-add'));
    await user.click(screen.getByTestId('constraint-remove-0'));
    expect(screen.queryByTestId('constraint-editor-0')).not.toBeInTheDocument();
  });
});
