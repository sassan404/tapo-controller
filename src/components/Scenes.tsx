import { useEffect, useState } from 'react';
import { invoke } from '../invoke';
import { Pencil, Save, Sparkles, Trash2 } from 'lucide-react';
import { SegmentColor } from '../segmentAnimation';
import { getStripChanges } from '../stripChanges';
import { SceneOptions, stopMusic, useLiveOutput } from '../music/liveOutput';
import { segmentStyle } from './SegmentStrip';
import { ViewLogsLink } from './ViewLogsLink';
import { ExplainedScene, LiveColorOption, SceneDescription, SceneExplanation } from './SceneExplanation';
import { loadSurpriseOptions, SurpriseOptionsPanel } from './SurpriseOptionsPanel';

export interface Scene {
  key: string;
  /** The strip reports this id while the scene runs. */
  id: string;
  name: string;
  group: 'mine' | keyof typeof GROUP_LABELS;
  colors: SegmentColor[];
  description: SceneDescription;
  /** Only for a live scene. The first is the default. */
  color_options: LiveColorOption[];
  /** Only for Sunrise and Sunset. */
  minute_choices: number[];
  can_turn_off_at_end: boolean;
}

const GROUP_LABELS = {
  live: 'Live',
  evolving: 'Evolving',
  extra: 'Extra',
  animated: 'Animated',
  single_color: 'Single color',
  classic: 'Classic',
};
const SURPRISE_KEY = 'surprise';
const SURPRISE_ID = 'TapoController_Surprise';
const LONGEST_NAME = 40;
/** The options chosen last for each scene of the app, by its key. */
const SCENE_OPTIONS_KEY = 'scene-options';
const KIND_LABELS = { strip: null, live: 'Live', evolving: 'Evolving' };

function loadSceneOptions(): Record<string, SceneOptions> {
  try {
    return JSON.parse(localStorage.getItem(SCENE_OPTIONS_KEY) ?? '{}');
  } catch {
    return {};
  }
}

const buttonClassName = 'flex items-center justify-center gap-1.5 px-3 py-2 text-sm rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed';
const plainButtonClassName = `${buttonClassName} bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700`;
const inputClassName = 'w-full min-w-0 px-2 py-1.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm text-zinc-200';

/** Says why the name cannot be used, or returns null. An empty name only disables saving. */
function duplicateNameProblem(name: string, savedScenes: Scene[], renamedKey?: string) {
  const trimmed = name.trim().toLowerCase();
  const isTaken = savedScenes.some(scene => scene.key !== renamedKey && scene.name.toLowerCase() === trimmed);
  return trimmed && isTaken ? `You already have a scene called "${name.trim()}".` : null;
}

function SceneButton({ scene, isMarked, onStart }: { scene: Scene; isMarked: boolean; onStart: () => void }) {
  return (
    <button type="button" aria-pressed={isMarked} onClick={onStart}
      className={`w-full flex flex-col justify-between gap-2 p-3 text-left text-sm rounded-lg transition-colors break-words ${isMarked ? 'bg-violet-600 text-white' : 'bg-zinc-900/50 text-zinc-300 hover:bg-zinc-800'}`}>
      <span className="flex items-start justify-between gap-1">
        {scene.name}
        {KIND_LABELS[scene.description.kind] && (
          <span className={`shrink-0 px-1.5 py-0.5 rounded text-xs ${isMarked ? 'bg-white/20' : 'bg-violet-600/20 text-violet-300'}`}>
            {KIND_LABELS[scene.description.kind]}
          </span>
        )}
      </span>
      <span className="flex w-full h-2 rounded overflow-hidden">
        {scene.colors.map((color, index) => <span key={index} className="flex-1" style={segmentStyle(color, 1)} />)}
      </span>
    </button>
  );
}

