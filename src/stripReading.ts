import { useEffect, useRef, useState } from 'react';
import { invoke } from './invoke';
import { useLiveFrames, useLiveOutput } from './music/liveOutput';
import type { SceneDescription } from './sceneDescriptions';
import { canAnimate, SegmentAnimation, SegmentColor } from './segmentAnimation';
import { Brush, getStripChanges } from './stripChanges';

export interface SegmentView {
  segment_count: number;
  segments: SegmentColor[];
  source: 'off' | 'segment_effect_rule' | 'lighting_effect' | 'solid';
  brightness: number;
  effect_id: string | null;
  animated: boolean;
  animation: SegmentAnimation | null;
  /** The unscaled color of each segment, or null when the strip cannot be painted. */
  design: Brush[] | null;
  can_change_motion: boolean;
  save_problem: string | null;
}

/** Made by strip_looks.rs, as are the condition and the answer below. */
export interface StripLook {
  name: string;
  description: SceneDescription;
  detail: string | null;
  app_need: string;
}

export interface StripCondition {
  kind: 'off' | 'unreachable' | 'login_refused';
  name: string;
  explanation: string;
}

interface NowOnStrip {
  view: SegmentView | null;
  look: StripLook | null;
  lit_segments: SegmentColor[] | null;
  condition: StripCondition | null;
  own_color: [hue: number, saturation: number] | null;
  drawn_by_app: boolean;
}

const REFRESH_DELAY_MILLISECONDS = 2000;
const NOTHING_READ: Omit<NowOnStrip, 'drawn_by_app'> = { view: null, look: null, lit_segments: null, condition: null, own_color: null };

/** Scales a color as `scaled_color` does in segments.rs. */
export function scaledColor({ hue, saturation, brightness }: Brush, overallBrightness: number): SegmentColor {
  const scaledBrightness = Math.max(1, Math.floor((brightness * overallBrightness) / 100));
  return { hue, saturation, brightness: brightness === 0 ? 0 : scaledBrightness };
}

/**
 * Keeps up with what is on the strip: it reads the strip, or follows the frames while the app draws.
 * Use it once per strip and share the result, as each use reads the strip.
 */
export function useStripReading(ip: string, { initialBrightness, onPowerRead, onLoginRefused }: {
  initialBrightness: number;
  onPowerRead: (isOn: boolean) => void;
  onLoginRefused: () => void;
}) {
  // After a failed read, it keeps the last known look
  const [reading, setReading] = useState(NOTHING_READ);
  /** The newest overall brightness, also when the strip does not have it yet. */
  const [brightness, setBrightness] = useState(initialBrightness);
  const changes = getStripChanges(ip);
  const [changesState, setChangesState] = useState(() => changes.getState());
  const live = useLiveOutput(ip);
  const frameCount = useRef(0);
  const { busy } = changesState;

  useEffect(() => changes.subscribe(setChangesState), [changes]);

  const showFrame = (view: SegmentView) => {
    setReading(current => ({ ...current, view, lit_segments: null }));
    // An older frame must not move the slider back while it is dragged
    if (!changes.getState().busy) setBrightness(view.brightness);
    onPowerRead(true);
  };

  useLiveFrames<SegmentView>(ip, view => {
    frameCount.current += 1;
    showFrame(view);
  });

  // Kept after the output ends, until the strip has been read
  useEffect(() => {
    if (live.running) setReading(current => ({ ...current, look: live.look ?? current.look, condition: live.condition }));
  }, [live.running, live.look, live.condition]);

  // Changes stop the reads, which also ignores a running one, and then start them again.
  // While the app draws, one read is enough: it returns the last frame, and the next ones follow.
  useEffect(() => {
    if (busy) return;
    let stopped = false;
    let isReading = false;
    let nextRead: ReturnType<typeof setTimeout> | undefined;

    const read = async () => {
      if (isReading || document.hidden) return;
      clearTimeout(nextRead);
      isReading = true;
      const frameCountBefore = frameCount.current;
      try {
        const now = await invoke<NowOnStrip>('now_on_strip', { ip });
        // A change that has just started may not have stopped this effect yet
        if (stopped || changes.getState().busy) return;
        if (now.drawn_by_app) {
          if (now.view && frameCount.current === frameCountBefore) showFrame(now.view);
        } else if (now.view) {
          setReading(now);
          changes.confirmRead(now.view);
          setBrightness(now.view.brightness);
          onPowerRead(now.view.source !== 'off');
        } else {
          setReading(current => ({ ...current, condition: now.condition }));
          if (now.condition?.kind === 'login_refused') onLoginRefused();
        }
      } catch {
        // Already in the log, and tried again below
      } finally {
        isReading = false;
      }
      if (!stopped && !live.running) nextRead = setTimeout(read, REFRESH_DELAY_MILLISECONDS);
    };

    read();
    document.addEventListener('visibilitychange', read);
    return () => {
      stopped = true;
      clearTimeout(nextRead);
      document.removeEventListener('visibilitychange', read);
    };
  }, [ip, busy, live.running]);

  const { view, condition } = reading;
  const { unconfirmed, unconfirmedMotion } = changesState;
  const hasUnconfirmed = unconfirmed.size > 0 || unconfirmedMotion !== null;
  // The design also replaces the unpainted segments, as painting turns a white strip into colors
  const segments = hasUnconfirmed && view?.design
    ? view.design.map((color, position) => scaledColor(unconfirmed.get(position) ?? color, brightness))
    : view?.segments ?? null;

  let animation = view?.animation ?? null;
  let isAnimated = view?.animated ?? false;
  if (unconfirmedMotion) {
    isAnimated = unconfirmedMotion.motion !== 'none';
    animation = isAnimated ? { ...unconfirmedMotion, carousel_colors: [] } : null;
  }

  return {
    ...reading,
    brightness,
    live,
    changes,
    changesState,
    hasUnconfirmed,
    /** With the strokes that no read has confirmed yet. */
    segments,
    /** Like the segments, but for a strip that is off, its colors when it is on. */
    knownSegments: reading.lit_segments ?? segments,
    animation,
    isAnimated,
    /** Whether the motion can be shown, which is an estimate. */
    isEstimated: canAnimate(animation) && condition === null,
    changeBrightness: (value: number) => {
      setBrightness(value);
      changes.setBrightness(value);
    },
  };
}

export type StripReading = ReturnType<typeof useStripReading>;
