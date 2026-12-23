import { useEffect, useId, useRef, useState } from 'react';
import { ChevronDown, Mic, Power, Save, SlidersHorizontal, Square, Sun, Undo2 } from 'lucide-react';
import { invoke } from '../invoke';
import { stopMusic } from '../music/liveOutput';
import { SoundMeter } from '../music/SoundMeter';
import { changeWord } from '../sceneDescriptions';
import type { StripReading } from '../stripReading';
import type { PanelLayout } from '../usePanelLayout';
import type { SceneLibrary } from '../useSceneLibrary';
import { LiveStrip } from './LiveStrip';
import { LookDetails } from './LookDetails';
import { NameForm, plainButtonClassName } from './NameForm';
import { hasChoices, SceneChoices } from './SceneChoices';
import { ViewLogsLink } from './ViewLogsLink';

const OPEN_KEY = 'now-panel-open';

/** Says why the look cannot be saved now, or returns null. */
function saveLimitation({ live, condition, changesState: { isReadCurrent, saveProblem } }: StripReading, savedLoadError: string) {
  if (savedLoadError) return 'Saving is off until your saved scenes can be read.';
  if (live.activity === 'music') return 'You can save this as a music look under Music in the Studio.';
  if (live.activity === 'show') return 'You can save this show under Show in the Studio.';
  if (live.activity === 'play') return 'Play keeps its settings by itself. Stop it to save the look from before.';
  if (live.musicRunning) return 'Stop the test to save the look from before.';
  // A running scene of the app is saved with its settings
  if (live.running) return null;
  if (condition && condition.kind !== 'off') return 'This look cannot be saved until the strip answers.';
  if (!isReadCurrent) return 'Waiting for the strip to confirm your last changes.';
  return saveProblem && `${saveProblem}, so this look cannot be saved.`;
}

/** Why music, a show or the click stopped by itself, until the next change. */
function useStopMessage({ live, changesState: { busy } }: StripReading) {
  const [message, setMessage] = useState('');
  const wasRunning = useRef(false);
  useEffect(() => { if (busy) setMessage(''); }, [busy]);
  useEffect(() => {
    // A scene says it in its description instead
    setMessage(wasRunning.current && !live.running ? live.musicMessage : '');
    wasRunning.current = live.running;
  }, [live.running]);
  return message;
}

