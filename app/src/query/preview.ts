// KaTeX and plain-English readings of a query, built from the Lezer parse
// tree (no engine call, so the preview updates as the user types and works
// even when the engine diagnostics are stale). Both functions return null
// when the text does not parse as a query.
import type { SyntaxNode } from '@lezer/common';
import { childNamed, childrenNamed, parseInput, textOf } from './parse';

const SHORTHAND_ENGLISH: Record<string, string> = {
  Ate: 'average treatment effect',
  Cde: 'controlled direct effect',
  Nde: 'natural direct effect',
  Nie: 'natural indirect effect',
  Pns: 'probability of necessity and sufficiency',
};

function linExprRoot(text: string): SyntaxNode | null {
  const parsed = parseInput(text);
  if (parsed.kind !== 'query' || !parsed.ok) return null;
  const query = childNamed(parsed.tree.topNode, 'Query');
  return query ? childNamed(query, 'LinExpr') : null;
}

/** Terms of a LinExpr with their signs, in source order. */
function signedTerms(node: SyntaxNode, text: string): { sign: string; term: SyntaxNode }[] {
  const out: { sign: string; term: SyntaxNode }[] = [];
  const first = childNamed(node, 'FirstTerm');
  if (!first) return out;
  const firstTerm = childNamed(first, 'Term');
  const firstSign = childNamed(first, 'Sign');
  if (firstTerm) out.push({ sign: firstSign ? textOf(firstSign, text) : '+', term: firstTerm });
  // Remaining children: (AddOp Term)*
  let pendingSign = '+';
  for (let child = first.nextSibling; child; child = child.nextSibling) {
    if (child.name === 'AddOp') pendingSign = textOf(child, text);
    else if (child.name === 'Term') {
      out.push({ sign: pendingSign, term: child });
      pendingSign = '+';
    }
  }
  return out;
}

function cfTermTex(node: SyntaxNode, text: string): string {
  const name = textOf(childNamed(node, 'Identifier')!, text);
  const args = childrenNamed(node, 'CfArg');
  if (args.length === 0) return name;
  const rendered = args.map((arg) => {
    const set = childNamed(arg, 'SetArg');
    if (set) {
      const varName = textOf(childNamed(set, 'Identifier')!, text);
      const level = textOf(childNamed(set, 'Level')!, text);
      return `${varName} = ${level}`;
    }
    const nested = childNamed(arg, 'NestedArg');
    return nested ? cfTermTex(childNamed(nested, 'CfTerm')!, text) : '?';
  });
  return `${name}(${rendered.join(', ')})`;
}

function eventTex(node: SyntaxNode, text: string): string {
  const cf = childNamed(node, 'CfEvent');
  if (cf) {
    const term = cfTermTex(childNamed(cf, 'CfTerm')!, text);
    const level = textOf(childNamed(cf, 'Level')!, text);
    return `${term} = ${level}`;
  }
  const obs = childNamed(node, 'ObsEvent');
  if (obs) {
    const name = textOf(childNamed(obs, 'Identifier')!, text);
    const level = textOf(childNamed(obs, 'Level')!, text);
    return `${name} = ${level}`;
  }
  return '?';
}

