// `.cobound` validation: JSON syntax, the JSON Schema (ajv, draft 2020-12) and the checks
// beyond JSON Schema that spec/README.md §5 makes normative.

import Ajv2020 from 'ajv/dist/2020.js';
import addFormats from 'ajv-formats';
import coboundSchema from '../../../spec/cobound.schema.json';
import { checkModelStructure } from '../model/checks';
import type { Cobound } from '../model/types';

/** The newest minor version of the .cobound format this reader understands (1.0.x). */
export const SUPPORTED_MINOR = 0;

export interface ProjectError {
  kind: 'json' | 'version' | 'schema' | 'model';
  /** JSON pointer, `''` for the whole document. */
  path: string;
  message: string;
}

export type ParseOutcome = { ok: true; doc: Cobound } | { ok: false; errors: ProjectError[] };

let validator: ReturnType<Ajv2020['compile']> | null = null;

function getValidator() {
  if (!validator) {
    const ajv = new Ajv2020({ allErrors: true, strict: false });
    addFormats(ajv);
    validator = ajv.compile(coboundSchema);
  }
  return validator;
}

export function validateCobound(value: unknown): ProjectError[] {
  // Newer minor versions would have unknown fields: say so rather than listing them.
  if (typeof value === 'object' && value !== null && 'schema_version' in value) {
    const m = /^1\.(\d+)\.\d+$/.exec(String((value as { schema_version: unknown }).schema_version));
    if (m && Number(m[1]) > SUPPORTED_MINOR) {
      return [
        {
          kind: 'version',
          path: '/schema_version',
          message: `This project uses format ${String((value as { schema_version: unknown }).schema_version)}, which is newer than this version of causaloptim2 understands (1.${SUPPORTED_MINOR}.x). Upgrade causaloptim2.`,
        },
      ];
    }
  }
  const validate = getValidator();
  if (!validate(value)) {
    return (validate.errors ?? []).map((e) => ({
      kind: 'schema' as const,
      path: e.instancePath,
      message: `${e.instancePath || '(document)'} ${e.message ?? 'is invalid'}`,
    }));
  }
  return checkModelStructure(value as unknown as Cobound).map((i) => ({
    kind: 'model' as const,
    path: i.path,
    message: i.message,
  }));
}

/** Parses and validates the text of a `.cobound` file. */
export function parseCobound(text: string): ParseOutcome {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch (e) {
    return {
      ok: false,
      errors: [
        {
          kind: 'json',
          path: '',
          message: `Not valid JSON: ${e instanceof Error ? e.message : String(e)}`,
        },
      ],
    };
  }
  const errors = validateCobound(value);
  return errors.length ? { ok: false, errors } : { ok: true, doc: value as Cobound };
}

/** 2-space-indented UTF-8 JSON with a trailing newline (spec/api.md `write_cobound`). */
export function serializeCobound(doc: Cobound): string {
  return JSON.stringify(doc, null, 2) + '\n';
}
