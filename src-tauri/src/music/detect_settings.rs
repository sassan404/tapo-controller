//! What the app looks for in the sound, as the user sets it.
use serde::{Deserialize, Serialize};

use super::beat_detection::{BeatLine, HIGHEST_THRESHOLD, LOWEST_THRESHOLD};
use super::music_rules::RuleRanges;
use super::note_analysis::{DetectedKey, NOTE_CLARITY};

pub const DEFAULT_HIT_THRESHOLD: f32 = 3.0;
pub const DEFAULT_HIT_GAP_MILLISECONDS: u16 = 150;
const LOWEST_HIT_GAP_MILLISECONDS: u16 = 50;
const HIGHEST_HIT_GAP_MILLISECONDS: u16 = 1000;
const LOWEST_NOTE_CLARITY: f32 = 0.1;
const HIGHEST_NOTE_CLARITY: f32 = 0.8;
const DEFAULT_SECTION_SENSITIVITY: f32 = 0.5;

pub const DEFAULT_BEATS_PER_BAR: u8 = 4;
pub const DEFAULT_BEAT_SENSITIVITY: f32 = 0.5;
const LOWEST_TEMPO: f32 = 40.0;
const HIGHEST_TEMPO: f32 = 220.0;
const LOWEST_FREQUENCY: u16 = 20;
const HIGHEST_FREQUENCY: u16 = 16_000;
/// The upper end of a range is at least this many times its lower end.
const NARROWEST_RANGE: f32 = 1.25;
const DEFAULT_PAUSE_MILLISECONDS: u16 = 400;
const DEFAULT_JUMP_SENSITIVITY: f32 = 0.5;

/// The semitones of the major and the natural minor scale above the tonic.
const MAJOR_SCALE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const MINOR_SCALE: [u8; 7] = [0, 2, 3, 5, 7, 8, 10];

/// One drum that is looked for.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct DrumChoice {
    pub enabled: bool,
    /// How much it must stand out from the sound around it, like the hit strength.
    pub threshold: f32,
}

impl Default for DrumChoice {
    fn default() -> Self {
        Self { enabled: true, threshold: DEFAULT_HIT_THRESHOLD }
    }
}

/// Corrects a tempo that was found at half or twice its speed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TempoSpeed {
    Half,
    #[default]
    AsFound,
    Double,
}

/// A part of the sound that the user picks, from low to high.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct OwnRange {
    /// In Hz.
    pub lowest: u16,
    pub highest: u16,
    /// How much a hit must stand out, like the hit strength.
    pub threshold: f32,
}

impl Default for OwnRange {
    /// The deep bass.
    fn default() -> Self {
        Self { lowest: 40, highest: 120, threshold: DEFAULT_HIT_THRESHOLD }
    }
}

impl OwnRange {
    fn corrected(self) -> Self {
        let (lowest, highest) = (self.lowest.min(self.highest), self.lowest.max(self.highest));
        let lowest = lowest.clamp(LOWEST_FREQUENCY, (f32::from(HIGHEST_FREQUENCY) / NARROWEST_RANGE) as u16);
        let least_highest = (f32::from(lowest) * NARROWEST_RANGE).ceil() as u16;
        Self {
            lowest,
            highest: highest.clamp(least_highest, HIGHEST_FREQUENCY),
            threshold: corrected_hit_threshold(self.threshold),
        }
    }
}

/// A part of the sound that one rule follows, in Hz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct SoundRange {
    pub lowest: u16,
    pub highest: u16,
}

impl SoundRange {
    pub fn corrected(self) -> Self {
        let OwnRange { lowest, highest, .. } = OwnRange { lowest: self.lowest, highest: self.highest, ..OwnRange::default() }.corrected();
        Self { lowest, highest }
    }
}

