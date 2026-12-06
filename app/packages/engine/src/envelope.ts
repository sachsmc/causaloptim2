// Envelope handling of spec/api.md §12: request construction, response
// validation, and the T000 transport-failure response used when the
// transport itself (not the engine) fails.

import { API_VERSION, isAbortError, type EngineResponse } from './types';

/** A response for failures of the transport itself (worker crash, malformed JSON, ...). */
export function transportFailure<T>(message: string): EngineResponse<T> {
  return {
    api_version: API_VERSION,
    ok: false,
    diagnostics: [
      {
        code: 'T000',
        severity: 'error',
        message,
        span: null,
        path: null,
        fix: null,
        theorem: null,
      },
    ],
  };
}

/** Build a request string: `{"api_version":"1", ...fields}`. */
export function buildRequest(_fn: string, fields: Record<string, unknown>): string {
  return JSON.stringify({ api_version: API_VERSION, ...fields });
}

/**
 * Parse and validate a raw engine response. Returns a `transportFailure`
 * (T000) response on malformed JSON or an unsupported `api_version`, so
 * callers never throw for engine-side problems.
 */
export function parseEngineResponse<T>(fn: string, raw: string): EngineResponse<T> {
  let response: EngineResponse<T>;
  try {
    response = JSON.parse(raw) as EngineResponse<T>;
  } catch {
    return transportFailure(`${fn}: the engine returned invalid JSON`);
  }
  if (typeof response !== 'object' || response === null) {
    return transportFailure(`${fn}: the engine returned a non-object response`);
  }
  if (response.api_version !== API_VERSION) {
    return transportFailure(
      `${fn}: engine api_version ${String(response.api_version)} is not supported (expected ${API_VERSION})`,
    );
  }
  if (typeof response.ok !== 'boolean') {
    return transportFailure(`${fn}: the engine response has no boolean "ok"`);
  }
  return { ...response, diagnostics: response.diagnostics ?? [] };
}

export function errorMessage(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export { isAbortError };
