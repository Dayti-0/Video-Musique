import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  createAudioTrack,
  createVideoClip,
  DEFAULT_SETTINGS,
  formatDuration,
  getActiveTracks,
  getExportDuration,
  getFileName,
  getMusicDuration,
  getVideoCrossfade,
  getVideoDuration,
  hasExtension,
  SUPPORTED_VIDEO_EXTENSIONS,
} from './index';

const clips = (...durations: number[]) => durations.map((d) => createVideoClip('/v.mp4', d));
const tracks = (...durations: number[]) => durations.map((d) => createAudioTrack('/m.mp3', d));

test('le nom du fichier est trouvé sur tous les systèmes', () => {
  assert.equal(getFileName('/home/moi/film.mp4'), 'film.mp4');
  assert.equal(getFileName('C:\\Vidéos\\film.mp4'), 'film.mp4');
  assert.equal(getFileName('film.mp4'), 'film.mp4');
});

test("l'extension est reconnue en majuscules", () => {
  assert.equal(hasExtension('/v/CLIP.MP4', SUPPORTED_VIDEO_EXTENSIONS), true);
  assert.equal(hasExtension('/v/mp4', SUPPORTED_VIDEO_EXTENSIONS), false);
});

// Mêmes valeurs que les essais de src-tauri/src/command.rs
test('le fondu ne dépasse pas un clip court', () => {
  assert.equal(getVideoCrossfade(clips(10, 10), 1), 1);
  assert.equal(getVideoCrossfade(clips(10, 2, 10), 5), 1);
  assert.equal(getVideoCrossfade(clips(3, 10), 5), 3);
  assert.equal(getVideoCrossfade(clips(10), 5), 0);
  assert.equal(getMusicDuration(tracks(30, 4, 60), 10), 80);
});

test('les durées tiennent compte des fondus', () => {
  assert.equal(getVideoDuration([], 1), 0);
  assert.equal(getVideoDuration(clips(30, 30), 1), 59);
  assert.equal(getMusicDuration(tracks(30, 30), 10), 50);
});

test("la durée de l'export suit la musique si elle n'est pas coupée", () => {
  const settings = { ...DEFAULT_SETTINGS, video_crossfade: 0 };
  assert.equal(getExportDuration(clips(10), tracks(30), settings), 30);
  assert.equal(getExportDuration(clips(10), tracks(30), { ...settings, cut_music_at_end: true }), 10);
  assert.equal(getExportDuration(clips(10), tracks(30), { ...settings, loop_music: true }), 10);
  assert.equal(getExportDuration(clips(10), tracks(30), { ...settings, include_music: false }), 10);
});

test('solo passe avant les autres pistes, muet avant solo', () => {
  const [a, b, c] = tracks(1, 2, 3);
  assert.deepEqual(getActiveTracks([a, { ...b, mute: true }, c]), [a, c]);
  assert.deepEqual(getActiveTracks([a, { ...b, solo: true }, c]), [{ ...b, solo: true }]);
  assert.deepEqual(getActiveTracks([a, { ...b, solo: true, mute: true }]), []);
});

test('les durées sont lisibles', () => {
  assert.equal(formatDuration(65.9), '1:05');
  assert.equal(formatDuration(3725), '1:02:05');
});
