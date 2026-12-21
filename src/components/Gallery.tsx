import { MusicLooks } from '../music/MusicLooks';
import { SavedShows } from '../music/SavedShows';
import type { StripReading } from '../stripReading';
import type { SceneLibrary } from '../useSceneLibrary';
import { BuiltInScenes, MyScenes, Surprise } from './Scenes';

/** Everything that is ready to start: surprises, scenes, music looks and saved shows. */
export function Gallery({ ip, reading, library, onEditShow }: {
  ip: string;
  reading: StripReading;
  library: SceneLibrary;
  /** Called once a saved show is open. */
  onEditShow: () => void;
}) {
  if (reading.changesState.hasSegments === false) {
    return <p className="text-sm text-zinc-400">This strip has no segment support, so it cannot show scenes, music or light shows.</p>;
  }
  return (
    <>
      <Surprise reading={reading} />
      <MyScenes reading={reading} library={library} />
      <MusicLooks ip={ip} live={reading.live} />
      <SavedShows ip={ip} onEdit={onEditShow} />
      <BuiltInScenes reading={reading} library={library} />
    </>
  );
}
