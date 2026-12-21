import { SavedShows } from '../music/SavedShows';
import type { StripReading } from '../stripReading';
import type { SceneLibrary } from '../useSceneLibrary';
import { BuiltInScenes, MyScenes, Surprise } from './Scenes';

/** Everything that is ready to start: surprises, scenes and saved shows. */
export function Gallery({ ip, reading, library, onEditShow }: {
  ip: string;
  reading: StripReading;
  library: SceneLibrary;
  /** Called once a saved show is open. */
  onEditShow: () => void;
}) {
  if (reading.changesState.hasSegments === false) {
    return <p className="text-sm text-zinc-400">This strip has no segment support, so it cannot show scenes or light shows.</p>;
  }
  return (
    <>
      <Surprise reading={reading} />
      <MyScenes reading={reading} library={library} />
      <SavedShows ip={ip} onEdit={onEditShow} />
      <BuiltInScenes reading={reading} library={library} />
    </>
  );
}
