import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { App } from '../App';
import { useAnalysis } from '../analysis/store';
import { setEngine, type CompileResult, type Engine } from '../engine';
import { useExplain } from '../explain/store';
import { useLayout } from '../layout/store';
import { useProject } from '../project/store';
import { useGraphHistory } from './graphStore';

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

/** A fake engine with the real E2 diagnostic codes and fix sentences. */
function fakeEngine(): Engine {
  return {
    kind: 'mock',
    version: () =>
      Promise.resolve({
        api_version: '1' as const,
        ok: true,
        result: {
          engine_version: 'fake-0.1.0',
          schema_versions: { cobound: '1.0.0', bound_result: '1.0.0' },
          backends: ['fake'],
          api_version: '1' as const,
        },
        diagnostics: [],
      }),
    check: () =>
      Promise.resolve({
        api_version: '1' as const,
        ok: true,
        result: { diagnostics: [] },
        diagnostics: [],
      }),
    parse: (text: string) =>
      Promise.resolve({
        api_version: '1' as const,
        ok: true,
        result: { canonical: text.trim(), ast: null, diagnostics: [] },
        diagnostics: [],
      }),
    compile: (model) => {
      const sides = model.sides;
      const violating =
        sides && sides.left.includes('X') && sides.right.includes('Z') && sides.right.includes('Y');
      if (violating) {
        return Promise.resolve({
          api_version: '1' as const,
          ok: false,
          diagnostics: [
            {
              code: 'M101',
              severity: 'error' as const,
              message:
                'Edge Z → X goes from the outcome side to the conditioning side (Condition 1: every edge between the sides must point from the conditioning side to the outcome side).',
              span: null,
              path: '/edges/0',
              fix: 'Move X to the outcome side.',
              theorem: null,
              nodes: ['X', 'Z'],
            },
          ],
        });
      }
      const eff = sides ?? { left: ['Z'], right: ['X', 'Y'] };
      return Promise.resolve({
        api_version: '1' as const,
        ok: true,
        result: {
          model_hash: 'sha256:fake',
          query_expanded: 'ATE(X -> Y)',
          constraints_canonical: [],
          sides: eff,
          alternatives: [],
          model_used: {
            sides: eff,
            latent_sets_used: [['X', 'Y']],
            latent_sets_added: [],
            n_response_types: 16,
            n_observables: 8,
          },
          sizes: { n_response_types: 16, n_observables: 8 },
          only_r: [{ term: 'ATE(X -> Y)', holds: true }],
          sharpness_preview: { label: 'sharp' },
        } as CompileResult,
        diagnostics: [],
      });
    },
    solve: () =>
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
    evaluate: () =>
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
    evaluateWithParameters: () =>
      Promise.resolve({ api_version: '1' as const, ok: false, diagnostics: [] }),
    evaluateParameterGrid: () =>
      Promise.resolve({ api_version: '1' as const, ok: false, diagnostics: [] }),
    export: () =>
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
    explainData: () =>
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
    certificates: () =>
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
  };
}

beforeEach(() => {
  setEngine(fakeEngine());
  useProject.setState({ doc: null, target: null, dirty: false, openErrors: null, revision: 0 });
  useAnalysis.getState().resetSolve();
  useExplain.getState().setOpen(false);
  useGraphHistory.getState().reset();
  useLayout.getState().resetAll();
});

