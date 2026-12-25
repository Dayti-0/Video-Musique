import { useShallow } from 'zustand/react/shallow';
import { useStore } from '../store/useStore';
import { getMusicDuration, SUPPORTED_AUDIO_EXTENSIONS } from '../types';
import MediaItem from './MediaItem';
import MediaPanel from './MediaPanel';

function AudioPanel() {
  const {
    audioTracks,
    crossfade,
    addAudioTracks,
    removeAudioTrack,
    updateAudioTrack,
    moveAudioTrack,
    clearAudioTracks,
  } = useStore(
    useShallow((state) => ({
      audioTracks: state.audioTracks,
      crossfade: state.settings.audio_crossfade,
      addAudioTracks: state.addAudioTracks,
      removeAudioTrack: state.removeAudioTrack,
      updateAudioTrack: state.updateAudioTrack,
      moveAudioTrack: state.moveAudioTrack,
      clearAudioTracks: state.clearAudioTracks,
    }))
  );
  const hasSolo = audioTracks.some((track) => track.solo);

  return (
    <MediaPanel
      title="Musiques"
      count={audioTracks.length}
      duration={getMusicDuration(audioTracks, crossfade)}
      icon="&#127925;"
      emptyText="Glissez des fichiers audio ici ou cliquez sur Ajouter"
      fileKind="Fichiers audio"
      extensions={SUPPORTED_AUDIO_EXTENSIONS}
      onAdd={addAudioTracks}
      onClear={clearAudioTracks}
    >
      {audioTracks.map((track, index) => (
        <MediaItem
          key={`${track.path}-${index}`}
          {...track}
          index={index}
          count={audioTracks.length}
          dimmed={track.mute || (hasSolo && !track.solo)}
          onMove={moveAudioTrack}
          onRemove={removeAudioTrack}
          badge={
            <div className="w-8 h-8 bg-accent-success/20 rounded flex items-center justify-center text-accent-success">
              &#9835;
            </div>
          }
        >
          <div className="flex items-center gap-2 w-32">
            <input
              type="range"
              min="0"
              max="110"
              value={Math.round(track.volume * 100)}
              onChange={(e) => updateAudioTrack(index, { volume: Number(e.target.value) / 100 })}
              className="slider flex-1 min-w-0"
              aria-label={`Volume de ${track.name}`}
            />
            <span className="text-xs text-gray-400 w-9 text-right">
              {Math.round(track.volume * 100)}%
            </span>
          </div>

          <button
            onClick={() => updateAudioTrack(index, { mute: !track.mute })}
            className={`toggle-btn ${track.mute ? 'bg-accent-error text-white' : 'inactive'}`}
            title={track.mute ? 'Remettre le son' : 'Couper le son'}
            aria-label={`Couper le son de ${track.name}`}
            aria-pressed={track.mute}
          >
            M
          </button>

          <button
            onClick={() => updateAudioTrack(index, { solo: !track.solo })}
            className={`toggle-btn ${track.solo ? 'bg-accent-warning text-dark-500' : 'inactive'}`}
            title={track.solo ? 'Désactiver le solo' : 'Écouter seulement cette piste'}
            aria-label={`Solo sur ${track.name}`}
            aria-pressed={track.solo}
          >
            S
          </button>
        </MediaItem>
      ))}
    </MediaPanel>
  );
}

export default AudioPanel;
