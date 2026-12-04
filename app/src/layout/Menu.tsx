import { createContext, useContext, useRef, type ReactNode } from 'react';

const CloseContext = createContext<() => void>(() => undefined);

/**
 * A disclosure menu built on <details>: keyboard accessible by default (Enter/Space on the
 * summary), closes on Escape and after an item is chosen (see `MenuItem`).
 */
export function Menu({
  label,
  testId,
  children,
}: {
  label: string;
  testId?: string;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDetailsElement>(null);
  const close = () => ref.current?.removeAttribute('open');
  return (
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Escape closes the disclosure
    <details
      className="menu"
      ref={ref}
      data-testid={testId}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.stopPropagation();
          close();
          ref.current?.querySelector('summary')?.focus();
        }
      }}
    >
      <summary className="btn">{label}</summary>
      <CloseContext.Provider value={close}>
        <ul className="menu-list">{children}</ul>
      </CloseContext.Provider>
    </details>
  );
}

export function MenuItem({
  onSelect,
  testId,
  children,
}: {
  onSelect: () => void;
  testId?: string;
  children: ReactNode;
}) {
  const close = useContext(CloseContext);
  return (
    <li>
      <button
        type="button"
        data-testid={testId}
        onClick={() => {
          close();
          onSelect();
        }}
      >
        {children}
      </button>
    </li>
  );
}

export function MenuNote({ children }: { children: ReactNode }) {
  return (
    <li>
      <span className="placeholder" style={{ padding: '5px 8px', display: 'block' }}>
        {children}
      </span>
    </li>
  );
}
