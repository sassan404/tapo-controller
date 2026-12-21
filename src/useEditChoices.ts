import { useRef, useState } from 'react';
import { HsvColor } from 'react-colorful';
import { getStripChanges } from './stripChanges';

export type EditMode = 'color' | 'white' | 'segments';

/** What is picked in the Edit tab. Kept outside the tab, so that leaving it loses nothing. */
export function useEditChoices(ip: string | null) {
  const [color, setColor] = useState<HsvColor>({ h: 200, s: 100, v: 100 });
  const [colorTemp, setColorTemp] = useState(4000);
  const [mode, setMode] = useState<EditMode>('color');
  const [offBrushChosen, setOffBrushChosen] = useState(false);
  const colorTimeout = useRef<ReturnType<typeof setTimeout>>(undefined);
  const tempTimeout = useRef<ReturnType<typeof setTimeout>>(undefined);
  /** The strip whose own color the picker has started from. */
  const startedFrom = useRef<string | null>(null);

  return {
    color,
    colorTemp,
    mode,
    brush: {
      hue: Math.round(color.h),
      saturation: Math.round(color.s),
      brightness: offBrushChosen ? 0 : Math.round(color.v),
    },
    chooseOffBrush: () => setOffBrushChosen(true),
    chooseLitBrush: () => setOffBrushChosen(false),
    /** Starts the picker from the strip's own color, once per strip. */
    startFromStrip: (hue: number, saturation: number) => {
      if (startedFrom.current === ip) return;
      startedFrom.current = ip;
      // In Segments mode the picked color is the brush
      if (mode !== 'segments') setColor(current => ({ ...current, h: hue, s: saturation }));
    },
    changeMode: (newMode: EditMode) => {
      // A delayed update would recolor the whole strip after the switch
      clearTimeout(colorTimeout.current);
      clearTimeout(tempTimeout.current);
      setMode(newMode);
    },
    changeColor: (newColor: HsvColor) => {
      setColor(newColor);
      setOffBrushChosen(false);
      if (mode === 'segments') return;
      const changes = getStripChanges(ip);
      changes.dropWaitingChanges();
      clearTimeout(colorTimeout.current);
      colorTimeout.current = setTimeout(() => {
        changes.sendWholeStripChange('device_color', { hue: Math.round(newColor.h), saturation: Math.round(newColor.s) });
      }, 100);
    },
    changeColorTemp: (kelvin: number) => {
      setColorTemp(kelvin);
      const changes = getStripChanges(ip);
      changes.dropWaitingChanges();
      clearTimeout(tempTimeout.current);
      tempTimeout.current = setTimeout(() => { changes.sendWholeStripChange('device_temperature', { kelvin }); }, 100);
    },
    applyQuickColor: (hue: number, saturation: number) => {
      setColor({ h: hue, s: saturation, v: mode === 'segments' ? 100 : color.v });
      setOffBrushChosen(false);
      if (mode !== 'segments') getStripChanges(ip).sendWholeStripChange('device_color', { hue, saturation });
    },
  };
}

export type EditChoices = ReturnType<typeof useEditChoices>;
