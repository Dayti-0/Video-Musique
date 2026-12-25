import { open } from '@tauri-apps/plugin-dialog';
import { useShallow } from 'zustand/react/shallow';
import { useStore } from '../store/useStore';
import { getFileName } from '../types';
import { chooseSavePath, confirmLoss } from '../utils/dialogs';

const PROJECT_FILES = 'Projets Video-Musique';

function Header() {
  const { newProject, saveProject, loadProject, currentProjectPath, hasUnsavedChanges, showError } =
    useStore(
      useShallow((state) => ({
        newProject: state.newProject,
        saveProject: state.saveProject,
        loadProject: state.loadProject,
        currentProjectPath: state.currentProjectPath,
        hasUnsavedChanges: state.hasUnsavedChanges,
        showError: state.showError,
      }))
    );

  /** Lance une action et montre son erreur dans la barre du bas. */
  const run = (action: () => Promise<void>) => () => action().catch(showError);

  const canDiscard = async () =>
    !hasUnsavedChanges ||
    confirmLoss(
      'Le projet a des modifications non sauvegardées. Continuer sans les garder ?',
      'Continuer'
    );

  const handleNew = run(async () => {
    if (await canDiscard()) newProject();
  });

  const handleOpen = run(async () => {
    if (!(await canDiscard())) return;
    const path = await open({ filters: [{ name: PROJECT_FILES, extensions: ['mixproj'] }] });
    if (path) await loadProject(path);
  });

  const saveAs = async () => {
    const path = await chooseSavePath(
      PROJECT_FILES,
      'mixproj',
      currentProjectPath ?? 'projet.mixproj'
    );
    if (path) await saveProject(path);
  };

  const handleSave = run(() => (currentProjectPath ? saveProject(currentProjectPath) : saveAs()));
  const handleSaveAs = run(saveAs);

  return (
    <header className="bg-dark-500 border-b border-dark-200 px-4 py-3">
      <div className="flex items-center justify-between gap-4">
        <div className="flex items-center gap-4 min-w-0">
          <h1 className="text-xl font-bold text-primary-500">Video-Musique</h1>
          <span className="text-gray-400 text-sm truncate" title={currentProjectPath ?? undefined}>
            {currentProjectPath ? getFileName(currentProjectPath) : 'Nouveau projet'}
            {hasUnsavedChanges && ' *'}
          </span>
        </div>

        <nav className="flex items-center gap-2 shrink-0">
          <button onClick={handleNew} className="btn btn-secondary text-sm">
            Nouveau
          </button>
          <button onClick={handleOpen} className="btn btn-secondary text-sm">
            Ouvrir
          </button>
          <button onClick={handleSave} className="btn btn-secondary text-sm">
            Sauvegarder
          </button>
          <button onClick={handleSaveAs} className="btn btn-secondary text-sm">
            Sauvegarder sous...
          </button>
        </nav>
      </div>
    </header>
  );
}

export default Header;
