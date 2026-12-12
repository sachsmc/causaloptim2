// The mock engine: spec/api.md §12 implemented as a JsonTransport over canned data.
//
//  * `version`, `check` and `parse` do real (shallow) work.
//  * `evaluate` and `export` (latex, markdown, text, json) are genuine for any bound result.
//  * `compile`, `solve`, `explain_data` answer from spec/examples/: only Balke-Pearl has a
//    full result in v1 of the spec; other models get an explicit diagnostic.
//
// Diagnostics added by the mock carry codes `X900`-`X903` so the UI (and tests) can tell
// canned answers from engine answers.

import { checkModelStructure } from '../../model/checks';
import type { BoundResult, Cobound } from '../../model/types';
import {
  API_VERSION,
  type CheckResult,
  type CompileResult,
  type Diagnostic,
  type EngineFn,
  type EngineResponse,
  type EvaluateInput,
  type ExplainData,
  type ExportFormat,
  type ExportResult,
  type JsonTransport,
  type ParseResult,
  type VersionResult,
  type CallOptions,
} from '../types';
import { evaluateBounds, evaluateParameterGrid, evaluateWithParameters } from './evaluate';
import { EXAMPLES, findExample } from './examples';
import { boundsLatex, boundsMarkdown, boundsText } from './format';

export interface MockOptions {
  /** Delay per progress step of `solve`, in ms (0 in unit tests). */
  stepDelayMs?: number;
}

const diag = (
  code: string,
  severity: Diagnostic['severity'],
  message: string,
  extra: Partial<Diagnostic> = {},
): Diagnostic => ({
  code,
  severity,
  message,
  span: null,
  path: null,
  fix: null,
  theorem: null,
  ...extra,
});

const ok = <T>(result: T, diagnostics: Diagnostic[] = []): EngineResponse<T> => ({
  api_version: API_VERSION,
  ok: true,
  result,
  diagnostics,
});

const fail = (diagnostics: Diagnostic[]): EngineResponse<never> => ({
  api_version: API_VERSION,
  ok: false,
  diagnostics,
});

function sleep(ms: number, signal?: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal?.aborted) return reject(new DOMException('aborted', 'AbortError'));
    const t = setTimeout(resolve, ms);
    signal?.addEventListener(
      'abort',
      () => {
        clearTimeout(t);
        reject(new DOMException('aborted', 'AbortError'));
      },
      { once: true },
    );
  });
}

const MOCK_NOTE =
  'Mock engine: this answer is canned from spec/examples/ and is replaced by the real engine in B2.';

// ---- check / parse -----------------------------------------------------------------

function check(model: Cobound): CheckResult {
  const diagnostics = checkModelStructure(model).map((i) =>
    diag('M100', 'error', i.message, { path: i.path }),
  );
  return { diagnostics };
}

const RESERVED = new Set(['p', 'ATE', 'CDE', 'NDE', 'NIE', 'PNS', 'via', 'and', 'forall']);

