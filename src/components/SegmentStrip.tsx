import { useEffect, useLayoutEffect, useRef, useState } from 'react';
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

interface Brush {
  hue: number;
  saturation: number;
  /** 0 turns segments off. */
  brightness: number;
}

interface Stroke {
  /** Counting from 0. */
  positions: number[];
  brush: Brush;
}

/** Relative to the grid, so that scrolling during a stroke does no harm. */
interface GridPoint {
  left: number;
  top: number;
}

interface ActiveStroke extends Stroke {
  pointerId: number;
  lastPoint: GridPoint;
}

const REFRESH_DELAY_MILLISECONDS = 2000;
const FRAME_MILLISECONDS = 50;

export function segmentStyle(segment: SegmentColor, level: number) {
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

function pointerPoint(event: React.PointerEvent<HTMLDivElement>): GridPoint {
  const gridBounds = event.currentTarget.getBoundingClientRect();
  return { left: event.clientX - gridBounds.left, top: event.clientY - gridBounds.top };
}

/** Finds the cells on the straight line between two points, checking it at every pixel. */
function positionsOnLine(grid: HTMLDivElement, start: GridPoint, end: GridPoint): number[] {
  const stepCount = Math.max(1, Math.ceil(Math.hypot(end.left - start.left, end.top - start.top)));
  const linePoints = Array.from({ length: stepCount + 1 }, (_, step) => ({
    left: start.left + ((end.left - start.left) * step) / stepCount,
    top: start.top + ((end.top - start.top) * step) / stepCount,
  }));
  return (Array.from(grid.children) as HTMLElement[]).flatMap((cell, position) => {
    const { offsetLeft, offsetTop, offsetWidth, offsetHeight } = cell;
    const isOnLine = linePoints.some(({ left, top }) =>
      left >= offsetLeft && left < offsetLeft + offsetWidth && top >= offsetTop && top < offsetTop + offsetHeight);
    return isOnLine ? [position] : [];
  });
}

function SegmentCells({ segments, animation, disabled, brush, sentStroke, onPaint }: {
  segments: SegmentColor[];
  animation: SegmentAnimation | null;
  disabled: boolean;
  /** Makes the segments paintable. */
  brush?: Brush;
  /** Shown until the strip has been read again. */
  sentStroke: Stroke | null;
  onPaint: (stroke: Stroke) => void;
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

  // The ref is always current, while the state can lag behind fast pointer events
  const activeStroke = useRef<ActiveStroke | null>(null);
  const [shownActiveStroke, setShownActiveStroke] = useState<ActiveStroke | null>(null);
  const shownStroke = shownActiveStroke ?? sentStroke;
  const strokeIsActive = shownActiveStroke !== null;
  const canPaint = brush !== undefined && !disabled;

  const updateActiveStroke = (stroke: ActiveStroke | null) => {
    activeStroke.current = stroke;
    setShownActiveStroke(stroke);
  };
  const discardStroke = () => updateActiveStroke(null);

  useLayoutEffect(() => {
    if (!canPaint) discardStroke();
  }, [canPaint]);

  useEffect(() => {
    if (!strokeIsActive) return;
    const discardOnEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') discardStroke();
    };
    window.addEventListener('keydown', discardOnEscape);
    return () => window.removeEventListener('keydown', discardOnEscape);
  }, [strokeIsActive]);

  const startStroke = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!brush || disabled || activeStroke.current || event.button !== 0 || !event.isPrimary) return;
    const point = pointerPoint(event);
    const positions = positionsOnLine(event.currentTarget, point, point);
    if (positions.length === 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    updateActiveStroke({ positions, brush, pointerId: event.pointerId, lastPoint: point });
  };

  const continueStroke = (event: React.PointerEvent<HTMLDivElement>) => {
    const stroke = activeStroke.current;
    if (!stroke || event.pointerId !== stroke.pointerId) return;
    const point = pointerPoint(event);
    const newPositions = positionsOnLine(event.currentTarget, stroke.lastPoint, point);
    const positions = [...new Set([...stroke.positions, ...newPositions])];
    // Releasing the main button while another one is held is a move, not a pointerup
    const mainButtonHeld = (event.buttons & 1) !== 0;
    if (mainButtonHeld) {
      updateActiveStroke({ ...stroke, positions, lastPoint: point });
    } else {
      discardStroke();
      onPaint({ positions, brush: stroke.brush });
    }
  };

  const shownSegments = canAnimate(animation)
    ? animateSegments(segments, animation, elapsedSeconds)
    : segments.map(color => ({ color, level: 1 }));

  return (
    <div onPointerDown={startStroke} onPointerMove={continueStroke} onPointerUp={continueStroke}
      onPointerCancel={discardStroke} onLostPointerCapture={discardStroke}
      className={`relative mt-3 grid gap-1 ${brush ? 'touch-none' : ''} ${segments.length === 1 ? 'grid-cols-1' : 'grid-cols-10 md:grid-cols-[repeat(25,minmax(0,1fr))]'}`}>
      {shownSegments.map(({ color, level }, index) => {
        const strokeBrush = shownStroke?.positions.includes(index) ? shownStroke.brush : null;
        const cellClassName = `h-5 md:h-12 rounded bg-zinc-800 overflow-hidden ${strokeBrush ? 'ring-2 ring-white' : ''}`;
        const fill = <span className="block h-full" style={strokeBrush ? segmentStyle(strokeBrush, 1) : segmentStyle(color, level)} />;
        return brush ? (
          <button key={index} type="button" aria-label={`Paint segment ${index + 1}`} title={`Paint segment ${index + 1}`}
            disabled={disabled}
            // Only for the keyboard (detail 0), as strokes handle the pointer
            onClick={event => { if (event.detail === 0) onPaint({ positions: [index], brush }); }}
            className={`${cellClassName} ${strokeBrush ? '' : 'enabled:hover:ring-2 ring-violet-400'} disabled:cursor-not-allowed`}>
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
export function SegmentStrip({ ip, brush, onBrightnessRead }: {
  ip: string;
  /** Makes the segments paintable with this brush. */
  brush?: Brush;
  onBrightnessRead: (brightness: number) => void;
}) {
  const [view, setView] = useState<SegmentView | null>(null);
  const [readFailed, setReadFailed] = useState(false);
  const [painting, setPainting] = useState(false);
  const [viewOutdated, setViewOutdated] = useState(false);
  const [sentStroke, setSentStroke] = useState<Stroke | null>(null);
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
        setSentStroke(null);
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

  const paintStroke = async (stroke: Stroke) => {
    setPaintError('');
    setSentStroke(stroke);
    setViewOutdated(true);
    setPainting(true);
    try {
      await invoke('paint_segments', { req: { positions: stroke.positions, ...stroke.brush, ip } });
    } catch (error) {
      setPaintError(String(error));
      setSentStroke(null);
    } finally {
      setPainting(false);
    }
  };

  if (!view && !readFailed) return null;

  const segmentsDisabled = !view?.paintable || viewOutdated;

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
          disabled={segmentsDisabled} brush={brush} sentStroke={sentStroke} onPaint={paintStroke} />
      )}
      {brush && view && (
        <button type="button" disabled={segmentsDisabled}
          onClick={() => paintStroke({ positions: view.segments.map((_, position) => position), brush })}
          className="mt-3 w-full py-2 text-sm text-zinc-400 enabled:hover:text-violet-400 border border-zinc-800 enabled:hover:border-zinc-700 rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
          {brush.brightness === 0 ? 'Turn all off' : 'Paint all'}
        </button>
      )}
      {brush && view && !view.paintable && <p className="mt-3 text-xs text-zinc-400">{notPaintableReason(view)}</p>}
      {brush && paintError && <p role="alert" className="mt-3 text-xs text-red-400">Painting failed: {paintError}</p>}
    </div>
  );
}
