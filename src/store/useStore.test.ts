import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';
import { mockIPC } from '@tauri-apps/api/mocks';
import { DEFAULT_SETTINGS, type ExportResult } from '../types';
import { useStore } from './useStore';

type Handlers = Record<string, (args: any) => unknown>;

/** Remplace le programme Rust par les réponses données. */
function backend(handlers: Handlers) {
  mockIPC((command, args) => {
    const handler = handlers[command];
    if (!handler) throw new Error(`Commande inattendue : ${command}`);
    return handler(args);
  });
}

const durationsFrom = (known: Record<string, number>): Handlers => ({
  get_durations_parallel: ({ paths }) => paths.map((path: string) => known[path] ?? 0),
});

const exportResult = (updates: Partial<ExportResult>): ExportResult => ({
  success: false,
  cancelled: false,
  error: null,
  encoder: 'libx264',
  gpu_accelerated: false,
  duration_seconds: 2,
  ...updates,
});

const store = () => useStore.getState();

beforeEach(() => {
  (globalThis as any).window ??= globalThis;
  useStore.setState(useStore.getInitialState(), true);
});

test('un fichier illisible est signalé et les autres sont ajoutés', async () => {
  backend(durationsFrom({ '/a.mp4': 5 }));
  await store().addVideos(['/a.mp4', '/perdu.mp4']);
  assert.deepEqual(store().videos.map((v) => v.name), ['a.mp4']);
  assert.equal(store().statusIsError, true);
  assert.match(store().statusMessage, /perdu\.mp4/);
});

test('les fichiers déposés vont dans la bonne liste', async () => {
  backend(durationsFrom({ '/a.mp4': 5, '/m.MP3': 60 }));
  await store().addDroppedFiles(['/a.mp4', '/m.MP3', '/notes.txt']);
  assert.equal(store().videos.length, 1);
  assert.equal(store().audioTracks.length, 1);

  await store().addDroppedFiles(['/notes.txt']);
  assert.equal(store().statusIsError, true);
});

test('déplacer une vidéo change l’ordre', async () => {
  backend(durationsFrom({ '/a.mp4': 1, '/b.mp4': 1, '/c.mp4': 1 }));
  await store().addVideos(['/a.mp4', '/b.mp4', '/c.mp4']);
  store().moveVideo(2, 0);
  assert.deepEqual(store().videos.map((v) => v.path), ['/c.mp4', '/a.mp4', '/b.mp4']);
});

test("l'annulation attend que l'export soit vraiment arrêté", async () => {
  let finish = (_: ExportResult) => {};
  backend({
    export_project: () => new Promise((resolve) => (finish = resolve)),
    cancel_export: () => null,
  });
  const running = store().startExport('/film.mkv');
  await store().cancelExport();
  assert.equal(store().isExporting, true);
  assert.equal(store().isCancelling, true);

  finish(exportResult({ cancelled: true }));
  await running;
  assert.equal(store().isExporting, false);
  assert.equal(store().isCancelling, false);
  assert.equal(store().statusMessage, 'Export annulé');
});

test("un échec d'export montre la raison", async () => {
  backend({ export_project: () => exportResult({ error: 'Disque plein' }) });
  await store().startExport('/film.mkv');
  assert.equal(store().statusMessage, 'Disque plein');
  assert.equal(store().statusIsError, true);
});

test("l'aperçu n'est lu que s'il a été terminé", async () => {
  const played: string[] = [];
  const play_preview = ({ path }: { path: string }) => void played.push(path);
  backend({ create_preview: () => null, play_preview });
  await store().showPreview(true);
  assert.deepEqual(played, []);

  backend({ create_preview: ({ fullLength }) => (fullLength ? '/complet.mkv' : '/court.mkv'), play_preview });
  await store().showPreview(true);
  await store().showPreview(false);
  assert.deepEqual(played, ['/complet.mkv', '/court.mkv']);
  assert.equal(store().isGeneratingPreview, false);
});

test('ouvrir un projet relit les durées et signale les fichiers perdus', async () => {
  backend({
    ...durationsFrom({ '/a.mp4': 8 }),
    load_project: () => ({
      videos: [{ path: '/a.mp4', name: '', duration: 1 }],
      audio_tracks: [{ path: '/perdu.mp3', name: 'perdu.mp3', duration: 60, volume: 1, mute: false, solo: false }],
      settings: { ...DEFAULT_SETTINGS, video_volume: 40 },
    }),
  });
  await store().loadProject('/p.mixproj');
  assert.deepEqual(store().videos, [{ path: '/a.mp4', name: 'a.mp4', duration: 8 }]);
  assert.equal(store().audioTracks[0].duration, 0);
  assert.equal(store().settings.video_volume, 40);
  assert.equal(store().hasUnsavedChanges, false);
  assert.match(store().statusMessage, /perdu\.mp3/);
});

test('une sauvegarde ratée garde le projet comme non sauvegardé', async () => {
  backend({
    save_project: () => {
      throw new Error('Disque plein');
    },
  });
  store().updateSettings({ video_volume: 50 });
  await assert.rejects(store().saveProject('/p.mixproj'));
  assert.equal(store().hasUnsavedChanges, true);
});
