import { useState } from 'react';
import { invoke } from '../invoke';
import { RefreshCw, Sparkles } from 'lucide-react';
import { changeWord, EVOLVING_WORD, LIVE_WORD } from '../sceneDescriptions';
import type { StripReading } from '../stripReading';
import type { Scene, SceneLibrary } from '../useSceneLibrary';
import { LookButton, SavedCard } from './LookCard';
import { buttonClassName, plainButtonClassName } from './NameForm';
import { loadSurpriseOptions, SurpriseOptionsPanel } from './SurpriseOptionsPanel';
import { ViewLogsLink } from './ViewLogsLink';

const GROUP_LABELS = {
  live: LIVE_WORD,
  evolving: EVOLVING_WORD,
  extra: 'Extra',
  animated: 'Animated',
  single_color: 'Single color',
  classic: 'Classic',
};
const SURPRISE_KEY = 'surprise';
const SURPRISE_ID = 'TapoController_Surprise';

function SceneButton({ scene, isMarked, onStart }: { scene: Scene; isMarked: boolean; onStart: () => void }) {
  return (
    <LookButton name={scene.name} word={scene.description.kind === 'strip' ? null : changeWord(scene.description)} colors={scene.colors}
      isMarked={isMarked} onStart={onStart} />
  );
}

/** Tells whether the scene with this key and strip id is on the strip or starting. */
function sceneMarker({ live, changesState: { unconfirmedScene, runningEffectId } }: StripReading) {
  // A running live or evolving scene stops the reads, so it is known from the live output instead
  const shownKey = unconfirmedScene ?? (live.running ? live.scene?.key : null) ?? null;
  return (key: string, id: string) => (shownKey ? key === shownKey : !live.running && id === runningEffectId);
}

export function Surprise({ reading }: { reading: StripReading }) {
  const [surpriseOptions, setSurpriseOptions] = useState(loadSurpriseOptions);
  const isSurprise = sceneMarker(reading)(SURPRISE_KEY, SURPRISE_ID);
  const startSurprise = () => reading.changes.startScene(SURPRISE_KEY, { surprise: surpriseOptions });
  return (
    <section aria-label="Surprise" className="space-y-2">
      <div className="flex gap-2">
        <button type="button" aria-pressed={isSurprise} onClick={startSurprise}
          className={`${buttonClassName} flex-1 ${isSurprise ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}>
          <Sparkles size={14} /> Surprise me
        </button>
        {isSurprise && (
          <button type="button" onClick={startSurprise} className={`${plainButtonClassName} flex-1`}>
            <RefreshCw size={14} /> Another
          </button>
        )}
      </div>
      <SurpriseOptionsPanel options={surpriseOptions} onChange={setSurpriseOptions} />
    </section>
  );
}

/** The saved scenes, to start, rename and delete. */
export function MyScenes({ reading, library }: { reading: StripReading; library: SceneLibrary }) {
  const [libraryError, setLibraryError] = useState('');
  const { savedLoadError, busy: libraryBusy, startScene } = library;
  const savedScenes = library.savedScenes ?? [];
  const isMarked = sceneMarker(reading);

  const changeSaved = async (change: () => Promise<unknown>) => {
    setLibraryError('');
    const problem = await library.change(change);
    setLibraryError(problem ?? '');
    return problem === null;
  };

  return (
    <section aria-label="My scenes">
      <h2 className="mb-2 text-sm text-zinc-400">My scenes</h2>
      {libraryError && <p role="alert" className="mb-2 text-xs text-red-400 break-words">{libraryError} <ViewLogsLink /></p>}
      {savedLoadError ? (
        <p role="alert" className="text-xs text-red-400 break-words">{savedLoadError} <ViewLogsLink /></p>
      ) : savedScenes.length === 0 ? (
        <p className="text-xs text-zinc-500">Nothing saved yet. Set up the lights, then press Save in the panel.</p>
      ) : (
        <div className="grid grid-cols-2 md:grid-cols-4 gap-2">
          {savedScenes.map(scene => {
            const id = scene.key.slice(scene.key.indexOf(':') + 1);
            return (
              <SavedCard key={scene.key} kind="scene" id={scene.id} name={scene.name} savedItems={savedScenes} busy={libraryBusy}
                deletingNote="The lights stay as they are."
                onRename={name => changeSaved(() => invoke('rename_saved_scene', { id, name }))}
                onDelete={() => changeSaved(() => invoke('delete_saved_scene', { id }))}>
                <SceneButton scene={scene} isMarked={isMarked(scene.key, scene.id)} onStart={() => startScene(scene)} />
              </SavedCard>
            );
          })}
        </div>
      )}
    </section>
  );
}

/** The scenes of the strip and of the app, in their groups. */
export function BuiltInScenes({ reading, library: { scenes, loadError, startScene } }: { reading: StripReading; library: SceneLibrary }) {
  const isMarked = sceneMarker(reading);
  return (
    <>
      {loadError && <p role="alert" className="text-xs text-red-400 break-words">Loading the scenes failed: {loadError} <ViewLogsLink /></p>}
      {Object.entries(GROUP_LABELS).map(([group, label]) => (
        <section key={group} aria-label={label}>
          <h2 className="mb-2 text-sm text-zinc-400">{label}</h2>
          <div className="grid grid-cols-2 md:grid-cols-4 gap-2">
            {scenes.filter(scene => scene.group === group).map(scene => (
              <SceneButton key={scene.key} scene={scene} isMarked={isMarked(scene.key, scene.id)}
                onStart={() => startScene(scene)} />
            ))}
          </div>
        </section>
      ))}
    </>
  );
}
