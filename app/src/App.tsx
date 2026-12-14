import { useEffect, type CSSProperties } from 'react';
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
import { Splitter } from './layout/Splitter';
import { useLayout, type PaneArea } from './layout/store';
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
  const sizes = useLayout((s) => s.sizes);
  const maximized = useLayout((s) => s.maximized);
  const setSize = useLayout((s) => s.setSize);
  const resetSize = useLayout((s) => s.resetSize);

  // Closing the explain drawer while it is maximized restores the normal layout.
  useEffect(() => {
    if (!explainOpen && useLayout.getState().maximized === 'explain') {
      useLayout.getState().setMaximized(null);
    }
  }, [explainOpen]);

  /** Workspace column classes: a column with no visible pane hides while one is maximized. */
  const colClass = (name: string, areas: PaneArea[]) => {
    const has = maximized !== null && areas.includes(maximized);
    const hidden = maximized !== null && !has;
    return `ws-col ws-col-${name}${has ? ' ws-col-max' : ''}${hidden ? ' ws-col-hidden' : ''}`;
  };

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
        data-maximized={maximized ?? undefined}
        style={
          {
            '--ws-left': sizes.left,
            '--ws-left-top': sizes.leftTop,
            '--ws-right-top': sizes.rightTop,
            '--ws-explain-w': `${sizes.explainWidth}px`,
          } as CSSProperties
        }
      >
        <div className={colClass('left', ['graph', 'constraints'])}>
          <GraphPane />
          <Splitter
            orientation="horizontal"
            label="Resize the graph and constraints panes"
            value={sizes.leftTop}
            onResize={(a, b) => setSize('leftTop', a / (a + b))}
            onReset={() => resetSize('leftTop')}
            testId="split-left"
          />
          <ConstraintsPane />
        </div>
        <Splitter
          orientation="vertical"
          label="Resize the left and right columns"
          value={sizes.left}
          minPrev={240}
          minNext={240}
          onResize={(a, b) => setSize('left', a / (a + b))}
          onReset={() => resetSize('left')}
          testId="split-columns"
        />
        <div className={colClass('right', ['query', 'results'])}>
          <QueryPane />
          <Splitter
            orientation="horizontal"
            label="Resize the query and results panes"
            value={sizes.rightTop}
            onResize={(a, b) => setSize('rightTop', a / (a + b))}
            onReset={() => resetSize('rightTop')}
            testId="split-right"
          />
          <ResultsPane />
        </div>
        {explainOpen && (
          <>
            <Splitter
              orientation="vertical"
              label="Resize the explain drawer"
              value={1 - sizes.explainWidth / Math.max(window.innerWidth, 1)}
              minPrev={240}
              minNext={260}
              onResize={(_a, b) => setSize('explainWidth', b)}
              onReset={() => resetSize('explainWidth')}
              testId="split-explain"
            />
            <div className={colClass('explain', ['explain'])}>
              <ExplainDrawer />
            </div>
          </>
        )}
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
