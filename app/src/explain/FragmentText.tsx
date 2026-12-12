import type { ReactNode } from 'react';

/**
 * Minimal renderer for the plain-Markdown doc fragments (docs/fragments/):
 * paragraphs, `* ` bullet lists, and inline `**bold**`, `*italic*` and
 * `` `code` ``. The fragments are constrained to exactly this subset by
 * docs/fragments/README.md, so no general Markdown parser is needed.
 */
function inline(text: string): ReactNode[] {
  const out: ReactNode[] = [];
  let rest = text;
  let key = 0;
  while (rest) {
    const m = rest.match(/(\*\*[^*]+\*\*|\*[^*]+\*|`[^`]+`)/);
    if (!m || m.index === undefined) {
      out.push(rest);
      break;
    }
    if (m.index > 0) out.push(rest.slice(0, m.index));
    const token = m[0];
    if (token.startsWith('**')) out.push(<strong key={key++}>{token.slice(2, -2)}</strong>);
    else if (token.startsWith('`')) out.push(<code key={key++}>{token.slice(1, -1)}</code>);
    else out.push(<em key={key++}>{token.slice(1, -1)}</em>);
    rest = rest.slice(m.index + token.length);
  }
  return out;
}

export function FragmentText({ text }: { text: string }) {
  const blocks: ReactNode[] = [];
  let list: string[] = [];
  const flush = (k: number) => {
    if (list.length) {
      blocks.push(
        <ul key={`ul-${k}`}>
          {list.map((item, i) => (
            <li key={i}>{inline(item)}</li>
          ))}
        </ul>,
      );
      list = [];
    }
  };
  text
    .trim()
    .split(/\n\s*\n/)
    .forEach((para, pi) => {
      const lines = para
        .split('\n')
        .map((l) => l.trim())
        .filter(Boolean);
      if (lines.every((l) => l.startsWith('* '))) {
        list.push(...lines.map((l) => l.slice(2)));
        flush(pi + 0.5);
      } else {
        flush(pi);
        blocks.push(<p key={pi}>{inline(lines.join(' '))}</p>);
      }
    });
  flush(999);
  return <div className="fragment">{blocks}</div>;
}
