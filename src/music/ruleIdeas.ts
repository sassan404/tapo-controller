import { correctedLightRule, defaultLightRule, LightRule } from './musicChoices';

const idea = (name: string, changed: Partial<LightRule>) => ({ name, rule: correctedLightRule({ ...defaultLightRule(), ...changed }) });
const CENTER = { from_percent: 33, to_percent: 67, mirrored: false };

/** Rules to start from, the most useful first. */
export const RULE_IDEAS: { name: string; rule: LightRule }[] = [
  idea('Flash on the kick', { sound: 'kick', effect: 'flash' }),
  idea('Sparkle on the hi-hat', { sound: 'hi_hat', effect: 'sparkle', smoothness: 50 }),
  idea('Equalizer', { sound: 'bands', effect: 'spectrum', bands: 16 }),
  idea('Fill with the music', { sound: 'volume', effect: 'fill' }),
  idea('New color on each beat', { sound: 'beat', effect: 'next_color', smoothness: 50 }),
  idea('Color wave', { sound: 'beat', effect: 'color_wave', every_beats: 4, fade_milliseconds: 950 }),
  idea('Glow with the voice', { sound: 'melody', effect: 'glow', area: CENTER }),
  idea('Burst on the drop', { sound: 'drop', effect: 'ripple', speed: 45, tail: 20 }),
];
