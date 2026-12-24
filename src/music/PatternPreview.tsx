import { useEffect, useRef } from 'react';
import type { SegmentColor } from '../segmentAnimation';
import type { LightRule, MusicStyle } from './musicChoices';
import { DEFAULT_PALETTE_COLORS, paletteSwatchStyle } from './paletteColors';
import { PREVIEW_LIGHTS, PreviewLight, previewLights, previewRule, previewRules, PreviewSettings } from './previewLights';

/** Enough to look smooth, and light work while the app also plays the strip. */
const FRAME_MILLISECONDS = 50;
/** A moment at which every pattern shows what it does, for users who want no movement. */
const STILL_SECONDS = 1.32;

/** Shows a pattern with a made-up song, also while no music plays. */
export function PatternPreview({ style, settings, colors }: { style: MusicStyle; settings: PreviewSettings; colors: SegmentColor[] }) {
  return <MovingStrip colors={colors} lightsAt={(colorCount, seconds) => previewLights(style, settings, colorCount, seconds)} />;
}

/** Shows what one rule does alone, in the same way. */
export function RulePreview({ rule, colors }: { rule: LightRule; colors: SegmentColor[] }) {
  return <MovingStrip colors={colors} lightsAt={(colorCount, seconds) => previewRule(rule, colorCount, seconds)} />;
}

/** Shows what several rules do together. */
export function RulesPreview({ rules, colors }: { rules: LightRule[]; colors: SegmentColor[] }) {
  return <MovingStrip colors={colors} lightsAt={(colorCount, seconds) => previewRules(rules, colorCount, seconds)} />;
}

function MovingStrip({ colors, lightsAt }: {
  /** Empty while they are unknown. */
  colors: SegmentColor[];
  lightsAt: (colorCount: number, seconds: number) => PreviewLight[];
}) {
  const strip = useRef<HTMLSpanElement>(null);
  const shown = useRef({ colors, lightsAt });
  shown.current = { colors, lightsAt };

  useEffect(() => {
    const element = strip.current;
    if (!element) return;
    const lights = Array.from(element.children) as HTMLElement[];
    const draw = (seconds: number) => {
      const current = shown.current;
      const palette = (current.colors.length > 0 ? current.colors : DEFAULT_PALETTE_COLORS).map(color => paletteSwatchStyle(color).backgroundColor);
      current.lightsAt(palette.length, seconds).forEach(({ color, level }, position) => {
        lights[position].style.backgroundColor = color === 'white' ? '#fff' : palette[color];
        lights[position].style.opacity = level.toFixed(2);
      });
    };
    draw(STILL_SECONDS);

    const wantsStill = window.matchMedia('(prefers-reduced-motion: reduce)');
    let request = 0;
    let lastDrawn = 0;
    let isVisible = false;
    const next = (now: number) => {
      if (now - lastDrawn >= FRAME_MILLISECONDS) {
        lastDrawn = now;
        draw(now / 1000);
      }
      request = requestAnimationFrame(next);
    };
    const update = () => {
      cancelAnimationFrame(request);
      if (isVisible && !wantsStill.matches) request = requestAnimationFrame(next);
      else draw(STILL_SECONDS);
    };
    const observer = new IntersectionObserver(entries => {
      isVisible = entries[entries.length - 1].isIntersecting;
      update();
    });
    observer.observe(element);
    wantsStill.addEventListener('change', update);
    return () => {
      cancelAnimationFrame(request);
      observer.disconnect();
      wantsStill.removeEventListener('change', update);
    };
  }, []);

  return (
    <span ref={strip} aria-hidden="true" className="flex h-2.5 w-full overflow-hidden rounded-full bg-black">
      {Array.from({ length: PREVIEW_LIGHTS }, (_, position) => <span key={position} className="flex-1" />)}
    </span>
  );
}
