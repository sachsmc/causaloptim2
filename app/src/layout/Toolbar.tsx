import { EXAMPLES } from '../engine/mock';
import { useGallery } from '../gallery/store';
import { appBase, shareHash } from '../gallery/share';
import { useExplain } from '../explain/store';
import { useProject } from '../project/store';
import { serializeCobound } from '../project/validate';
import { ThemeToggle } from '../theme/ThemeToggle';
import { Menu, MenuItem, MenuNote } from './Menu';

export function Toolbar() {
  const doc = useProject((s) => s.doc);
  const recent = useProject((s) => s.recent);
  const dirty = useProject((s) => s.dirty);
  const { newProject, openFromDialog, openExample, openRecent, save, saveAs, clearRecent } =
    useProject.getState();
  const explainOpen = useExplain((s) => s.open);
  const toggleExplain = useExplain((s) => s.toggle);
  const toggleGallery = useGallery((s) => s.toggle);

  /** Copy a share link for the open project: the compressed `.cobound` in the
   * URL hash (see gallery/share.ts). Works under any sub-path. */
  const share = () => {
    const current = useProject.getState().doc;
    if (!current) return;
    const hash = shareHash(serializeCobound(current));
    window.location.hash = hash;
    navigator.clipboard
      ?.writeText(`${window.location.origin}${appBase()}${window.location.search}${hash}`)
      .catch(() => undefined);
  };

  return (
    <div className="toolbar" role="toolbar" aria-label="Project">
      <h1>causaloptim2</h1>
      <button type="button" className="btn" onClick={newProject} data-testid="new-project">
        New
      </button>
      <button
        type="button"
        className="btn"
        onClick={() => void openFromDialog()}
        aria-keyshortcuts="Control+O"
        data-testid="open-project"
      >
        Open…
      </button>
      <Menu label="Examples" testId="examples-menu">
        {EXAMPLES.map((ex) => (
          <MenuItem key={ex.id} onSelect={() => openExample(ex.id)} testId={`example-${ex.id}`}>
            {ex.title}
          </MenuItem>
        ))}
      </Menu>
      <Menu label="Recent" testId="recent-menu">
        {recent.length === 0 && <MenuNote>No recent projects</MenuNote>}
        {recent.map((r) => (
          <MenuItem key={r.id} onSelect={() => void openRecent(r)} testId="recent-item">
            {r.title ?? r.name}
            <span className="placeholder"> {r.path ?? r.name}</span>
          </MenuItem>
        ))}
        {recent.length > 0 && (
          <MenuItem onSelect={clearRecent} testId="clear-recent">
            Clear recent projects
          </MenuItem>
        )}
      </Menu>
      <button
        type="button"
        className="btn"
        disabled={!doc}
        onClick={() => void save()}
        aria-keyshortcuts="Control+S"
        data-testid="save-project"
      >
        Save{dirty ? ' *' : ''}
      </button>
      <button
        type="button"
        className="btn"
        disabled={!doc}
        onClick={() => void saveAs()}
        aria-keyshortcuts="Control+Shift+S"
        data-testid="save-project-as"
      >
        Save as…
      </button>
      <span className="spacer" />
      <button type="button" className="btn" onClick={toggleGallery} data-testid="open-gallery">
        Gallery
      </button>
      <button
        type="button"
        className="btn"
        disabled={!doc}
        onClick={() => share()}
        data-testid="share-link"
      >
        Share link
      </button>
      <button
        type="button"
        className="btn"
        aria-pressed={explainOpen}
        aria-keyshortcuts="Alt+5"
        onClick={toggleExplain}
        data-testid="toggle-explain"
      >
        Explain
      </button>
      <ThemeToggle />
    </div>
  );
}
