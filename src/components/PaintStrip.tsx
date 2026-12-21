import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Palette, Sparkles, Undo2 } from 'lucide-react';
import { canAnimate, SegmentColor } from '../segmentAnimation';
import { segmentStyle } from '../segmentStyle';
import { Brush } from '../stripChanges';
import { scaledColor, SegmentView, StripReading } from '../stripReading';
import { LiveStrip } from './LiveStrip';
import { MotionControls } from './MotionControls';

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

function SegmentCells({ segments, disabled, brush, overallBrightness, activeStroke, onPaint }: {
  segments: SegmentColor[];
  disabled: boolean;
  brush: Brush;
  overallBrightness: number;
  /** Always current, while the shown stroke can lag behind fast pointer events. */
  activeStroke: React.RefObject<ActiveStroke | null>;
  onPaint: (stroke: Stroke) => void;
}) {
  const [shownStroke, setShownStroke] = useState<ActiveStroke | null>(null);
  const strokeIsActive = shownStroke !== null;

  const updateActiveStroke = (stroke: ActiveStroke | null) => {
    activeStroke.current = stroke;
    setShownStroke(stroke);
  };
  const discardStroke = () => updateActiveStroke(null);

  useLayoutEffect(() => {
    if (disabled) discardStroke();
  }, [disabled]);

  useEffect(() => {
    if (!strokeIsActive) return;
    const discardOnEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') discardStroke();
    };
    window.addEventListener('keydown', discardOnEscape);
    return () => window.removeEventListener('keydown', discardOnEscape);
  }, [strokeIsActive]);

  const startStroke = (event: React.PointerEvent<HTMLDivElement>) => {
    if (disabled || activeStroke.current || event.button !== 0 || !event.isPrimary) return;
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
      className={`relative mt-3 grid gap-1 touch-none ${segments.length === 1 ? 'grid-cols-1' : 'grid-cols-10 md:grid-cols-[repeat(25,minmax(0,1fr))]'}`}>
      {segments.map((color, index) => {
        const strokeBrush = shownStroke?.positions.includes(index) ? shownStroke.brush : null;
        const cellClassName = `h-5 md:h-12 rounded bg-zinc-800 overflow-hidden ${strokeBrush ? 'ring-2 ring-white' : ''}`;
        const fill = <span className="block h-full" style={strokeBrush ? segmentStyle(scaledColor(strokeBrush, overallBrightness), 1) : segmentStyle(color, 1)} />;
        return (
          <button key={index} type="button" aria-label={`Paint segment ${index + 1}`} title={`Paint segment ${index + 1}`}
            disabled={disabled}
            // Only for the keyboard (detail 0), as strokes handle the pointer
            onClick={event => { if (event.detail === 0) onPaint({ positions: [index], brush }); }}
            className={`${cellClassName} ${strokeBrush ? '' : 'enabled:hover:ring-2 ring-violet-400'} disabled:cursor-not-allowed`}>
            {fill}
          </button>
        );
      })}
    </div>
  );
}

/** The large strip of the Paint tab, whose segments can be painted. The reading is shared with the panel. */
export function PaintStrip({ reading, brush, onSurprise }: {
  reading: StripReading;
  brush: Brush;
  /** Paints every segment with invented colors. */
  onSurprise: (segmentCount: number) => void;
}) {
  const { view, look, condition, segments, animation, brightness, changes, changesState, hasUnconfirmed } = reading;
  const { busy, readNeeded, canUndo } = changesState;
  const activeStroke = useRef<ActiveStroke | null>(null);

  const paintStroke = (stroke: Stroke) => changes.paint(stroke.positions, stroke.brush);

  const segmentsDisabled = !view?.design || readNeeded;
  const undoDisabled = segmentsDisabled || !canUndo;
  const undo = () => {
    if (!undoDisabled && !activeStroke.current) changes.undo();
  };

  useEffect(() => {
    const undoOnShortcut = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.shiftKey || event.altKey || event.key.toLowerCase() !== 'z') return;
      // A text field, such as the name of a scene, has its own undo
      if (event.target instanceof HTMLInputElement && event.target.type === 'text') return;
      event.preventDefault();
      undo();
    };
    window.addEventListener('keydown', undoOnShortcut);
    return () => window.removeEventListener('keydown', undoOnShortcut);
  });

  const limitation = view && limitationReason(view);
  const isLost = condition !== null && condition.kind !== 'off';

  return (
    <div className="bg-zinc-900/50 rounded-xl p-4">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <Palette size={14} className="text-violet-400 shrink-0" />
          <span className="text-sm text-zinc-400 truncate">{look?.name ?? 'Strip'}</span>
          {reading.isAnimated && (
            <span title={canAnimate(animation) ? 'Estimated motion, not in step with the strip' : undefined}
              className="px-1.5 py-0.5 bg-violet-600/20 text-violet-400 rounded text-xs">
              {canAnimate(animation) ? 'Preview' : 'Animated'}
            </span>
          )}
        </div>
        <div className="flex items-center gap-2 shrink-0">
          <span className={`text-xs text-zinc-500 ${hasUnconfirmed ? '' : 'invisible'}`}>Saving</span>
          {isLost && <span className="text-xs text-zinc-500">not updating</span>}
          {view && <span className="text-sm font-medium text-amber-400">{view.source === 'off' ? 'Off' : `${view.brightness}%`}</span>}
        </div>
      </div>
      {view && segments && (
        <>
          {/* Always takes up its space, as a preview that appears during a stroke must not move the segments */}
          <div className="mt-3 h-2 pointer-events-none">
            {canAnimate(animation) && <LiveStrip segments={segments} animation={animation} className="h-full" />}
          </div>
          <SegmentCells segments={segments} disabled={segmentsDisabled} brush={brush} overallBrightness={brightness}
            activeStroke={activeStroke} onPaint={paintStroke} />
          <div className="mt-3 flex gap-2">
            <button type="button" disabled={segmentsDisabled}
              onClick={() => paintStroke({ positions: view.segments.map((_, position) => position), brush })}
              className="flex-1 py-2 text-sm text-zinc-400 enabled:hover:text-violet-400 border border-zinc-800 enabled:hover:border-zinc-700 rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
              {brush.brightness === 0 ? 'Turn all off' : 'Paint all'}
            </button>
            <button type="button" disabled={segmentsDisabled} onClick={() => onSurprise(view.segment_count)}
              className="flex flex-1 items-center justify-center gap-1 py-2 text-sm text-zinc-400 enabled:hover:text-violet-400 border border-zinc-800 enabled:hover:border-zinc-700 rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
              <Sparkles size={14} /> Surprise me
            </button>
            <button type="button" disabled={undoDisabled} onClick={undo} title="Undo (Ctrl+Z)"
              className="flex items-center gap-1 px-4 py-2 text-sm text-zinc-400 enabled:hover:text-violet-400 border border-zinc-800 enabled:hover:border-zinc-700 rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
              <Undo2 size={14} /> Undo
            </button>
          </div>
          <MotionControls animation={animation} disabled={!view.can_change_motion}
            lastSpeed={changes.lastSpeed} onChoose={choice => changes.chooseMotion(choice)} />
          {limitation && <p className="mt-3 text-xs text-zinc-400">{limitation}</p>}
          {needsReplacing(view) && (
            <button type="button" disabled={busy} onClick={() => changes.sendWholeStripChange('start_painting', {})}
              className="mt-3 w-full py-2 text-sm font-medium bg-violet-600 enabled:hover:bg-violet-500 rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
              Start painting
            </button>
          )}
        </>
      )}
    </div>
  );
}
