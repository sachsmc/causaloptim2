import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { App } from './App';
import { useAnalysis } from './analysis/store';
import { setEngine } from './engine';
import { createMockEngine } from './engine/mock';
import { useExplain } from './explain/store';
import { useProject } from './project/store';

beforeEach(() => {
  setEngine(createMockEngine({ stepDelayMs: 0 }));
  useProject.setState({ doc: null, target: null, dirty: false, openErrors: null, revision: 0 });
  useAnalysis.getState().resetSolve();
  useExplain.getState().setOpen(false);
});

describe('App shell', () => {
  it('shows the five regions with placeholders before a project is open', () => {
    render(<App />);
    for (const name of ['Graph', 'Query', 'Constraints', 'Results']) {
      expect(screen.getByRole('region', { name })).toBeInTheDocument();
    }
    expect(screen.queryByRole('region', { name: 'Explain' })).not.toBeInTheDocument();
    expect(screen.getByText('No project open')).toBeInTheDocument();
    expect(screen.getByTestId('solve')).toBeDisabled();
  });

  it('has landmarks, a skip link and a labelled toolbar', () => {
    render(<App />);
    expect(screen.getByRole('banner')).toBeInTheDocument();
    expect(screen.getByRole('main')).toBeInTheDocument();
    expect(screen.getByRole('contentinfo')).toBeInTheDocument();
    expect(screen.getByRole('toolbar', { name: 'Project' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: /skip to the workspace/i })).toBeInTheDocument();
  });

  it('opens an example from the menu, solves and renders the bounds', async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByText('Examples'));
    await user.click(screen.getByTestId('example-balke-pearl'));

    const graph = screen.getByRole('region', { name: 'Graph' });
    expect(within(graph).getByText('Variable Z, 2 levels')).toBeInTheDocument();
    expect(screen.getByTestId('status-file')).toHaveTextContent('balke-pearl.cobound');
    // Live compile through the engine interface.
    await waitFor(() =>
      expect(screen.getByTestId('compile-summary')).toHaveTextContent('16 response types'),
    );

    await user.click(screen.getByTestId('solve'));
    await waitFor(() => expect(screen.getByTestId('sharpness')).toHaveTextContent('sharp'));
    expect(within(screen.getByTestId('lower-terms')).getAllByRole('listitem')).toHaveLength(8);
    expect(within(screen.getByTestId('upper-terms')).getAllByRole('listitem')).toHaveLength(8);
  });

  it('opens the explain drawer and lists the response types', async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByText('Examples'));
    await user.click(screen.getByTestId('example-balke-pearl'));
    await user.click(screen.getByTestId('toggle-explain'));
    const drawer = await screen.findByRole('region', { name: 'Explain' });
    await waitFor(() => expect(within(drawer).getByTestId('response-types')).toBeInTheDocument());
    expect(within(drawer).getAllByRole('row')).toHaveLength(17);
    await user.click(within(drawer).getByTestId('close-explain'));
    expect(screen.queryByRole('region', { name: 'Explain' })).not.toBeInTheDocument();
  });

  it('keeps going when the engine refuses: solving an example without a canned result', async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByText('Examples'));
    await user.click(screen.getByTestId('example-two-ivs'));
    await user.click(screen.getByTestId('solve'));
    await waitFor(() => expect(screen.getByRole('alert')).toHaveTextContent('The solve failed'));
    expect(
      within(screen.getByRole('region', { name: 'Results' })).getByText('X902'),
    ).toBeInTheDocument();
  });

  it('moves focus between panes with Alt+1..5 and opens the drawer for Alt+5', async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.keyboard('{Alt>}3{/Alt}');
    await waitFor(() => expect(screen.getByTestId('pane-constraints')).toHaveFocus());
    await user.keyboard('{Alt>}5{/Alt}');
    expect(await screen.findByRole('region', { name: 'Explain' })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByTestId('pane-explain')).toHaveFocus());
    await user.keyboard('{Escape}');
    await waitFor(() =>
      expect(screen.queryByRole('region', { name: 'Explain' })).not.toBeInTheDocument(),
    );
  });

  it('reports a file that fails validation in an alert dialog', async () => {
    render(<App />);
    act(() => {
      useProject
        .getState()
        .openText('broken.cobound', '{"schema_version":"1.0.0","variables":[],"edges":[]}');
    });
    const dialog = await screen.findByRole('alertdialog');
    expect(dialog).toHaveTextContent('broken.cobound is not a valid causaloptim2 project');
    await userEvent.setup().click(within(dialog).getByRole('button', { name: 'Close' }));
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  });

  it('lists recent projects after opening one', async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByText('Examples'));
    await user.click(screen.getByTestId('example-iv-monotone'));
    expect(useProject.getState().recent).toHaveLength(0); // examples are not "files"
    act(() => {
      useProject.getState().openText('mine.cobound', JSON.stringify(useProject.getState().doc));
    });
    await user.click(screen.getByText('Recent'));
    expect(screen.getAllByTestId('recent-item')).toHaveLength(1);
  });
});
