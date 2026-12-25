import { useShallow } from 'zustand/react/shallow';
import { useStore } from '../store/useStore';

const plural = (count: number, word: string) => `${count} ${word}${count > 1 ? 's' : ''}`;

function StatusBar() {
  const { statusMessage, statusIsError, gpuInfo, hasFfmpeg, videoCount, trackCount } = useStore(
    useShallow((state) => ({
      statusMessage: state.statusMessage,
      statusIsError: state.statusIsError,
      gpuInfo: state.gpuInfo,
      hasFfmpeg: state.dependencies?.has_ffmpeg,
      videoCount: state.videos.length,
      trackCount: state.audioTracks.length,
    }))
  );

  return (
    <footer className="bg-dark-500 border-t border-dark-200 px-4 py-2">
      <div className="flex items-center justify-between gap-4 text-sm">
        <span
          role="status"
          title={statusMessage}
          className={`truncate ${statusIsError ? 'text-accent-error' : 'text-gray-400'}`}
        >
          {statusMessage || 'Prêt'}
        </span>

        <div className="flex items-center gap-4 shrink-0">
          <span className="text-gray-500">
            {plural(videoCount, 'vidéo')} | {plural(trackCount, 'musique')}
          </span>

          {gpuInfo && (
            <span
              className={`flex items-center gap-1 ${
                gpuInfo.available ? 'text-accent-success' : 'text-gray-500'
              }`}
            >
              <span className="w-2 h-2 rounded-full bg-current" />
              {gpuInfo.available ? `GPU : ${gpuInfo.gpu_type?.toUpperCase()}` : 'Sans GPU'}
            </span>
          )}

          {hasFfmpeg !== undefined && (
            <span
              className={`flex items-center gap-1 ${
                hasFfmpeg ? 'text-accent-success' : 'text-accent-error'
              }`}
            >
              <span className="w-2 h-2 rounded-full bg-current" />
              FFmpeg {hasFfmpeg ? 'OK' : 'manquant'}
            </span>
          )}
        </div>
      </div>
    </footer>
  );
}

export default StatusBar;
