import { useEffect, useRef } from 'react';
import katex from 'katex';
import 'katex/dist/katex.min.css';

/** Renders TeX with KaTeX; never throws (errors are shown in the output, in red). */
export function Tex({ tex, display = false }: { tex: string; display?: boolean }) {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (ref.current) {
      katex.render(tex, ref.current, {
        displayMode: display,
        throwOnError: false,
        strict: 'ignore',
      });
    }
  }, [tex, display]);
  return <span ref={ref} aria-label={tex} role="math" />;
}