function shorthandParts(
  node: SyntaxNode,
  text: string,
): { name: string; spec: string; extra: string; options: string } {
  const name = node.name; // Ate | Cde | Nde | Nie | Pns
  const specNode = childNamed(node, 'EffectSpec');
  const spec = specNode
    ? `${textOf(childNamed(specNode, 'Identifier')!, text)} \\to ${textOf(childrenNamed(specNode, 'Identifier')[1]!, text)}`
    : '';
  const extra: string[] = [];
  for (const arg of childrenNamed(node, 'SetArg')) {
    extra.push(
      `${textOf(childNamed(arg, 'Identifier')!, text)} = ${textOf(childNamed(arg, 'Level')!, text)}`,
    );
  }
  const viaIdentifiers = childrenNamed(node, 'Identifier');
  if (viaIdentifiers.length > 0)
    extra.push(`via ${viaIdentifiers.map((i) => textOf(i, text)).join(', ')}`);
  // Shorthand options (`; treat = 1, control = 0`) change the estimand
  // (spec/query-language.md §4.3), so they must appear in both readings.
  const options: string[] = [];
  const shOptions = childNamed(node, 'ShOptions');
  if (shOptions) {
    for (const opt of childrenNamed(shOptions, 'ShOption')) {
      const optName = childNamed(opt, 'OptionName');
      const optLevel = childNamed(opt, 'Level');
      if (optName && optLevel) options.push(`${textOf(optName, text)} = ${textOf(optLevel, text)}`);
    }
  }
  return { name, spec, extra: extra.join(', '), options: options.join(', ') };
}

function factorTex(node: SyntaxNode, text: string): string {
  const prob = childNamed(node, 'Prob');
  if (prob) {
    const events = childrenNamed(prob, 'Event').map((e) => eventTex(e, text));
    return `\\Pr\\{ ${events.join('; ')} \\}`;
  }
  const shorthand = childNamed(node, 'Shorthand');
  if (shorthand) {
    const kind = shorthand.firstChild;
    if (kind) {
      const { name, spec, extra, options } = shorthandParts(kind, text);
      const label =
        name === 'Ate'
          ? 'ATE'
          : name === 'Cde'
            ? 'CDE'
            : name === 'Nde'
              ? 'NDE'
              : name === 'Nie'
                ? 'NIE'
                : 'PNS';
      const tail = extra ? (name === 'Cde' ? ` \\mid ${extra}` : `, ${extra}`) : '';
      const optTail = options ? `; ${options}` : '';
      return `\\mathrm{${label}}(${spec}${tail}${optTail})`;
    }
  }
  const group = childNamed(node, 'Group');
  if (group) {
    const inner = childNamed(group, 'LinExpr');
    return `(${inner ? linExprTex(inner, text) : '?'})`;
  }
  const parameter = childNamed(node, 'Parameter');
  if (parameter) return textOf(childNamed(parameter, 'Identifier')!, text);
  return '?';
}

function linExprTex(node: SyntaxNode, text: string): string {
  const parts: string[] = [];
  for (const { sign, term } of signedTerms(node, text)) {
    const coefficient = childNamed(term, 'Coefficient');
    const factor = childNamed(term, 'Factor');
    const constant = childNamed(term, 'Constant');
    let body: string;
    if (factor) {
      body = factorTex(factor, text);
      if (coefficient) body = `${textOf(childNamed(coefficient, 'Number')!, text)} \\cdot ${body}`;
    } else if (constant) {
      body = textOf(childNamed(constant, 'Number')!, text);
    } else {
      body = '?';
    }
    if (parts.length === 0) parts.push(sign === '-' ? `-${body}` : body);
    else parts.push(`${sign} ${body}`);
  }
  return parts.join(' ');
}

/** KaTeX source for the query, or null when it does not parse. */
export function queryToTex(text: string): string | null {
  const root = linExprRoot(text);
  return root ? linExprTex(root, text) : null;
}

function cfTermEnglish(node: SyntaxNode, text: string): string {
  const name = textOf(childNamed(node, 'Identifier')!, text);
  const args = childrenNamed(node, 'CfArg');
  if (args.length === 0) return name;
  const rendered = args.map((arg) => {
    const set = childNamed(arg, 'SetArg');
    if (set) {
      const varName = textOf(childNamed(set, 'Identifier')!, text);
      const level = textOf(childNamed(set, 'Level')!, text);
      return `${varName} is set to ${level}`;
    }
    const nested = childNamed(arg, 'NestedArg');
    return nested ? cfTermEnglish(childNamed(nested, 'CfTerm')!, text) : '?';
  });
  return `${name} when ${rendered.join(' and ')}`;
}

