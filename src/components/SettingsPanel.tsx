import { useShallow } from 'zustand/react/shallow';
import { useStore } from '../store/useStore';
import type { ProjectSettings, SpeedPreset } from '../types';

type SettingsOf<T> = {
  [K in keyof ProjectSettings]: ProjectSettings[K] extends T ? K : never;
}[keyof ProjectSettings];

const speedPresetLabels: Record<SpeedPreset, string> = {
  ultrafast: 'Ultra-rapide',
  fast: 'Rapide',
  balanced: 'Équilibré',
  quality: 'Qualité',
};

function SettingsPanel() {
  const { settings, updateSettings, gpuInfo } = useStore(
    useShallow((state) => ({
      settings: state.settings,
      updateSettings: state.updateSettings,
      gpuInfo: state.gpuInfo,
    }))
  );

  const checkbox = (setting: SettingsOf<boolean>, label: string, note?: string) => (
    <label className="flex items-center gap-3 cursor-pointer">
      <input
        type="checkbox"
        checked={settings[setting]}
        onChange={(e) => updateSettings({ [setting]: e.target.checked })}
        className="w-4 h-4 accent-primary-500"
      />
      <span>
        {label}
        {note && <span className="text-gray-400 text-xs ml-2">({note})</span>}
      </span>
    </label>
  );

  const slider = (
    setting: SettingsOf<number>,
    label: string,
    range: { min: number; max: number; step?: number },
    value: string
  ) => (
    <label className="block">
      <span className="flex justify-between text-sm mb-1">
        <span>{label}</span>
        <span className="text-gray-400">{value}</span>
      </span>
      <input
        type="range"
        {...range}
        value={settings[setting]}
        onChange={(e) => updateSettings({ [setting]: Number(e.target.value) })}
        className="slider"
      />
    </label>
  );

  let gpuNote: string | undefined;
  if (gpuInfo) gpuNote = gpuInfo.available ? gpuInfo.gpu_type?.toUpperCase() : 'non disponible';

  return (
    <section className="card flex-1 min-h-0 overflow-y-auto" aria-label="Paramètres">
      <h2 className="text-lg font-semibold mb-3">Paramètres</h2>

      <div className="space-y-4">
        <div className="space-y-2">
          <h3 className="settings-title">Audio</h3>
          {checkbox('include_video_audio', "Inclure l'audio des vidéos")}
          {checkbox('include_music', 'Inclure les musiques')}
          {checkbox('loop_music', "Répéter la musique jusqu'à la fin de la vidéo")}
          {!settings.loop_music &&
            checkbox('cut_music_at_end', 'Couper la musique à la fin de la vidéo')}
        </div>

        <div className="space-y-2">
          <h3 className="settings-title">Volumes</h3>
          {slider(
            'video_volume',
            'Volume des vidéos',
            { min: 0, max: 110 },
            `${Math.round(settings.video_volume)}%`
          )}
          {slider(
            'music_volume',
            'Volume des musiques',
            { min: 0, max: 110 },
            `${Math.round(settings.music_volume)}%`
          )}
        </div>

        <div className="space-y-2">
          <h3 className="settings-title">Transitions</h3>
          {slider(
            'video_crossfade',
            'Fondu entre les vidéos',
            { min: 0, max: 5, step: 0.1 },
            `${settings.video_crossfade.toFixed(1)} s`
          )}
          {slider(
            'audio_crossfade',
            'Fondu entre les musiques',
            { min: 1, max: 20 },
            `${Math.round(settings.audio_crossfade)} s`
          )}
          {slider(
            'music_fade_out',
            'Fondu de fin de la musique',
            { min: 0, max: 10 },
            settings.music_fade_out > 0 ? `${Math.round(settings.music_fade_out)} s` : 'aucun'
          )}
        </div>

        <div className="space-y-2">
          <h3 className="settings-title">Performance</h3>
          {checkbox('use_gpu', 'Utiliser le GPU', gpuNote)}
          <label className="block">
            <span className="text-sm block mb-2">Vitesse d'encodage</span>
            <select
              value={settings.speed_preset}
              onChange={(e) => updateSettings({ speed_preset: e.target.value as SpeedPreset })}
              className="input w-full"
            >
              {(Object.keys(speedPresetLabels) as SpeedPreset[]).map((preset) => (
                <option key={preset} value={preset}>
                  {speedPresetLabels[preset]}
                </option>
              ))}
            </select>
          </label>
        </div>
      </div>
    </section>
  );
}

export default SettingsPanel;
