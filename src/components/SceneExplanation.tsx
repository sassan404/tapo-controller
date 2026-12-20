import { RefreshCw, Save, Square } from 'lucide-react';
import { SegmentColor } from '../segmentAnimation';
import { SceneOptions } from '../music/liveOutput';
import { segmentStyle } from './SegmentStrip';

export interface NamedColor {
  color: SegmentColor;
  name: string;
}

/** Made by scene_descriptions.rs. */
export interface SceneDescription {
  kind: 'strip' | 'live' | 'evolving';
  colors: NamedColor[];
  more_color_count: number;
  layout: string | null;
  motion: string;
  speed: string | null;
  color_choice: string | null;
  /** For an evolving scene: its steps and how long they take. */
  timing: string | null;
}

/** Colors that a live scene can use, from the scene with this key. */
export interface LiveColorOption {
  key: string;
  name: string;
  colors: NamedColor[];
}

/** What the card explains, or null when no known scene runs. */
export interface ExplainedScene {
  name: string;
  /** Null for a surprise that started before the app did. */
  description: SceneDescription | null;
  isSurprise: boolean;
  /** Stopped is only for a live or evolving scene, whose last frame the strip keeps. */
  state: 'starting' | 'running' | 'stopped';
  /** The choices that a scene of the app offers, and what is chosen now. */
  colorOptions: LiveColorOption[];
  minuteChoices: number[];
  canTurnOffAtEnd: boolean;
  options: SceneOptions;
  /** Why the scene stopped, if the user should know. */
  stopMessage: string;
}

const buttonClassName = 'flex items-center justify-center gap-1.5 px-3 py-2 text-sm rounded-lg transition-colors bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50 disabled:cursor-not-allowed';
const STATE_LABELS = { starting: 'Starting: ', running: 'Running now: ', stopped: 'Stopped: ' };
const KIND_LABELS = { strip: null, live: 'Live', evolving: 'Evolving' };
const choiceClassName = (isChosen: boolean) =>
  `flex items-center gap-1.5 px-2.5 py-1.5 text-xs rounded-lg transition-colors ${isChosen ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`;

function Detail({ label, value }: { label: string; value: string | null }) {
  if (!value) return null;
  return (
    <div className="flex flex-col min-[400px]:flex-row min-[400px]:gap-2">
      <dt className="shrink-0 min-[400px]:w-28 text-zinc-500">{label}</dt>
      <dd className="text-zinc-300 break-words">{value}</dd>
    </div>
  );
}

function ColorChips({ colors, moreColorCount }: { colors: NamedColor[]; moreColorCount: number }) {
  return (
    <ul aria-label="Colors" className="flex flex-wrap gap-x-3 gap-y-1.5 text-xs text-zinc-300">
      {colors.map(({ color, name }, index) => (
        <li key={index} className="flex items-center gap-1.5">
          <span aria-hidden="true" className="w-3 h-3 rounded-full bg-zinc-800 border border-zinc-700" style={segmentStyle(color, 1)} />
          {name}
        </li>
      ))}
      {moreColorCount > 0 && <li className="text-zinc-500">and {moreColorCount} more</li>}
    </ul>
  );
}

/** The colors of a live scene, the length of Sunrise and Sunset, and whether Sunset turns the strip off. */
function SceneChoices({ scene, onChangeOptions }: { scene: ExplainedScene; onChangeOptions: (options: SceneOptions) => void }) {
  const chosenColors = scene.options.colors ?? scene.colorOptions[0]?.key;
  const chosenMinutes = scene.options.minutes ?? 20;
  return (
    <>
      {scene.colorOptions.length > 0 && (
        <div role="group" aria-label={`Colors for ${scene.name}`} className="flex flex-wrap gap-1">
          {scene.colorOptions.map(option => (
            <button key={option.key} type="button" aria-pressed={option.key === chosenColors}
              onClick={() => onChangeOptions({ ...scene.options, colors: option.key })} className={choiceClassName(option.key === chosenColors)}>
              {option.name}
              <span aria-hidden="true" className="flex w-6 h-2 rounded overflow-hidden">
                {option.colors.map(({ color }, index) => <span key={index} className="flex-1" style={segmentStyle(color, 1)} />)}
              </span>
            </button>
          ))}
        </div>
      )}
      {scene.minuteChoices.length > 0 && (
        <div role="group" aria-label={`Length of ${scene.name}`} className="flex flex-wrap items-center gap-1">
          <span className="mr-1 text-xs text-zinc-400">Length</span>
          {scene.minuteChoices.map(minutes => (
            <button key={minutes} type="button" aria-pressed={minutes === chosenMinutes}
              onClick={() => onChangeOptions({ ...scene.options, minutes })} className={choiceClassName(minutes === chosenMinutes)}>
              {minutes} minutes
            </button>
          ))}
        </div>
      )}
      {scene.canTurnOffAtEnd && (
        <label className="flex items-center gap-2 text-xs text-zinc-300">
          <input type="checkbox" checked={scene.options.turn_off_at_end ?? false}
            onChange={event => onChangeOptions({ ...scene.options, turn_off_at_end: event.target.checked })} />
          Turn the strip off at the end
        </label>
      )}
    </>
  );
}

