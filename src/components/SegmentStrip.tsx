import { useEffect, useState } from 'react';
import { Palette } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { animateSegments, canAnimate, SegmentAnimation, SegmentColor } from '../segmentAnimation';

interface SegmentView {
  segment_count: number;
  segments: SegmentColor[];
  source: 'off' | 'segment_effect_rule' | 'lighting_effect' | 'solid';
  brightness: number;
  effect_name: string | null;
  animated: boolean;
  animation: SegmentAnimation | null;
  paintable: boolean;
}

interface PaintColor {
  hue: number;
  saturation: number;
}

const REFRESH_DELAY_MILLISECONDS = 2000;
const FRAME_MILLISECONDS = 50;

function segmentStyle(segment: SegmentColor, level: number) {
  if (segment.brightness === 0) return undefined;
  const backgroundColor = 'color_temp' in segment
    ? `hsl(30, 100%, ${65 + ((segment.color_temp - 2500) / 4000) * 33}%)`
    : `hsl(${segment.hue}, 100%, ${100 - segment.saturation / 2}%)`;
  // Keep dim segments recognisable next to dark ones
  return { backgroundColor, opacity: (0.4 + (segment.brightness / 100) * 0.6) * level };
}

function notPaintableReason(view: SegmentView) {
  if (view.segment_count === 1) return 'This strip has no segment support.';
  if (view.source === 'off') return 'Turn the strip on to paint it.';
  return `A ${view.animation ? 'motion' : 'scene'} is running. Choose a color or white first to paint segments.`;
}

function SegmentCells({ segments, animation, disabled, onPaint }: {
  segments: SegmentColor[];
  animation: SegmentAnimation | null;
  disabled: boolean;
  /** Makes the segments clickable. Positions count from 0. */
  onPaint?: (position: number) => void;
}) {
  const [elapsedSeconds, setElapsedSeconds] = useState(0);
  const motion = canAnimate(animation) ? animation.motion : null;

  useEffect(() => {
    if (!motion) return;
    const startedAt = performance.now();
    const frames = setInterval(() => {
      if (!document.hidden) setElapsedSeconds((performance.now() - startedAt) / 1000);
    }, FRAME_MILLISECONDS);
    return () => clearInterval(frames);
  }, [motion]);

  const shownSegments = canAnimate(animation)
    ? animateSegments(segments, animation, elapsedSeconds)
    : segments.map(color => ({ color, level: 1 }));

  return (
    <div className={`mt-3 grid gap-1 ${segments.length === 1 ? 'grid-cols-1' : 'grid-cols-10 md:grid-cols-[repeat(25,minmax(0,1fr))]'}`}>
      {shownSegments.map(({ color, level }, index) => {
        const cellClassName = 'h-5 md:h-12 rounded bg-zinc-800 overflow-hidden';
        const fill = <span className="block h-full" style={segmentStyle(color, level)} />;
        return onPaint ? (
          <button key={index} type="button" aria-label={`Paint segment ${index + 1}`} title={`Paint segment ${index + 1}`}
            disabled={disabled} onClick={() => onPaint(index)}
            className={`${cellClassName} enabled:hover:ring-2 ring-violet-400 disabled:cursor-not-allowed`}>
            {fill}
          </button>
        ) : (
          <div key={index} title={`Segment ${index + 1}`} className={cellClassName}>{fill}</div>
        );
      })}
    </div>
  );
}

/** Shows the strip's segment colors. Render it with the device's ip as key. */
export function SegmentStrip({ ip, paintColor, onBrightnessRead }: {
  ip: string;
  /** Makes the segments clickable, to paint them with this color. */
  paintColor?: PaintColor;
  onBrightnessRead: (brightness: number) => void;
}) {
  const [view, setView] = useState<SegmentView | null>(null);
  const [readFailed, setReadFailed] = useState(false);
  const [painting, setPainting] = useState(false);
  const [viewOutdated, setViewOutdated] = useState(false);
  const [paintError, setPaintError] = useState('');

  // Painting stops the reads, which also ignores a running one, and then starts them again
  useEffect(() => {
    if (painting) return;
    let stopped = false;
    let reading = false;
    let nextRead: ReturnType<typeof setTimeout> | undefined;

    const read = async () => {
      if (reading || document.hidden) return;
      clearTimeout(nextRead);
      reading = true;
      try {
        const latestView = await invoke<SegmentView>('device_segments', { ip });
        if (stopped) return;
        setView(latestView);
        setReadFailed(false);
        setViewOutdated(false);
      } catch {
        if (stopped) return;
        setReadFailed(true);
      } finally {
        reading = false;
      }
      nextRead = setTimeout(read, REFRESH_DELAY_MILLISECONDS);
    };

    read();
    document.addEventListener('visibilitychange', read);
    return () => {
      stopped = true;
      clearTimeout(nextRead);
      document.removeEventListener('visibilitychange', read);
    };
  }, [ip, painting]);

  useEffect(() => {
    if (view) onBrightnessRead(view.brightness);
  }, [view]);

  const paintSegment = async (position: number) => {
    setPaintError('');
    setViewOutdated(true);
    setPainting(true);
    try {
      await invoke('paint_segments', { req: { positions: [position], ...paintColor, ip } });
    } catch (error) {
      setPaintError(String(error));
    } finally {
      setPainting(false);
    }
  };

  if (!view && !readFailed) return null;

  return (
    <div className="bg-zinc-900/50 rounded-xl p-4">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <Palette size={14} className="text-violet-400 shrink-0" />
          <span className="text-sm text-zinc-400 truncate">{view?.effect_name ?? 'Strip'}</span>
          {view?.animated && (
            <span title={canAnimate(view.animation) ? 'Estimated motion, not in step with the strip' : undefined}
              className="px-1.5 py-0.5 bg-violet-600/20 text-violet-400 rounded text-xs">
              {canAnimate(view.animation) ? 'Preview' : 'Animated'}
            </span>
          )}
        </div>
        <div className="flex items-center gap-2 shrink-0">
          {readFailed && <span className="text-xs text-zinc-500">not updating</span>}
          {view && <span className="text-sm font-medium text-amber-400">{view.source === 'off' ? 'Off' : `${view.brightness}%`}</span>}
        </div>
      </div>
      {view && (
        <SegmentCells segments={view.segments} animation={view.animation}
          disabled={!view.paintable || viewOutdated} onPaint={paintColor && paintSegment} />
      )}
      {paintColor && view && !view.paintable && <p className="mt-3 text-xs text-zinc-400">{notPaintableReason(view)}</p>}
      {paintColor && paintError && <p role="alert" className="mt-3 text-xs text-red-400">Painting failed: {paintError}</p>}
    </div>
  );
}