/** Shows what is on the strip, whatever tab is open, and holds the controls that act on it. */
export function NowPanel({ ip, reading, library, layout, isOn, isOnListeningTool, onPower, onOpenTool }: {
  ip: string;
  reading: StripReading;
  library: SceneLibrary;
  layout: PanelLayout;
  isOn: boolean;
  /** Whether the open tool listens and reacts to sound. */
  isOnListeningTool: boolean;
  onPower: () => void;
  onOpenTool: (tool: 'music' | 'show' | 'play') => void;
}) {
  const { live, look, condition, changesState } = reading;
  const [isKeptOpen, setKeptOpen] = useState(() => localStorage.getItem(OPEN_KEY) === 'true');
  const [openSection, setOpenSection] = useState<'adjust' | 'save' | null>(null);
  const [isSoundOpen, setSoundOpen] = useState(false);
  const [actionError, setActionError] = useState('');
  const [savedName, setSavedName] = useState('');
  const [backNote, setBackNote] = useState('');
  const stopMessage = useStopMessage(reading);
  const saveButton = useRef<HTMLButtonElement>(null);
  const bodyId = useId();
  const messageId = useId();

  useEffect(() => { if (changesState.busy) { setActionError(''); setSavedName(''); setBackNote(''); } }, [changesState.busy]);

  const isLine = layout === 'line';
  const isOpen = !isLine || isKeptOpen;
  const toggleOpen = () => {
    setKeptOpen(!isOpen);
    localStorage.setItem(OPEN_KEY, String(!isOpen));
  };

  // The meter rests while nothing listens. A strip that is one light cannot follow music.
  const showsSound = isOnListeningTool && changesState.hasSegments !== false;
  // Only the side has room for the full meter without covering the tab
  const showsFullSound = showsSound && (layout === 'side' || isSoundOpen);

  const runningScene = live.running ? live.scene : null;
  const adjustedScene = library.scenes.find(scene => scene.key === runningScene?.key && hasChoices(scene)) ?? null;
  const settingsTool = live.activity === 'show' || live.activity === 'play' ? live.activity : live.activity === 'music' || live.activity === 'light_delay_test' ? 'music' : null;
  const limitation = saveLimitation(reading, library.savedLoadError);
  const isAdjusting = openSection === 'adjust' && adjustedScene !== null;
  const isSaving = openSection === 'save';

  const stop = async () => {
    setActionError('');
    try {
      await (live.activity === 'show' ? invoke('stop_show', { req: { ip } }) : stopMusic(ip));
    } catch (error) {
      setActionError(`Stopping failed: ${error}`);
    }
  };
  const goBack = async () => {
    const note = await reading.changes.goBack();
    setBackNote(note ?? '');
  };
  const closeSave = () => {
    setOpenSection(null);
    saveButton.current?.focus();
  };
  const save = async (name: string) => {
    const problem = await library.change(() => invoke('save_scene', { req: { name, ip } }));
    setActionError(problem ? `Saving failed: ${problem}` : '');
    if (problem) return;
    setSavedName(name.trim());
    closeSave();
  };

  const name = condition?.name ?? look?.name ?? 'Reading the strip…';
  const word = !condition && look ? changeWord(look.description) : '';
  const animation = condition ? null : reading.animation;
  const segments = reading.knownSegments ?? [];
  const dimmedClassName = condition ? 'opacity-30' : '';
  const error = changesState.changeError || actionError;
  const isStarting = changesState.busy && changesState.unconfirmedScene !== null;
  const news = backNote || stopMessage || (savedName && `Saved as "${savedName}" in the Gallery.`);
  const hint = isStarting ? 'Starting the scene…' : limitation;

  // In place of the strip, as another row would move the segments that are being painted
  const showsMessageInLine = !isOpen && (error !== '' || backNote !== '');
  const errorText = error && <p role="alert" className="text-red-400 break-words">{error} <ViewLogsLink /></p>;
  const adjustAndSave = (
    <>
      {(adjustedScene || settingsTool) && (
        <button type="button" aria-expanded={adjustedScene ? isAdjusting : undefined} className={plainButtonClassName}
          onClick={() => (settingsTool ? onOpenTool(settingsTool) : setOpenSection(isAdjusting ? null : 'adjust'))}>
          <SlidersHorizontal size={14} /> Adjust
        </button>
      )}
      <button ref={saveButton} type="button" aria-expanded={isSaving} disabled={limitation !== null && !isSaving}
        aria-describedby={limitation ? messageId : undefined} className={plainButtonClassName}
        onClick={() => { setActionError(''); setOpenSection(isSaving ? null : 'save'); }}>
        <Save size={14} /> Save
      </button>
    </>
  );

  return (
    <section aria-labelledby={`${bodyId}-title`} className="bg-zinc-900/50 rounded-xl p-3 space-y-3">
      <div className="flex items-center gap-2 h-9">
        <h2 id={`${bodyId}-title`} className={isLine ? 'sr-only' : 'flex-1 min-w-0 truncate text-xs uppercase tracking-wider text-zinc-500'}>
          Now on the strip
        </h2>
        {isLine && (
          <button type="button" aria-expanded={isOpen} aria-controls={bodyId} onClick={toggleOpen}
            className={`flex min-w-0 h-full items-center gap-2 text-left rounded-lg hover:bg-zinc-800/60 ${showsMessageInLine ? 'shrink-0' : 'flex-1'}`}>
            <ChevronDown aria-hidden="true" size={16} className={`shrink-0 text-zinc-400 transition-transform ${isOpen ? 'rotate-180' : ''}`} />
            {!isOpen && !showsMessageInLine && <LiveStrip segments={segments} animation={animation} className={`flex-1 min-w-[24px] h-4 ${dimmedClassName}`} />}
            {live.uses_microphone && <Mic aria-label="Microphone on" size={14} className="shrink-0 text-red-400" />}
            <span className={showsMessageInLine ? 'sr-only' : `truncate text-sm font-medium ${isOpen ? 'flex-1' : 'max-w-[45%] shrink-0'}`}>{name}</span>
          </button>
        )}
        {showsMessageInLine && (
          <div className="flex-1 min-w-0 max-h-8 overflow-y-auto text-xs leading-4 text-zinc-400">{errorText || <p role="status">{backNote}</p>}</div>
        )}
        {layout === 'top' && adjustAndSave}
        {changesState.hasSegments !== false && (
          <button type="button" onClick={goBack} disabled={changesState.busy} aria-label="Back to the previous look" title="Back to the previous look"
            className={`${plainButtonClassName} shrink-0`}>
            <Undo2 aria-hidden="true" size={14} /> {!isLine && 'Back'}
          </button>
        )}
        {live.running && (
          <button type="button" onClick={stop} className={`${plainButtonClassName} shrink-0`}>
            <Square size={14} /> Stop
          </button>
        )}
        <button type="button" onClick={onPower} aria-label={isOn ? 'Turn the strip off' : 'Turn the strip on'} title={isOn ? 'Turn off' : 'Turn on'}
          className={`shrink-0 p-2.5 rounded-lg transition-colors ${isOn ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-400 hover:bg-zinc-700'}`}>
          <Power size={16} />
        </button>
      </div>

      {/* Stays mounted while closed, so that a name that is being typed survives a smaller window */}
      <div id={bodyId} hidden={!isOpen} className="space-y-3">
        {isOpen && <LiveStrip segments={segments} animation={animation} className={`h-9 ${dimmedClassName}`} />}
        {isOpen && showsFullSound && (
          <div>
            <SoundMeter />
            {layout !== 'side' && (
              <button type="button" aria-expanded onClick={() => setSoundOpen(false)} className="text-xs text-violet-400 hover:text-violet-300">Less</button>
            )}
          </div>
        )}
        <div className={layout === 'top' ? 'flex items-center gap-4' : 'space-y-2'}>
          <div className="flex flex-1 min-w-0 items-center gap-2 h-6">
            <p className="truncate font-medium" title={name}>{name}</p>
            {word && <span className="shrink-0 px-1.5 py-0.5 bg-violet-600/20 text-violet-300 rounded text-xs">{word}</span>}
          </div>
          <label className={`flex items-center gap-2 h-6 text-xs text-zinc-400 ${layout === 'top' ? 'w-72' : ''}`}>
            <Sun aria-hidden="true" size={14} className="text-amber-400" /> Brightness
            <input type="range" min="1" max="100" value={reading.brightness}
              onChange={event => reading.changeBrightness(Number(event.target.value))} className="flex-1 min-w-0 brightness-slider" />
            <span className="w-9 text-right text-sm font-medium text-amber-400">{reading.brightness}%</span>
          </label>
        </div>
        <LookDetails look={look} condition={condition} isWide={layout === 'top'}
          showsSoundLine={showsSound && !showsFullSound} onShowSound={() => setSoundOpen(true)} />
        {layout !== 'top' && <div className="flex gap-2 [&>button]:flex-1">{adjustAndSave}</div>}
        <div id={messageId} className="h-8 overflow-y-auto text-xs leading-4 text-zinc-400">
          {errorText}
          <span role="status">{!errorText && news}</span>
          {!errorText && !news && hint}
        </div>
        {isAdjusting && (
          <SceneChoices scene={adjustedScene} options={runningScene?.options ?? {}} onChange={options => library.startScene(adjustedScene, options)} />
        )}
        {isSaving && (
          <NameForm kind="scene" label="Name of the scene" initialName="" savedItems={library.savedScenes ?? []}
            busy={library.busy || limitation !== null} onSave={save} onCancel={closeSave} />
        )}
      </div>
      {/* Says a new look once. The details that change while it runs are left out. */}
      <p className="sr-only" role="status">{condition || look ? `Now on the strip: ${name}${word && `, ${word}`}` : ''}</p>
    </section>
  );
}
