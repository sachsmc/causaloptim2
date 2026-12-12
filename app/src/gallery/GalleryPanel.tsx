import { useProject } from '../project/store';
import { GALLERY, galleryFileName, type GalleryEntry } from './gallery';
import { useGallery } from './store';

/** The example gallery: about a dozen published corpus examples, each loadable
 *  in one click. Loading copies the example, so Save asks for a location. */
export function GalleryPanel() {
  const setOpen = useGallery((s) => s.setOpen);
  const openText = useProject((s) => s.openText);
  const notice = useProject((s) => s.notice);

  const load = (entry: GalleryEntry) => {
    if (openText(galleryFileName(entry), entry.text)) setOpen(false);
  };

  return (
    <div
      className="gallery-backdrop"
      data-testid="gallery-panel"
      role="dialog"
      aria-modal="true"
      aria-label="Example gallery"
    >
      <section className="gallery" aria-label="Example gallery">
        <div className="pane-head">
          <h2>Example gallery</h2>
          <span style={{ flex: 1 }} />
          <button
            type="button"
            className="btn"
            onClick={() => setOpen(false)}
            data-testid="close-gallery"
          >
            Close
          </button>
        </div>
        <p className="placeholder">
          Published examples from the causaloptim 1.1.0 corpus. Loading an entry opens it as a copy;
          press Solve to compute its bounds.
        </p>
        <ul className="gallery-list">
          {GALLERY.map((entry) => (
            <li key={entry.id} className="gallery-item">
              <div>
                <strong>{entry.title}</strong>
                <span className="gallery-reference"> — {entry.reference}</span>
                <p>{entry.blurb}</p>
                <p>
                  <code>{entry.query}</code>
                </p>
              </div>
              <button
                type="button"
                className="btn"
                onClick={() => load(entry)}
                data-testid={`gallery-load-${entry.id}`}
              >
                Open
              </button>
            </li>
          ))}
        </ul>
        {notice && <p role="status">{notice}</p>}
      </section>
    </div>
  );
}
