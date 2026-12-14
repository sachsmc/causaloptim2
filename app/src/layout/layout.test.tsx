import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Splitter } from './Splitter';
import { DEFAULT_LAYOUT, sanitizeLayout, useLayout } from './store';

beforeEach(() => {
  useLayout.getState().resetAll();
});

describe('layout store', () => {
  it('clamps stored sizes and falls back to the defaults', () => {
    expect(sanitizeLayout(null)).toEqual(DEFAULT_LAYOUT);
    expect(sanitizeLayout('nope')).toEqual(DEFAULT_LAYOUT);
    expect(sanitizeLayout({ left: 2, leftTop: -1, explainWidth: 10, graphCanvas: 'x' })).toEqual({
      ...DEFAULT_LAYOUT,
      left: 0.95,
      leftTop: 0.05,
      explainWidth: 240,
    });
  });

  it('persists a resized split and resets it', () => {
    useLayout.getState().setSize('left', 0.3);
    expect(useLayout.getState().sizes.left).toBe(0.3);
    expect(JSON.parse(localStorage.getItem('causaloptim2.layout') ?? '{}').left).toBe(0.3);
    useLayout.getState().resetSize('left');
    expect(useLayout.getState().sizes.left).toBe(DEFAULT_LAYOUT.left);
  });

  it('toggles the maximized pane', () => {
    useLayout.getState().toggleMaximized('graph');
    expect(useLayout.getState().maximized).toBe('graph');
    useLayout.getState().toggleMaximized('graph');
    expect(useLayout.getState().maximized).toBeNull();
  });
});

function sized(height: number) {
  return (el: HTMLDivElement | null) => {
    if (el)
      el.getBoundingClientRect = () =>
        ({ width: 300, height, top: 0, left: 0, right: 300, bottom: height }) as DOMRect;
  };
}

describe('Splitter', () => {
  it('is a focusable separator that resizes with the arrow keys and resets on Enter', () => {
    const onResize = vi.fn();
    const onReset = vi.fn();
    render(
      <div>
        <div ref={sized(200)} />
        <Splitter
          orientation="horizontal"
          label="Resize the panes"
          value={0.5}
          onResize={onResize}
          onReset={onReset}
          minPrev={50}
          minNext={50}
        />
        <div ref={sized(200)} />
      </div>,
    );
    const sep = screen.getByRole('separator', { name: 'Resize the panes' });
    expect(sep).toHaveAttribute('aria-orientation', 'horizontal');
    expect(sep).toHaveAttribute('aria-valuenow', '50');
    expect(sep).toHaveAttribute('tabindex', '0');

    fireEvent.keyDown(sep, { key: 'ArrowDown' });
    expect(onResize).toHaveBeenLastCalledWith(224, 176);
    fireEvent.keyDown(sep, { key: 'ArrowUp', shiftKey: true });
    expect(onResize).toHaveBeenLastCalledWith(104, 296);
    // Home collapses the previous pane to its minimum, End the next one.
    fireEvent.keyDown(sep, { key: 'Home' });
    expect(onResize).toHaveBeenLastCalledWith(50, 350);
    fireEvent.keyDown(sep, { key: 'End' });
    expect(onResize).toHaveBeenLastCalledWith(350, 50);
    fireEvent.keyDown(sep, { key: 'Enter' });
    expect(onReset).toHaveBeenCalledTimes(1);
    fireEvent.doubleClick(sep);
    expect(onReset).toHaveBeenCalledTimes(2);
  });
});
