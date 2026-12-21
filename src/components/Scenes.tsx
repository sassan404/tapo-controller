import { useState } from 'react';
import { invoke } from '../invoke';
import { Pencil, RefreshCw, Sparkles, Trash2 } from 'lucide-react';
import { changeWord, EVOLVING_WORD, LIVE_WORD } from '../sceneDescriptions';
import { segmentStyle } from '../segmentStyle';
import type { StripReading } from '../stripReading';
import type { Scene, SceneLibrary } from '../useSceneLibrary';
import { buttonClassName, NameForm, plainButtonClassName } from './NameForm';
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
    <button type="button" aria-pressed={isMarked} onClick={onStart}
      className={`w-full flex flex-col justify-between gap-2 p-3 text-left text-sm rounded-lg transition-colors break-words ${isMarked ? 'bg-violet-600 text-white' : 'bg-zinc-900/50 text-zinc-300 hover:bg-zinc-800'}`}>
      <span className="flex items-start justify-between gap-1">
        {scene.name}
        {scene.description.kind !== 'strip' && (
          <span className={`shrink-0 px-1.5 py-0.5 rounded text-xs ${isMarked ? 'bg-white/20' : 'bg-violet-600/20 text-violet-300'}`}>
            {changeWord(scene.description)}
          </span>
        )}
      </span>
      <span className="flex w-full h-2 rounded overflow-hidden">
        {scene.colors.map((color, index) => <span key={index} className="flex-1" style={segmentStyle(color, 1)} />)}
      </span>
    </button>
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
  const [renamingKey, setRenamingKey] = useState<string | null>(null);
  const [deletingKey, setDeletingKey] = useState<string | null>(null);
  const { savedLoadError, busy: libraryBusy, startScene } = library;
  const savedScenes = library.savedScenes ?? [];
  const isMarked = sceneMarker(reading);

  const changeSaved = async (change: () => Promise<unknown>) => {
    setLibraryError('');
    const problem = await library.change(change);
    setLibraryError(problem ?? '');
    return problem === null;
  };
  const rename = async (key: string, name: string) => {
    const id = key.slice(key.indexOf(':') + 1);
    if (await changeSaved(() => invoke('rename_saved_scene', { id, name }))) setRenamingKey(null);
  };
  const remove = async (key: string) => {
    const id = key.slice(key.indexOf(':') + 1);
    if (await changeSaved(() => invoke('delete_saved_scene', { id }))) setDeletingKey(null);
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
          {savedScenes.map(scene => (
            <div key={scene.key} className="flex flex-col gap-1">
              {renamingKey === scene.key ? (
                <NameForm label={`New name for ${scene.name}`} initialName={scene.name} savedScenes={savedScenes}
                  renamedKey={scene.key} busy={libraryBusy} onSave={name => rename(scene.key, name)} onCancel={() => setRenamingKey(null)} />
              ) : deletingKey === scene.key ? (
                <div className="p-3 space-y-2 rounded-lg bg-zinc-900/50" onKeyDown={event => { if (event.key === 'Escape') setDeletingKey(null); }}>
                  <p className="text-sm text-zinc-300 break-words">Delete "{scene.name}"? The lights stay as they are.</p>
                  <div className="flex gap-2">
                    <button type="button" disabled={libraryBusy} onClick={() => remove(scene.key)}
                      className={`${buttonClassName} flex-1 bg-red-600 text-white enabled:hover:bg-red-500`}>
                      Delete
                    </button>
                    <button type="button" autoFocus onClick={() => setDeletingKey(null)} className={`${plainButtonClassName} flex-1`}>Cancel</button>
                  </div>
                </div>
              ) : (
                <>
                  <SceneButton scene={scene} isMarked={isMarked(scene.key, scene.id)} onStart={() => startScene(scene)} />
                  <div className="flex gap-1">
                    <button type="button" aria-label={`Rename ${scene.name}`} title="Rename"
                      onClick={() => { setLibraryError(''); setDeletingKey(null); setRenamingKey(scene.key); }}
                      className={`${plainButtonClassName} flex-1 py-1`}>
                      <Pencil size={14} />
                    </button>
                    <button type="button" aria-label={`Delete ${scene.name}`} title="Delete"
                      onClick={() => { setLibraryError(''); setRenamingKey(null); setDeletingKey(scene.key); }}
                      className={`${plainButtonClassName} flex-1 py-1`}>
                      <Trash2 size={14} />
                    </button>
                  </div>
                </>
              )}
            </div>
          ))}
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
