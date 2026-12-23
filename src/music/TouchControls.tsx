import type { LightTouch } from './lightTouch';
import { Slider } from './MusicStyleSettings';
import { HINTS } from './musicHints';

function vividnessWording(value: number) {
  if (value === 50) return 'As picked';
  return value < 50 ? 'Paler' : 'Stronger';
}

/** The sliders for the echo of earlier colors and for vibration. */
export function TouchControls({ touch, onChange, trembleNote }: {
  touch: LightTouch;
  onChange: (touch: LightTouch) => void;
  trembleNote?: string;
}) {
  const change = (changed: Partial<LightTouch>) => onChange({ ...touch, ...changed });
  return (
    <div className="space-y-4">
      <div className="flex flex-wrap gap-4">
        <Slider label="Echo" value={touch.echo} hint={HINTS.echo}
          format={value => (value === 0 ? 'Off' : `${(0.4 + 3.6 * value / 100).toFixed(1)} s`)} onChange={echo => change({ echo })} />
        <Slider label="Vividness" hint={HINTS.vividness} value={touch.vividness} format={vividnessWording} onChange={vividness => change({ vividness })} />
      </div>
      <div className="flex flex-wrap gap-4">
        <Slider label="Tremble" hint={HINTS.tremble} value={touch.tremble} note={trembleNote}
          format={value => (value === 0 ? 'Off' : `${value}%`)} onChange={tremble => change({ tremble })} />
        <Slider label="Tremble speed" hint={HINTS.trembleSpeed} value={touch.tremble_speed} lowest={5} highest={25} disabled={touch.tremble === 0}
          format={value => `${(value / 10).toFixed(1)} per second`} onChange={tremble_speed => change({ tremble_speed })} />
      </div>
    </div>
  );
}