/** A name field with Save and Cancel. Escape cancels. */
function NameForm({ label, initialName, savedScenes, renamedKey, busy, onSave, onCancel }: {
  label: string;
  initialName: string;
  savedScenes: Scene[];
  renamedKey?: string;
  busy: boolean;
  onSave: (name: string) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(initialName);
  const problem = duplicateNameProblem(name, savedScenes, renamedKey);
  return (
    <form className="space-y-2" onSubmit={event => { event.preventDefault(); if (name.trim() && !problem && !busy) onSave(name); }}
      onKeyDown={event => { if (event.key === 'Escape') onCancel(); }}>
      <label className="block text-xs text-zinc-400">
        {label}
        <input autoFocus value={name} maxLength={LONGEST_NAME} onChange={event => setName(event.target.value)}
          className={`mt-1 ${inputClassName}`} />
      </label>
      {problem && <p className="text-xs text-amber-400">{problem}</p>}
      <div className="flex gap-2">
        <button type="submit" disabled={!name.trim() || problem !== null || busy}
          className={`${buttonClassName} flex-1 bg-violet-600 text-white enabled:hover:bg-violet-500`}>
          Save
        </button>
        <button type="button" onClick={onCancel} className={`${plainButtonClassName} flex-1`}>Cancel</button>
      </div>
    </form>
  );
}

export function Scenes({ ip }: { ip: string }) {
  const [scenes, setScenes] = useState<Scene[]>([]);
  const [savedScenes, setSavedScenes] = useState<Scene[]>([]);
  const [loadError, setLoadError] = useState('');
  const [savedLoadError, setSavedLoadError] = useState('');
  const [libraryError, setLibraryError] = useState('');
  const [isNaming, setIsNaming] = useState(false);
  const [renamingKey, setRenamingKey] = useState<string | null>(null);
  const [deletingKey, setDeletingKey] = useState<string | null>(null);
  const [libraryBusy, setLibraryBusy] = useState(false);
  const changes = getStripChanges(ip);
  const [{ unconfirmedScene, runningEffectId, hasSegments, isReadCurrent, saveProblem, surpriseDescription }, setChangesState] = useState(() => changes.getState());
  const live = useLiveOutput(ip);
  const [sceneOptions, setSceneOptions] = useState(loadSceneOptions);
  const [surpriseOptions, setSurpriseOptions] = useState(loadSurpriseOptions);

  useEffect(() => changes.subscribe(setChangesState), [changes]);

  const loadSavedScenes = () => invoke<Scene[]>('list_saved_scenes')
    .then(saved => { setSavedScenes(saved); setSavedLoadError(''); })
    .catch(error => setSavedLoadError(String(error)));

  useEffect(() => {
    invoke<Scene[]>('list_scenes').then(setScenes).catch(error => setLoadError(String(error)));
    loadSavedScenes();
  }, []);

  if (hasSegments === false) {
    return <p className="text-sm text-zinc-400">This strip has no segment support, so it cannot show scenes.</p>;
  }

  // A running live or evolving scene stops the reads, so it is known from the live output instead
  const runningScene = live.running ? live.scene : null;
  const shownKey = unconfirmedScene ?? runningScene?.key ?? null;
  const isMarked = (key: string, id: string) => (shownKey ? key === shownKey : id === runningEffectId);

  /** Starts a scene, a scene of the app with its options, which are remembered when they are new. */
  const startScene = (scene: Scene, options?: SceneOptions) => {
    if (options) {
      const newSceneOptions = { ...sceneOptions, [scene.key]: options };
      setSceneOptions(newSceneOptions);
      localStorage.setItem(SCENE_OPTIONS_KEY, JSON.stringify(newSceneOptions));
    }
    changes.startScene(scene.key, { options: options ?? sceneOptions[scene.key] ?? {} });
  };
  const startSurprise = () => changes.startScene(SURPRISE_KEY, { surprise: surpriseOptions });

  const explainedListedScene = [...savedScenes, ...scenes].find(listed => isMarked(listed.key, listed.id)) ?? null;
  const explainedScene = ((): ExplainedScene | null => {
    const isSurprise = isMarked(SURPRISE_KEY, SURPRISE_ID);
    const description = isSurprise ? surpriseDescription : explainedListedScene?.description ?? null;
    if (!isSurprise && !explainedListedScene) return null;
    const key = isSurprise ? SURPRISE_KEY : explainedListedScene!.key;
    // The app runs live and evolving scenes, and after they stop the strip still shows their last frame
    const isRunByApp = description !== null && description.kind !== 'strip';
    const isRunning = runningScene !== null && runningScene.key === key && (unconfirmedScene === null || unconfirmedScene === key);
    let state: ExplainedScene['state'] = unconfirmedScene ? 'starting' : 'running';
    if (isRunByApp) state = isRunning ? 'running' : unconfirmedScene ? 'starting' : 'stopped';
    return {
      name: isSurprise ? 'Surprise' : explainedListedScene!.name,
      description,
      isSurprise,
      state,
      colorOptions: isSurprise ? [] : explainedListedScene!.color_options,
      minuteChoices: isSurprise ? [] : explainedListedScene!.minute_choices,
      canTurnOffAtEnd: !isSurprise && explainedListedScene!.can_turn_off_at_end,
      options: isRunning ? runningScene!.options : sceneOptions[key] ?? {},
      stopMessage: live.kind === 'scene' ? live.message : '',
    };
  })();

  /** Runs a change of the saved scenes, then lists them again. Returns whether it worked. */
  const changeLibrary = async (change: () => Promise<unknown>) => {
    setLibraryError('');
    setLibraryBusy(true);
    try {
      await change();
      return true;
    } catch (error) {
      setLibraryError(String(error));
      return false;
    } finally {
      await loadSavedScenes();
      setLibraryBusy(false);
    }
  };

  let saveLimitation: string | null = null;
  if (savedLoadError) saveLimitation = 'Saving is off until your saved scenes can be read.';
  else if (live.musicRunning) saveLimitation = 'Stop the music to save this look.';
  // A running scene of the app is saved with its settings
  else if (live.running) saveLimitation = null;
  else if (!isReadCurrent) saveLimitation = 'Waiting for the strip to confirm your last changes.';
  else if (saveProblem) saveLimitation = `${saveProblem}, so this look cannot be saved.`;

  const saveLook = async (name: string) => {
    if (await changeLibrary(() => invoke('save_scene', { req: { name, ip } }))) setIsNaming(false);
  };
  const rename = async (key: string, name: string) => {
    const id = key.slice(key.indexOf(':') + 1);
    if (await changeLibrary(() => invoke('rename_saved_scene', { id, name }))) setRenamingKey(null);
  };
  const remove = async (key: string) => {
    const id = key.slice(key.indexOf(':') + 1);
    if (await changeLibrary(() => invoke('delete_saved_scene', { id }))) setDeletingKey(null);
  };

  return (
    <>
      {loadError && <p role="alert" className="text-xs text-red-400 break-words">Loading the scenes failed: {loadError} <ViewLogsLink /></p>}

      <section aria-label="Surprise and save" className="space-y-2">
        <div className="grid grid-cols-2 gap-2">
          <button type="button" aria-pressed={isMarked(SURPRISE_KEY, SURPRISE_ID)} onClick={startSurprise}
            className={`${buttonClassName} ${isMarked(SURPRISE_KEY, SURPRISE_ID) ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}>
            <Sparkles size={14} /> Surprise me
          </button>
          <button type="button" disabled={saveLimitation !== null || isNaming} onClick={() => { setLibraryError(''); setIsNaming(true); }}
            className={plainButtonClassName}>
            <Save size={14} /> Save this look
          </button>
        </div>
        <SurpriseOptionsPanel options={surpriseOptions} onChange={setSurpriseOptions} />
      </section>

      <SceneExplanation scene={explainedScene} saveDisabled={saveLimitation !== null || isNaming}
        onAnother={startSurprise} onSave={() => { setLibraryError(''); setIsNaming(true); }}
        onChangeOptions={options => { if (explainedListedScene) startScene(explainedListedScene, options); }}
        onStop={() => { stopMusic(ip).catch(() => {}); }} />

      {(isNaming || saveLimitation) && (
        <section aria-label="Save" className="space-y-2">
          {isNaming && (
            <NameForm label="Name of the scene" initialName="" savedScenes={savedScenes}
              busy={libraryBusy || saveLimitation !== null} onSave={saveLook} onCancel={() => setIsNaming(false)} />
          )}
          {saveLimitation && <p className="text-xs text-zinc-400">{saveLimitation}</p>}
        </section>
      )}

      <section aria-label="My scenes">
        <h2 className="mb-2 text-sm text-zinc-400">My scenes</h2>
        {libraryError && <p role="alert" className="mb-2 text-xs text-red-400 break-words">{libraryError} <ViewLogsLink /></p>}
        {savedLoadError ? (
          <p role="alert" className="text-xs text-red-400 break-words">{savedLoadError} <ViewLogsLink /></p>
        ) : savedScenes.length === 0 ? (
          <p className="text-xs text-zinc-500">Nothing saved yet. Set up the lights, then press "Save this look".</p>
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