/// Settings made before these existed get the defaults, which detect as the app did then.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct DetectSettings {
    pub kick: DrumChoice,
    pub snare: DrumChoice,
    pub hi_hat: DrumChoice,
    /// At least this long between two hits of the same kind.
    pub hit_gap_milliseconds: u16,
    /// Which notes count, C first.
    pub notes: [bool; 12],
    /// From 0 to 1, how far a note must stand out from the others.
    pub note_clarity: f32,
    /// The key that the user set, or `None` to find it.
    pub key: Option<DetectedKey>,
    /// Ignore the notes outside the key.
    pub only_key_notes: bool,
    /// From 0 to 1. Higher finds smaller build-ups, breaks and drops.
    pub section_sensitivity: f32,
    /// From 0 (only strong beats) to 1 (soft ones too), while the app finds the beats itself.
    pub beat_sensitivity: f32,
    pub tempo_speed: TempoSpeed,
    /// The beats per minute that the user tapped, or `None` to find the tempo.
    pub own_tempo: Option<f32>,
    /// 3 or 4.
    pub beats_per_bar: u8,
    pub own_range: OwnRange,
    /// How long the music has to stop for a pause.
    pub pause_milliseconds: u16,
    /// Whether the lights go out in a pause.
    pub dark_in_pauses: bool,
    /// From 0 to 1. Higher finds smaller jumps in the volume.
    pub jump_sensitivity: f32,
}

impl Default for DetectSettings {
    fn default() -> Self {
        Self {
            kick: DrumChoice::default(),
            snare: DrumChoice::default(),
            hi_hat: DrumChoice::default(),
            hit_gap_milliseconds: DEFAULT_HIT_GAP_MILLISECONDS,
            notes: [true; 12],
            note_clarity: NOTE_CLARITY,
            key: None,
            only_key_notes: false,
            section_sensitivity: DEFAULT_SECTION_SENSITIVITY,
            beat_sensitivity: DEFAULT_BEAT_SENSITIVITY,
            tempo_speed: TempoSpeed::AsFound,
            own_tempo: None,
            beats_per_bar: DEFAULT_BEATS_PER_BAR,
            own_range: OwnRange::default(),
            pause_milliseconds: DEFAULT_PAUSE_MILLISECONDS,
            dark_in_pauses: false,
            jump_sensitivity: DEFAULT_JUMP_SENSITIVITY,
        }
    }
}

/// Limits a hit threshold and rounds it to the steps of its slider.
pub fn corrected_hit_threshold(value: f32) -> f32 {
    if value.is_finite() {
        (value.clamp(LOWEST_THRESHOLD, HIGHEST_THRESHOLD) * 10.0).round() / 10.0
    } else {
        DEFAULT_HIT_THRESHOLD
    }
}

impl DetectSettings {
    pub fn corrected(self) -> Self {
        let drum = |choice: DrumChoice| DrumChoice { threshold: corrected_hit_threshold(choice.threshold), ..choice };
        let finite = |value: f32, lowest: f32, highest: f32, fallback: f32| {
            if value.is_finite() { value.clamp(lowest, highest) } else { fallback }
        };
        Self {
            kick: drum(self.kick),
            snare: drum(self.snare),
            hi_hat: drum(self.hi_hat),
            hit_gap_milliseconds: self.hit_gap_milliseconds.clamp(LOWEST_HIT_GAP_MILLISECONDS, HIGHEST_HIT_GAP_MILLISECONDS),
            notes: if self.notes.contains(&true) { self.notes } else { [true; 12] },
            note_clarity: finite(self.note_clarity, LOWEST_NOTE_CLARITY, HIGHEST_NOTE_CLARITY, NOTE_CLARITY),
            key: self.key.map(|key| DetectedKey { tonic: key.tonic % 12, ..key }),
            only_key_notes: self.only_key_notes,
            section_sensitivity: finite(self.section_sensitivity, 0.0, 1.0, DEFAULT_SECTION_SENSITIVITY),
            beat_sensitivity: finite(self.beat_sensitivity, 0.0, 1.0, DEFAULT_BEAT_SENSITIVITY),
            tempo_speed: self.tempo_speed,
            own_tempo: self.own_tempo.filter(|tempo| tempo.is_finite()).map(|tempo| tempo.clamp(LOWEST_TEMPO, HIGHEST_TEMPO)),
            beats_per_bar: if self.beats_per_bar == 3 { 3 } else { DEFAULT_BEATS_PER_BAR },
            own_range: self.own_range.corrected(),
            pause_milliseconds: self.pause_milliseconds.clamp(200, 3000),
            dark_in_pauses: self.dark_in_pauses,
            jump_sensitivity: finite(self.jump_sensitivity, 0.0, 1.0, DEFAULT_JUMP_SENSITIVITY),
        }
    }