function parse(text: string, start: 'query' | 'constraint', model?: Cobound): ParseResult {
  const diagnostics: Diagnostic[] = [];
  const path = start === 'query' ? '/query' : null;
  if (text.trim() === '') {
    diagnostics.push(diag('Q100', 'error', `empty ${start}`, { path, span: { start: 0, end: 0 } }));
    return { canonical: null, ast: null, diagnostics };
  }
  const closing: Record<string, string> = { '{': '}', '(': ')', '[': ']' };
  const stack: { ch: string; at: number }[] = [];
  for (let i = 0; i < text.length; i++) {
    const ch = text[i] as string;
    if (ch in closing) stack.push({ ch, at: i });
    else if (ch === '}' || ch === ')' || ch === ']') {
      const top = stack.pop();
      if (!top || closing[top.ch] !== ch) {
        diagnostics.push(
          diag('Q100', 'error', `unbalanced '${ch}'`, { path, span: { start: i, end: i + 1 } }),
        );
        return { canonical: null, ast: null, diagnostics };
      }
    }
  }
  for (const open of stack) {
    diagnostics.push(
      diag('Q100', 'error', `'${open.ch}' is never closed`, {
        path,
        span: { start: open.at, end: open.at + 1 },
      }),
    );
  }
  if (model && diagnostics.length === 0) {
    const known = new Set([
      ...model.variables.map((v) => v.name),
      ...(model.parameters ?? []).map((p) => p.name),
    ]);
    for (const m of text.matchAll(/[A-Za-z][A-Za-z0-9]*/g)) {
      if (!known.has(m[0]) && !RESERVED.has(m[0])) {
        diagnostics.push(
          diag('Q101', 'error', `unknown variable ${m[0]}`, {
            path,
            span: { start: m.index, end: m.index + m[0].length },
          }),
        );
      }
    }
  }
  if (diagnostics.some((d) => d.severity === 'error'))
    return { canonical: null, ast: null, diagnostics };
  diagnostics.push(diag('X900', 'info', `${MOCK_NOTE} (parse only checks brackets and names)`));
  return { canonical: text.trim().replace(/\s+/g, ' '), ast: null, diagnostics };
}

// ---- compile -----------------------------------------------------------------------

function descendants(model: Cobound, roots: Set<string>): Set<string> {
  const out = new Set(roots);
  let grew = true;
  while (grew) {
    grew = false;
    for (const e of model.edges) {
      if (out.has(e.from) && !out.has(e.to)) {
        out.add(e.to);
        grew = true;
      }
    }
  }
  return out;
}

/** Crude placeholder for side assignment and size estimates of models without canned data. */
function estimateCompile(model: Cobound): CompileResult {
  const names = model.variables.map((v) => v.name);
  const levels = new Map(model.variables.map((v) => [v.name, v.levels]));
  const latent = new Set((model.latent_sets ?? []).flatMap((l) => l.members));
  const right = model.sides
    ? new Set(model.sides.right)
    : descendants(model, latent.size ? latent : new Set(names.slice(-1)));
  const left = names.filter((n) => !right.has(n));
  let nTypes = 1;
  for (const v of right) {
    const pa = model.edges.filter((e) => e.to === v).map((e) => levels.get(e.from) ?? 2);
    const cells = pa.reduce((a, b) => a * b, 1);
    nTypes *= (levels.get(v) ?? 2) ** cells;
  }
  const nObs = names.reduce((a, n) => a * (levels.get(n) ?? 2), 1);
  const rightList = [...right].sort();
  return {
    model_hash: 'sha256:mock-estimate',
    query_expanded: model.query ?? null,
    constraints_canonical: model.constraints ?? [],
    sides: { left: left.sort(), right: rightList },
    alternatives: [],
    model_used: {
      sides: { left: left.sort(), right: rightList },
      latent_sets_used: (model.latent_sets ?? []).map((l) => l.members),
      latent_sets_added: [],
      n_response_types: nTypes,
      n_observables: nObs,
    },
    sizes: { n_response_types: nTypes, n_observables: nObs },
    only_r: [],
    sharpness_preview: null,
  };
}

function compile(model: Cobound): EngineResponse<CompileResult> {
  const issues = checkModelStructure(model);
  if (issues.length) {
    return fail(issues.map((i) => diag('M100', 'error', i.message, { path: i.path })));
  }
  const example = findExample(model);
  if (example?.result) {
    const r = example.result;
    return ok<CompileResult>(
      {
        model_hash: r.provenance.model_hash,
        query_expanded: r.query_expanded ?? r.query,
        constraints_canonical: r.constraints ?? [],
        sides: r.model_used?.sides ?? { left: [], right: [] },
        alternatives: [],
        model_used: r.model_used ?? {},
        sizes: {
          n_response_types: r.model_used?.n_response_types ?? 0,
          n_observables: r.model_used?.n_observables ?? 0,
        },
        only_r: [{ term: r.query_expanded ?? r.query, holds: true }],
        sharpness_preview: { label: r.sharpness.label, reasons: r.sharpness.reasons },
      },
      [diag('X900', 'info', MOCK_NOTE)],
    );
  }
  return ok(estimateCompile(model), [
    diag(
      'X901',
      'info',
      `${MOCK_NOTE} Sides and sizes for this model are rough estimates, not engine output.`,
    ),
  ]);
}

