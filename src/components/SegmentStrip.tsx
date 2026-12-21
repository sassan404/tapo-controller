import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Palette, Undo2 } from 'lucide-react';
import { invoke } from '../invoke';
import { AnimatedSegment, animateSegments, canAnimate, SegmentAnimation, SegmentColor } from '../segmentAnimation';
import { Brush, getStripChanges } from '../stripChanges';
import { MotionControls } from './MotionControls';
import { useLiveOutput } from '../music/liveOutput';
import { ViewLogsLink } from './ViewLogsLink';

interface SegmentView {
  segment_count: number;
  segments: SegmentColor[];
  source: 'off' | 'segment_effect_rule' | 'lighting_effect' | 'solid';
  brightness: number;
  effect_id: string | null;
  effect_name: string | null;
  animated: boolean;
  animation: SegmentAnimation | null;
  /** The unscaled color of each segment, or null when the strip cannot be painted. */
  design: Brush[] | null;
  can_change_motion: boolean;
  save_problem: string | null;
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

/** Scales a color as `scaled_color` does in segments.rs. */
function scaledColor({ hue, saturation, brightness }: Brush, overallBrightness: number): SegmentColor {
  const scaledBrightness = Math.max(1, Math.floor((brightness * overallBrightness) / 100));
  return { hue, saturation, brightness: brightness === 0 ? 0 : scaledBrightness };
}

/** Whether something is running that has to be replaced before painting. */
function needsReplacing(view: SegmentView) {
  return view.segment_count > 1 && view.source !== 'off' && !view.design;
}

/** Says why the strip cannot be painted or moved, or returns null when both work. */
function limitationReason(view: SegmentView) {
  if (view.segment_count === 1) return 'This strip has no segment support.';
  if (view.source === 'off') return 'Turn the strip on to paint it.';
  if (view.can_change_motion) return null;
  // A color cycle without a motion can be painted, but not moved
  if (view.design) return 'This is a color cycle. Paint it or choose a color or white first to use a motion.';
  let running = 'A scene';
  if (view.animation) running = view.animation.carousel_colors.length > 0 ? 'A color cycle' : 'A motion';
  const replacement = canAnimate(view.animation) ? 'a design that keeps the motion' : 'a still design';
  return `${running} is running. "Start painting" replaces it with ${replacement}.`;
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

/** Moves the colors as the strip might. They stand still without a known motion. */
function useAnimatedSegments(segments: SegmentColor[], animation: SegmentAnimation | null): AnimatedSegment[] {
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

  return canAnimate(animation)
    ? animateSegments(segments, animation, elapsedSeconds)
    : segments.map(color => ({ color, level: 1 }));
}

function MotionPreview({ segments, animation }: { segments: SegmentColor[]; animation: SegmentAnimation }) {
  return (
    <div className="flex h-full rounded overflow-hidden bg-zinc-800">
      {useAnimatedSegments(segments, animation).map(({ color, level }, index) => (
        <span key={index} className="flex-1" style={segmentStyle(color, level)} />
      ))}
    </div>
  );
}

function SegmentCells({ segments, animation, disabled, brush, overallBrightness, activeStroke, onPaint }: {
  segments: SegmentColor[];
  animation: SegmentAnimation | null;
  disabled: boolean;
  /** Makes the segments paintable. */
  brush?: Brush;
  overallBrightness: number;
  /** Always current, while the shown stroke can lag behind fast pointer events. */
  activeStroke: React.RefObject<ActiveStroke | null>;
  onPaint: (stroke: Stroke) => void;
}) {
  const shownSegments = useAnimatedSegments(segments, animation);

  const [shownStroke, setShownStroke] = useState<ActiveStroke | null>(null);
  const strokeIsActive = shownStroke !== null;
  const canPaint = brush !== undefined && !disabled;

  const updateActiveStroke = (stroke: ActiveStroke | null) => {
    activeStroke.current = stroke;
    setShownStroke(stroke);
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

  return (
    <div onPointerDown={startStroke} onPointerMove={continueStroke} onPointerUp={continueStroke}
      onPointerCancel={discardStroke} onLostPointerCapture={discardStroke}
      className={`relative mt-3 grid gap-1 ${brush ? 'touch-none' : ''} ${segments.length === 1 ? 'grid-cols-1' : 'grid-cols-10 md:grid-cols-[repeat(25,minmax(0,1fr))]'}`}>
      {shownSegments.map(({ color, level }, index) => {
        const strokeBrush = shownStroke?.positions.includes(index) ? shownStroke.brush : null;
        const cellClassName = `h-5 md:h-12 rounded bg-zinc-800 overflow-hidden ${strokeBrush ? 'ring-2 ring-white' : ''}`;
        const fill = <span className="block h-full" style={strokeBrush ? segmentStyle(scaledColor(strokeBrush, overallBrightness), 1) : segmentStyle(color, level)} />;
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

/** Says which change failed. Separate from the strip, which is hidden while choosing a color or white. */
export function ChangeError({ ip }: { ip: string }) {
  const changes = getStripChanges(ip);
  const [{ changeError }, setChangesState] = useState(() => changes.getState());

  useEffect(() => changes.subscribe(setChangesState), [changes]);

  return changeError && <p role="alert" className="text-xs text-red-400 break-words">{changeError} <ViewLogsLink /></p>;
}

/** Shows the strip's segment colors. Render it with the device's ip as key. */
export function SegmentStrip({ ip, brush, brightness, onBrightnessRead, onPowerRead, onReadFailed }: {
  ip: string;
  /** Makes the segments paintable with this brush. */
  brush?: Brush;
  /** The newest overall brightness, also when the strip does not have it yet. */
  brightness: number;
  onBrightnessRead: (brightness: number) => void;
  onPowerRead: (isOn: boolean) => void;
  onReadFailed: () => void;
}) {
  const [view, setView] = useState<SegmentView | null>(null);
  const [readFailed, setReadFailed] = useState(false);
  const changes = getStripChanges(ip);
  const [{ unconfirmed, unconfirmedMotion, busy, readNeeded, canUndo }, setChangesState] = useState(() => changes.getState());
  const activeStroke = useRef<ActiveStroke | null>(null);
  const live = useLiveOutput<SegmentView>(ip);

  useEffect(() => changes.subscribe(setChangesState), [changes]);

  // The music's frames replace the reads
  useEffect(() => {
    if (!live.frame) return;
    setView(live.frame);
    setReadFailed(false);
    onBrightnessRead(live.frame.brightness);
  }, [live.frame]);

  // Changes and the music stop the reads, which also ignores a running one, and then start them again
  useEffect(() => {
    if (busy || live.running) return;
    let stopped = false;
    let reading = false;
    let nextRead: ReturnType<typeof setTimeout> | undefined;

    const read = async () => {
      if (reading || document.hidden) return;
      clearTimeout(nextRead);
      reading = true;
      try {
        const latestView = await invoke<SegmentView>('device_segments', { ip });
        // A change that has just started may not have stopped this effect yet
        if (stopped || changes.getState().busy) return;
        setView(latestView);
        setReadFailed(false);
        changes.confirmRead(latestView);
        onBrightnessRead(latestView.brightness);
        onPowerRead(latestView.source !== 'off');
      } catch {
        if (stopped) return;
        setReadFailed(true);
        onReadFailed();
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
  }, [ip, busy, live.running]);

  const paintStroke = (stroke: Stroke) => changes.paint(stroke.positions, stroke.brush);

  const segmentsDisabled = !view?.design || readNeeded;
  const undoDisabled = segmentsDisabled || !canUndo;
  const undo = () => {
    if (!undoDisabled && !activeStroke.current) changes.undo();
  };

  useEffect(() => {
    if (!brush) return;
    const undoOnShortcut = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.shiftKey || event.altKey || event.key.toLowerCase() !== 'z') return;
      event.preventDefault();
      undo();
    };
    window.addEventListener('keydown', undoOnShortcut);
    return () => window.removeEventListener('keydown', undoOnShortcut);
  });

  if (!view && !readFailed) return null;

  const hasUnconfirmed = unconfirmed.size > 0 || unconfirmedMotion !== null;
  // The design also replaces the unpainted segments, as painting turns a white strip into colors
  const shownSegments = hasUnconfirmed && view?.design
    ? view.design.map((color, position) => scaledColor(unconfirmed.get(position) ?? color, brightness))
    : view?.segments;

  let shownAnimation = view?.animation ?? null;
  let isAnimated = view?.animated;
  const limitation = view && limitationReason(view);
  if (unconfirmedMotion) {
    isAnimated = unconfirmedMotion.motion !== 'none';
    shownAnimation = isAnimated ? { ...unconfirmedMotion, carousel_colors: [] } : null;
  }

  return (
    <div className="bg-zinc-900/50 rounded-xl p-4">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <Palette size={14} className="text-violet-400 shrink-0" />
          <span className="text-sm text-zinc-400 truncate">{view?.effect_name ?? 'Strip'}</span>
          {isAnimated && (
            <span title={canAnimate(shownAnimation) ? 'Estimated motion, not in step with the strip' : undefined}
              className="px-1.5 py-0.5 bg-violet-600/20 text-violet-400 rounded text-xs">
              {canAnimate(shownAnimation) ? 'Preview' : 'Animated'}
            </span>
          )}
        </div>
        <div className="flex items-center gap-2 shrink-0">
          <span className={`text-xs text-zinc-500 ${hasUnconfirmed ? '' : 'invisible'}`}>Saving</span>
          {readFailed && <span className="text-xs text-zinc-500">not updating</span>}
          {view && <span className="text-sm font-medium text-amber-400">{view.source === 'off' ? 'Off' : `${view.brightness}%`}</span>}
        </div>
      </div>
      {/* Always takes up its space, as a preview that appears during a stroke must not move the segments */}
      {brush && view && shownSegments && (
        <div aria-hidden="true" className="mt-3 h-2 pointer-events-none">
          {canAnimate(shownAnimation) && <MotionPreview segments={shownSegments} animation={shownAnimation} />}
        </div>
      )}
      {view && shownSegments && (
        <SegmentCells segments={shownSegments} animation={brush ? null : shownAnimation} disabled={segmentsDisabled}
          brush={brush} overallBrightness={brightness} activeStroke={activeStroke} onPaint={paintStroke} />
      )}
      {brush && view && (
        <div className="mt-3 flex gap-2">
          <button type="button" disabled={segmentsDisabled}
            onClick={() => paintStroke({ positions: view.segments.map((_, position) => position), brush })}
            className="flex-1 py-2 text-sm text-zinc-400 enabled:hover:text-violet-400 border border-zinc-800 enabled:hover:border-zinc-700 rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
            {brush.brightness === 0 ? 'Turn all off' : 'Paint all'}
          </button>
          <button type="button" disabled={undoDisabled} onClick={undo} title="Undo (Ctrl+Z)"
            className="flex items-center gap-1 px-4 py-2 text-sm text-zinc-400 enabled:hover:text-violet-400 border border-zinc-800 enabled:hover:border-zinc-700 rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
            <Undo2 size={14} /> Undo
          </button>
        </div>
      )}
      {brush && view && (
        <MotionControls animation={shownAnimation} disabled={!view.can_change_motion}
          lastSpeed={changes.lastSpeed} onChoose={choice => changes.chooseMotion(choice)} />
      )}
      {brush && limitation && <p className="mt-3 text-xs text-zinc-400">{limitation}</p>}
      {brush && view && needsReplacing(view) && (
        <button type="button" disabled={busy} onClick={() => changes.sendWholeStripChange('start_painting', {})}
          className="mt-3 w-full py-2 text-sm font-medium bg-violet-600 enabled:hover:bg-violet-500 rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
          Start painting
        </button>
      )}
    </div>
  );
}