function eventEnglish(node: SyntaxNode, text: string): string {
  const cf = childNamed(node, 'CfEvent');
  if (cf) {
    const term = cfTermEnglish(childNamed(cf, 'CfTerm')!, text);
    const level = textOf(childNamed(cf, 'Level')!, text);
    return `${term} equals ${level}`;
  }
  const obs = childNamed(node, 'ObsEvent');
  if (obs) {
    const name = textOf(childNamed(obs, 'Identifier')!, text);
    const level = textOf(childNamed(obs, 'Level')!, text);
    return `${name} equals ${level}`;
  }
  return '?';
}

function factorEnglish(node: SyntaxNode, text: string): string {
  const prob = childNamed(node, 'Prob');
  if (prob) {
    const events = childrenNamed(prob, 'Event').map((e) => eventEnglish(e, text));
    return `the probability that ${events.join(' and ')}`;
  }
  const shorthand = childNamed(node, 'Shorthand');
  if (shorthand) {
    const kind = shorthand.firstChild;
    if (kind) {
      const specNode = childNamed(kind, 'EffectSpec');
      const ids = specNode ? childrenNamed(specNode, 'Identifier').map((i) => textOf(i, text)) : [];
      const label = SHORTHAND_ENGLISH[kind.name] ?? kind.name;
      let out = `the ${label} of ${ids[0] ?? '?'} on ${ids[1] ?? '?'}`;
      const via = childrenNamed(kind, 'Identifier').map((i) => textOf(i, text));
      if (via.length > 0) out += ` through ${via.join(', ')}`;
      const sets = childrenNamed(kind, 'SetArg').map(
        (a) =>
          `${textOf(childNamed(a, 'Identifier')!, text)} set to ${textOf(childNamed(a, 'Level')!, text)}`,
      );
      if (sets.length > 0) out += ` with ${sets.join(' and ')}`;
      const shOptions = childNamed(kind, 'ShOptions');
      if (shOptions) {
        const opts = childrenNamed(shOptions, 'ShOption').map((opt) => {
          const optName = childNamed(opt, 'OptionName');
          const optLevel = childNamed(opt, 'Level');
          return optName && optLevel
            ? `${textOf(optName, text)} set to ${textOf(optLevel, text)}`
            : '?';
        });
        if (opts.length > 0) out += ` with ${opts.join(' and ')}`;
      }
      return out;
    }
  }
  const group = childNamed(node, 'Group');
  if (group) {
    const inner = childNamed(group, 'LinExpr');
    return `(${inner ? linExprEnglish(inner, text) : '?'})`;
  }
  const parameter = childNamed(node, 'Parameter');
  if (parameter) return textOf(childNamed(parameter, 'Identifier')!, text);
  return '?';
}

function linExprEnglish(node: SyntaxNode, text: string): string {
  const parts: string[] = [];
  for (const { sign, term } of signedTerms(node, text)) {
    const coefficient = childNamed(term, 'Coefficient');
    const factor = childNamed(term, 'Factor');
    const constant = childNamed(term, 'Constant');
    let body: string;
    if (factor) {
      body = factorEnglish(factor, text);
      if (coefficient) body = `${textOf(childNamed(coefficient, 'Number')!, text)} times ${body}`;
    } else if (constant) {
      body = textOf(childNamed(constant, 'Number')!, text);
    } else {
      body = '?';
    }
    if (parts.length === 0) parts.push(sign === '-' ? `minus ${body}` : body);
    else parts.push(`${sign === '+' ? 'plus' : 'minus'} ${body}`);
  }
  return parts.join(' ');
}

/** A plain-English reading of the query, or null when it does not parse. */
export function queryToEnglish(text: string): string | null {
  const root = linExprRoot(text);
  return root ? linExprEnglish(root, text) : null;
}
