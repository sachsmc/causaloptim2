import { useEffect } from 'react';
import { useExplain } from '../explain/store';
import { useProject } from '../project/store';

const AREAS = ['graph', 'query', 'constraints', 'results', 'explain'] as const;

export function focusPane(area: (typeof AREAS)[number]): void {
  if (area === 'explain') useExplain.getState().setOpen(true);
  // The drawer mounts on the next render.
  requestAnimationFrame(() => document.getElementById(`pane-${area}`)?.focus());
}

/**
 * Global keyboard shortcuts: Ctrl/Cmd+O open, Ctrl/Cmd+S save, Ctrl/Cmd+Shift+S save as,
 * Alt+1..5 focus the five panes (opening the explain drawer for Alt+5), Escape closes the
 * explain drawer. Listed in the Help text of the toolbar.
 */
export function useShortcuts(): void {
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      const mod = e.ctrlKey || e.metaKey;
      const project = useProject.getState();
      if (mod && e.key.toLowerCase() === 'o') {
        e.preventDefault();
        void project.openFromDialog();
      } else if (mod && e.key.toLowerCase() === 's') {
        e.preventDefault();
        void (e.shiftKey ? project.saveAs() : project.save());
      } else if (e.altKey && !mod && /^[1-5]$/.test(e.key)) {
        e.preventDefault();
        focusPane(AREAS[Number(e.key) - 1] as (typeof AREAS)[number]);
      } else if (e.key === 'Escape') {
        const explain = useExplain.getState();
        if (explain.open && !document.querySelector('details[open]')) explain.setOpen(false);
      }
    }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);
}
