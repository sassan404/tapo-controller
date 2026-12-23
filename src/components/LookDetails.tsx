import { CompactSoundMeter } from '../music/SoundMeter';
import type { NamedColor } from '../sceneDescriptions';
import { segmentStyle } from '../segmentStyle';
import type { StripCondition, StripLook } from '../stripReading';

function ColorChips({ colors, moreColorCount, className }: { colors: NamedColor[]; moreColorCount: number; className: string }) {
  return (
    <ul aria-label="Colors" className={`flex flex-wrap content-start gap-x-3 gap-y-1 text-xs leading-4 text-zinc-300 overflow-hidden ${className}`}>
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

/** The colors, the motion and what the look needs. Every row keeps its height, so that a new look moves nothing. */
export function LookDetails({ look, condition, isWide, sound, onShowSound }: {
  look: StripLook | null;
  condition: StripCondition | null;
  /** Whether each row fits on one line. */
  isWide: boolean;
  /** Replaces the detail with one line of what the app hears, or leaves it out for the full meter elsewhere. */
  sound: 'line' | 'full' | null;
  onShowSound: () => void;
}) {
  const rowClassName = `text-xs leading-4 overflow-hidden ${isWide ? 'h-4 truncate' : 'h-8'}`;
  const motion = look && [look.description.motion, look.description.speed].filter(Boolean).join('. Speed: ');
  const lastLook = condition && look && `${condition.kind === 'off' ? 'Set to' : 'Last seen'}: ${look.name}`;
  const detail = lastLook ?? look?.detail ?? '';
  const appNeed = condition ? condition.explanation : look?.app_need ?? '';
  return (
    <div className="space-y-1.5">
      <div className={`space-y-1.5 ${condition ? 'opacity-50' : ''}`}>
        <ColorChips colors={look?.description.colors ?? []} moreColorCount={look?.description.more_color_count ?? 0}
          className={isWide ? 'h-4' : 'h-14'} />
        <p title={motion ?? undefined} className={`${rowClassName} text-zinc-300`}>{motion}</p>
      </div>
      {sound === 'line' && (
        <div className={`${rowClassName} flex items-start gap-2`}>
          <div className="flex-1 min-w-0"><CompactSoundMeter /></div>
          <button type="button" aria-expanded={false} onClick={onShowSound} className="shrink-0 text-violet-400 hover:text-violet-300">More</button>
        </div>
      )}
      {sound === null && <p title={detail} className={`${rowClassName} text-zinc-300`}>{detail}</p>}
      <p title={appNeed} className={`${rowClassName} text-zinc-400`}>{appNeed}</p>
    </div>
  );
}
