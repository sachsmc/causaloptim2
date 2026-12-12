import { useEffect } from 'react';
import { useAnalysis } from './analysis/store';
import { useShortcuts } from './a11y/shortcuts';
import { getEngine } from './engine';
import { ConstraintsPane } from './constraints/ConstraintsPane';
import { ExplainDrawer } from './explain/ExplainDrawer';
import { useExplain } from './explain/store';
import { GalleryPanel } from './gallery/GalleryPanel';
import { openSharedProject } from './gallery/share';
import { useGallery } from './gallery/store';
import { GraphPane } from './graph/GraphPane';
import { OpenErrorDialog } from './layout/OpenErrorDialog';
import { Toolbar } from './layout/Toolbar';
import { useProject } from './project/store';
import { QueryPane } from './query/QueryPane';
import { ResultsPane } from './results/ResultsPane';

export function App() {
  useShortcuts();
  const doc = useProject((s) => s.doc);
  const target = useProject((s) => s.target);
  const dirty = useProject((s) => s.dirty);
  const notice = useProject((s) => s.notice);
  const revision = useProject((s) => s.revision);
  const explainOpen = useExplain((s) => s.open);
  const galleryOpen = useGallery((s) => s.open);
  const refreshCompile = useAnalysis((s) => s.refreshCompile);
  const resetSolve = useAnalysis((s) => s.resetSolve);
  const engineKind = getEngine().kind;

  // A share link (`#/p/…`, see gallery/share.ts) opens its project on load.
  // Damaged or unsupported links surface as a status-bar notice.
  useEffect(() => {
    const { openText, setNotice } = useProject.getState();
    openSharedProject(
      (name, text) => openText(name, text),
      window.location.hash,
      (message) => setNotice(message),
    );
  }, []);

  // Live `compile` on every edit (cheap by contract, spec/api.md §12). Edits invalidate the
  // previous solve result.
  useEffect(() => {
    resetSolve();
    const t = setTimeout(() => void refreshCompile(), 150);
    return () => clearTimeout(t);
  }, [revision, refreshCompile, resetSolve]);

  return (
    <div className="app">
      <a
        className="skip-link"
        href="#pane-graph"
        onClick={(e) => {
          e.preventDefault();
          document.getElementById('pane-graph')?.focus();
        }}
      >
        Skip to the workspace
      </a>
      <header>
        <Toolbar />
      </header>
      <main
        id="workspace"
        className={`workspace ${explainOpen ? 'with-drawer' : ''}`}
        aria-label="Workspace"
      >
        <GraphPane />
        <QueryPane />
        <ConstraintsPane />
        <ResultsPane />
        {explainOpen && <ExplainDrawer />}
      </main>
      {galleryOpen && <GalleryPanel />}
      <footer className="statusbar" aria-label="Status">
        <span data-testid="status-file">
          {doc
            ? `${target?.name ?? 'Untitled'}${dirty ? ' (unsaved changes)' : ''}`
            : 'No project open'}
        </span>
        <span data-testid="status-engine">Engine: {engineKind}</span>
        <span role="status" aria-live="polite" data-testid="status-notice">
          {notice}
        </span>
      </footer>
      <OpenErrorDialog />
    </div>
  );
}