/** Describes the scene that runs or is starting, so that its look is clear before and after it starts. */
export function SceneExplanation({ scene, saveDisabled, onAnother, onSave, onChangeOptions, onStop }: {
  scene: ExplainedScene | null;
  saveDisabled: boolean;
  onAnother: () => void;
  onSave: () => void;
  /** Starts the scene again with these options. */
  onChangeOptions: (options: SceneOptions) => void;
  onStop: () => void;
}) {
  const description = scene?.description;
  const kindLabel = description ? KIND_LABELS[description.kind] : null;
  const isDrawn = kindLabel !== null;
  const chosenColorOption = scene?.colorOptions.find(option => option.key === scene.options.colors) ?? scene?.colorOptions[0];
  return (
    <section aria-labelledby="scene-explanation-title" aria-live="polite" className="bg-zinc-900/50 rounded-xl p-4 space-y-3">
      <h2 id="scene-explanation-title" className="text-sm text-zinc-200 break-words">
        {scene ? <><span className="text-zinc-400">{STATE_LABELS[scene.state]}</span>{scene.name}</> : 'No scene is running'}
        {kindLabel && <span className="ml-2 px-1.5 py-0.5 bg-violet-600/20 text-violet-300 rounded text-xs">{kindLabel}</span>}
      </h2>
      {!scene && <p className="text-xs text-zinc-500">Choose a scene below, or press Surprise me.</p>}
      {scene && !description && (
        <p className="text-xs text-zinc-500">
          {scene.state === 'starting' ? 'Inventing a new scene…' : 'This surprise started earlier, so the app no longer knows how it was made.'}
        </p>
      )}
      {scene?.state === 'stopped' && (
        <p className="text-xs text-zinc-400">{scene.stopMessage || 'Stopped.'} The strip keeps its last frame as a still design.</p>
      )}
      {description && (
        <>
          <ColorChips colors={chosenColorOption ? chosenColorOption.colors : description.colors}
            moreColorCount={chosenColorOption ? 0 : description.more_color_count} />
          <dl className="space-y-1 text-xs">
            <Detail label="Layout" value={description.layout} />
            <Detail label="Motion" value={description.motion} />
            <Detail label="Speed" value={description.speed} />
            <Detail label="Steps" value={description.timing} />
            <Detail label="Colors chosen" value={description.color_choice} />
          </dl>
        </>
      )}
      {scene && <SceneChoices scene={scene} onChangeOptions={onChangeOptions} />}
      {isDrawn && scene?.state !== 'stopped' && (
        <div className="space-y-2">
          <button type="button" onClick={onStop} className={`${buttonClassName} w-full`}>
            <Square size={14} /> Stop
          </button>
          <p className="text-xs text-zinc-500">
            The app runs this scene, so it stops when you close the window or quit, and the strip keeps what it shows. Minimizing keeps it running.
          </p>
        </div>
      )}
      {scene?.isSurprise && (
        <div className="grid grid-cols-2 gap-2">
          <button type="button" onClick={onAnother} className={buttonClassName}>
            <RefreshCw size={14} /> Another
          </button>
          <button type="button" onClick={onSave} disabled={saveDisabled} className={buttonClassName}>
            <Save size={14} /> Save
          </button>
        </div>
      )}
    </section>
  );
}
