import { create } from 'zustand';
import { invoke } from '@tauri-apps/api/core';
import {
  AudioTrack,
  VideoClip,
  ProjectSettings,
  Project,
  GpuInfo,
  Dependencies,
  ExportResult,
  DEFAULT_SETTINGS,
  SUPPORTED_AUDIO_EXTENSIONS,
  SUPPORTED_VIDEO_EXTENSIONS,
  createAudioTrack,
  createVideoClip,
  getFileName,
  hasExtension,
} from '../types';

interface AppState {
  // Media
  videos: VideoClip[];
  audioTracks: AudioTrack[];
  settings: ProjectSettings;

  // Status
  isExporting: boolean;
  exportProgress: number;
  isGeneratingPreview: boolean;
  isCancelling: boolean;
  isDraggingFiles: boolean;
  statusMessage: string;
  statusIsError: boolean;

  // GPU Info
  gpuInfo: GpuInfo | null;
  dependencies: Dependencies | null;

  // Project
  currentProjectPath: string | null;
  hasUnsavedChanges: boolean;

  // Actions - Videos
  addVideos: (paths: string[]) => Promise<void>;
  removeVideo: (index: number) => void;
  moveVideo: (fromIndex: number, toIndex: number) => void;
  clearVideos: () => void;

  // Actions - Audio
  addAudioTracks: (paths: string[]) => Promise<void>;
  removeAudioTrack: (index: number) => void;
  updateAudioTrack: (index: number, updates: Partial<AudioTrack>) => void;
  moveAudioTrack: (fromIndex: number, toIndex: number) => void;
  clearAudioTracks: () => void;

  // Actions - Drag and drop
  addDroppedFiles: (paths: string[]) => Promise<void>;
  setDraggingFiles: (isDragging: boolean) => void;

  // Actions - Settings
  updateSettings: (updates: Partial<ProjectSettings>) => void;

  // Actions - Export
  startExport: (outputPath: string) => Promise<void>;
  cancelExport: () => Promise<void>;
  setExportProgress: (progress: number) => void;

  // Actions - Preview
  showPreview: (fullLength: boolean) => Promise<void>;

  // Actions - Project
  newProject: () => void;
  saveProject: (path: string) => Promise<void>;
  loadProject: (path: string) => Promise<void>;

  // Actions - System
  checkDependencies: () => Promise<void>;
  detectGpu: () => Promise<void>;
  setStatusMessage: (message: string) => void;
  showError: (error: unknown) => void;
}

const status = (statusMessage: string) => ({ statusMessage, statusIsError: false });
const failure = (error: unknown) => ({
  statusMessage: error instanceof Error ? error.message : String(error),
  statusIsError: true,
});

const readDurations = (paths: string[]) => invoke<number[]>('get_durations_parallel', { paths });

const unreadableMessage = (paths: string[]) =>
  `Introuvable ou illisible : ${paths.map(getFileName).join(', ')}`;

function moveItem<T>(items: T[], fromIndex: number, toIndex: number): T[] {
  const moved = [...items];
  const [item] = moved.splice(fromIndex, 1);
  moved.splice(toIndex, 0, item);
  return moved;
}

function describeExport(result: ExportResult): string {
  const method = result.encoder === 'copy' ? 'image copiée sans perte' : result.encoder;
  return `Export terminé en ${result.duration_seconds.toFixed(1)} s (${method})`;
}

