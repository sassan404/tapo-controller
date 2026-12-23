import { useEffect, useRef, useState } from 'react';
import type { KeyboardEvent, PointerEvent } from 'react';
import { listen } from '@tauri-apps/api/event';
import type { SoundSource } from './SoundMeter';

interface GraphStep {
  strength: number;
  needed: number;
  is_beat: boolean;
}

/** What the graph can show, in the order that sound_listener.rs sends the graphs. */
export const GRAPH_LABELS = {
  beat: 'Beats', kick: 'Kick', snare: 'Snare', hi_hat: 'Hi-hat', bass: 'Bass hits', middle: 'Middle hits', high: 'High hits', own: 'My range',
} as const;
export type GraphKind = keyof typeof GRAPH_LABELS;
const GRAPH_ORDER = Object.keys(GRAPH_LABELS) as GraphKind[];

interface SoundEvent {
  source: SoundSource;
  steps: GraphStep[][];
  step_milliseconds: number;
}

interface GraphPoint extends GraphStep {
  time: number;
}

const GRAPH_SECONDS = 6;
const LOWEST_STRENGTH = 0.5;
const HIGHEST_STRENGTH = 16;
const LOWEST_THRESHOLD = 1.5;
const HIGHEST_THRESHOLD = 12;
const TOP_PADDING = 12;
const BOTTOM_PADDING = 12;
const HIT_DISTANCE = 18;
const FALLBACK_STEP_MILLISECONDS = 10.67;

function verticalForStrength(strength: number, height: number): number {
  const top = TOP_PADDING;
  const bottom = height - BOTTOM_PADDING;
  const clamped = Math.min(HIGHEST_STRENGTH, Math.max(LOWEST_STRENGTH, strength));
  const share = Math.log(clamped / LOWEST_STRENGTH) / Math.log(HIGHEST_STRENGTH / LOWEST_STRENGTH);
  return bottom - share * (bottom - top);
}

function strengthAtVertical(vertical: number, height: number): number {
  const top = TOP_PADDING;
  const bottom = height - BOTTOM_PADDING;
  const share = Math.min(1, Math.max(0, (bottom - vertical) / (bottom - top)));
  return LOWEST_STRENGTH * Math.pow(HIGHEST_STRENGTH / LOWEST_STRENGTH, share);
}

function thresholdAtVertical(vertical: number, height: number): number {
  const threshold = Math.min(HIGHEST_THRESHOLD, Math.max(LOWEST_THRESHOLD, strengthAtVertical(vertical, height)));
  return Math.round(threshold * 10) / 10;
}

function sourceKey(source: SoundSource): string {
  return source.kind === 'room' ? `room:${source.microphone_id ?? ''}` : 'this_computer';
}

function stepTime(now: number, stepMilliseconds: number, steps: GraphStep[]): GraphPoint[] {
  const step = stepMilliseconds > 0 ? stepMilliseconds : FALLBACK_STEP_MILLISECONDS;
  return steps.map((item, index) => ({
    ...item,
    time: now - (steps.length - 1 - index) * step,
  }));
}

