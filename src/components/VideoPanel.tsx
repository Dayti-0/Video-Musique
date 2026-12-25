import { useShallow } from 'zustand/react/shallow';
import { useStore } from '../store/useStore';
import { getVideoDuration, SUPPORTED_VIDEO_EXTENSIONS } from '../types';
import MediaItem from './MediaItem';
import MediaPanel from './MediaPanel';

function VideoPanel() {
  const { videos, crossfade, addVideos, removeVideo, moveVideo, clearVideos } = useStore(
    useShallow((state) => ({
      videos: state.videos,
      crossfade: state.settings.video_crossfade,
      addVideos: state.addVideos,
      removeVideo: state.removeVideo,
      moveVideo: state.moveVideo,
      clearVideos: state.clearVideos,
    }))
  );

  return (
    <MediaPanel
      title="Vidéos"
      count={videos.length}
      duration={getVideoDuration(videos, crossfade)}
      icon="&#128249;"
      emptyText="Glissez des vidéos ici ou cliquez sur Ajouter"
      fileKind="Fichiers vidéo"
      extensions={SUPPORTED_VIDEO_EXTENSIONS}
      onAdd={addVideos}
      onClear={clearVideos}
    >
      {videos.map((video, index) => (
        <MediaItem
          key={`${video.path}-${index}`}
          {...video}
          index={index}
          count={videos.length}
          onMove={moveVideo}
          onRemove={removeVideo}
          badge={
            <div className="w-8 h-8 bg-primary-500/20 rounded flex items-center justify-center text-primary-500">
              {index + 1}
            </div>
          }
        />
      ))}
    </MediaPanel>
  );
}

export default VideoPanel;