describe('graph editor with the engine interface', () => {
  it('shows the auto sides, the size meter and no errors for Balke–Pearl', async () => {
    render(<App />);
    useProject.getState().openText('bp.cobound', JSON.stringify(BP));
    await waitFor(() => expect(screen.getByTestId('size-meter')).toHaveTextContent('|q| = 16'));
    expect(screen.getByTestId('size-meter')).toHaveTextContent('|p| = 8');
    expect(screen.getByTestId('side-left')).toHaveTextContent('Z');
    expect(screen.getByTestId('side-right')).toHaveTextContent('X, Y');
    expect(screen.getByTestId('no-errors')).toHaveTextContent('No diagnostics.');
    // Side shading classes on the nodes (the canvas sync runs after the compile settles).
    await waitFor(() =>
      expect(document.querySelector('.graph-node.side-left')).toHaveTextContent('Z'),
    );
    expect(document.querySelectorAll('.graph-node.side-right')).toHaveLength(2);
  });

  it('Condition 1: override to an R→L edge, highlight, one-click fix, clears', async () => {
    const user = userEvent.setup();
    render(<App />);
    useProject.getState().openText('bp.cobound', JSON.stringify(BP));
    await waitFor(() => expect(screen.getByTestId('size-meter')).toHaveTextContent('|q| = 16'));

    // Two override steps (Z to the outcome side, then X to the conditioning side) make
    // the existing edge Z→X an R→L edge. Wait for the live compile between steps so
    // the second move starts from the fresh sides.
    await user.click(screen.getByTestId('side-Z-right'));
    await waitFor(() => expect(screen.getByTestId('side-right')).toHaveTextContent('Z, X, Y'));
    await user.click(screen.getByTestId('side-X-left'));
    await waitFor(() => expect(screen.getByTestId('diagnostic-M101')).toBeInTheDocument());
    expect(screen.getByTestId('diagnostic-M101')).toHaveTextContent('Condition 1');
    await waitFor(() => expect(document.querySelector('.graph-node-diag')).not.toBeNull());
    // The offending-edge highlight renders only once nodes are measured, which jsdom
    // cannot do; the browser spec covers `.edge-diag`.
    expect(useProject.getState().doc?.sides).toEqual({ left: ['X'], right: ['Z', 'Y'] });

    await user.click(screen.getByTestId('apply-fix'));
    await waitFor(() => expect(screen.queryByTestId('diagnostic-M101')).not.toBeInTheDocument());
    expect(screen.getByTestId('no-errors')).toHaveTextContent('No diagnostics.');
    expect(useProject.getState().doc?.sides).toEqual({ left: [], right: ['X', 'Y', 'Z'] });
  });

  it('edits variables, edges, monotone toggles and undo', async () => {
    const user = userEvent.setup();
    render(<App />);
    useProject.getState().openText('bp.cobound', JSON.stringify(BP));
    await waitFor(() => expect(screen.getByTestId('size-meter')).toHaveTextContent('|q| = 16'));

    const nameInput = within(screen.getByRole('toolbar', { name: 'Graph editing' })).getByTestId(
      'new-var-name',
    );
    await user.type(nameInput, 'W');
    await user.click(screen.getByTestId('add-variable'));
    expect(useProject.getState().doc?.variables.map((v) => v.name)).toEqual(['Z', 'X', 'Y', 'W']);

    await user.selectOptions(screen.getByTestId('add-edge-from'), 'W');
    await user.selectOptions(screen.getByTestId('add-edge-to'), 'Y');
    await user.click(screen.getByTestId('add-edge'));
    expect(useProject.getState().doc?.edges).toContainEqual({ from: 'W', to: 'Y' });

    await user.click(screen.getByTestId('undo'));
    expect(useProject.getState().doc?.edges).not.toContainEqual({ from: 'W', to: 'Y' });
    await user.click(screen.getByTestId('redo'));
    expect(useProject.getState().doc?.edges).toContainEqual({ from: 'W', to: 'Y' });
  });

  it('adds variables with Enter, explains invalid names, and adds confounding by name', async () => {
    const user = userEvent.setup();
    render(<App />);
    useProject.getState().openText('bp.cobound', JSON.stringify(BP));
    await waitFor(() => expect(screen.getByTestId('size-meter')).toHaveTextContent('|q| = 16'));

    await user.type(screen.getByTestId('new-var-name'), 'X{Enter}');
    expect(screen.getByRole('alert')).toHaveTextContent('X already exists.');
    expect(screen.getByTestId('new-var-name')).toHaveAttribute('aria-invalid', 'true');

    await user.clear(screen.getByTestId('new-var-name'));
    await user.type(screen.getByTestId('new-var-name'), 'W{Enter}');
    expect(useProject.getState().doc?.variables.map((v) => v.name)).toContain('W');
    expect(screen.getByTestId('new-var-name')).toHaveValue('');
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();

    await user.selectOptions(screen.getByTestId('add-edge-from'), 'W');
    await user.selectOptions(screen.getByTestId('add-edge-to'), 'Z');
    expect(screen.getByTestId('add-confounding')).toHaveTextContent('W ↔ Z');
    await user.click(screen.getByTestId('add-confounding'));
    expect(useProject.getState().doc?.latent_sets).toContainEqual({ members: ['W', 'Z'] });
    expect(screen.getByTestId('graph-hint')).toHaveTextContent(
      'Added unmeasured confounding W ↔ Z',
    );
    // Adding it again is reported, not silently ignored.
    await user.click(screen.getByTestId('add-confounding'));
    expect(screen.getByTestId('graph-hint')).toHaveTextContent('already confounded');

    // Same From and To: nothing to add.
    await user.selectOptions(screen.getByTestId('add-edge-to'), 'W');
    expect(screen.getByTestId('add-edge')).toBeDisabled();
    expect(screen.getByTestId('add-confounding')).toBeDisabled();
  });

  it('switches the drawing mode and shows the drawing help', async () => {
    const user = userEvent.setup();
    render(<App />);
    useProject.getState().openText('bp.cobound', JSON.stringify(BP));
    await waitFor(() => expect(screen.getByTestId('size-meter')).toHaveTextContent('|q| = 16'));

    // The help is open on first use and explains both kinds of edge.
    expect(screen.getByTestId('graph-help')).toHaveTextContent('Causal edge X → Y');
    expect(screen.getByTestId('graph-help')).toHaveTextContent('Unmeasured confounding X ↔ Y');
    await user.click(screen.getByTestId('graph-help-toggle'));
    expect(screen.queryByTestId('graph-help')).not.toBeInTheDocument();
    expect(localStorage.getItem('causaloptim2.graphHelp')).toBe('closed');

    expect(screen.getByTestId('mode-causal')).toBeChecked();
    expect(screen.getByTestId('graph-hint')).toHaveTextContent('causal edge');
    await user.click(screen.getByTestId('mode-confounding'));
    expect(screen.getByTestId('mode-confounding')).toBeChecked();
    expect(screen.getByTestId('graph-hint')).toHaveTextContent('unmeasured confounding');
  });

  it('maximizes a pane and restores the layout', async () => {
    const user = userEvent.setup();
    render(<App />);
    useProject.getState().openText('bp.cobound', JSON.stringify(BP));
    await user.click(screen.getByTestId('maximize-graph'));
    expect(screen.getByTestId('pane-graph')).toHaveClass('pane-maximized');
    expect(screen.getByTestId('pane-query')).toHaveClass('pane-hidden');
    expect(screen.getByTestId('maximize-graph')).toHaveAttribute('aria-pressed', 'true');
    await user.click(screen.getByTestId('maximize-graph'));
    expect(screen.getByTestId('pane-query')).not.toHaveClass('pane-hidden');
    expect(screen.getAllByRole('separator').length).toBeGreaterThanOrEqual(4);
  });
});