export const useStore = create<AppState>((set, get) => {
  const getProject = (): Project => {
    const { videos, audioTracks, settings } = get();
    return { videos, audio_tracks: audioTracks, settings };
  };

  /** Lit les durées, puis ajoute les fichiers lisibles et signale les autres. */
  const addFiles = async (
    paths: string[],
    append: (state: AppState, readable: [path: string, duration: number][]) => Partial<AppState>
  ) => {
    if (paths.length === 0) return;
    try {
      const durations = await readDurations(paths);
      const files = paths.map((path, i): [string, number] => [path, durations[i]]);
      const readable = files.filter(([, duration]) => duration > 0);
      const unreadable = files.filter(([, duration]) => duration <= 0).map(([path]) => path);

      if (readable.length > 0) {
        set((state) => ({ ...append(state, readable), hasUnsavedChanges: true, ...status('') }));
      }
      if (unreadable.length > 0) set(failure(unreadableMessage(unreadable)));
    } catch (error) {
      set(failure(error));
    }
  };

  return {
    // Initial state
    videos: [],
    audioTracks: [],
    settings: DEFAULT_SETTINGS,
    isExporting: false,
    exportProgress: 0,
    isGeneratingPreview: false,
    isCancelling: false,
    isDraggingFiles: false,
    statusMessage: '',
    statusIsError: false,
    gpuInfo: null,
    dependencies: null,
    currentProjectPath: null,
    hasUnsavedChanges: false,

    // Videos
    addVideos: (paths) =>
      addFiles(paths, (state, files) => ({
        videos: [...state.videos, ...files.map((file) => createVideoClip(...file))],
      })),

    removeVideo: (index) => {
      set((state) => ({
        videos: state.videos.filter((_, i) => i !== index),
        hasUnsavedChanges: true,
      }));
    },

    moveVideo: (fromIndex, toIndex) => {
      set((state) => ({
        videos: moveItem(state.videos, fromIndex, toIndex),
        hasUnsavedChanges: true,
      }));
    },

    clearVideos: () => set({ videos: [], hasUnsavedChanges: true }),

    // Audio
    addAudioTracks: (paths) =>
      addFiles(paths, (state, files) => ({
        audioTracks: [...state.audioTracks, ...files.map((file) => createAudioTrack(...file))],
      })),

    removeAudioTrack: (index) => {
      set((state) => ({
        audioTracks: state.audioTracks.filter((_, i) => i !== index),
        hasUnsavedChanges: true,
      }));
    },

    updateAudioTrack: (index, updates) => {
      set((state) => ({
        audioTracks: state.audioTracks.map((track, i) =>
          i === index ? { ...track, ...updates } : track
        ),
        hasUnsavedChanges: true,
      }));
    },

    moveAudioTrack: (fromIndex, toIndex) => {
      set((state) => ({
        audioTracks: moveItem(state.audioTracks, fromIndex, toIndex),
        hasUnsavedChanges: true,
      }));
    },

    clearAudioTracks: () => set({ audioTracks: [], hasUnsavedChanges: true }),

    // Drag and drop
    addDroppedFiles: async (paths) => {
      const videos = paths.filter((path) => hasExtension(path, SUPPORTED_VIDEO_EXTENSIONS));
      const tracks = paths.filter((path) => hasExtension(path, SUPPORTED_AUDIO_EXTENSIONS));
      if (videos.length + tracks.length === 0) {
        set(failure('Format non pris en charge'));
        return;
      }
      await get().addVideos(videos);
      await get().addAudioTracks(tracks);
    },

    setDraggingFiles: (isDraggingFiles) => set({ isDraggingFiles }),

    // Settings
    updateSettings: (updates) => {
      set((state) => ({
        settings: { ...state.settings, ...updates },
        hasUnsavedChanges: true,
      }));
    },

    // Export
    startExport: async (outputPath) => {
      const { settings } = get();
      set({ isExporting: true, exportProgress: 0, ...status('Export en cours...') });

      try {
        const result = await invoke<ExportResult>('export_project', {
          project: getProject(),
          outputPath,
          useGpu: settings.use_gpu,
          speedPreset: settings.speed_preset,
        });

        if (result.success) set(status(describeExport(result)));
        else if (result.cancelled) set(status('Export annulé'));
        else set(failure(result.error || "L'export a échoué"));
      } catch (error) {
        set(failure(error));
      } finally {
        set({ isExporting: false, isCancelling: false });
      }
    },

    // Le traitement n'est fini que lorsque ffmpeg s'est arrêté : startExport le dira
    cancelExport: async () => {
      set({ isCancelling: true });
      try {
        await invoke('cancel_export');
      } catch (error) {
        set({ isCancelling: false, ...failure(error) });
      }
    },

    setExportProgress: (progress) => set({ exportProgress: progress }),

    // Preview
    showPreview: async (fullLength) => {
      set({ isGeneratingPreview: true, exportProgress: 0, ...status("Génération de l'aperçu...") });

      try {
        const path = await invoke<string | null>('create_preview', {
          project: getProject(),
          fullLength,
        });
        if (path) {
          await invoke('play_preview', { path });
          set(status('Aperçu prêt'));
        } else {
          set(status('Aperçu annulé'));
        }
      } catch (error) {
        set(failure(error));
      } finally {
        set({ isGeneratingPreview: false, isCancelling: false });
      }
    },

    // Project
    newProject: () => {
      set({
        videos: [],
        audioTracks: [],
        settings: DEFAULT_SETTINGS,
        currentProjectPath: null,
        hasUnsavedChanges: false,
        ...status('Nouveau projet'),
      });
    },

    saveProject: async (path) => {
      await invoke('save_project', { project: getProject(), filePath: path });
      set({ currentProjectPath: path, hasUnsavedChanges: false, ...status('Projet sauvegardé') });
    },

    loadProject: async (path) => {
      const project = await invoke<Project>('load_project', { filePath: path });
      const media = [...project.videos, ...project.audio_tracks];
      const durations = await readDurations(media.map((item) => item.path));
      const refresh = <T extends VideoClip | AudioTrack>(items: T[], firstIndex: number) =>
        items.map((item, i) => ({
          ...item,
          name: item.name || getFileName(item.path),
          duration: durations[firstIndex + i],
        }));

      set({
        videos: refresh(project.videos, 0),
        audioTracks: refresh(project.audio_tracks, project.videos.length),
        settings: project.settings,
        currentProjectPath: path,
        hasUnsavedChanges: false,
        ...status('Projet chargé'),
      });

      const missing = media.filter((_, i) => durations[i] <= 0).map((item) => item.path);
      if (missing.length > 0) set(failure(unreadableMessage(missing)));
    },

    // System
    checkDependencies: async () => {
      try {
        set({ dependencies: await invoke<Dependencies>('check_dependencies') });
      } catch (error) {
        set(failure(error));
      }
    },

    detectGpu: async () => {
      try {
        set({ gpuInfo: await invoke<GpuInfo>('get_gpu_info') });
      } catch (error) {
        set(failure(error));
      }
    },

    setStatusMessage: (message) => set(status(message)),
    showError: (error) => set(failure(error)),
  };
});
