import { describe, expect, it } from 'vitest';
import { buildRequest, parseEngineResponse, transportFailure } from './envelope';
import { API_VERSION } from './types';

describe('envelope', () => {
  it('builds requests with api_version 1', () => {
    expect(JSON.parse(buildRequest('compile', { model: { a: 1 } }))).toEqual({
      api_version: '1',
      model: { a: 1 },
    });
  });

  it('parses a well-formed ok response and defaults missing diagnostics', () => {
    const res = parseEngineResponse<{ x: number }>(
      'solve',
      JSON.stringify({ api_version: '1', ok: true, result: { x: 1 } }),
    );
    expect(res.ok).toBe(true);
    expect(res.result).toEqual({ x: 1 });
    expect(res.diagnostics).toEqual([]);
  });

  it('returns T000 on malformed JSON', () => {
    const res = parseEngineResponse('solve', 'not json');
    expect(res.ok).toBe(false);
    expect(res.diagnostics[0]).toMatchObject({ code: 'T000', severity: 'error' });
    expect(res.diagnostics[0]?.message).toMatch(/invalid JSON/);
  });

  it('returns T000 on an unsupported api_version', () => {
    const res = parseEngineResponse(
      'solve',
      JSON.stringify({ api_version: '2', ok: true, diagnostics: [] }),
    );
    expect(res.ok).toBe(false);
    expect(res.diagnostics[0]?.message).toMatch(/api_version 2 is not supported/);
  });

  it('returns T000 on a non-object response and on missing ok', () => {
    expect(parseEngineResponse('solve', '42').diagnostics[0]?.code).toBe('T000');
    expect(
      parseEngineResponse('solve', JSON.stringify({ api_version: '1' })).diagnostics[0]?.message,
    ).toMatch(/boolean "ok"/);
  });

  it('transportFailure carries api_version 1 and one T000 diagnostic', () => {
    const res = transportFailure('boom');
    expect(res.api_version).toBe(API_VERSION);
    expect(res.result).toBeUndefined();
    expect(res.diagnostics).toHaveLength(1);
  });
});