/** The live graph of one kind of sound. It keeps the points in a ref and draws at about 20 frames per second. */
export function BeatGraph({ kind, threshold, onThresholdChange }: {
  kind: GraphKind;
  /** Null while the app sets the line itself. */
  threshold: number | null;
  onThresholdChange: (threshold: number) => void;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const slider = useRef<HTMLDivElement>(null);
  const points = useRef<GraphPoint[]>([]);
  const dragging = useRef(false);
  const lineRef = useRef(threshold);
  lineRef.current = threshold;
  const changeRef = useRef(onThresholdChange);
  changeRef.current = onThresholdChange;
  const [autoValue, setAutoValue] = useState(2.0);
  const autoValueRef = useRef(2.0);
  const sliderValue = threshold ?? Math.round(Math.min(HIGHEST_THRESHOLD, Math.max(LOWEST_THRESHOLD, autoValue)) * 10) / 10;

  useEffect(() => {
    points.current = [];
    // The listener of the last kind can still get an event while it is being removed
    let isCurrent = true;
    let currentSource: string | null = null;
    const levelsListening = listen<SoundEvent>('sound-levels', event => {
      if (!isCurrent) return;
      const key = sourceKey(event.payload.source);
      if (key !== currentSource) {
        currentSource = key;
        points.current = [];
        autoValueRef.current = 2.0;
        setAutoValue(2.0);
      }
      const steps = event.payload.steps.map(graphs => graphs[GRAPH_ORDER.indexOf(kind)]);
      if (steps.length === 0) return;
      const now = performance.now();
      points.current.push(...stepTime(now, event.payload.step_milliseconds, steps));
      const cutoff = now - GRAPH_SECONDS * 1000 - 1000;
      while (points.current.length > 0 && points.current[0].time < cutoff) points.current.shift();
      const needed = Math.min(HIGHEST_THRESHOLD, Math.max(LOWEST_THRESHOLD, steps[steps.length - 1].needed));
      if (Math.abs(needed - autoValueRef.current) >= 0.05) {
        autoValueRef.current = needed;
        setAutoValue(needed);
      }
    });
    const stoppedListening = listen('sound-stopped', () => {
      if (!isCurrent) return;
      currentSource = null;
      points.current = [];
      autoValueRef.current = 2.0;
      setAutoValue(2.0);
    });
    return () => {
      isCurrent = false;
      levelsListening.then(stopListening => stopListening());
      stoppedListening.then(stopListening => stopListening());
    };
  }, [kind]);

  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    let frame = 0;
    let lastDraw = -Infinity;
    const draw = (time: number) => {
      frame = requestAnimationFrame(draw);
      if (time - lastDraw < 45) return;
      lastDraw = time;
      const width = element.clientWidth;
      const height = element.clientHeight;
      if (width === 0 || height === 0) return;
      const ratio = window.devicePixelRatio || 1;
      const pixelWidth = Math.round(width * ratio);
      const pixelHeight = Math.round(height * ratio);
      if (element.width !== pixelWidth || element.height !== pixelHeight) {
        element.width = pixelWidth;
        element.height = pixelHeight;
      }
      const context = element.getContext('2d');
      if (!context) return;
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, width, height);

      const now = performance.now();
      const startTime = now - GRAPH_SECONDS * 1000;
      while (points.current.length > 0 && points.current[0].time < startTime - 1000) points.current.shift();
      const visible = points.current.filter(point => point.time >= startTime && point.time <= now);
      const horizontalAt = (time: number) => ((time - startTime) / (GRAPH_SECONDS * 1000)) * width;
      const bottom = height - BOTTOM_PADDING;
      const top = TOP_PADDING;

      context.strokeStyle = 'rgba(113, 113, 122, 0.2)';
      context.lineWidth = 1;
      for (const strength of [LOWEST_STRENGTH, 2, 4, 8, HIGHEST_STRENGTH]) {
        const vertical = verticalForStrength(strength, height);
        context.beginPath();
        context.moveTo(0, vertical);
        context.lineTo(width, vertical);
        context.stroke();
      }

      if (visible.length > 0) {
        context.beginPath();
        visible.forEach((point, index) => {
          const horizontal = horizontalAt(point.time);
          const vertical = verticalForStrength(point.strength, height);
          if (index === 0) context.moveTo(horizontal, bottom);
          context.lineTo(horizontal, vertical);
        });
        context.lineTo(horizontalAt(visible[visible.length - 1].time), bottom);
        context.closePath();
        context.fillStyle = 'rgba(139, 92, 246, 0.28)';
        context.fill();

        context.beginPath();
        visible.forEach((point, index) => {
          const horizontal = horizontalAt(point.time);
          const vertical = verticalForStrength(point.strength, height);
          if (index === 0) context.moveTo(horizontal, vertical);
          else context.lineTo(horizontal, vertical);
        });
        context.strokeStyle = 'rgb(167, 139, 250)';
        context.lineWidth = 1.5;
        context.setLineDash([]);
        context.stroke();
      }

      const currentLine = lineRef.current;
      context.strokeStyle = 'rgb(251, 191, 36)';
      context.lineWidth = 2;
      if (currentLine !== null) {
        const vertical = verticalForStrength(currentLine, height);
        context.setLineDash([]);
        context.beginPath();
        context.moveTo(0, vertical);
        context.lineTo(width, vertical);
        context.stroke();
      } else {
        context.setLineDash([5, 4]);
        context.beginPath();
        if (visible.length > 0) {
          visible.forEach((point, index) => {
            const horizontal = horizontalAt(point.time);
            const vertical = verticalForStrength(point.needed, height);
            if (index === 0) context.moveTo(horizontal, vertical);
            else context.lineTo(horizontal, vertical);
          });
        } else {
          const vertical = verticalForStrength(2.0, height);
          context.moveTo(0, vertical);
          context.lineTo(width, vertical);
        }
        context.stroke();
        context.setLineDash([]);
      }

      for (const point of visible) {
        if (!point.is_beat) continue;
        const horizontal = horizontalAt(point.time);
        const vertical = verticalForStrength(point.strength, height);
        context.beginPath();
        context.arc(horizontal, Math.min(bottom, Math.max(top, vertical)), 4, 0, Math.PI * 2);
        context.fillStyle = 'rgb(251, 191, 36)';
        context.fill();
        context.strokeStyle = 'rgb(69, 26, 3)';
        context.lineWidth = 1.5;
        context.stroke();
      }
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, []);

  const lineStrengthAt = (horizontal: number, width: number): number => {
    if (lineRef.current !== null) return lineRef.current;
    const now = performance.now();
    const startTime = now - GRAPH_SECONDS * 1000;
    const time = startTime + (Math.min(1, Math.max(0, horizontal / width))) * GRAPH_SECONDS * 1000;
    let closest: GraphPoint | null = null;
    for (const point of points.current) {
      if (closest === null || Math.abs(point.time - time) < Math.abs(closest.time - time)) closest = point;
    }
    return closest ? closest.needed : 2.0;
  };

  const localPosition = (event: PointerEvent<HTMLDivElement>) => {
    const rect = event.currentTarget.getBoundingClientRect();
    return {
      horizontal: event.clientX - rect.left,
      vertical: event.clientY - rect.top,
      width: rect.width,
      height: rect.height,
    };
  };

  const startDrag = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 && event.pointerType === 'mouse') return;
    const { horizontal, vertical, width, height } = localPosition(event);
    const lineVertical = verticalForStrength(lineStrengthAt(horizontal, width), height);
    if (Math.abs(vertical - lineVertical) > HIT_DISTANCE) return;
    event.preventDefault();
    event.currentTarget.focus();
    event.currentTarget.setPointerCapture(event.pointerId);
    dragging.current = true;
  };

  const continueDrag = (event: PointerEvent<HTMLDivElement>) => {
    if (!dragging.current) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const vertical = event.clientY - rect.top;
    changeRef.current(thresholdAtVertical(vertical, rect.height));
  };

  const endDrag = (event: PointerEvent<HTMLDivElement>) => {
    if (!dragging.current) return;
    dragging.current = false;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId);
  };

  const changeBy = (amount: number) => {
    const base = threshold ?? sliderValue;
    const next = Math.round(Math.min(HIGHEST_THRESHOLD, Math.max(LOWEST_THRESHOLD, base + amount)) * 10) / 10;
    if (next !== base) changeRef.current(next);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    switch (event.key) {
      case 'ArrowUp':
      case 'ArrowRight':
        event.preventDefault();
        changeBy(0.1);
        break;
      case 'ArrowDown':
      case 'ArrowLeft':
        event.preventDefault();
        changeBy(-0.1);
        break;
      case 'PageUp':
        event.preventDefault();
        changeBy(1);
        break;
      case 'PageDown':
        event.preventDefault();
        changeBy(-1);
        break;
      case 'Home':
        event.preventDefault();
        changeRef.current(LOWEST_THRESHOLD);
        break;
      case 'End':
        event.preventDefault();
        changeRef.current(HIGHEST_THRESHOLD);
        break;
      default:
        break;
    }
  };

  return (
    <div className="relative">
      <canvas ref={canvas} aria-hidden="true" className="block w-full h-44 rounded-lg bg-zinc-950" />
      <div ref={slider} role="slider" tabIndex={0}
        aria-label={`${GRAPH_LABELS[kind]} threshold`}
        aria-valuemin={LOWEST_THRESHOLD}
        aria-valuemax={HIGHEST_THRESHOLD}
        aria-valuenow={sliderValue}
        aria-valuetext={`${sliderValue.toFixed(1)}x`}
        onPointerDown={startDrag}
        onPointerMove={continueDrag}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onKeyDown={onKeyDown}
        className="absolute inset-0 touch-none rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-violet-500" />
      <span className="pointer-events-none absolute top-2 right-2 px-1.5 py-0.5 text-xs font-medium tabular-nums rounded bg-zinc-900/80 text-amber-300">
        {sliderValue.toFixed(1)}x
      </span>
      <span className="pointer-events-none absolute top-2 left-2 text-[10px] text-zinc-500">16x</span>
      <span className="pointer-events-none absolute bottom-2 left-2 text-[10px] text-zinc-500">0.5x</span>
    </div>
  );
}
