import { useState } from 'react';
import { useShallow } from 'zustand/react/shallow';
import { useStore } from '../store/useStore';
import { chooseSavePath } from '../utils/dialogs';
import { getExportDuration, formatDuration } from '../types';

type OutputFormat = 'mkv' | 'mp4' | 'webm';

const formatInfo: Record<OutputFormat, { label: string; description: string }> = {
  mkv: { label: 'MKV', description: 'Recommandé' },
  mp4: { label: 'MP4', description: 'Compatible partout' },
  webm: { label: 'WebM', description: 'Pour le web' },
};
const formats = Object.keys(formatInfo) as OutputFormat[];

function ProgressSection() {
  const { isExporting, isCancelling, exportProgress, cancelExport } = useStore(
    useShallow((state) => ({
      isExporting: state.isExporting,
      isCancelling: state.isCancelling,
      exportProgress: state.exportProgress,
      cancelExport: state.cancelExport,
    }))
  );
  const label = isExporting ? 'Export en cours...' : "Génération de l'aperçu...";

  return (
    <div className="space-y-2">
      <div className="flex justify-between text-sm">
        <span>{isCancelling ? 'Annulation...' : label}</span>
        <span>{Math.round(exportProgress)}%</span>
      </div>
      <div
        className="progress-bar"
        role="progressbar"
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(exportProgress)}
      >
        <div className="progress-bar-fill" style={{ width: `${exportProgress}%` }} />
      </div>
      <button onClick={cancelExport} disabled={isCancelling} className="btn btn-danger w-full">
        Annuler
      </button>
    </div>
  );
}

function ExportPanel() {
  const { videos, audioTracks, settings, isBusy, hasPlayer, startExport, showPreview, showError } =
    useStore(
      useShallow((state) => ({
        videos: state.videos,
        audioTracks: state.audioTracks,
        settings: state.settings,
        isBusy: state.isExporting || state.isGeneratingPreview,
        hasPlayer: state.dependencies?.has_ffplay ?? true,
        startExport: state.startExport,
        showPreview: state.showPreview,
        showError: state.showError,
      }))
    );

  const [outputFormat, setOutputFormat] = useState<OutputFormat>('mkv');

  const handleExport = async () => {
    try {
      const { label } = formatInfo[outputFormat];
      const path = await chooseSavePath(label, outputFormat, `export.${outputFormat}`, formats);
      if (path) await startExport(path);
    } catch (error) {
      showError(error);
    }
  };

  return (
    <section className="card flex flex-col shrink-0" aria-label="Export">
      <div className="flex justify-between items-baseline mb-3">
        <h2 className="text-lg font-semibold">Export</h2>
        {videos.length > 0 && (
          <span className="text-sm text-gray-400">
            Durée totale : {formatDuration(getExportDuration(videos, audioTracks, settings))}
          </span>
        )}
      </div>

      {videos.length === 0 ? (
        <p className="text-center text-gray-400 py-4">Ajoutez des vidéos pour exporter</p>
      ) : (
        <div className="space-y-3">
          <div className="grid grid-cols-3 gap-2" role="group" aria-label="Format de sortie">
            {formats.map((format) => (
              <button
                key={format}
                onClick={() => setOutputFormat(format)}
                disabled={isBusy}
                aria-pressed={outputFormat === format}
                className={`p-2 rounded-lg text-center transition-colors disabled:opacity-50 ${
                  outputFormat === format
                    ? 'bg-primary-500 text-white'
                    : 'bg-dark-400 text-gray-300 hover:bg-dark-200'
                }`}
              >
                <div className="font-medium">{formatInfo[format].label}</div>
                <div className="text-xs opacity-75">{formatInfo[format].description}</div>
              </button>
            ))}
          </div>

          {isBusy ? (
            <ProgressSection />
          ) : (
            <>
              <div
                className="grid grid-cols-2 gap-2"
                title={hasPlayer ? undefined : 'ffplay est nécessaire pour voir un aperçu'}
              >
                <button
                  onClick={() => showPreview(false)}
                  disabled={!hasPlayer}
                  className="btn btn-secondary"
                >
                  Aperçu 60 s
                </button>
                <button
                  onClick={() => showPreview(true)}
                  disabled={!hasPlayer}
                  className="btn btn-secondary"
                >
                  Aperçu complet
                </button>
              </div>
              <button onClick={handleExport} className="btn btn-success w-full text-lg py-3">
                Exporter
              </button>
            </>
          )}
        </div>
      )}
    </section>
  );
}

export default ExportPanel;
