import { createJsonEngine } from '../jsonEngine';
import type { Engine } from '../types';
import { createMockTransport, type MockOptions } from './transport';

export { EXAMPLES, findExample, modelKey, type ExampleProject } from './examples';
export { createMockTransport, type MockOptions } from './transport';

/** The mock engine behind the `Engine` interface (the same wrapper B2's transport gets). */
export function createMockEngine(options?: MockOptions): Engine {
  return createJsonEngine('mock', createMockTransport(options));
}
