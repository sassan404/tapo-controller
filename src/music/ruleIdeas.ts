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
  idea('Grow with a held note', { sound: 'held_note', effect: 'patches', count: 2, size: 12 }),
  idea('Burst on the drop', { sound: 'drop', effect: 'ripple', speed: 45, tail: 20 }),
];

/** Rules that work together, each in one of the first three colors. Music looks have the same as Follow the Song. */
export const SONG_RULES: LightRule[] = [
  { sound: 'bass', effect: 'patches', color: { set_color: 0 }, count: 3, size: 10 },
  { sound: 'held_note', effect: 'patches', color: { set_color: 1 }, count: 2, size: 12 },
  { sound: 'beat', effect: 'sparkle', color: { set_color: 2 }, count: 4, size: 3, smoothness: 50, louder_is_brighter: true },
].map(changed => correctedLightRule({ ...defaultLightRule(), ...changed }));
