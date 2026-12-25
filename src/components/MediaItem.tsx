import type { ReactNode } from 'react';
import { formatDuration } from '../types';

interface MediaItemProps {
  name: string;
  path: string;
  duration: number;
  index: number;
  count: number;
  badge: ReactNode;
  dimmed?: boolean;
  onMove: (fromIndex: number, toIndex: number) => void;
  onRemove: (index: number) => void;
  children?: ReactNode;
}

/** Une ligne de liste : ordre, nom, durée, réglages éventuels et retrait. */
function MediaItem(props: MediaItemProps) {
  const { name, path, duration, index, count, badge, dimmed, onMove, onRemove, children } = props;

  return (
    <li className={`media-item ${dimmed ? 'opacity-50' : ''}`}>
      <div className="flex flex-col">
        <button
          onClick={() => onMove(index, index - 1)}
          disabled={index === 0}
          className="move-btn"
          title="Monter"
          aria-label={`Monter ${name}`}
        >
          &#9650;
        </button>
        <button
          onClick={() => onMove(index, index + 1)}
          disabled={index === count - 1}
          className="move-btn"
          title="Descendre"
          aria-label={`Descendre ${name}`}
        >
          &#9660;
        </button>
      </div>

      {badge}

      <div className="flex-1 min-w-0">
        <p className="text-sm font-medium truncate" title={path}>
          {name}
        </p>
        {duration > 0 ? (
          <p className="text-xs text-gray-400">{formatDuration(duration)}</p>
        ) : (
          <p className="text-xs text-accent-error">Fichier introuvable</p>
        )}
      </div>

      {children}

      <button
        onClick={() => onRemove(index)}
        className="px-1 text-gray-400 hover:text-accent-error transition-colors"
        title="Retirer"
        aria-label={`Retirer ${name}`}
      >
        &#10005;
      </button>
    </li>
  );
}

export default MediaItem;
