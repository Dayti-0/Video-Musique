import type { ReactNode } from 'react';
import { useStore } from '../store/useStore';
import { chooseFiles } from '../utils/dialogs';
import { formatDuration } from '../types';

interface MediaPanelProps {
  title: string;
  count: number;
  duration: number;
  icon: string;
  emptyText: string;
  fileKind: string;
  extensions: string[];
  onAdd: (paths: string[]) => Promise<void>;
  onClear: () => void;
  children: ReactNode;
}

/** Cadre commun aux listes de vidéos et de musiques. */
function MediaPanel(props: MediaPanelProps) {
  const { title, count, duration, icon, emptyText, fileKind, extensions, onAdd, onClear } = props;
  const isDraggingFiles = useStore((state) => state.isDraggingFiles);
  const showError = useStore((state) => state.showError);

  const handleAdd = async () => {
    try {
      await onAdd(await chooseFiles(fileKind, extensions));
    } catch (error) {
      showError(error);
    }
  };

  return (
    <section className="card flex-1 flex flex-col min-h-0" aria-label={title}>
      <div className="flex items-center justify-between mb-3">
        <h2 className="text-lg font-semibold">
          {title} ({count})
        </h2>
        <div className="flex items-center gap-2">
          <span className="text-sm text-gray-400">Durée : {formatDuration(duration)}</span>
          <button onClick={handleAdd} className="btn btn-primary text-sm">
            + Ajouter
          </button>
          {count > 0 && (
            <button onClick={onClear} className="btn btn-danger text-sm">
              Vider
            </button>
          )}
        </div>
      </div>

      {count === 0 ? (
        <div
          className={`drop-zone flex-1 flex items-center justify-center ${
            isDraggingFiles ? 'active' : ''
          }`}
        >
          <div className="text-center">
            <div className="text-4xl mb-2 opacity-50">{icon}</div>
            <p className="text-gray-400">{emptyText}</p>
            <p className="text-sm text-gray-500 mt-1">Formats : {extensions.join(', ')}</p>
          </div>
        </div>
      ) : (
        <ul className={`media-list flex-1 ${isDraggingFiles ? 'active' : ''}`}>
          {props.children}
        </ul>
      )}
    </section>
  );
}

export default MediaPanel;
