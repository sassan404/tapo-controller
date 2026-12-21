import { useEffect, useRef, useState } from 'react';
import { HsvColor } from 'react-colorful';
import { getStripChanges } from './stripChanges';

/** What is picked in the Color and Paint tabs. Kept outside them, so that leaving them loses nothing. */
export function useColorChoices(ip: string | null, isPainting: boolean) {
  const [color, setColor] = useState<HsvColor>({ h: 200, s: 100, v: 100 });
  const [colorTemp, setColorTemp] = useState(4000);
  const [offBrushChosen, setOffBrushChosen] = useState(false);
  const sendTimeout = useRef<ReturnType<typeof setTimeout>>(undefined);
  /** The strip whose own color the picker has started from. */
  const startedFrom = useRef<string | null>(null);

  // A delayed update would recolor the whole strip after the switch to painting
  useEffect(() => clearTimeout(sendTimeout.current), [isPainting]);

  /** Sends only the last of many quick changes. */
  const sendSoon = (command: 'device_color' | 'device_temperature', request: Record<string, unknown>) => {
    const changes = getStripChanges(ip);
    changes.dropWaitingChanges();
    clearTimeout(sendTimeout.current);
    sendTimeout.current = setTimeout(() => { changes.sendWholeStripChange(command, request); }, 100);
  };

  return {
    color,
    colorTemp,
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
      // While painting, the picked color is the brush
      if (!isPainting) setColor(current => ({ ...current, h: hue, s: saturation }));
    },
    changeColor: (newColor: HsvColor) => {
      setColor(newColor);
      setOffBrushChosen(false);
      if (!isPainting) sendSoon('device_color', { hue: Math.round(newColor.h), saturation: Math.round(newColor.s) });
    },
    changeColorTemp: (kelvin: number) => {
      setColorTemp(kelvin);
      sendSoon('device_temperature', { kelvin });
    },
    applyQuickColor: (hue: number, saturation: number) => {
      setColor({ h: hue, s: saturation, v: isPainting ? 100 : color.v });
      setOffBrushChosen(false);
      if (isPainting) return;
      clearTimeout(sendTimeout.current);
      getStripChanges(ip).sendWholeStripChange('device_color', { hue, saturation });
    },
  };
}

export type ColorChoices = ReturnType<typeof useColorChoices>;