// ---- solve / explain ---------------------------------------------------------------

function noCannedResult(model: Cobound): EngineResponse<never> {
  const example = findExample(model);
  const hint = example
    ? ` The 1.x result for "${example.title}" is described in its metadata.description.`
    : '';
  return fail([
    diag(
      'X902',
      'error',
      `The mock engine has a canned solve result only for the Balke-Pearl example.${hint}`,
      {
        path: '/query',
        fix: 'Open examples/balke-pearl, or build against the real engine (card B2).',
      },
    ),
  ]);
}

function explain(model: Cobound): EngineResponse<ExplainData> {
  const example = findExample(model);
  if (!example?.result) return noCannedResult(model) as EngineResponse<ExplainData>;
  // Balke-Pearl: R_X: Z -> X (4 functions), R_Y: X -> Y (4 functions) = 16 response types.
  const fns = [
    ['0', '0'],
    ['0', '1'],
    ['1', '0'],
    ['1', '1'],
  ];
  const rows: (string | number)[][] = [];
  const labels: (string | null)[] = [];
  const xNames = ['never-taker', 'complier', 'defier', 'always-taker'];
  fns.forEach((fx, i) =>
    fns.forEach((fy) => {
      rows.push([rows.length, `(${fx[0]}, ${fx[1]})`, `(${fy[0]}, ${fy[1]})`]);
      labels.push(xNames[i] ?? null);
    }),
  );
  return ok(
    {
      response_types: {
        columns: ['q', 'R_X = (X(Z=0), X(Z=1))', 'R_Y = (Y(X=0), Y(X=1))'],
        rows,
        labels,
      },
      citations: [
        {
          step: 'response_types',
          proposition: 'Proposition 2 (Sachs et al.)',
          theorem: 'CausalOptim.Bound.proposition4_valid',
        },
        {
          step: 'term_map',
          proposition: 'Proposition 4 (sharpness)',
          theorem: 'CausalOptim.Bound.proposition4_tight',
        },
      ],
    },
    [diag('X900', 'info', `${MOCK_NOTE} Only the response-type table is provided.`)],
  );
}

// ---- export ------------------------------------------------------------------------

function exportBounds(bounds: BoundResult, format: ExportFormat): EngineResponse<ExportResult> {
  switch (format) {
    case 'latex':
      return ok({ text: boundsLatex(bounds), mime: 'application/x-latex', filename: 'bounds.tex' });
    case 'markdown':
      return ok({ text: boundsMarkdown(bounds), mime: 'text/markdown', filename: 'bounds.md' });
    case 'text':
      return ok({ text: boundsText(bounds), mime: 'text/plain', filename: 'bounds.txt' });
    case 'json':
      return ok({
        text: JSON.stringify(bounds, null, 2) + '\n',
        mime: 'application/json',
        filename: 'bounds.bound.json',
      });
    default:
      return fail([
        diag(
          'X903',
          'error',
          `The mock engine exports latex, markdown, text and json, not ${format}.`,
        ),
      ]);
  }
}

// ---- transport ---------------------------------------------------------------------

type Req = Record<string, unknown>;

