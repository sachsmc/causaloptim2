// Pure helpers over the generated Lezer parser (src/query/query.grammar).
// These are used by the editor (highlighting/autocomplete), the KaTeX
// preview and the grammar unit tests, and never touch the engine.
import type { SyntaxNode, Tree } from '@lezer/common';
import { parser } from './parser';

export type InputKind = 'query' | 'constraint';

export interface ParsedInput {
  tree: Tree;
  /** Which start symbol the input derives from, if any. */
  kind: InputKind | null;
  /** Error (`⚠`) node spans, in UTF-16 offsets. */
  errors: { from: number; to: number }[];
  /** True when the whole input derives from `kind` with no error nodes. */
  ok: boolean;
}

export function parseInput(text: string): ParsedInput {
  const tree = parser.parse(text);
  const top = tree.topNode;
  const errors: { from: number; to: number }[] = [];
  const cursor = tree.cursor();
  do {
    if (cursor.name === '⚠') errors.push({ from: cursor.from, to: cursor.to });
  } while (cursor.next());

  // The top rule is `QueryInput { Query | Constraint }`: the first named
  // child says which start symbol was used. Error recovery can still nest a
  // Query inside a broken Constraint (and vice versa), so a kind only counts
  // when its subtree covers the whole input without error nodes.
  let kind: InputKind | null = null;
  let ok = false;
  for (let child = top.firstChild; child; child = child.nextSibling) {
    if (child.name !== 'Query' && child.name !== 'Constraint') continue;
    const coversAll = text.slice(0, child.from).trim() === '' && text.slice(child.to).trim() === '';
    const childHasError = errors.some((e) => e.from >= child.from && e.to <= child.to);
    kind = child.name === 'Query' ? 'query' : 'constraint';
    ok = coversAll && !childHasError && errors.length === 0;
    break;
  }
  return { tree, kind, ok, errors };
}

/** True when `text` parses as a query (start symbol `query` of the EBNF). */
export function isQuery(text: string): boolean {
  const p = parseInput(text);
  return p.kind === 'query' && p.ok;
}

/** True when `text` parses as one constraint (start symbol `constraint`). */
export function isConstraint(text: string): boolean {
  const p = parseInput(text);
  return p.kind === 'constraint' && p.ok;
}

/** All child nodes of `node` with the given Lezer type name. */
export function childrenNamed(node: SyntaxNode, name: string): SyntaxNode[] {
  const out: SyntaxNode[] = [];
  for (let child = node.firstChild; child; child = child.nextSibling) {
    if (child.name === name) out.push(child);
  }
  return out;
}

/** First child of `node` with the given Lezer type name, if any. */
export function childNamed(node: SyntaxNode, name: string): SyntaxNode | null {
  for (let child = node.firstChild; child; child = child.nextSibling) {
    if (child.name === name) return child;
  }
  return null;
}

/** The source text of a node. */
export function textOf(node: SyntaxNode, text: string): string {
  return text.slice(node.from, node.to);
}
