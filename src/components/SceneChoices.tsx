import type { SceneOptions } from '../music/liveOutput';
import { segmentStyle } from '../segmentStyle';
import type { Scene } from '../useSceneLibrary';

const choiceClassName = (isChosen: boolean) =>
  `flex items-center gap-1.5 px-2.5 py-1.5 text-xs rounded-lg transition-colors ${isChosen ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`;

export function hasChoices(scene: Scene) {
  return scene.color_options.length > 0 || scene.minute_choices.length > 0 || scene.can_turn_off_at_end;
}

/** The colors of a live scene, the length of Sunrise and Sunset, and whether Sunset turns the strip off. */
export function SceneChoices({ scene, options, onChange }: {
  scene: Scene;
  options: SceneOptions;
  /** Starts the scene again with these options. */
  onChange: (options: SceneOptions) => void;
}) {
  const chosenColors = options.colors ?? scene.color_options[0]?.key;
  const chosenMinutes = options.minutes ?? 20;
  return (
    <div className="space-y-2">
      {scene.color_options.length > 0 && (
        <div role="group" aria-label={`Colors for ${scene.name}`} className="flex flex-wrap gap-1">
          {scene.color_options.map(option => (
            <button key={option.key} type="button" aria-pressed={option.key === chosenColors}
              onClick={() => onChange({ ...options, colors: option.key })} className={choiceClassName(option.key === chosenColors)}>
              {option.name}
              <span aria-hidden="true" className="flex w-6 h-2 rounded overflow-hidden">
                {option.colors.map(({ color }, index) => <span key={index} className="flex-1" style={segmentStyle(color, 1)} />)}
              </span>
            </button>
          ))}
        </div>
      )}
      {scene.minute_choices.length > 0 && (
        <div role="group" aria-label={`Length of ${scene.name}`} className="flex flex-wrap items-center gap-1">
          <span className="mr-1 text-xs text-zinc-400">Length</span>
          {scene.minute_choices.map(minutes => (
            <button key={minutes} type="button" aria-pressed={minutes === chosenMinutes}
              onClick={() => onChange({ ...options, minutes })} className={choiceClassName(minutes === chosenMinutes)}>
              {minutes} minutes
            </button>
          ))}
        </div>
      )}
      {scene.can_turn_off_at_end && (
        <label className="flex items-center gap-2 text-xs text-zinc-300">
          <input type="checkbox" checked={options.turn_off_at_end ?? false}
            onChange={event => onChange({ ...options, turn_off_at_end: event.target.checked })} />
          Turn the strip off at the end
        </label>
      )}
      <p className="text-xs text-zinc-500">A change starts the scene again.</p>
    </div>
  );
}