export function createMockTransport(options: MockOptions = {}): JsonTransport {
  const stepDelay = options.stepDelayMs ?? 80;

  async function handle(fn: EngineFn, req: Req, opts?: CallOptions): Promise<unknown> {
    switch (fn) {
      case 'version':
        return ok<VersionResult>({
          engine_version: 'mock-0.1.0',
          schema_versions: { cobound: '1.0.0', bound_result: '1.0.0' },
          backends: ['mock'],
          api_version: API_VERSION,
        });
      case 'check':
        return ok(check(req.model as Cobound));
      case 'parse':
        return ok(
          parse(req.text as string, req.start as 'query' | 'constraint', req.model as Cobound),
        );
      case 'compile':
        return compile(req.model as Cobound);
      case 'solve': {
        const model = req.model as Cobound;
        const issues = checkModelStructure(model);
        if (issues.length) {
          return fail(issues.map((i) => diag('M100', 'error', i.message, { path: i.path })));
        }
        if (!model.query) {
          return fail([diag('M102', 'error', 'The project has no query.', { path: '/query' })]);
        }
        const example = findExample(model);
        if (!example?.result) return noCannedResult(model);
        const phases = ['construct', 'enumerate', 'prune'] as const;
        for (const [i, phase] of phases.entries()) {
          opts?.onProgress?.({ type: 'progress', phase, fraction: i / phases.length });
          await sleep(stepDelay, opts?.signal);
        }
        opts?.onProgress?.({ type: 'progress', phase: 'prune', fraction: 1 });
        return ok(structuredClone(example.result), [diag('X900', 'info', MOCK_NOTE)]);
      }
      case 'evaluate': {
        try {
          return ok(
            evaluateBounds(
              req.bounds as BoundResult,
              req as unknown as EvaluateInput,
              req.exact === true,
            ),
          );
        } catch (e) {
          return fail([diag('E100', 'error', e instanceof Error ? e.message : String(e))]);
        }
      }
      case 'evaluate_with_parameters': {
        try {
          return ok(
            evaluateWithParameters(
              req.bounds as BoundResult,
              req.probabilities as Record<string, string | number>,
              req.parameters as Record<string, string | number>,
              req.exact === true,
            ),
          );
        } catch (e) {
          return fail([diag('E100', 'error', e instanceof Error ? e.message : String(e))]);
        }
      }
      case 'evaluate_parameter_grid': {
        try {
          return ok(
            evaluateParameterGrid(
              req.bounds as BoundResult,
              req.probabilities as Record<string, string | number>,
              req.points as Record<string, string | number>[],
              req.exact === true,
            ),
          );
        } catch (e) {
          return fail([diag('E100', 'error', e instanceof Error ? e.message : String(e))]);
        }
      }
      case 'export': {
        const source = req as { bounds?: BoundResult; format: ExportFormat };
        if (!source.bounds) {
          return fail([
            diag('X903', 'error', 'The mock engine exports bounds only, not LP files.'),
          ]);
        }
        return exportBounds(source.bounds, source.format);
      }
      case 'explain_data':
        return explain(req.model as Cobound);
      case 'certificates': {
        // Genuine only as an echo: the mock has no LP, so it cannot produce
        // certificates. A result that already carries them (e.g. embedded by
        // the real engine) is returned unchanged.
        const embedded = (req.bounds as BoundResult | undefined)?.certificates;
        if (embedded) return ok(embedded, [diag('X900', 'info', MOCK_NOTE)]);
        return fail([
          diag(
            'X903',
            'error',
            'The mock engine cannot compute certificates (no LP); solve with the real engine instead.',
          ),
        ]);
      }
      case 'covariates':
        return fail([
          diag(
            'X903',
            'error',
            'The mock engine cannot compute covariate bounds; run with the real engine instead.',
            { path: '/covariate' },
          ),
        ]);
    }
  }

  return async (fn, request, opts) => {
    const req = JSON.parse(request) as Req;
    if (req.api_version !== API_VERSION) {
      return JSON.stringify(
        fail([diag('E001', 'error', `unsupported api_version ${String(req.api_version)}`)]),
      );
    }
    return JSON.stringify(await handle(fn, req, opts));
  };
}

/** Titles of the bundled examples, for the "Open example" menu. */
export const EXAMPLE_LIST = EXAMPLES.map((e) => ({ id: e.id, title: e.title }));