    /// Which notes count while the music is in this key.
    pub fn allowed_notes(&self, key: Option<DetectedKey>) -> [bool; 12] {
        let Some(key) = key.filter(|_| self.only_key_notes) else { return self.notes };
        let scale = if key.minor { MINOR_SCALE } else { MAJOR_SCALE };
        std::array::from_fn(|note| self.notes[note] && scale.contains(&((note as u8 + 12 - key.tonic % 12) % 12)))
    }
}

/// Everything that changes how the sound is analyzed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListenSettings {
    pub beat_line: Option<BeatLine>,
    pub hit_threshold: f32,
    pub drum_beats: bool,
    pub detect: DetectSettings,
    pub rule_ranges: RuleRanges,
}

impl Default for ListenSettings {
    fn default() -> Self {
        Self { beat_line: None, hit_threshold: DEFAULT_HIT_THRESHOLD, drum_beats: false, detect: DetectSettings::default(), rule_ranges: RuleRanges::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_settings_get_the_defaults_and_wrong_ones_are_limited() {
        let old: DetectSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(old, DetectSettings::default());
        assert_eq!(old.corrected(), old, "the defaults are valid");
        let part: DetectSettings = serde_json::from_str(r#"{"kick":{"enabled":false}}"#).unwrap();
        assert_eq!(part.kick, DrumChoice { enabled: false, threshold: 3.0 });

        let wrong = DetectSettings {
            snare: DrumChoice { enabled: true, threshold: 99.0 },
            hit_gap_milliseconds: 1,
            notes: [false; 12],
            note_clarity: f32::NAN,
            key: Some(DetectedKey { tonic: 14, minor: true }),
            section_sensitivity: 7.0,
            ..Default::default()
        }.corrected();
        assert_eq!((wrong.snare.threshold, wrong.hit_gap_milliseconds, wrong.notes), (12.0, 50, [true; 12]));
        assert_eq!((wrong.note_clarity, wrong.section_sensitivity), (NOTE_CLARITY, 1.0));
        assert_eq!(wrong.key.unwrap().tonic, 2);

        let wrong = DetectSettings {
            own_tempo: Some(900.0),
            beats_per_bar: 9,
            own_range: OwnRange { lowest: 60_000, highest: 5, threshold: 0.0 },
            pause_milliseconds: 0,
            jump_sensitivity: f32::NAN,
            beat_sensitivity: 7.0,
            ..Default::default()
        }.corrected();
        assert_eq!((wrong.own_tempo, wrong.beats_per_bar, wrong.pause_milliseconds, wrong.jump_sensitivity), (Some(220.0), 4, 200, 0.5));
        assert_eq!(wrong.beat_sensitivity, 1.0);
        assert_eq!(wrong.own_range, OwnRange { lowest: 20, highest: 16_000, threshold: 1.5 }, "the ends are put in order");
        let narrow = OwnRange { lowest: 100, highest: 101, threshold: 3.0 }.corrected();
        assert_eq!((narrow.lowest, narrow.highest), (100, 125));
        let top = OwnRange { lowest: 16_000, highest: 16_000, threshold: 3.0 }.corrected();
        assert_eq!((top.lowest, top.highest), (12_800, 16_000));
    }

    #[test]
    fn only_the_notes_of_the_key_count_when_the_user_wants_that() {
        let c_major = Some(DetectedKey { tonic: 0, minor: false });
        let all = DetectSettings::default();
        assert_eq!(all.allowed_notes(c_major), [true; 12]);
        let in_key = DetectSettings { only_key_notes: true, ..all };
        assert_eq!(in_key.allowed_notes(None), [true; 12], "no key is known yet");
        let white_keys = [true, false, true, false, true, true, false, true, false, true, false, true];
        assert_eq!(in_key.allowed_notes(c_major), white_keys);
        assert_eq!(in_key.allowed_notes(Some(DetectedKey { tonic: 9, minor: true })), white_keys, "A minor has the same notes");
    }
}
