import { readFileSync } from 'node:fs';
import { act, fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it } from 'vitest';
import { useProject } from '../project/store';
import { serializeCobound } from '../project/validate';
import { ObservationEditor } from './ObservationEditor';

beforeEach(() => {
  useProject.setState({ doc: null, target: null, dirty: false, revision: 0 });
});

describe('observation editor', () => {
  it('resets draft and errors on a successful same-name, same-observation load', () => {
    const first = JSON.parse(readFileSync('../corpus/cases/iv_experimental_arm.cobound', 'utf8'));
    const second = structuredClone(first);
    second.variables.push({ name: 'W', levels: 2 });
    second.sides.left.push('W');
    expect(useProject.getState().openText('same.cobound', JSON.stringify(first))).toBe(true);
    render(<ObservationEditor />);
    fireEvent.change(screen.getByLabelText('Observation JSON'), { target: { value: '{bad' } });
    fireEvent.click(screen.getByText('Apply observation'));
    expect(screen.getByRole('alert')).toBeInTheDocument();
    act(() => {
      expect(useProject.getState().openText('same.cobound', JSON.stringify(second))).toBe(true);
    });
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(
      JSON.parse((screen.getByLabelText('Observation JSON') as HTMLTextAreaElement).value),
    ).toEqual(second.observation);
    fireEvent.click(screen.getByText('Apply observation'));
    expect(useProject.getState().doc?.observation).toEqual(second.observation);
  });

  it('resets the upgrade checkbox on loading another 1.0 project', () => {
    useProject.getState().newProject();
    const text = serializeCobound(useProject.getState().doc!);
    render(<ObservationEditor />);
    fireEvent.click(screen.getByLabelText('Upgrade project format to 1.1.0'));
    act(() => {
      expect(useProject.getState().openText('same.cobound', text)).toBe(true);
    });
    expect(screen.getByLabelText('Upgrade project format to 1.1.0')).not.toBeChecked();
  });
  it.each(['iv_bivariate', 'iv_experimental_arm', 'iv_missing_cell', 'iv_missing_x1_z1'])(
    'opens %s without changing its observation or document',
    (name) => {
      const text = readFileSync(`../corpus/cases/${name}.cobound`, 'utf8');
      expect(useProject.getState().openText(`${name}.cobound`, text)).toBe(true);
      render(<ObservationEditor />);
      expect(JSON.parse(serializeCobound(useProject.getState().doc!))).toEqual(JSON.parse(text));
      expect(useProject.getState().dirty).toBe(false);
      expect(
        JSON.parse((screen.getByLabelText('Observation JSON') as HTMLTextAreaElement).value),
      ).toEqual(JSON.parse(text).observation);
    },
  );

  it('validates edits and explicitly upgrades 1.0 when requested', () => {
    useProject.getState().newProject();
    render(<ObservationEditor />);
    const field = screen.getByLabelText('Observation JSON');
    const observation = { regime: 'experimental', arms: [{ do: { X: 1 }, observe: ['Y'] }] };
    fireEvent.change(field, { target: { value: JSON.stringify(observation) } });
    fireEvent.click(screen.getByText('Apply observation'));
    expect(screen.getByRole('alert')).toBeInTheDocument();
    expect(useProject.getState().doc?.observation).toBeUndefined();
    fireEvent.click(screen.getByLabelText('Upgrade project format to 1.1.0'));
    fireEvent.click(screen.getByText('Apply observation'));
    expect(useProject.getState().doc?.observation).toEqual(observation);
    expect(useProject.getState().doc?.schema_version).toBe('1.1.0');
    expect(useProject.getState().dirty).toBe(true);
    fireEvent.change(screen.getByLabelText('Observation JSON'), { target: { value: '{bad' } });
    fireEvent.click(screen.getByText('Apply observation'));
    expect(screen.getByRole('alert')).toHaveTextContent('Invalid JSON');
    expect(useProject.getState().doc?.observation).toEqual(observation);
  });
});
