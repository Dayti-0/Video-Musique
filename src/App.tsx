import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useStore } from './store/useStore';
import { confirmLoss } from './utils/dialogs';
import Header from './components/Header';
import VideoPanel from './components/VideoPanel';
import AudioPanel from './components/AudioPanel';
import SettingsPanel from './components/SettingsPanel';
import ExportPanel from './components/ExportPanel';
import StatusBar from './components/StatusBar';

function App() {
  const dependencies = useStore((state) => state.dependencies);

  useEffect(() => {
    const store = useStore.getState();
    store.checkDependencies();
    store.detectGpu();

    const listeners = [
      listen<number>('export-progress', (event) => store.setExportProgress(event.payload)),

      // Tauri donne les vrais chemins des fichiers déposés, pas la page web
      getCurrentWebview().onDragDropEvent(({ payload }) => {
        if (payload.type === 'over') return;
        store.setDraggingFiles(payload.type === 'enter');
        if (payload.type === 'drop') store.addDroppedFiles(payload.paths);
      }),

      getCurrentWindow().onCloseRequested(async (event) => {
        const { hasUnsavedChanges, isExporting } = useStore.getState();
        if (!hasUnsavedChanges && !isExporting) return;
        const message = isExporting
          ? 'Un export est en cours : il sera interrompu. Fermer quand même ?'
          : 'Le projet a des modifications non sauvegardées. Fermer quand même ?';
        if (!(await confirmLoss(message, 'Fermer'))) event.preventDefault();
      }),
    ];

    return () => {
      listeners.forEach((listener) => listener.then((unlisten) => unlisten()));
    };
  }, []);

  const hasTools = !dependencies || (dependencies.has_ffmpeg && dependencies.has_ffprobe);
  if (!hasTools) {
    return (
      <div className="h-full flex items-center justify-center bg-dark-400">
        <div className="card max-w-md text-center">
          <div className="text-4xl mb-4">!</div>
          <h1 className="text-xl font-bold mb-2">FFmpeg introuvable</h1>
          <p className="text-gray-400 mb-6">
            Video-Musique a besoin de FFmpeg (ffmpeg et ffprobe) pour fonctionner. Installez-le,
            puis redémarrez l'application.
          </p>
          <a
            href="https://ffmpeg.org/download.html"
            target="_blank"
            rel="noopener noreferrer"
            className="btn btn-primary inline-block"
          >
            Télécharger FFmpeg
          </a>
        </div>
      </div>
    );
  }

  return (
    <div className="h-full flex flex-col bg-dark-400">
      <Header />

      <main className="flex-1 overflow-hidden p-4">
        <div className="h-full grid grid-cols-12 gap-4">
          {/* Left column - Media panels */}
          <div className="col-span-7 flex flex-col gap-4 min-h-0">
            <VideoPanel />
            <AudioPanel />
          </div>

          {/* Right column - Settings and Export */}
          <div className="col-span-5 flex flex-col gap-4 min-h-0">
            <SettingsPanel />
            <ExportPanel />
          </div>
        </div>
      </main>

      <StatusBar />
    </div>
  );
}

export default App;
