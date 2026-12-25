export interface AudioTrack {
  path: string;
  volume: number;
  name: string;
  duration: number;
  mute: boolean;
  solo: boolean;
}

export interface VideoClip {
  path: string;
  name: string;
  duration: number;
}

export interface ProjectSettings {
  include_video_audio: boolean;
  include_music: boolean;
  audio_crossfade: number;
  video_crossfade: number;
  cut_music_at_end: boolean;
  loop_music: boolean;
  music_fade_out: number;
  video_volume: number;
  music_volume: number;
  use_gpu: boolean;
  speed_preset: SpeedPreset;
}

export type SpeedPreset = 'ultrafast' | 'fast' | 'balanced' | 'quality';

export interface Project {
  videos: VideoClip[];
  audio_tracks: AudioTrack[];
  settings: ProjectSettings;
}

export interface GpuInfo {
  available: boolean;
  gpu_type: string | null;
  encoder: string | null;
}

export interface Dependencies {
  has_ffmpeg: boolean;
  has_ffprobe: boolean;
  has_ffplay: boolean;
}

export interface ExportResult {
  success: boolean;
  cancelled: boolean;
  error: string | null;
  encoder: string | null;
  gpu_accelerated: boolean;
  duration_seconds: number;
}

export interface Config {
  last_directory: string;
  theme: string;
  window_width: number;
  window_height: number;
  audio_crossfade: number;
  video_crossfade: number;
  music_volume: number;
  video_volume: number;
  use_gpu: boolean;
  speed_preset: SpeedPreset;
}

export const SUPPORTED_VIDEO_EXTENSIONS = ['.mp4', '.mkv', '.mov', '.avi', '.webm'];
export const SUPPORTED_AUDIO_EXTENSIONS = ['.mp3', '.wav', '.flac', '.aac', '.m4a', '.ogg'];

export const DEFAULT_SETTINGS: ProjectSettings = {
  include_video_audio: true,
  include_music: true,
  audio_crossfade: 10,
  video_crossfade: 1,
  cut_music_at_end: false,
  loop_music: false,
  music_fade_out: 0,
  video_volume: 100,
  music_volume: 70,
  use_gpu: true,
  speed_preset: 'balanced',
};

/** Nom du fichier seul, pour un chemin Linux, macOS ou Windows. */
export function getFileName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

export function hasExtension(path: string, extensions: string[]): boolean {
  const name = path.toLowerCase();
  return extensions.some((extension) => name.endsWith(extension));
}

export function createAudioTrack(path: string, duration: number = 0): AudioTrack {
  return {
    path,
    volume: 1.0,
    name: getFileName(path),
    duration,
    mute: false,
    solo: false,
  };
}

export function createVideoClip(path: string, duration: number = 0): VideoClip {
  return {
    path,
    name: getFileName(path),
    duration,
  };
}

export function getActiveTracks(tracks: AudioTrack[]): AudioTrack[] {
  if (tracks.length === 0) return [];

  const solos = tracks.filter((t) => t.solo);
  if (solos.length > 0) {
    return solos.filter((t) => !t.mute);
  }

  return tracks.filter((t) => !t.mute);
}

/**
 * Fondu réellement appliqué : raccourci si un clip est trop court pour lui.
 * Même calcul que `fit_video_crossfade` dans `src-tauri/src/command.rs`.
 */
export function getVideoCrossfade(videos: VideoClip[], crossfade: number): number {
  if (videos.length < 2) return 0;

  const longestPossible = videos.map((video, i) =>
    i === 0 || i === videos.length - 1 ? video.duration : video.duration / 2
  );
  return Math.max(Math.min(crossfade, ...longestPossible), 0);
}

export function getVideoDuration(videos: VideoClip[], crossfade: number): number {
  const base = videos.reduce((sum, v) => sum + v.duration, 0);
  return base - getVideoCrossfade(videos, crossfade) * Math.max(videos.length - 1, 0);
}

/** Même calcul que `fit_music_crossfades` dans `src-tauri/src/command.rs`. */
export function getMusicDuration(tracks: AudioTrack[], crossfade: number): number {
  return getActiveTracks(tracks).reduce((total, track, i) => {
    const fade = i === 0 ? 0 : Math.max(Math.min(crossfade, total, track.duration), 0);
    return total + track.duration - fade;
  }, 0);
}

/** Durée du fichier exporté : la musique peut continuer après la vidéo. */
export function getExportDuration(
  videos: VideoClip[],
  tracks: AudioTrack[],
  settings: ProjectSettings
): number {
  const video = getVideoDuration(videos, settings.video_crossfade);
  if (!settings.include_music || settings.cut_music_at_end || settings.loop_music) return video;
  return Math.max(video, getMusicDuration(tracks, settings.audio_crossfade));
}

export function formatDuration(seconds: number): string {
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = Math.floor(seconds % 60);

  if (h > 0) {
    return `${h}:${m.toString().padStart(2, '0')}:${s.toString().padStart(2, '0')}`;
  }
  return `${m}:${s.toString().padStart(2, '0')}`;
}
