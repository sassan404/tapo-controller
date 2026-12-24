use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use super::beat_clock::{shortest_recent_gap, BeatClock};
pub use super::beat_clock::{FlashShape, FlashStyle};
pub use super::beat_detection::BeatLine;
use super::color_reaction::{
    apply as apply_reaction, color_change_progress, corrected_beats_per_color, follow_mood_in_palette, notes_as_light,
    dim_by_note, notes_as_light_in_palette, ColorReaction, ReactionMoment,
};
use super::color_sets::{corrected_custom_colors, CUSTOM_COLORS, RANDOM_COLORS};
use super::note_analysis::circle_of_fifths_target;
use super::bass_and_chords::Chord;
use super::detect_settings::{corrected_hit_threshold, DetectSettings, ListenSettings, DEFAULT_BEAT_SENSITIVITY, DEFAULT_HIT_THRESHOLD};
use super::loudness_range::LoudnessRange;
use super::light_touch::{vibrate, ColorEcho, LightNotes, LightTouch};
use super::frame::{keep_short_flashes, Frame};
use super::frame_writer::FrameSource;
use super::live_activity::{ActivityReader, LiveActivity, LiveSource};
use super::music_rules::{LightRule, RuleRanges, RuleSound, MAXIMUM_LIGHT_RULES};
use super::held_notes::HeldNote;
pub use super::music_styles::{TrailSounds, WaveStart};
use super::music_styles::{render, render_rules, HitRange, MusicStyle, StyleHit, StyleMoment, StylePulse, TrailSample, HIT_RANGE_COUNT, TRAIL_COUNT};
use super::sound_analysis::SoundLevels;
use super::sound_input::{SoundInput, SoundSource};
use super::sound_listener::LiveSound;
use crate::segments::{SegmentColor, SegmentState};


/// How fast the lights settle in silence and wake up with music.
const WAKING_SECONDS: f32 = 0.3;
/// How fast the lights go out when the music stops.
const PAUSE_FADE_SECONDS: f32 = 0.15;
const SETTLING_SECONDS: f32 = 2.0;
/// How fast the lights follow a louder and a quieter moment while they go dark and white with the
/// loudness. Slow enough not to flicker with every drum.
const LOUDER_SECONDS: f32 = 0.12;
const QUIETER_SECONDS: f32 = 0.4;
/// How many times louder than the background noise music has to be, at the lowest and highest
/// sensitivity.
const LEAST_SENSITIVE_RATIO: f32 = 4.0;
const MOST_SENSITIVE_RATIO: f32 = 1.3;
/// How fast Flow drifts in silence, and how much faster with loud music, in segments per second.
const CALM_DRIFT_SPEED: f32 = 0.5;
const LIVELY_DRIFT_SPEED: f32 = 6.0;
/// Quiet moments shorter than this on this computer do not dim the lights or lose a beat.
const SILENCE_TOLERANCE_SECONDS: f32 = 0.5;
/// How long the tone and the loudness take to follow the sound for the color reactions.
const TONE_SECONDS: f32 = 0.3;
const LOUDNESS_SECONDS: f32 = 0.5;
const EFFECT_HISTORY_SECONDS: Duration = Duration::from_secs(8);
const TRAIL_SMOOTHING_SECONDS: f32 = 0.4;
/// How long the brightness takes to follow the notes with only the selected colors.
const NOTE_DIMMING_SECONDS: f32 = 0.3;
/// How smoothly colors that are played by hand come and go while a look keeps its older timing.
const DEFAULT_NOTE_SMOOTHNESS: u8 = 30;
/// The strength of a predicted beat is guessed from this many heard ones.
const BEATS_FOR_A_GUESS: usize = 4;
/// A heard beat belongs to a flash that is at most this far away.
const SAME_BEAT: Duration = Duration::from_millis(250);
/// A held note for the Test button.
const TESTED_NOTE: HeldNote = HeldNote { seconds: 60.0, last_seconds: 0.0, since_last: 0.0 };

fn default_beats_per_color() -> u8 { 1 }
fn default_color_amount() -> f32 { 0.7 }
fn default_beats_per_flash() -> u8 { 1 }
fn default_wave_speed() -> u8 { 25 }
fn default_ripple_tail() -> u8 { 12 }
fn default_sparkle_count() -> u8 { 4 }
fn default_hit_threshold() -> f32 { DEFAULT_HIT_THRESHOLD }
fn default_spectrum_bands() -> u8 { 3 }
fn default_true() -> bool { true }

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct MusicSettings {
    pub style: MusicStyle,
    /// A color set from `color_sets`, `STRIP_COLORS`, `CUSTOM_COLORS`, `RANDOM_COLORS` or the key of a saved scene.
    pub colors: String,
    /// The colors of the Custom choice.
    #[serde(default)]
    pub custom_colors: Vec<SegmentColor>,
    /// From 0 to 1. Higher reacts to quieter music, and also to more noise.
    pub sensitivity: f32,
    /// From 0 to 1. Higher makes the lights change more.
    pub strength: f32,
    /// How the colors react to the music.
    #[serde(default)]
    pub color_reaction: ColorReaction,
    /// 1, 2 or 4 pulses between color changes.
    #[serde(default = "default_beats_per_color")]
    pub beats_per_color: u8,
    /// From 0 to 1. Higher makes the colors follow the tone or loudness more.
    #[serde(default = "default_color_amount")]
    pub color_amount: f32,
    /// `None` finds and predicts the beats automatically.
    #[serde(default)]
    pub beat_line: Option<BeatLine>,
    /// `None` keeps the ordinary pulse fade.
    #[serde(default)]
    pub flash_shape: Option<FlashShape>,
    /// From 0 sharp to 100 smooth. `None` keeps the older timing.
    #[serde(default)]
    pub smoothness: Option<u8>,
    /// 1, 2 or 4 beats between flashes, for Pulse.
    #[serde(default = "default_beats_per_flash")]
    pub beats_per_flash: u8,
    #[serde(default, deserialize_with = "super::music_styles::deserialize_wave_start")]
    pub wave_start: WaveStart,
    #[serde(default = "default_wave_speed")]
    pub wave_speed: u8,
    #[serde(default = "default_ripple_tail")]
    pub ripple_tail: u8,
    #[serde(default, deserialize_with = "super::music_styles::deserialize_trail_sounds")]
    pub trail_sounds: TrailSounds,
    #[serde(default = "default_sparkle_count")]
    pub sparkle_count: u8,
    #[serde(default = "default_hit_threshold")]
    pub hit_threshold: f32,
    #[serde(default = "default_spectrum_bands")]
    pub spectrum_bands: u8,
    /// Which drums, notes and parts of a song are looked for.
    #[serde(default)]
    pub detect: DetectSettings,
    /// When on, beats and hits are found from the drums only.
    #[serde(default)]
    pub drum_beats: bool,
    /// Flash beat flashes white. Older looks keep this on.
    #[serde(default = "default_true")]
    pub white_flash: bool,
    /// Tint the colors towards the note's light, and allow note-coloured rules.
    #[serde(default = "default_true")]
    pub note_tint: bool,
    /// Keep the colors to the selected palette: only placement and brightness change.
    #[serde(default)]
    pub strict_colors: bool,
    /// The echo of earlier colors, and vibration.
    #[serde(default)]
    pub touch: LightTouch,
    /// `Some` makes the lights go dark in quiet moments and white in loud ones.
    #[serde(default)]
    pub loudness: Option<LoudnessRange>,
    /// `Some` makes the rules replace the style.
    #[serde(default)]
    pub rules: Option<Vec<LightRule>>,
}

impl MusicSettings {
    /// Limits values that a file changed by hand or an older interface could have.
    pub fn corrected(self) -> Self {
        let finite = |value: f32, fallback: f32| if value.is_finite() { value.clamp(0.0, 1.0) } else { fallback };
        let custom_colors = corrected_custom_colors(self.custom_colors);
        let colors = if self.colors == CUSTOM_COLORS && custom_colors.is_empty() {
            RANDOM_COLORS.to_string()
        } else {
            self.colors
        };
        Self {
            colors,
            custom_colors,
            sensitivity: finite(self.sensitivity, 0.5),
            strength: finite(self.strength, 0.7),
            beats_per_color: corrected_beats_per_color(self.beats_per_color),
            color_amount: finite(self.color_amount, 0.7),
            beat_line: self.beat_line.map(BeatLine::corrected),
            flash_shape: self.flash_shape.map(FlashShape::corrected),
            smoothness: self.smoothness.map(|smoothness| smoothness.min(100)),
            beats_per_flash: match self.beats_per_flash {
                1 | 2 | 4 => self.beats_per_flash,
                _ => 1,
            },
            wave_start: self.wave_start,
            wave_speed: self.wave_speed.clamp(10, 45),
            ripple_tail: self.ripple_tail.clamp(6, 20),
            trail_sounds: self.trail_sounds,
            sparkle_count: self.sparkle_count.clamp(1, 6),
            hit_threshold: corrected_hit_threshold(self.hit_threshold),
            detect: self.detect.corrected(),
            spectrum_bands: match self.spectrum_bands {
                3 | 8 | 16 => self.spectrum_bands,
                _ => default_spectrum_bands(),
            },
            touch: self.touch.corrected(),
            loudness: self.loudness.map(LoudnessRange::corrected),
            rules: self.rules.map(|rules| rules.into_iter().take(MAXIMUM_LIGHT_RULES).map(LightRule::corrected).collect()),
            ..self
        }
    }

    /// The part that changes how the sound is analyzed.
    pub fn listening(&self) -> ListenSettings {
        ListenSettings {
            beat_line: self.beat_line,
            hit_threshold: self.hit_threshold,
            drum_beats: self.drum_beats,
            detect: self.detect,
            rule_ranges: self.rules.as_deref().map(RuleRanges::of).unwrap_or_default(),
        }
    }
}

fn corrected_beats_per_flash(beats_per_flash: u8) -> u8 {
    match beats_per_flash {
        1 | 2 | 4 => beats_per_flash,
        _ => 1,
    }
}

/// What the interface can change while the music plays.
pub struct MusicChoices {
    pub settings: MusicSettings,
    pub palette: Vec<SegmentState>,
    pub input: Arc<SoundInput>,
    /// The rule index that the Test button asked to fire once.
    pub test_light_rule: Option<usize>,
    /// The colors that are played by hand over the music.
    pub notes: LightNotes,
}

/// Turns what the input hears into frames.
pub struct MusicSource {
    pub choices: Arc<Mutex<MusicChoices>>,
    clock: BeatClock,
    last_beat_count: u64,
    presence: f32,
    /// From 1 while music plays to 0 in a pause, if the lights go out then.
    pause_light: f32,
    /// How loud it is, following the sound softly.
    shown_loudness: f32,
    drift: f32,
    last_moment: Option<Instant>,
    silence_seconds: f32,
    last_levels: SoundLevels,
    tone_target: f32,
    loudness_target: f32,
    last_hit_counts: [u64; HIT_RANGE_COUNT],
    next_color_pulses: u64,
    next_color_hits: [u64; HIT_RANGE_COUNT],
    last_hit_times: [Option<std::time::Instant>; HIT_RANGE_COUNT],
    hit_gaps: [VecDeque<Duration>; HIT_RANGE_COUNT],
    hit_intervals: [Option<Duration>; HIT_RANGE_COUNT],
    style_pulses: VecDeque<StylePulse>,
    style_hits: VecDeque<StyleHit>,
    /// The newest last.
    beat_strengths: VecDeque<f32>,
    wandered_seconds: f32,
    trails: [TrailHistory; TRAIL_COUNT],
    pending_test_rule: Option<usize>,
    test_level: Option<TestLevel>,
    echo: ColorEcho,
    /// Trembling starts here.
    started_at: Instant,
    /// How strongly each note counts for the brightness, following the notes softly.
    note_weights: [f32; 12],
}

#[derive(Clone, Copy)]
struct TestLevel {
    sound: RuleSound,
    until: Instant,
}

#[derive(Default)]
struct TrailHistory {
    smoothed: f32,
    last_at: Option<Instant>,
    recent: VecDeque<(Instant, f32)>,
    samples: VecDeque<TrailSample>,
}

impl TrailHistory {
    fn push(&mut self, at: Instant, heard: f32) {
        let elapsed = self.last_at.map_or(0.13, |last| at.saturating_duration_since(last).as_secs_f32()).min(0.5);
        self.smoothed += (heard.clamp(0.0, 1.0) - self.smoothed) * (1.0 - (-elapsed / TRAIL_SMOOTHING_SECONDS).exp());
        self.last_at = Some(at);
        self.recent.push_back((at, self.smoothed));
        while self.recent.front().is_some_and(|(time, _)| at.saturating_duration_since(*time) > Duration::from_secs(4)) {
            self.recent.pop_front();
        }
        while self.recent.len() > 256 {
            self.recent.pop_front();
        }
        let lowest = self.recent.iter().map(|(_, level)| *level).fold(f32::MAX, f32::min);
        let highest = self.recent.iter().map(|(_, level)| *level).fold(0.0f32, f32::max);
        let range = (highest - lowest).max(highest * 0.3);
        let level = if self.smoothed < 0.001 {
            0.0
        } else {
            ((self.smoothed - (highest - range)) / range.max(f32::EPSILON)).clamp(0.0, 1.0)
        };
        self.samples.push_back(TrailSample { at, level });
        while self.samples.front().is_some_and(|sample| at.saturating_duration_since(sample.at) > EFFECT_HISTORY_SECONDS) {
            self.samples.pop_front();
        }
        while self.samples.len() > 128 {
            self.samples.pop_front();
        }
    }
}

impl MusicSource {
    pub fn new(choices: Arc<Mutex<MusicChoices>>) -> Self {
        Self {
            choices,
            clock: BeatClock::default(),
            last_beat_count: 0,
            presence: 0.0,
            pause_light: 1.0,
            shown_loudness: 0.0,
            drift: 0.0,
            last_moment: None,
            silence_seconds: SILENCE_TOLERANCE_SECONDS,
            last_levels: SoundLevels::default(),
            tone_target: 0.0,
            loudness_target: 0.0,
            last_hit_counts: [0; HIT_RANGE_COUNT],
            next_color_pulses: 0,
            next_color_hits: [0; HIT_RANGE_COUNT],
            last_hit_times: [None; HIT_RANGE_COUNT],
            hit_gaps: Default::default(),
            hit_intervals: [None; HIT_RANGE_COUNT],
            style_pulses: VecDeque::new(),
            style_hits: VecDeque::new(),
            beat_strengths: VecDeque::new(),
            wandered_seconds: 0.0,
            trails: Default::default(),
            pending_test_rule: None,
            test_level: None,
            echo: ColorEcho::default(),
            started_at: Instant::now(),
            note_weights: [0.0; 12],
        }
    }

    /// The next frame from what was heard, for tests without a sound device.
    pub fn frame_from(&mut self, sound: &LiveSound, settings: &MusicSettings, palette: &[SegmentState], source: &SoundSource, from: Instant, until: Instant) -> Frame {
        let settings = settings.clone().corrected();
        let elapsed = self.last_moment.map_or(Duration::ZERO, |last| until.saturating_duration_since(last))
            .min(Duration::from_millis(500)).as_secs_f32();
        self.last_moment = Some(until);

        let tested_rule = self.pending_test_rule.take()
            .and_then(|index| settings.rules.as_ref().and_then(|rules| rules.get(index)).copied());
        let rule_ranges = settings.rules.as_deref().map(RuleRanges::of).unwrap_or_default();
        self.wandered_seconds += elapsed;
        if let Some(rule) = tested_rule {
            match (rule.sound, HitRange::of_rule(&rule, &rule_ranges)) {
                (RuleSound::Beat, _) => {
                    let every = u64::from(rule.every_beats.max(1));
                    let pulse_count = ((self.next_color_pulses / every) + 1) * every;
                    self.next_color_pulses = pulse_count;
                    self.style_pulses.push_back(StylePulse { started_at: until, pulse_count, strength: 1.0 });
                }
                (_, Some(range)) => {
                    self.next_color_hits[range.index()] += 1;
                    let seed = self.style_hits.iter().map(|hit| hit.seed).max().unwrap_or(0) + 1;
                    self.style_hits.push_back(StyleHit { started_at: until, range, seed, strength: 1.0 });
                }
                (sound, None) => {
                    self.test_level = Some(TestLevel { sound, until: until + Duration::from_millis(200) });
                }
            }
        }
        let active_test_sound = self.test_level.and_then(|level| (until <= level.until).then_some(level.sound));
        if self.test_level.is_some_and(|level| until > level.until) {
            self.test_level = None;
        }

        let mut test_drums = 0.0f32;
        let mut test_melody = 0.0f32;
        let mut test_note_level: Option<f32> = None;
        let sensitivity = settings.sensitivity.clamp(0.0, 1.0);
        let needed_ratio = LEAST_SENSITIVE_RATIO * (MOST_SENSITIVE_RATIO / LEAST_SENSITIVE_RATIO).powf(sensitivity);
        if !sound.silent {
            self.last_levels = sound.levels;
        }
        let (hears_music, mut levels) = match source {
            SoundSource::ThisComputer => {
                self.silence_seconds = if sound.silent { self.silence_seconds + elapsed } else { 0.0 };
                let keeps_awake = self.silence_seconds < SILENCE_TOLERANCE_SECONDS;
                let levels = if sound.silent && keeps_awake { self.last_levels } else { sound.levels };
                (keeps_awake, levels)
            }
            SoundSource::Room { .. } => (!sound.silent && sound.above_noise >= needed_ratio, sound.levels),
        };
        let hears = f32::from(u8::from(hears_music));
        match active_test_sound {
            Some(RuleSound::Volume) => levels.volume = 1.0,
            Some(RuleSound::Bass) => levels.bass = 1.0,
            Some(RuleSound::Middle) => levels.middle = 1.0,
            Some(RuleSound::High) => levels.high = 1.0,
            Some(RuleSound::Drums) => test_drums = 1.0,
            Some(RuleSound::Melody) => test_melody = 1.0,
            Some(RuleSound::Note) => test_note_level = Some(1.0),
            _ => {}
        }
        let drums = if test_drums > 0.0 { test_drums } else if sound.silent { 0.0 } else { sound.drums };
        let melody = if test_melody > 0.0 { test_melody } else if sound.silent { 0.0 } else { sound.melody };
        let note_level = test_note_level.unwrap_or_else(|| sound.note.map(circle_of_fifths_target).unwrap_or(0.0));
        // Between songs nothing builds up or has a chord
        let (mut build_up, mut quiet_break) = (sound.build_up * hears, sound.quiet_break * hears);
        let (mut bass_note, mut bass_note_level) = (sound.bass_note, sound.bass_note_level * hears);
        let (mut chord, mut chord_level) = (sound.chord, sound.chord_level * hears);
        let (mut own_range, mut energy) = (sound.own_range * hears, sound.energy * hears);
        let mut sides = sound.sides.map(|level| level * hears);
        let mut range_levels = sound.rule_ranges.map(|heard| heard.level * hears);
        let mut held_notes = sound.rule_ranges.map(|heard| heard.held);
        match active_test_sound {
            Some(RuleSound::OwnRange) => (own_range, range_levels) = (1.0, [1.0; MAXIMUM_LIGHT_RULES]),
            Some(RuleSound::HeldNote) => held_notes = [TESTED_NOTE; MAXIMUM_LIGHT_RULES],
            Some(RuleSound::Energy) => energy = 1.0,
            Some(RuleSound::Left) => sides[0] = 1.0,
            Some(RuleSound::Right) => sides[1] = 1.0,
            Some(RuleSound::BuildUp) => build_up = 1.0,
            Some(RuleSound::QuietBreak) => quiet_break = 1.0,
            // F, which is at the end of the colors
            Some(RuleSound::BassNote) => (bass_note, bass_note_level) = (Some(5), 1.0),
            Some(RuleSound::Chord) => (chord, chord_level) = (Some(Chord { root: 5, minor: false }), 1.0),
            _ => {}
        }
        let mut shown_spectrum = sound.spectrum;
        if active_test_sound == Some(RuleSound::Bands) {
            shown_spectrum = [1.0; 16];
        }
        let mut heard_levels = [
            levels.volume,
            levels.bass,
            levels.middle,
            levels.high,
            if sound.silent { 0.0 } else { self.tone_target },
            note_level,
            drums,
            melody,
            build_up,
            quiet_break,
            bass_note_level,
            chord_level,
            own_range,
            energy,
            sides[0],
            sides[1],
        ];
        if active_test_sound == Some(RuleSound::Tone) {
            heard_levels[4] = 1.0;
        }
        for (history, heard) in self.trails.iter_mut().zip(heard_levels.into_iter().chain(range_levels)) {
            history.push(until, heard);
        }
        let [bass, middle, high] = sound.hits;
        let [kick, snare, hi_hat] = sound.drum_hits;
        // In the order of `HitRange::at`
        let shared_hits = [bass, middle, high, kick, snare, hi_hat, sound.bar_start, sound.drop, sound.own_range_hit, sound.loud_jump];
        for (band, hit) in shared_hits.into_iter().chain(sound.rule_ranges.map(|heard| heard.hit)).enumerate() {
            let range = HitRange::at(band);
            if hears_music && hit.count > self.last_hit_counts[band] && hit.last_at.is_some() {
                // The time between the hits as they were heard, as frames would round it
                if let (Some(heard_at), Some(last)) = (hit.last_at, self.last_hit_times[band]) {
                    let new_hits = u32::try_from(hit.count - self.last_hit_counts[band]).unwrap_or(1).max(1);
                    let gap = heard_at.saturating_duration_since(last) / new_hits;
                    if gap > Duration::ZERO && gap <= Duration::from_secs(10) {
                        self.hit_intervals[band] = Some(shortest_recent_gap(&mut self.hit_gaps[band], gap));
                    }
                }
                self.last_hit_times[band] = hit.last_at;
                let first_new = (self.last_hit_counts[band] + 1).max(hit.count.saturating_sub(7));
                for count in first_new..=hit.count {
                    self.next_color_hits[band] += 1;
                    self.style_hits.push_back(StyleHit { started_at: until, range, seed: count, strength: hit.strength });
                }
            }
            // A hit that was found early was still getting louder
            if let Some(newest) = self.style_hits.iter_mut().rev().find(|known| known.range == range && known.seed == hit.count) {
                newest.strength = newest.strength.max(hit.strength);
            }
            self.last_hit_counts[band] = hit.count;
        }
        while self.style_hits.front().is_some_and(|hit| until.saturating_duration_since(hit.started_at) > Duration::from_secs(1)) {
            self.style_hits.pop_front();
        }
        while self.style_hits.len() > 64 {
            self.style_hits.pop_front();
        }
        let (target, seconds) = if hears_music { (1.0, WAKING_SECONDS) } else { (0.0, SETTLING_SECONDS) };
        self.presence += (target - self.presence) * (1.0 - (-elapsed / seconds).exp());
        if !hears_music && self.presence < 0.5 {
            self.clock.forget();
        }

        if sound.beat_count != self.last_beat_count {
            self.last_beat_count = sound.beat_count;
            self.beat_strengths.push_back(sound.last_beat_strength);
            if self.beat_strengths.len() > BEATS_FOR_A_GUESS {
                self.beat_strengths.pop_front();
            }
            if let (true, Some(heard_at)) = (hears_music, sound.last_beat_at) {
                self.clock.add_beat(Instant::from_std(heard_at));
            }
        }

        // The last beat was still getting louder when it was found
        if let Some(strength) = self.beat_strengths.back_mut() {
            *strength = strength.max(sound.last_beat_strength);
        }
        let guessed_strength = if self.beat_strengths.is_empty() {
            1.0
        } else {
            self.beat_strengths.iter().sum::<f32>() / self.beat_strengths.len() as f32
        };

        if !sound.silent {
            let follow = |shown: f32, heard: f32, follow_seconds: f32| {
                shown + (heard.clamp(0.0, 1.0) - shown) * (1.0 - (-elapsed / follow_seconds).exp())
            };
            self.tone_target = follow(self.tone_target, sound.tone, TONE_SECONDS);
            self.loudness_target = follow(self.loudness_target, levels.volume, LOUDNESS_SECONDS);
        }
        let shown_tone = if active_test_sound == Some(RuleSound::Tone) { 1.0 } else { self.tone_target };

        let drift_speed = CALM_DRIFT_SPEED + LIVELY_DRIFT_SPEED * levels.volume * self.presence;
        let (drift_at_until, presence) = (self.drift + drift_speed * elapsed, self.presence);
        let tempo = if settings.beat_line.is_some() { None } else { sound.tempo };
        let uses_rules = settings.rules.is_some();
        let reaction = if settings.style == MusicStyle::Wave || uses_rules { ColorReaction::Off } else { settings.color_reaction };
        let beats_per_color = u64::from(corrected_beats_per_color(settings.beats_per_color));
        let beats_per_flash = if uses_rules {
            1
        } else if settings.style == MusicStyle::Pulse {
            u64::from(corrected_beats_per_flash(settings.beats_per_flash))
        } else {
            1
        };
        let color_beats = if settings.style == MusicStyle::Pulse && !uses_rules {
            beats_per_color.max(beats_per_flash)
        } else {
            beats_per_color
        };
        let flash_style = if !uses_rules && settings.style == MusicStyle::Pulse {
            match settings.smoothness {
                Some(smoothness) => FlashStyle::Smooth(smoothness),
                None => FlashStyle::Legacy(settings.flash_shape.map(FlashShape::corrected)),
            }
        } else {
            FlashStyle::Legacy(None)
        };
        let color_amount = settings.color_amount;
        let reaction_target = match reaction {
            ColorReaction::FollowTone => self.tone_target,
            ColorReaction::FollowLoudness => self.loudness_target,
            _ => 0.0,
        };
        self.clock.start_frame(until);
        self.clock.set_only_strong(settings.beat_line.is_none() && settings.detect.beat_sensitivity < DEFAULT_BEAT_SENSITIVITY);
        let clock = &mut self.clock;
        let mut pulses: Vec<StylePulse> = self.style_pulses.iter().copied().collect();
        let selected_trail = match settings.trail_sounds {
            TrailSounds::Volume => 0,
            TrailSounds::Bass => 1,
            TrailSounds::Middle => 2,
            TrailSounds::High => 3,
        };
        let sound_trail_samples: [Vec<TrailSample>; TRAIL_COUNT] = std::array::from_fn(|index| {
            self.trails[index].samples.iter().copied().collect()
        });
        let sound_trail_slices: [&[TrailSample]; TRAIL_COUNT] = std::array::from_fn(|index| sound_trail_samples[index].as_slice());
        let trail_samples: Vec<TrailSample> = sound_trail_samples[selected_trail].clone();
        let hits: Vec<StyleHit> = self.style_hits.iter().copied().collect();
        let hit_counts = self.next_color_hits;
        let hit_intervals = self.hit_intervals;
        let mut next_color_pulses = self.next_color_pulses;
        let heard_beat_at = sound.last_beat_at.map(Instant::from_std);
        let wandered_seconds = self.wandered_seconds;
        let white_flash = settings.white_flash;
        // With only the selected colors, the note changes how bright they are and not their hue
        let dims_by_note = settings.note_tint && settings.strict_colors;
        let follow_share = 1.0 - (-elapsed / NOTE_DIMMING_SECONDS).exp();
        for (note, weight) in self.note_weights.iter_mut().enumerate() {
            let target = if !sound.silent && sound.note.map(usize::from) == Some(note) { 1.0 } else { 0.0 };
            *weight += (target - *weight) * follow_share;
        }
        let note_weights = self.note_weights.map(|weight| weight * presence);
        let note_tint = settings.note_tint && !settings.strict_colors;
        let goes_dark = settings.detect.dark_in_pauses && sound.paused;
        // The music comes back at once, and the lights with it
        self.pause_light = if goes_dark { self.pause_light * (-elapsed / PAUSE_FADE_SECONDS).exp() } else { 1.0 };
        let mut colors = keep_short_flashes(from, until, |moment| {
            let (pulse, beat_count, new_pulse) = clock.flash_and_count_with_style(moment, tempo, beats_per_flash as u32, flash_style);
            if let Some(new_pulse) = new_pulse {
                next_color_pulses += 1;
                let started_at = if new_pulse.started_at < from { until } else { new_pulse.started_at };
                // The Test button also counts as a beat, so this can be ahead of the clock
                pulses.push(StylePulse { started_at, pulse_count: next_color_pulses, strength: guessed_strength });
            }
            if let Some(heard_at) = heard_beat_at {
                let gap = |pulse: &StylePulse| pulse.started_at.saturating_duration_since(heard_at).max(heard_at.saturating_duration_since(pulse.started_at));
                if let Some(same) = pulses.iter_mut().min_by_key(|pulse| gap(pulse)).filter(|pulse| gap(pulse) <= SAME_BEAT) {
                    same.strength = sound.last_beat_strength;
                }
            }
            let pulse_interval = clock.pulse_interval();
            let color_steps = beat_count / color_beats;
            let color_progress = settings.smoothness
                .filter(|_| reaction == ColorReaction::NextColorOnBeat)
                .map(|smoothness| {
                    let counted_ahead = next_color_pulses.saturating_sub(beat_count);
                    let change = pulses.iter().rev()
                        .find(|pulse| pulse.pulse_count == color_steps * color_beats + counted_ahead);
                    let interval = pulse_interval.unwrap_or(Duration::from_millis(500)) * color_beats as u32;
                    // A change that is no longer remembered finished long ago
                    change.map_or(1.0, |pulse| {
                        color_change_progress(smoothness, moment.saturating_duration_since(pulse.started_at), interval)
                    })
                });
            let reacted = match (reaction, note_tint) {
                (ColorReaction::NotesAsLight, false) => notes_as_light_in_palette(palette, sound.note, color_amount * presence),
                (ColorReaction::FollowMood, _) => follow_mood_in_palette(palette, sound.mood, color_amount * presence),
                _ => apply_reaction(reaction, palette, &ReactionMoment {
                    pulse_steps: color_steps,
                    target: reaction_target,
                    amount: color_amount * presence,
                    note: sound.note,
                    mood: sound.mood,
                    color_progress,
                    strict_colors: settings.strict_colors,
                }),
            };
            let reacted = if note_tint && reaction != ColorReaction::NotesAsLight {
                notes_as_light(&reacted, sound.note, 0.5 * presence)
            } else if dims_by_note {
                dim_by_note(&reacted, &note_weights)
            } else {
                reacted
            };
            let seconds_before_until = until.saturating_duration_since(moment).as_secs_f32();
            let moment = StyleMoment {
                palette: &reacted,
                levels,
                spectrum: &shown_spectrum,
                spectrum_bands: settings.spectrum_bands,
                at: moment,
                wave_start: settings.wave_start,
                wave_speed: settings.wave_speed,
                ripple_tail: settings.ripple_tail,
                trail_speed: settings.wave_speed,
                trail_samples: &trail_samples,
                sparkle_count: settings.sparkle_count,
                beats_per_color: settings.beats_per_color,
                smoothness: settings.smoothness,
                pulse_interval,
                automatic_fade: clock.automatic_fade(),
                hit_intervals,
                pulses: &pulses,
                hits: &hits,
                pulse_count: next_color_pulses,
                hit_counts,
                pulse,
                presence,
                strength: settings.strength,
                goes_dark: settings.loudness.is_some(),
                white_flash,
                strict_colors: settings.strict_colors,
                drift: drift_at_until - drift_speed * seconds_before_until,
                tone: shown_tone,
                note: sound.note,
                note_level,
                drums,
                melody,
                build_up,
                quiet_break,
                bass_note,
                bass_note_level,
                chord,
                chord_level,
                own_range,
                energy,
                sides,
                rule_ranges,
                range_levels,
                held_notes,
                wandered_seconds: wandered_seconds - seconds_before_until,
                sound_trails: sound_trail_slices,
            };
            match settings.rules.as_deref() {
                Some(rules) => render_rules(rules, &moment),
                None => render(settings.style, &moment),
            }
        });
        pulses.retain(|pulse| pulse.started_at > until || until.saturating_duration_since(pulse.started_at) <= EFFECT_HISTORY_SECONDS);
        while pulses.len() > 64 {
            pulses.remove(0);
        }
        self.style_pulses = pulses.into();
        self.next_color_pulses = next_color_pulses;
        self.drift = drift_at_until % palette.len().max(1) as f32;
        let follow_seconds = if sound.loudness > self.shown_loudness { LOUDER_SECONDS } else { QUIETER_SECONDS };
        self.shown_loudness += (sound.loudness - self.shown_loudness) * (1.0 - (-elapsed / follow_seconds).exp());
        if let Some(range) = settings.loudness {
            range.apply(&mut colors, palette, self.shown_loudness);
        }
        if self.pause_light < 1.0 {
            for [_, _, brightness, _] in &mut colors {
                *brightness = (f32::from(*brightness) * self.pause_light).round() as u16;
            }
        }
        Frame::still(colors)
    }
}

impl FrameSource for MusicSource {
    fn next_frame(&mut self, from: Instant, until: Instant) -> Option<Frame> {
        let (sound, settings, palette, source, test_rule) = {
            let mut choices = self.choices.lock().unwrap();
            let sound = choices.input.sound.lock().unwrap().clone();
            let test_rule = choices.test_light_rule.take();
            (sound, choices.settings.clone(), choices.palette.clone(), choices.input.source.clone(), test_rule)
        };
        self.pending_test_rule = test_rule;
        let Frame { mut segments, .. } = self.frame_from(&sound, &settings, &palette, &source, from, until);
        self.echo.apply(&mut segments, until, &settings.touch, settings.strict_colors);
        let smoothness = settings.smoothness.unwrap_or(DEFAULT_NOTE_SMOOTHNESS);
        self.choices.lock().unwrap().notes.play(&mut segments, until, &settings.touch, smoothness, settings.strict_colors);
        let seconds = until.saturating_duration_since(self.started_at).as_secs_f32();
        vibrate(&mut segments, seconds, &settings.touch, settings.strict_colors);
        Some(Frame::still(segments))
    }
}

impl LiveSource for MusicSource {
    /// Holds the choices weakly, as they keep the sound input open.
    fn activity_reader(&self) -> ActivityReader {
        let choices = Arc::downgrade(&self.choices);
        Arc::new(move || {
            let choices = choices.upgrade()?;
            let choices = choices.lock().unwrap();
            Some(LiveActivity::Music {
                style: choices.settings.style,
                colors: choices.palette.clone(),
                source: choices.input.source.clone(),
                rules: choices.settings.rules.as_ref().map(|rules| rules.len()),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::beat_detection::Tempo;
    use crate::music::color_sets::palette as color_palette;
    use crate::music::fake_strip::strip_data;
    use crate::music::flash_limit::FlashLimiter;
    use crate::music::music_looks::built_in_looks;
    use crate::music::music_rules::{rules_from_style, LightRule, RuleArea, RuleColor, RuleEffect, RuleSound};
    use crate::music::sound_analysis::SoundLevels;
    use crate::music::detect_settings::SoundRange;
    use crate::music::sound_listener::{RangeSound, SoundHit};
    use crate::music::beat_detection::BeatSounds;
    use serde_json::Value;

    const FRAME: Duration = Duration::from_millis(130);

    fn settings(style: MusicStyle) -> MusicSettings {
        MusicSettings {
            style,
            colors: "disco".to_string(),
            custom_colors: Vec::new(),
            sensitivity: 0.5,
            strength: 0.8,
            color_reaction: ColorReaction::Off,
            beats_per_color: 1,
            color_amount: 0.7,
            beat_line: None,
            flash_shape: None,
            smoothness: None,
            beats_per_flash: 1,
            wave_start: WaveStart::Center,
            wave_speed: 25,
            ripple_tail: 12,
            trail_sounds: TrailSounds::Volume,
            sparkle_count: 4,
            hit_threshold: 3.0,
            spectrum_bands: 3,
            detect: Default::default(),
            drum_beats: false,
            white_flash: false,
            note_tint: false,
            strict_colors: false,
            touch: Default::default(),
            loudness: None,
            rules: None,
        }
    }

    fn palette() -> Vec<SegmentState> {
        (0..50).map(|position| [(position * 7) as u16, 100, 100, 0]).collect()
    }

    fn blocks() -> Vec<SegmentState> {
        (0..50).map(|position| if position < 25 { [0, 100, 100, 0] } else { [240, 100, 100, 0] }).collect()
    }

    fn microphone() -> SoundSource {
        SoundSource::Room { microphone_id: None }
    }

    fn frames_for(
        settings: MusicSettings,
        palette: &[SegmentState],
        source: &SoundSource,
        frame_count: usize,
        sound_at: impl Fn(f64, std::time::Instant) -> LiveSound,
    ) -> Vec<Frame> {
        let (start, standard_start) = (Instant::now(), std::time::Instant::now());
        frames_from(settings, palette, source, frame_count, start, standard_start, sound_at)
    }

    fn frames_from(
        settings: MusicSettings,
        palette: &[SegmentState],
        source: &SoundSource,
        frame_count: usize,
        start: Instant,
        standard_start: std::time::Instant,
        sound_at: impl Fn(f64, std::time::Instant) -> LiveSound,
    ) -> Vec<Frame> {
        let mut music_source = MusicSource::new_for_test();
        let mut from = start;
        (1..=frame_count)
            .map(|number| {
                let until = start + FRAME * number as u32;
                let sound = sound_at((until - start).as_secs_f64(), standard_start);
                let frame = music_source.frame_from(&sound, &settings, palette, source, from, until);
                from = until;
                frame
            })
            .collect()
    }

    /// Plays 20 seconds of sound and returns the frames.
    fn frames(style: MusicStyle, sound_at: impl Fn(f64, std::time::Instant) -> LiveSound) -> Vec<Frame> {
        frames_for(settings(style), &palette(), &SoundSource::ThisComputer, 20_000 / FRAME.as_millis() as usize, sound_at)
    }

    impl MusicSource {
        fn new_for_test() -> Self {
            Self::new(Arc::new(Mutex::new(MusicChoices {
                settings: settings(MusicStyle::Pulse),
                palette: palette(),
                input: Arc::new(SoundInput::start_for_test()),
                test_light_rule: None,
                notes: LightNotes::default(),
            })))
        }
    }

    /// Noise with a random beat now and then, which must not show.
    fn noise(seconds: f64, start: std::time::Instant) -> LiveSound {
        let beat_count = (seconds * 1.7) as u64;
        LiveSound {
            levels: SoundLevels { volume: 0.7 + 0.3 * (seconds * 13.0).sin() as f32, bass: 0.5, middle: 0.8, high: 0.9 },
            silent: false,
            above_noise: 1.2,
            beat_count,
            last_beat_at: Some(start + Duration::from_secs_f64(beat_count as f64 / 1.7)),
            ..Default::default()
        }
    }

    /// Music at 120 BPM, with the beats heard 50 milliseconds late.
    fn music(seconds: f64, start: std::time::Instant) -> LiveSound {
        music_with_tempo(seconds, start, |seconds| seconds > 4.0)
    }

    fn music_with_tempo(seconds: f64, start: std::time::Instant, steady_at: impl Fn(f64) -> bool) -> LiveSound {
        let beat_count = (seconds * 2.0 - 0.1).max(0.0) as u64;
        LiveSound {
            levels: SoundLevels { volume: 0.8, bass: 0.9, middle: 0.5, high: 0.3 },
            silent: false,
            above_noise: 8.0,
            beat_count,
            last_beat_at: Some(start + Duration::from_secs_f64(beat_count as f64 / 2.0)),
            tempo: steady_at(seconds).then_some(Tempo { beats_per_minute: 120.0, steady: true }),
            ..Default::default()
        }
    }

    #[test]
    fn noise_settles_into_calm_dim_colors_without_flicker() {
        for style in [MusicStyle::Pulse, MusicStyle::Level, MusicStyle::Spectrum] {
            let frames = frames_for(settings(style), &palette(), &microphone(), 20_000 / FRAME.as_millis() as usize, noise);
            let calm = &frames[frames.len() / 2..];
            assert!(calm.windows(2).all(|pair| pair[0] == pair[1]), "{style:?} flickers on noise");
            assert!(calm[0].segments.iter().all(|segment| segment[2] == 15), "{style:?}");
        }
        let silence = frames(MusicStyle::Pulse, |_, _| LiveSound { silent: true, ..Default::default() });
        assert!(silence.last().unwrap().segments.iter().all(|segment| segment[2] == 15));
    }

    #[test]
    fn steady_loud_computer_sound_keeps_the_lights_awake_but_microphone_noise_does_not() {
        let frame_count = 20_000 / FRAME.as_millis() as usize;
        let music_settings = settings(MusicStyle::Level);
        let computer = frames_for(music_settings.clone(), &palette(), &SoundSource::ThisComputer, frame_count, noise);
        let room = frames_for(music_settings, &palette(), &microphone(), frame_count, noise);
        assert!(computer.last().unwrap().segments[25][2] > 50, "steady computer sound should light up");
        assert!(room.last().unwrap().segments.iter().all(|segment| segment[2] == 15), "the microphone still checks for noise");
    }

    #[test]
    fn short_silence_on_this_computer_does_not_dim_the_lights_but_a_long_one_does() {
        let start = Instant::now();
        let mut source = MusicSource::new_for_test();
        let frame_count = 8_000 / FRAME.as_millis() as u32;
        let mut brightness = Vec::new();
        for number in 1..=frame_count {
            let until = start + FRAME * number;
            let seconds = (until - start).as_secs_f64();
            let sound = if (2.0..2.4).contains(&seconds) || seconds >= 5.0 {
                LiveSound { silent: true, ..Default::default() }
            } else {
                LiveSound {
                    levels: SoundLevels { volume: 0.9, bass: 0.5, middle: 0.5, high: 0.5 },
                    silent: false,
                    ..Default::default()
                }
            };
            let from = until - FRAME;
            let frame = source.frame_from(&sound, &settings(MusicStyle::Level), &palette(), &SoundSource::ThisComputer, from, until);
            brightness.push((seconds, frame.segments[25][2]));
        }
        let after_short_silence = brightness.iter().rev().find(|(seconds, _)| *seconds < 2.4).unwrap().1;
        assert!(after_short_silence > 50, "short silence dimmed the lights to {after_short_silence}");
        let after_long_silence = brightness.last().unwrap().1;
        assert!(after_long_silence < 25, "long silence settles the lights, not {after_long_silence}");
    }

    #[test]
    fn the_lights_go_dark_when_quiet_and_white_when_loud_only_if_the_user_wants_that() {
        let at_loudness = |loudness: f32| move |seconds: f64, start: std::time::Instant| LiveSound { loudness, ..music(seconds, start) };
        let last = |style, range, loudness| {
            let chosen = MusicSettings { loudness: range, ..settings(style) };
            frames_for(chosen, &palette(), &SoundSource::ThisComputer, 60, at_loudness(loudness)).pop().unwrap().segments
        };
        let range = Some(LoudnessRange { dark_below: 0.4, white_above: 0.8 });
        for style in [MusicStyle::Pulse, MusicStyle::Level, MusicStyle::Flow] {
            assert!(last(style, range, 0.3).iter().all(|segment| segment[2] == 0), "{style:?} is not dark");
            assert!(last(style, range, 0.85).iter().all(|segment| segment[1] == 0 && segment[2] == 100), "{style:?} is not white");
            assert!(last(style, range, 0.65).iter().all(|segment| segment[1] == 100), "{style:?} loses its colors");
            let never_white = Some(LoudnessRange { dark_below: 0.4, white_above: 1.0 });
            assert!(last(style, never_white, 1.0).iter().all(|segment| segment[1] == 100), "{style:?} is white");
            assert_eq!(last(style, None, 0.3), last(style, None, 1.0), "{style:?} follows the loudness while it is off");
        }
    }

    #[test]
    fn a_louder_beat_flashes_brighter_whether_it_was_heard_or_predicted() {
        for steady in [false, true] {
            let light = |strength: f32| {
                let mut chosen = settings(MusicStyle::Pulse);
                chosen.rules = Some(vec![LightRule { louder_is_brighter: true, smoothness: Some(30), ..LightRule::default() }]);
                let frames = frames_for(chosen, &palette(), &SoundSource::ThisComputer, 80, |seconds, start| {
                    LiveSound { last_beat_strength: strength, ..music_with_tempo(seconds, start, |at| steady && at > 2.0) }
                });
                frames[50..].iter().map(|frame| frame.segments[0][2]).max().unwrap()
            };
            let (soft, middle, loud) = (light(0.0), light(0.5), light(1.0));
            assert!(soft + 15 < middle && middle + 15 < loud, "steady {steady}: {soft} {middle} {loud}");
        }
    }

    #[test]
    fn a_held_note_and_the_ranges_of_rules_light_their_rules() {
        let ranged = |sound, effect| LightRule { sound, effect, range: Some(SoundRange { lowest: 500, highest: 900 }), grow_seconds: 2.0, ..LightRule::default() };
        let light = |rule: LightRule, heard: RangeSound| {
            let mut chosen = settings(MusicStyle::Pulse);
            chosen.rules = Some(vec![rule]);
            let frames = frames_for(chosen, &palette(), &SoundSource::ThisComputer, 30, |_, _| {
                let mut sound = LiveSound { silent: false, ..Default::default() };
                sound.rule_ranges[0] = heard;
                sound
            });
            frames[29].segments.iter().map(|segment| segment[2]).max().unwrap()
        };
        let held = |seconds| RangeSound { held: HeldNote { seconds, ..Default::default() }, ..Default::default() };
        let glow = ranged(RuleSound::HeldNote, RuleEffect::Glow);
        assert!(light(glow, held(0.0)) < light(glow, held(1.0)) && light(glow, held(1.0)) < light(glow, held(3.0)));
        for effect in [RuleEffect::Glow, RuleEffect::Fill, RuleEffect::Trail, RuleEffect::Patches] {
            let level = |level| RangeSound { level, ..Default::default() };
            assert!(light(ranged(RuleSound::OwnRange, effect), level(1.0)) > light(ranged(RuleSound::OwnRange, effect), level(0.0)) + 20, "{effect:?}");
        }
    }

    #[test]
    fn the_activity_follows_the_choices_and_does_not_keep_the_sound_open() {
        let source = MusicSource::new_for_test();
        let read_activity = source.activity_reader();
        source.choices.lock().unwrap().settings.style = MusicStyle::Flow;
        let expected = LiveActivity::Music {
            style: MusicStyle::Flow,
            colors: palette(),
            source: crate::music::sound_input::SoundSource::ThisComputer,
            rules: None,
        };
        assert_eq!(read_activity(), Some(expected));
        assert_eq!(Arc::strong_count(&source.choices), 1);
        drop(source);
        assert_eq!(read_activity(), None);
    }

    #[test]
    fn music_pulses_with_every_beat() {
        let frames = frames(MusicStyle::Pulse, music);
        let brightness: Vec<u16> = frames.iter().map(|frame| frame.segments[0][2]).collect();
        let pulse_count = brightness[frames.len() / 2..].windows(2).filter(|pair| pair[1] >= pair[0] + 30).count();
        // 10 seconds at 120 BPM
        assert!((18..=21).contains(&pulse_count), "{pulse_count} pulses: {brightness:?}");
    }

    #[test]
    fn drums_show_each_hit_at_full_strength_and_my_line_does_not_change_the_ranges() {
        let sound = LiveSound {
            levels: SoundLevels { volume: 0.8, bass: 0.8, middle: 0.8, high: 0.8 },
            silent: false,
            above_noise: 8.0,
            hits: [SoundHit { count: 1, last_at: Some(std::time::Instant::now()), strength: 1.0 }, SoundHit::default(), SoundHit::default()],
            ..Default::default()
        };
        let render_with_line = |beat_line| {
            let mut music_settings = settings(MusicStyle::Drums);
            music_settings.strength = 1.0;
            music_settings.beat_line = beat_line;
            let mut source = MusicSource::new_for_test();
            let start = Instant::now();
            let mut from = start;
            for number in 1..=8 {
                let until = start + FRAME * number;
                let quiet = LiveSound { levels: sound.levels, silent: false, above_noise: 8.0, ..Default::default() };
                source.frame_from(&quiet, &music_settings, &palette(), &SoundSource::ThisComputer, from, until);
                from = until;
            }
            source.frame_from(&sound, &music_settings, &palette(), &SoundSource::ThisComputer, from, from + FRAME)
        };
        let automatic = render_with_line(None);
        let my_line = render_with_line(Some(BeatLine {
            threshold: 12.0, shortest_gap_milliseconds: 2000, sounds: BeatSounds::High,
        }));
        assert_eq!(automatic, my_line);
        assert!(automatic.segments[25][2] >= 90, "the first visible bass hit was dimmed");
        assert!(automatic.segments[0][2] < 30 && automatic.segments[10][2] < 30, "bass hit lit another range");
    }

    #[test]
    fn flow_drifts_slowly_in_silence_and_faster_with_music() {
        let moved = |sound_at: fn(f64, std::time::Instant) -> LiveSound, source: SoundSource| {
            let frames = frames_for(settings(MusicStyle::Flow), &palette(), &source, 20_000 / FRAME.as_millis() as usize, sound_at);
            frames.windows(2).filter(|pair| pair[0] != pair[1]).count()
        };
        assert!(moved(music, SoundSource::ThisComputer) > 2 * moved(noise, microphone()));
    }

    fn hue_transitions(frames: &[Frame]) -> usize {
        frames.windows(2).filter(|pair| pair[0].segments[0][0] != pair[1].segments[0][0]).count()
    }

    #[test]
    fn next_color_steps_once_per_beat_for_1_2_and_4_beats_with_heard_predicted_and_switching_beats() {
        let modes: [(&str, fn(f64) -> bool); 3] = [
            ("heard", |_| false),
            ("predicted", |_| true),
            ("switching", |seconds| (2.0..6.0).contains(&seconds) || (10.0..14.0).contains(&seconds)),
        ];
        for (mode, steady_at) in modes {
            for (beats_per_color, expected) in [(1, 20), (2, 10), (4, 5)] {
                let mut with_reaction = settings(MusicStyle::Pulse);
                with_reaction.color_reaction = ColorReaction::NextColorOnBeat;
                with_reaction.beats_per_color = beats_per_color;
                let frames = frames_for(
                    with_reaction,
                    &blocks(),
                    &SoundSource::ThisComputer,
                    20_000 / FRAME.as_millis() as usize,
                    |seconds, start| music_with_tempo(seconds, start, steady_at),
                );
                let transitions = hue_transitions(&frames[frames.len() / 2..]);
                assert!(
                    transitions.abs_diff(expected) <= 2,
                    "{mode}, every {beats_per_color}: {transitions} steps instead of {expected}",
                );
            }
        }
    }

    #[test]
    fn wave_uses_heard_and_predicted_pulses_every_one_two_or_four_beats() {
        for (mode, predicted) in [("heard", false), ("predicted", true)] {
            for (beats_per_color, expected) in [(1, 10), (2, 5), (4, 2)] {
                let mut wave = settings(MusicStyle::Wave);
                wave.wave_start = WaveStart::Start;
                wave.wave_speed = 45;
                wave.beats_per_color = beats_per_color;
                wave.color_reaction = ColorReaction::FollowTone;
                wave.color_amount = 1.0;
                let frames = frames_for(
                    wave,
                    &blocks(),
                    &SoundSource::ThisComputer,
                    20_000 / FRAME.as_millis() as usize,
                    |seconds, start| music_with_tempo(seconds, start, |time| predicted && time > 4.0),
                );
                let transitions = hue_transitions(&frames[frames.len() * 3 / 4..]);
                assert!(transitions.abs_diff(expected) <= 1, "{mode}, every {beats_per_color}: {transitions} changes, expected {expected}");
            }
        }
    }

    #[test]
    fn follow_tone_and_loudness_amounts_and_silence() {
        let steady_loud = |_seconds: f64, _: std::time::Instant| LiveSound {
            levels: SoundLevels { volume: 0.8, bass: 0.4, middle: 0.6, high: 0.7 },
            silent: false,
            tone: 0.9,
            above_noise: 8.0,
            ..Default::default()
        };
        for reaction in [ColorReaction::FollowTone, ColorReaction::FollowLoudness] {
            let mut whole = settings(MusicStyle::Pulse);
            whole.color_reaction = reaction;
            whole.color_amount = 1.0;
            let frames = frames_for(whole.clone(), &blocks(), &SoundSource::ThisComputer, 10_000 / FRAME.as_millis() as usize, steady_loud);
            let last = frames.last().unwrap();
            assert_eq!(last.segments[0][0], 240, "{reaction:?} should show the last color");
            assert_eq!(last.segments[49][0], 240, "{reaction:?} should show one color");
            let calm = &frames[frames.len() / 2..];
            assert!(calm.windows(2).all(|pair| pair[0].segments[0][0] == pair[1].segments[0][0]), "{reaction:?} flickers on a steady sound");

            let mut none = settings(MusicStyle::Pulse);
            none.color_reaction = reaction;
            none.color_amount = 0.0;
            let unchanged = frames_for(none, &blocks(), &SoundSource::ThisComputer, 4_000 / FRAME.as_millis() as usize, steady_loud);
            assert_eq!(unchanged.last().unwrap().segments[0][0], 0, "{reaction:?} at amount 0 keeps colors");
            assert_eq!(unchanged.last().unwrap().segments[49][0], 240, "{reaction:?} at amount 0 keeps colors");

            let silence = |_: f64, _: std::time::Instant| LiveSound { silent: true, ..Default::default() };
            let mut back = settings(MusicStyle::Pulse);
            back.color_reaction = reaction;
            back.color_amount = 1.0;
            let start = Instant::now();
            let mut source = MusicSource::new_for_test();
            let mut from = start;
            let mut color = 0;
            for number in 1..=(12_000 / FRAME.as_millis() as u32) {
                let until = start + FRAME * number;
                let sound = if number < 20 { steady_loud(0.0, std::time::Instant::now()) } else { silence(0.0, std::time::Instant::now()) };
                color = source.frame_from(&sound, &back, &blocks(), &SoundSource::ThisComputer, from, until).segments[0][0];
                from = until;
            }
            assert_eq!(color, 0, "{reaction:?} returns to its places in silence");
        }
    }

    fn large_flashes_per_second(frames: &[(Instant, Vec<SegmentState>)]) -> f32 {
        let mut extremes: Vec<(f32, f32, i8)> = frames[0].1.iter()
            .map(|&segment| (f32::from(segment[2]) / 100.0, f32::from(segment[2]) / 100.0, 0))
            .collect();
        let mut turns = Vec::new();
        for (time, segments) in frames {
            let mut turned_count = 0;
            for ((lowest, highest, direction), &segment) in extremes.iter_mut().zip(segments) {
                let level = f32::from(segment[2]) / 100.0;
                if *direction <= 0 && level - *lowest >= 0.2 {
                    (*lowest, *highest, *direction) = (level, level, 1);
                    turned_count += 1;
                } else if *direction >= 0 && *highest - level >= 0.2 {
                    (*lowest, *highest, *direction) = (level, level, -1);
                    turned_count += 1;
                }
                *lowest = lowest.min(level);
                *highest = highest.max(level);
            }
            if turned_count * 4 >= segments.len() {
                turns.push(*time);
            }
        }
        turns.iter()
            .map(|&start| turns.iter().filter(|&&turn| turn >= start && turn - start < Duration::from_secs(1)).count())
            .max().unwrap_or(0) as f32 / 2.0
    }

    fn limiter_changed_frame_percentage(
        settings: MusicSettings,
        palette: &[SegmentState],
        sound_at: impl Fn(f64, std::time::Instant) -> LiveSound,
    ) -> f32 {
        let frame_count = 20_000 / FRAME.as_millis() as usize;
        let frames = frames_for(settings, palette, &SoundSource::ThisComputer, frame_count, sound_at);
        let start = Instant::now();
        let mut limiter = FlashLimiter::default();
        let mut changed = 0;
        for (number, frame) in frames.into_iter().enumerate() {
            let mut shown = frame.segments.clone();
            limiter.limit(&mut shown, start + FRAME * (number + 1) as u32);
            changed += usize::from(shown != frame.segments);
        }
        changed as f32 * 100.0 / frame_count as f32
    }

    #[test]
    fn new_styles_keep_the_flash_limiter_from_holding_back_frames() {
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        let vivid = color_palette("vivid", 50, &solid, &[]).unwrap();
        for (style, speed) in [
            (MusicStyle::Wave, 10),
            (MusicStyle::Wave, 25),
            (MusicStyle::Wave, 45),
            (MusicStyle::Ripple, 10),
            (MusicStyle::Ripple, 25),
            (MusicStyle::Ripple, 45),
            (MusicStyle::Trail, 10),
            (MusicStyle::Trail, 25),
            (MusicStyle::Trail, 45),
            (MusicStyle::Sparkle, 10),
            (MusicStyle::Sparkle, 25),
            (MusicStyle::Sparkle, 45),
        ] {
            let mut strong = settings(style);
            strong.colors = "vivid".to_string();
            strong.strength = 1.0;
            strong.wave_speed = speed;
            strong.color_reaction = ColorReaction::NextColorOnBeat;
            strong.beats_per_color = 1;
            let changed = limiter_changed_frame_percentage(strong, &vivid, |seconds, start| {
                let mut sound = music_with_tempo(seconds, start, |time| time > 4.0);
                if style == MusicStyle::Trail {
                    let since_hit = seconds % 0.5;
                    sound.levels.volume = if since_hit < 0.08 {
                        1.0 - (-since_hit as f32 / 0.03).exp()
                    } else {
                        (1.0 - (-0.08f32 / 0.03).exp()) * (-(since_hit as f32 - 0.08) / 0.25).exp()
                    };
                }
                if style == MusicStyle::Sparkle {
                    let hit_count = (seconds * 7.0) as u64;
                    sound.hits[2] = SoundHit {
                        strength: 1.0,
                        count: hit_count,
                        last_at: (hit_count > 0).then(std::time::Instant::now),
                    };
                }
                sound
            });
            assert!(changed <= 5.0, "{style:?} at {speed} segments/s: limiter changed {changed:.1}% of frames");
        }

        let mut drums = settings(MusicStyle::Drums);
        drums.colors = "vivid".to_string();
        drums.strength = 1.0;
        let changed = limiter_changed_frame_percentage(drums, &vivid, |seconds, start| {
            let mut sound = music_with_tempo(seconds, start, |time| time > 4.0);
            let hit_count = (seconds * 2.0) as u64;
            let hit = SoundHit {
                strength: 1.0,
                count: hit_count,
                last_at: (hit_count > 0).then(std::time::Instant::now),
            };
            sound.hits = [hit; 3];
            sound
        });
        assert!(changed <= 10.0, "Drums: limiter changed {changed:.1}% of frames");
    }

    #[test]
    fn at_160_bpm_pulse_vivid_and_full_strength_stay_within_three_flashes_per_second() {
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        let vivid = color_palette("vivid", 50, &solid, &[]).unwrap();
        let mut strong = settings(MusicStyle::Pulse);
        strong.colors = "vivid".to_string();
        strong.strength = 1.0;
        strong.color_reaction = ColorReaction::NextColorOnBeat;
        strong.color_amount = 1.0;
        let frame_count = 20_000 / FRAME.as_millis() as usize;
        let frames = frames_for(strong, &vivid, &SoundSource::ThisComputer, frame_count, |seconds, start| {
            let beat_count = (seconds * (160.0 / 60.0) - 0.1).max(0.0) as u64;
            LiveSound {
                levels: SoundLevels { volume: 0.8, bass: 0.8, middle: 0.7, high: 0.6 },
                silent: false,
                above_noise: 8.0,
                beat_count,
                last_beat_at: Some(start + Duration::from_secs_f64(beat_count as f64 * 60.0 / 160.0)),
                tempo: (seconds > 2.0).then_some(Tempo { beats_per_minute: 160.0, steady: true }),
                ..Default::default()
            }
        });
        let start = Instant::now();
        let mut limiter = FlashLimiter::default();
        let limited: Vec<(Instant, Vec<SegmentState>)> = frames.into_iter().enumerate()
            .map(|(number, frame)| {
                let time = start + FRAME * (number + 1) as u32;
                let mut segments = frame.segments;
                limiter.limit(&mut segments, time);
                (time, segments)
            })
            .collect();
        let flashes = large_flashes_per_second(&limited);
        assert!(flashes <= 3.0, "{flashes} large flashes per second");
    }

    fn pulse_settings() -> MusicSettings {
        let mut pulse = settings(MusicStyle::Pulse);
        pulse.strength = 0.8;
        pulse
    }

    #[test]
    fn no_sound_before_it_is_heard_or_when_it_cannot_be_opened_keeps_the_lights_calm() {
        assert!(LiveSound::default().silent);
        let frame_count = 3_000 / FRAME.as_millis() as usize;
        let silent = frames_for(pulse_settings(), &palette(), &SoundSource::ThisComputer, frame_count, |_, _| LiveSound::default());
        assert!(silent.iter().all(|frame| frame.segments.iter().all(|segment| segment[2] == 15)), "it lit up before any sound");
        let failed = |_, _: std::time::Instant| LiveSound {
            problem: "The sound input could not be opened".to_string(),
            ..Default::default()
        };
        let microphone_failed = frames_for(pulse_settings(), &palette(), &microphone(), frame_count, failed);
        assert!(microphone_failed.iter().all(|frame| frame.segments.iter().all(|segment| segment[2] == 15)), "it lit up while unavailable");
    }

    #[test]
    fn a_heard_flash_reaches_full_strength_at_any_light_delay() {
        for delay_milliseconds in [0u64, 100, 200, 500] {
            let standard_heard_at = std::time::Instant::now() + Duration::from_secs(1);
            let heard_at = Instant::from_std(standard_heard_at);
            let until = heard_at + Duration::from_millis(delay_milliseconds);
            let mut source = MusicSource::new_for_test();
            let mut whole = pulse_settings();
            whole.strength = 1.0;
            let quiet_sound = LiveSound {
                levels: SoundLevels { volume: 0.8, bass: 0.6, middle: 0.6, high: 0.6 },
                silent: false,
                ..Default::default()
            };
            let warm_start = heard_at - 11 * FRAME;
            let mut from = warm_start;
            for number in 1..=10 {
                let warm_until = warm_start + FRAME * number;
                source.frame_from(&quiet_sound, &whole, &palette(), &SoundSource::ThisComputer, from, warm_until);
                from = warm_until;
            }
            let sound = LiveSound {
                levels: SoundLevels { volume: 0.8, bass: 0.6, middle: 0.6, high: 0.6 },
                silent: false,
                beat_count: 1,
                last_beat_at: Some(standard_heard_at),
                ..Default::default()
            };
            let frame = source.frame_from(&sound, &whole, &palette(), &SoundSource::ThisComputer, from, until);
            let brightness = frame.segments[0][2];
            assert!(brightness >= 90, "at {delay_milliseconds} ms delay the flash showed at {brightness}");
        }
    }

    #[test]
    fn my_line_never_uses_the_prediction_even_with_a_steady_tempo() {
        let mut automatic = pulse_settings();
        automatic.beat_line = None;
        let mut manual = pulse_settings();
        manual.beat_line = Some(BeatLine {
            threshold: 1.5, shortest_gap_milliseconds: 400, sounds: BeatSounds::All,
        });
        let sound_at = |seconds: f64, start: std::time::Instant| {
            music_with_tempo(seconds.min(2.5), start, |_| true)
        };
        let frame_count = 8_000 / FRAME.as_millis() as usize;
        let count_flashes = |settings: MusicSettings| {
            let frames = frames_for(settings, &palette(), &SoundSource::ThisComputer, frame_count, sound_at);
            frames[20..31].windows(2).filter(|pair| pair[1].segments[0][2] >= pair[0].segments[0][2] + 30).count()
        };
        let predicted = count_flashes(automatic);
        let heard_only = count_flashes(manual);
        assert!(predicted > 0, "automatic did not predict the steady tempo");
        assert_eq!(heard_only, 0, "My line still flashed {heard_only} predicted beats");
    }

    #[test]
    fn pulse_flashes_every_one_two_or_four_beats_for_pulse_only() {
        for (beats_per_flash, expected_flashes) in [(1u8, 20usize), (2, 10), (4, 5)] {
            let mut pulse = settings(MusicStyle::Pulse);
            pulse.beats_per_flash = beats_per_flash;
            let frames = frames_for(pulse, &palette(), &SoundSource::ThisComputer, 20_000 / FRAME.as_millis() as usize, music);
            let brightness: Vec<u16> = frames.iter().map(|frame| frame.segments[0][2]).collect();
            let flashes = brightness[frames.len() / 2..].windows(2).filter(|pair| pair[1] >= pair[0] + 30).count();
            assert!(flashes.abs_diff(expected_flashes) <= 2, "every {beats_per_flash} beats gave {flashes} flashes instead of {expected_flashes}");
        }

        let mut one = settings(MusicStyle::Level);
        one.beats_per_flash = 1;
        let mut four = one.clone();
        four.beats_per_flash = 4;
        let frame_count = 6_000 / FRAME.as_millis() as usize;
        let plain = frames_for(one, &blocks(), &SoundSource::ThisComputer, frame_count, music);
        let every_four = frames_for(four, &blocks(), &SoundSource::ThisComputer, frame_count, music);
        assert_eq!(plain, every_four, "a style other than Pulse should ignore beats per flash");
    }

    fn four_colors() -> Vec<SegmentState> {
        let colors = [[0, 100, 100, 0], [90, 100, 100, 0], [180, 100, 100, 0], [270, 100, 100, 0]];
        (0..50).map(|position| colors[position * colors.len() / 50]).collect()
    }

    fn color_change_sequence(frames: &[Frame]) -> Vec<u16> {
        let mut changes = Vec::new();
        let mut previous = frames.first().map_or(0, |frame| frame.segments[0][0]);
        for frame in &frames[1..] {
            let hue = frame.segments[0][0];
            if hue != previous {
                changes.push(hue);
                previous = hue;
            }
        }
        changes
    }

    #[test]
    fn next_color_rules_step_through_all_four_colors_for_every_hit_range() {
        for (gap_seconds, duration_seconds) in [(0.5, 4.0), (1.5, 8.0)] {
            for range_index in 0..3 {
                let rule_sound = [RuleSound::BassHit, RuleSound::MiddleHit, RuleSound::HighHit][range_index];
                let mut strict = settings(MusicStyle::Pulse);
                strict.strength = 0.0;
                strict.rules = Some(vec![LightRule {
                    sound: rule_sound,
                    effect: RuleEffect::NextColor,
                    ..LightRule::default()
                }]);
                let frame_count = (duration_seconds * 1000.0 / FRAME.as_millis() as f64) as usize;
                let frames = frames_for(strict, &four_colors(), &SoundSource::ThisComputer, frame_count, |seconds, start| {
                    let count = (seconds / gap_seconds) as u64;
                    let mut hits = [SoundHit::default(); 3];
                    hits[range_index] = SoundHit {
                        strength: 1.0,
                        count,
                        last_at: (count > 0).then(|| start + Duration::from_secs_f64(count as f64 * gap_seconds)),
                    };
                    LiveSound {
                        levels: SoundLevels { volume: 0.8, bass: 0.8, middle: 0.8, high: 0.8 },
                        hits,
                        silent: false,
                        above_noise: 8.0,
                        ..Default::default()
                    }
                });
                let sequence = color_change_sequence(&frames);
                let expected: Vec<u16> = (0..sequence.len()).map(|step| ((step + 1) % 4 * 90) as u16).collect();
                assert!(sequence.len() >= 4, "{rule_sound:?} every {gap_seconds}s only changed {} times", sequence.len());
                assert_eq!(sequence, expected, "{rule_sound:?} every {gap_seconds}s went backwards");
            }
        }
    }

    #[test]
    fn a_break_longer_than_eight_seconds_does_not_reset_the_next_color_beat_rule() {
        let mut strict = settings(MusicStyle::Pulse);
        strict.strength = 0.0;
        strict.rules = Some(vec![LightRule {
            sound: RuleSound::Beat,
            effect: RuleEffect::NextColor,
            ..LightRule::default()
        }]);
        let beat_state = |seconds: f64| -> (u64, Option<f64>) {
            let mut count = 0u64;
            let mut last = None;
            let mut at = 0.5;
            while at <= seconds + 1e-9 {
                if at < 5.5 || at >= 16.0 {
                    count += 1;
                    last = Some(at);
                }
                at += 0.5;
            }
            (count, last)
        };
        let frame_count = (15_000.0 / FRAME.as_millis() as f64) as usize;
        let frames = frames_for(strict, &four_colors(), &SoundSource::ThisComputer, frame_count, |seconds, start| {
            let (beat_count, last) = beat_state(seconds);
            LiveSound {
                levels: SoundLevels { volume: 0.8, bass: 0.8, middle: 0.8, high: 0.8 },
                silent: false,
                above_noise: 8.0,
                beat_count,
                last_beat_at: last.map(|at| start + Duration::from_secs_f64(at)),
                ..Default::default()
            }
        });
        // Ten beats at 120 BPM leave the palette two colors forward, and the music then pauses.
        let hue = frames.last().unwrap().segments[0][0];
        assert_eq!(hue, 180, "the color jumped back during the break");
    }

    #[test]
    fn pulse_colors_change_together_with_every_second_or_fourth_beat() {
        for beats_per_flash in [2u8, 4] {
            for beats_per_color in [1u8, 2, 4] {
                let mut pulse = settings(MusicStyle::Pulse);
                pulse.color_reaction = ColorReaction::NextColorOnBeat;
                pulse.beats_per_color = beats_per_color;
                pulse.beats_per_flash = beats_per_flash;
                pulse.flash_shape = Some(FlashShape { rise_milliseconds: 0, hold_milliseconds: 300, fade_milliseconds: 1000 });
                let frames = frames_for(pulse, &blocks(), &SoundSource::ThisComputer, 20_000 / FRAME.as_millis() as usize, music);
                let from = frames.len() / 2;
                let mut changes: usize = 0;
                for number in (from + 1)..frames.len() {
                    if frames[number].segments[0][0] != frames[number - 1].segments[0][0] {
                        changes += 1;
                        assert!(frames[number].segments[0][2] > 60, "a color changed without a flash at frame {number}");
                    }
                }
                let expected = 20 / usize::from(beats_per_color.max(beats_per_flash));
                assert!(changes.abs_diff(expected) <= 2, "every {beats_per_color} colors and {beats_per_flash} flashes changed {changes} instead of {expected}");
            }
        }
    }

    fn steady_tempo_music(seconds: f64, start: std::time::Instant, bpm: f64) -> LiveSound {
        let period = 60.0 / bpm;
        let beat_count = (seconds / period) as u64;
        LiveSound {
            levels: SoundLevels { volume: 0.8, bass: 0.8, middle: 0.7, high: 0.6 },
            silent: false,
            above_noise: 8.0,
            beat_count,
            last_beat_at: Some(start + Duration::from_secs_f64(beat_count as f64 * period)),
            tempo: Some(Tempo { beats_per_minute: bpm as f32, steady: true }),
            ..Default::default()
        }
    }

    fn checked_flashes(
        bpm: f64,
        beats_per_flash: u8,
        describe: &str,
        settings: MusicSettings,
    ) -> f32 {
        let frame_count = (11_000.0 / FRAME.as_millis() as f64) as usize;
        let frames = frames_for(settings, &vec![[0, 100, 100, 0]; 50], &SoundSource::ThisComputer, frame_count, |seconds, start| {
            steady_tempo_music(seconds, start, bpm)
        });
        let period = 60.0 / bpm;
        let flash_interval = period * f64::from(beats_per_flash);
        let mut flash_time = flash_interval;
        let mut checked = 0;
        let mut tail_sum = 0.0f32;
        while flash_time < 10.0 {
            if flash_time >= 6.0 {
                let window_end = flash_time + flash_interval - 1e-6;
                let mut peak_index = None;
                let mut peak_brightness = 0u16;
                for (index, frame) in frames.iter().enumerate() {
                    let time = (index + 1) as f64 * FRAME.as_secs_f64();
                    if time >= flash_time - 1e-6 && time < window_end && frame.segments[0][2] > peak_brightness {
                        peak_brightness = frame.segments[0][2];
                        peak_index = Some(index);
                    }
                }
                let peak_index = peak_index.unwrap_or_else(|| panic!("{describe}: no frame after a flash"));
                let peak_time = (peak_index + 1) as f64 * FRAME.as_secs_f64();
                assert!(peak_time - flash_time <= 0.133, "{describe}: peak came {:.0} ms after the beat", (peak_time - flash_time) * 1000.0);
                assert!(peak_brightness > 40, "{describe}: peak brightness was only {peak_brightness}");
                let mut lowest_between = u16::MAX;
                for (index, frame) in frames.iter().enumerate() {
                    let time = (index + 1) as f64 * FRAME.as_secs_f64();
                    if time > peak_time && time < window_end {
                        lowest_between = lowest_between.min(frame.segments[0][2]);
                        tail_sum += f32::from(frame.segments[0][2]);
                    }
                }
                assert!(lowest_between != u16::MAX, "{describe}: no frame between flashes");
                assert!(lowest_between <= 50, "{describe}: only dimmed to {lowest_between} between flashes");
                checked += 1;
            }
            flash_time += flash_interval;
        }
        assert!(checked > 0, "{describe}: no steady flashes checked");
        tail_sum
    }

    #[test]
    fn sharp_middle_and_smooth_pulses_fall_low_and_peak_on_time_at_every_tempo_and_interval() {
        for bpm in [90.0, 120.0, 160.0] {
            for beats_per_flash in [1u8, 2, 4] {
                let mut tails = Vec::new();
                for smoothness in [0u8, 50, 100] {
                    let mut pulse = settings(MusicStyle::Pulse);
                    pulse.strength = 1.0;
                    pulse.beats_per_flash = beats_per_flash;
                    pulse.smoothness = Some(smoothness);
                    let describe = format!("{bpm} BPM, every {beats_per_flash}, smoothness {smoothness}");
                    tails.push(checked_flashes(bpm, beats_per_flash, &describe, pulse));
                }
                assert!(tails[2] > tails[0] + 1.0, "{bpm} BPM, every {beats_per_flash}: smooth {tails:?} was not slower than sharp");
                assert!(tails[1] >= tails[0] - 0.5, "{bpm} BPM, every {beats_per_flash}: middle {tails:?} fell before sharp");
            }
        }
    }

    #[test]
    fn old_hold_fade_and_rise_shapes_still_flash_and_follow_the_time_between_flashes() {
        for (name, flash_shape) in [
            ("Hold 500", FlashShape { rise_milliseconds: 0, hold_milliseconds: 500, fade_milliseconds: 300 }),
            ("Fade 2000", FlashShape { rise_milliseconds: 0, hold_milliseconds: 100, fade_milliseconds: 2000 }),
            ("Rise 500", FlashShape { rise_milliseconds: 500, hold_milliseconds: 100, fade_milliseconds: 300 }),
        ] {
            let mut pulse = settings(MusicStyle::Pulse);
            pulse.strength = 1.0;
            pulse.flash_shape = Some(flash_shape);
            checked_flashes(120.0, 1, name, pulse);
        }
    }

    #[test]
    fn a_custom_flash_shape_peaks_on_the_beat_and_fades_within_the_interval() {
        let mut shaped = pulse_settings();
        shaped.strength = 1.0;
        shaped.flash_shape = Some(FlashShape { rise_milliseconds: 200, hold_milliseconds: 200, fade_milliseconds: 500 });
        let standard_heard_at = std::time::Instant::now() + Duration::from_secs(1);
        let heard_at = Instant::from_std(standard_heard_at);
        let mut source = MusicSource::new_for_test();
        let quiet_sound = LiveSound {
            levels: SoundLevels { volume: 0.8, bass: 0.6, middle: 0.6, high: 0.6 },
            silent: false,
            ..Default::default()
        };
        let sound = LiveSound { beat_count: 1, last_beat_at: Some(standard_heard_at), ..quiet_sound.clone() };
        let warm_start = heard_at - 11 * FRAME;
        let mut from = warm_start;
        for number in 1..=10 {
            let warm_until = warm_start + FRAME * number;
            source.frame_from(&quiet_sound, &shaped, &palette(), &SoundSource::ThisComputer, from, warm_until);
            from = warm_until;
        }
        let mut brightness_at = |milliseconds: u64| {
            let until = heard_at + Duration::from_millis(milliseconds);
            let brightness = source.frame_from(&sound, &shaped, &palette(), &SoundSource::ThisComputer, from, until).segments[0][2];
            from = until;
            brightness
        };
        let peak = brightness_at(0);
        let holding = brightness_at(130);
        let fading = brightness_at(300);
        let late = brightness_at(500);
        assert!(peak > 95, "the shape did not peak on the beat: {peak}");
        assert!(holding >= fading && fading > late, "shape brightness peak {peak}, hold {holding}, fade {fading}, late {late}");
        assert!(late < 30, "late {late}");
    }

    #[test]
    fn the_flash_limit_holds_with_my_line_at_full_strength_and_vivid() {
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        let vivid = color_palette("vivid", 50, &solid, &[]).unwrap();
        let mut strong = settings(MusicStyle::Pulse);
        strong.colors = "vivid".to_string();
        strong.strength = 1.0;
        strong.beat_line = Some(BeatLine { threshold: 1.5, shortest_gap_milliseconds: 400, sounds: BeatSounds::All });
        strong.color_reaction = ColorReaction::NextColorOnBeat;
        strong.color_amount = 1.0;
        let frame_count = 20_000 / FRAME.as_millis() as usize;
        let frames = frames_for(strong, &vivid, &SoundSource::ThisComputer, frame_count, |seconds, start| {
            let beat_count = (seconds / 0.4 + 0.05) as u64;
            LiveSound {
                levels: SoundLevels { volume: 0.8, bass: 0.8, middle: 0.7, high: 0.6 },
                silent: false,
                above_noise: 8.0,
                beat_count,
                last_beat_at: Some(start + Duration::from_secs_f64(beat_count as f64 * 0.4)),
                tempo: None,
                ..Default::default()
            }
        });
        let start = Instant::now();
        let mut limiter = FlashLimiter::default();
        let limited: Vec<(Instant, Vec<SegmentState>)> = frames.into_iter().enumerate()
            .map(|(number, frame)| {
                let time = start + FRAME * (number + 1) as u32;
                let mut segments = frame.segments;
                limiter.limit(&mut segments, time);
                (time, segments)
            })
            .collect();
        let flashes = large_flashes_per_second(&limited);
        assert!(flashes <= 3.0, "{flashes} large flashes per second");
    }

    fn rich_music(seconds: f64, start: std::time::Instant) -> LiveSound {
        let beat_count = (seconds * 2.0 - 0.1).max(0.0) as u64;
        let hit_at = start + Duration::from_secs_f64(beat_count as f64 / 2.0);
        let mut spectrum = [0.0; 16];
        for (index, value) in spectrum.iter_mut().enumerate() {
            *value = (index % 5) as f32 / 4.0;
        }
        LiveSound {
            levels: SoundLevels { volume: 0.8, bass: 0.9, middle: 0.5, high: 0.7 },
            spectrum,
            hits: [SoundHit { count: beat_count, last_at: Some(hit_at), strength: 1.0 }; 3],
            silent: false,
            above_noise: 8.0,
            beat_count,
            last_beat_at: Some(hit_at),
            tempo: (seconds > 4.0).then_some(Tempo { beats_per_minute: 120.0, steady: true }),
            tone: 0.65,
            ..Default::default()
        }
    }

    #[test]
    fn testing_a_next_color_rule_moves_one_color_forward_for_hits_and_beats() {
        let palette = four_colors();
        let quiet = LiveSound { levels: SoundLevels::default(), silent: false, above_noise: 8.0, ..Default::default() };
        for sound in [RuleSound::Beat, RuleSound::BassHit] {
            let mut tested = settings(MusicStyle::Pulse);
            tested.strength = 0.0;
            tested.rules = Some(vec![LightRule {
                sound,
                effect: RuleEffect::NextColor,
                ..LightRule::default()
            }]);
            let mut source = MusicSource::new_for_test();
            let start = Instant::now();
            let mut from = start;
            for number in 1..=6 {
                let until = start + FRAME * number;
                source.frame_from(&quiet, &tested, &palette, &SoundSource::ThisComputer, from, until);
                from = until;
            }
            assert_eq!(source.frame_from(&quiet, &tested, &palette, &SoundSource::ThisComputer, from, from + FRAME).segments[0][0], 0);
            from += FRAME;
            for step in 1..=4u16 {
                source.pending_test_rule = Some(0);
                let until = from + FRAME;
                let frame = source.frame_from(&quiet, &tested, &palette, &SoundSource::ThisComputer, from, until);
                from = until;
                assert_eq!(frame.segments[0][0], (step * 90) % 360, "{sound:?} Test step {step}");
            }
        }
    }

    #[test]
    fn the_flash_limit_holds_with_the_new_smooth_timing() {
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        let vivid = color_palette("vivid", 50, &solid, &[]).unwrap();
        let color_changes = [(ColorReaction::Off, false), (ColorReaction::NextColorOnBeat, false), (ColorReaction::NextColorOnBeat, true)];
        for (bpm, smoothness, (color_reaction, strict_colors)) in [90.0, 120.0, 140.0, 160.0].into_iter()
            .flat_map(|bpm| [0u8, 25, 50, 75, 100].map(|smoothness| (bpm, smoothness)))
            .flat_map(|(bpm, smoothness)| color_changes.map(|change| (bpm, smoothness, change))) {
            let mut strong = settings(MusicStyle::Pulse);
            strong.colors = "vivid".to_string();
            strong.strength = 1.0;
            strong.smoothness = Some(smoothness);
            strong.color_reaction = color_reaction;
            strong.strict_colors = strict_colors;
            let frame_count = 20_000 / FRAME.as_millis() as usize;
            let frames = frames_for(strong, &vivid, &SoundSource::ThisComputer, frame_count, |seconds, start| {
                let beat_count = (seconds * (bpm / 60.0) - 0.1).max(0.0) as u64;
                LiveSound {
                    levels: SoundLevels { volume: 0.8, bass: 0.8, middle: 0.7, high: 0.6 },
                    silent: false,
                    above_noise: 8.0,
                    beat_count,
                    last_beat_at: Some(start + Duration::from_secs_f64(beat_count as f64 * 60.0 / bpm)),
                    tempo: (seconds > 2.0).then_some(Tempo { beats_per_minute: bpm as f32, steady: true }),
                    ..Default::default()
                }
            });
            let start = Instant::now();
            let mut limiter = FlashLimiter::default();
            let limited: Vec<(Instant, Vec<SegmentState>)> = frames.into_iter().enumerate()
                .map(|(number, frame)| {
                    let time = start + FRAME * (number + 1) as u32;
                    let mut segments = frame.segments;
                    limiter.limit(&mut segments, time);
                    (time, segments)
                })
                .collect();
            let flashes = large_flashes_per_second(&limited);
            assert!(flashes <= 3.0, "{bpm} BPM, smoothness {smoothness}, {color_reaction:?}, only my colors {strict_colors}: {flashes} large flashes per second");
        }
    }

    #[test]
    fn converting_pulse_to_rules_keeps_smoothness_and_legacy_flash_shapes() {
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        let vivid = color_palette("vivid", 50, &solid, &[]).unwrap();
        let frame_count = 5_000 / FRAME.as_millis() as usize;
        let compare = |original: MusicSettings, label: &str| {
            let converted_rules = rules_from_style(&original).rules;
            let mut converted = original.clone();
            converted.rules = Some(converted_rules.clone());
            let (start, standard_start) = (Instant::now(), std::time::Instant::now());
            let original_frames = frames_from(original, &vivid, &SoundSource::ThisComputer, frame_count, start, standard_start, rich_music);
            let converted_frames = frames_from(converted, &vivid, &SoundSource::ThisComputer, frame_count, start, standard_start, rich_music);
            let mut largest = 0i32;
            for (first, second) in original_frames.iter().zip(&converted_frames) {
                for (one, two) in first.segments.iter().zip(&second.segments) {
                    largest = largest.max((i32::from(one[2]) - i32::from(two[2])).abs());
                }
            }
            assert!(largest <= 20, "{label}: Pulse and its rules differed by {largest}");
            converted_rules
        };
        for smoothness in [0u8, 50, 100] {
            let mut original = settings(MusicStyle::Pulse);
            original.colors = "vivid".to_string();
            original.strength = 1.0;
            original.smoothness = Some(smoothness);
            let rules = compare(original, &format!("smoothness {smoothness}"));
            assert_eq!(rules[0].smoothness, Some(smoothness), "the Flash rule lost the smoothness");
        }
        for (name, flash_shape) in [
            ("Hold 500", FlashShape { rise_milliseconds: 0, hold_milliseconds: 500, fade_milliseconds: 300 }),
            ("Fade 2000", FlashShape { rise_milliseconds: 0, hold_milliseconds: 100, fade_milliseconds: 2000 }),
            ("Rise 500", FlashShape { rise_milliseconds: 500, hold_milliseconds: 100, fade_milliseconds: 300 }),
        ] {
            let mut original = settings(MusicStyle::Pulse);
            original.colors = "vivid".to_string();
            original.strength = 1.0;
            original.flash_shape = Some(flash_shape);
            let rules = compare(original, name);
            assert_eq!(rules[0].flash_shape, Some(flash_shape), "{name}: the Flash rule lost the old shape");
        }
    }

    #[test]
    fn rules_from_style_plays_like_each_style() {
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        let vivid = color_palette("vivid", 50, &solid, &[]).unwrap();
        let frame_count = 5_000 / FRAME.as_millis() as usize;
        let styles = [
            MusicStyle::Pulse, MusicStyle::Level, MusicStyle::Flow, MusicStyle::Spectrum,
            MusicStyle::Wave, MusicStyle::Ripple, MusicStyle::Trail, MusicStyle::Sparkle, MusicStyle::Drums,
        ];
        // The other styles match exactly. Pulse and Wave are very close but not identical: rule flashes
        // fade linearly over fade_milliseconds and cannot keep a custom flash shape, a wave's front
        // uses fade_milliseconds which is capped at 2000 ms for slow speeds, and following the loudness
        // uses the level directly instead of the smoothed loudness target.
        for style in styles {
            for reaction in [ColorReaction::Off, ColorReaction::NextColorOnBeat, ColorReaction::FollowTone, ColorReaction::FollowLoudness] {
                let mut original = settings(style);
                original.colors = "vivid".to_string();
                original.color_reaction = reaction;
                original.beats_per_color = 2;
                original.beats_per_flash = 1;
                original.spectrum_bands = if style == MusicStyle::Spectrum { 8 } else { 3 };
                original.trail_sounds = TrailSounds::Bass;
                let mut converted = original.clone();
                converted.rules = Some(rules_from_style(&original).rules);
                let (start, standard_start) = (Instant::now(), std::time::Instant::now());
                let original_frames = frames_from(original.clone(), &vivid, &SoundSource::ThisComputer, frame_count, start, standard_start, rich_music);
                let converted_frames = frames_from(converted.clone(), &vivid, &SoundSource::ThisComputer, frame_count, start, standard_start, rich_music);
                let exact_colors = matches!(reaction, ColorReaction::Off | ColorReaction::NextColorOnBeat);
                for (number, (first, second)) in original_frames.iter().zip(&converted_frames).enumerate() {
                    for (position, (one, two)) in first.segments.iter().zip(&second.segments).enumerate() {
                        if exact_colors {
                            assert_eq!((one[0], one[1]), (two[0], two[1]), "{style:?}, {reaction:?}, frame {number}, segment {position}");
                        }
                        let difference = (i32::from(one[2]) - i32::from(two[2])).abs();
                        assert!(difference <= 35, "{style:?}, {reaction:?}, frame {number}, segment {position}: {one:?} vs {two:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_tested_rule_fires_its_sound_once_and_stops() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let mut beat_rule = settings(MusicStyle::Pulse);
        beat_rule.strength = 1.0;
        beat_rule.rules = Some(vec![
            LightRule { sound: RuleSound::Beat, effect: RuleEffect::Flash, color: RuleColor::White, fade_milliseconds: 100, ..LightRule::default() },
            LightRule { sound: RuleSound::BassHit, effect: RuleEffect::Flash, color: RuleColor::White, fade_milliseconds: 100, ..LightRule::default() },
            LightRule { sound: RuleSound::Volume, effect: RuleEffect::Glow, color: RuleColor::White, ..LightRule::default() },
        ]);
        let quiet = LiveSound { levels: SoundLevels::default(), silent: false, above_noise: 8.0, ..Default::default() };
        let start = Instant::now();
        let mut source = MusicSource::new_for_test();
        let mut from = start;
        for number in 1..=12 {
            let until = start + FRAME * number;
            source.frame_from(&quiet, &beat_rule, &palette, &SoundSource::ThisComputer, from, until);
            from = until;
        }
        for (index, expected_frames) in [(0usize, 1usize), (1, 1), (2, 2)] {
            source.pending_test_rule = Some(index);
            let mut lit_frames = 0;
            for _ in 0..4 {
                let until = from + FRAME;
                let frame = source.frame_from(&quiet, &beat_rule, &palette, &SoundSource::ThisComputer, from, until);
                from = until;
                if frame.segments[25][2] > 50 {
                    lit_frames += 1;
                }
            }
            assert_eq!(lit_frames, expected_frames, "rule {index}");
        }
    }

    #[test]
    fn club_and_concert_stay_below_ten_percent_held_back_at_120_bpm() {
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        let vivid = color_palette("vivid", 50, &solid, &[]).unwrap();
        let sound_at = |seconds: f64, start: std::time::Instant| {
            let beat_count = (seconds * 2.0 - 0.1).max(0.0) as u64;
            let hit_at = Some(start + Duration::from_secs_f64(beat_count as f64 / 2.0));
            let hit = SoundHit { count: beat_count, last_at: hit_at, strength: 1.0 };
            LiveSound {
                levels: SoundLevels { volume: 0.8, bass: 0.9, middle: 0.5, high: 0.7 },
                spectrum: [0.5; 16],
                hits: [hit; 3],
                silent: false,
                above_noise: 8.0,
                beat_count,
                last_beat_at: hit_at,
                tempo: (seconds > 4.0).then_some(Tempo { beats_per_minute: 120.0, steady: true }),
                tone: 0.5,
                ..Default::default()
            }
        };
        for name in ["Club", "Concert"] {
            let look = built_in_looks().into_iter().find(|look| look.name == name).unwrap();
            let changed = limiter_changed_frame_percentage(look.settings, &vivid, sound_at);
            assert!(changed <= 10.0, "{name}: limiter changed {changed:.1}% of frames");
        }
    }

    #[test]
    fn a_tested_note_drums_or_melody_rule_is_lit_for_about_200_milliseconds() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let mut settings = settings(MusicStyle::Pulse);
        settings.strength = 1.0;
        settings.rules = Some(vec![
            LightRule { sound: RuleSound::Note, effect: RuleEffect::Fill, color: RuleColor::White, ..LightRule::default() },
            LightRule { sound: RuleSound::Drums, effect: RuleEffect::Glow, color: RuleColor::White, ..LightRule::default() },
            LightRule { sound: RuleSound::Melody, effect: RuleEffect::Glow, color: RuleColor::White, ..LightRule::default() },
        ]);
        let quiet = LiveSound { levels: SoundLevels::default(), silent: false, above_noise: 8.0, ..Default::default() };
        let start = Instant::now();
        let mut source = MusicSource::new_for_test();
        let mut from = start;
        for number in 1..=12 {
            let until = start + FRAME * number;
            source.frame_from(&quiet, &settings, &palette, &SoundSource::ThisComputer, from, until);
            from = until;
        }
        for (index, expected_frames) in [(0usize, 2usize), (1, 2), (2, 2)] {
            source.pending_test_rule = Some(index);
            let mut lit_frames = 0;
            for _ in 0..4 {
                let until = from + FRAME;
                let frame = source.frame_from(&quiet, &settings, &palette, &SoundSource::ThisComputer, from, until);
                from = until;
                if frame.segments[25][2] > 50 {
                    lit_frames += 1;
                }
            }
            assert_eq!(lit_frames, expected_frames, "rule {index}");
        }
    }

    #[test]
    fn next_color_on_the_beat_blends_or_spreads_only_with_palette_colors() {
        let palette: Vec<SegmentState> = (0..50)
            .map(|position| if position < 25 { [0, 100, 100, 0] } else { [240, 100, 100, 0] })
            .collect();
        let red = [0, 100, 100, 0];
        let blue = [240, 100, 100, 0];
        let pattern = |frame: &Frame, first: SegmentState, second: SegmentState| {
            frame.segments.iter().enumerate().all(|(position, segment)| *segment == if position < 25 { first } else { second })
        };
        let tick = |strict_colors: bool| {
            let mut with_reaction = settings(MusicStyle::Pulse);
            with_reaction.strength = 0.0;
            with_reaction.color_reaction = ColorReaction::NextColorOnBeat;
            with_reaction.smoothness = Some(100);
            with_reaction.strict_colors = strict_colors;
            let frame_count = (6_000.0 / FRAME.as_millis() as f64) as usize;
            frames_for(with_reaction, &palette, &SoundSource::ThisComputer, frame_count, |seconds, start| {
                steady_tempo_music(seconds, start, 120.0)
            })
        };
        let blending = tick(false);
        let blended_frame = blending[30..].iter().any(|frame| {
            frame.segments.iter().any(|segment| segment[0] != 0 && segment[0] != 240)
        });
        assert!(blended_frame, "Only my colors off never blended the old and new colors");

        let spreading = tick(true);
        let palette_only = spreading.iter().all(|frame| {
            frame.segments.iter().all(|segment| {
                (segment[0] == 0 || segment[0] == 240) && segment[1] == 100
            })
        });
        assert!(palette_only, "Only my colors on showed a mixed color");
        assert!(spreading[40..].iter().any(|frame| !pattern(frame, red, blue) && !pattern(frame, blue, red)),
            "Only my colors on jumped straight to one color instead of spreading from the center");
    }

    #[test]
    fn white_and_note_rules_work_without_the_extras_and_respect_only_my_colors() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let steady = |_seconds: f64, _: std::time::Instant| LiveSound {
            levels: SoundLevels { volume: 1.0, ..Default::default() },
            silent: false,
            above_noise: 8.0,
            note: Some(9),
            ..Default::default()
        };
        for (color, expected) in [
            (RuleColor::White, [0, 0, 100]),
            (RuleColor::NoteLight, {
                let light = crate::music::note_analysis::note_light(9);
                [light.hue, light.saturation, 100]
            }),
        ] {
            let mut with_rule = settings(MusicStyle::Level);
            with_rule.strength = 0.0;
            with_rule.white_flash = false;
            with_rule.note_tint = false;
            with_rule.rules = Some(vec![LightRule {
                sound: RuleSound::Volume,
                effect: RuleEffect::Glow,
                color,
                ..LightRule::default()
            }]);
            let frame = frames_for(with_rule.clone(), &palette, &SoundSource::ThisComputer, 10, steady).pop().unwrap();
            assert_eq!(frame.segments[0][..2], expected[..2], "the rule waited for an Extras button");
            assert!(frame.segments[0][2] > 80, "the rule did not light: {:?}", frame.segments[0]);
            with_rule.strict_colors = true;
            let strict_frame = frames_for(with_rule, &palette, &SoundSource::ThisComputer, 10, steady).pop().unwrap();
            assert_eq!(strict_frame.segments[0][..2], palette[0][..2], "Only my colors did not block the rule color");
        }
    }

    #[test]
    fn live_note_and_mood_reactions_follow_the_heard_sound() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let steady = |_seconds: f64, _: std::time::Instant| {
            LiveSound {
                levels: SoundLevels { volume: 0.8, bass: 0.5, middle: 0.5, high: 0.5 },
                silent: false,
                above_noise: 8.0,
                note: Some(9),
                mood: -1.0,
                ..Default::default()
            }
        };
        let mut note_settings = settings(MusicStyle::Pulse);
        note_settings.color_reaction = ColorReaction::NotesAsLight;
        note_settings.color_amount = 1.0;
        note_settings.strength = 1.0;
        note_settings.note_tint = true;
        let frame = frames_for(note_settings, &palette, &SoundSource::ThisComputer, 20, steady).pop().unwrap();
        let light = crate::music::note_analysis::note_light(9);
        assert_eq!((frame.segments[0][0], frame.segments[0][1]), (light.hue, light.saturation));

        let mood_palette = [vec![[0, 100, 100, 0]; 25], vec![[240, 100, 100, 0]; 25]].concat();
        let mut mood_settings = settings(MusicStyle::Pulse);
        mood_settings.color_reaction = ColorReaction::FollowMood;
        mood_settings.color_amount = 1.0;
        mood_settings.strength = 1.0;
        let frame = frames_for(mood_settings, &mood_palette, &SoundSource::ThisComputer, 20, steady).pop().unwrap();
        assert_eq!(frame.segments[0][0], 240, "cool mood moves to the coolest selected color");
        assert!(frame.segments.iter().all(|segment| segment[0] == 0 || segment[0] == 240), "mood stays within the selected colors");

        let mut strict_settings = settings(MusicStyle::Level);
        strict_settings.color_reaction = ColorReaction::NotesAsLight;
        strict_settings.color_amount = 1.0;
        strict_settings.strength = 1.0;
        strict_settings.white_flash = true;
        strict_settings.note_tint = true;
        strict_settings.strict_colors = true;
        let frame = frames_for(strict_settings, &palette, &SoundSource::ThisComputer, 20, steady).pop().unwrap();
        assert!(frame.segments.iter().all(|segment| segment[0] == 0 && segment[1] == 100), "the note never changes the hue with Only my colors");
    }

    #[test]
    fn with_only_my_colors_beats_can_flash_white_and_notes_dim_the_other_colors() {
        let two_colors = [vec![[0, 100, 100, 0]; 25], vec![[240, 100, 100, 0]; 25]].concat();
        let mut flashing = settings(MusicStyle::Pulse);
        (flashing.strict_colors, flashing.white_flash, flashing.strength) = (true, true, 1.0);
        let frames = frames_for(flashing.clone(), &two_colors, &SoundSource::ThisComputer, 80, music);
        let whites = frames.iter().filter(|frame| frame.segments.iter().all(|segment| segment[1] == 0)).count();
        assert!(whites >= 10, "{whites} white frames");
        assert!(frames.iter().flat_map(|frame| &frame.segments)
            .all(|segment| segment[1] == 0 || ([0, 240].contains(&segment[0]) && segment[1] == 100)));

        // The light of the note A is orange, so red is closer than blue
        let with_note = |seconds: f64, start: std::time::Instant| LiveSound { note: Some(9), ..music(seconds, start) };
        let light = crate::music::note_analysis::note_light(9).hue;
        assert!(!(120..300).contains(&light), "{light}");
        (flashing.style, flashing.white_flash, flashing.note_tint) = (MusicStyle::Flow, false, true);
        flashing.strength = 0.0;
        let single = vec![[0, 100, 100, 0]; 50];
        let frame = frames_for(flashing.clone(), &two_colors, &SoundSource::ThisComputer, 40, with_note).pop().unwrap();
        let brightest = |hue: u16| frame.segments.iter().filter(|segment| segment[0] == hue).map(|segment| segment[2]).max().unwrap();
        assert!(brightest(0) > 90 && (35..60).contains(&brightest(240)), "{} and {}", brightest(0), brightest(240));
        let frame = frames_for(flashing, &single, &SoundSource::ThisComputer, 40, with_note).pop().unwrap();
        assert!(frame.segments.iter().all(|segment| segment[2] > 90), "a single color has nothing to dim against");
    }

    #[test]
    fn the_echo_a_played_color_and_vibration_reach_the_frames_of_the_music() {
        use crate::music::light_touch::LightNote;
        let mut source = MusicSource::new_for_test();
        let start = Instant::now();
        {
            let mut choices = source.choices.lock().unwrap();
            choices.palette = vec![[0, 100, 100, 0]; 50];
            choices.settings.strict_colors = true;
            choices.notes.press(LightNote {
                id: 1, color: [120, 100, 100, 0], from: 0.0, to: 0.2, pressed_at: start, released_at: None, stays: false,
            });
        }
        let mut frame = Frame::still(vec![]);
        for number in 1..=10 {
            frame = source.next_frame(start, start + FRAME * number).unwrap();
        }
        assert_eq!((frame.segments[5], frame.segments[30][0]), ([120, 100, 100, 0], 0));
        source.choices.lock().unwrap().settings.touch = LightTouch { vividness: 0, ..Default::default() };
        assert!(source.next_frame(start, start + FRAME * 11).unwrap().segments[30][1] < 50);
    }

    #[test]
    fn the_slider_clearly_changes_the_fade_and_uses_the_longer_time_of_every_fourth_beat() {
        let red = vec![[0, 100, 100, 0]; 50];
        // The average brightness once steady, at a tempo whose beats fall everywhere between frames
        let average = |smoothness: u8, beats_per_flash: u8| {
            let mut pulse = settings(MusicStyle::Pulse);
            pulse.strength = 1.0;
            pulse.smoothness = Some(smoothness);
            pulse.beats_per_flash = beats_per_flash;
            let frames = frames_for(pulse, &red, &SoundSource::ThisComputer, 250, |seconds, start| steady_tempo_music(seconds, start, 117.3));
            frames[50..].iter().map(|frame| f32::from(frame.segments[0][2])).sum::<f32>() / 200.0
        };
        for beats_per_flash in [1u8, 2, 4] {
            let (sharp, middle, smooth) = (average(0, beats_per_flash), average(50, beats_per_flash), average(100, beats_per_flash));
            assert!(sharp + 3.0 < middle && middle + 3.0 < smooth,
                "every {beats_per_flash}: sharp {sharp}, middle {middle} and smooth {smooth} look alike");
        }
    }

    #[test]
    fn a_smooth_flash_still_falls_to_half_when_heard_beats_return_after_a_gap() {
        let beats = [0.5, 1.0, 1.5, 2.0, 5.0, 5.5, 6.0, 6.5];
        for as_rule in [false, true] {
            let mut pulse = settings(MusicStyle::Pulse);
            pulse.strength = 1.0;
            pulse.smoothness = Some(100);
            if as_rule {
                pulse.rules = Some(rules_from_style(&pulse).rules);
            }
            let frames = frames_for(pulse, &vec![[0, 100, 100, 0]; 50], &SoundSource::ThisComputer, 50, |seconds, start| {
                let heard = beats.iter().filter(|&&beat| beat <= seconds).count();
                LiveSound {
                    levels: SoundLevels { volume: 0.8, bass: 0.8, middle: 0.7, high: 0.6 },
                    silent: false,
                    above_noise: 8.0,
                    beat_count: heard as u64,
                    last_beat_at: heard.checked_sub(1).map(|last| start + Duration::from_secs_f64(beats[last])),
                    ..Default::default()
                }
            });
            for pair in beats[4..].windows(2) {
                let lowest = frames.iter().enumerate()
                    .filter(|(index, _)| (pair[0]..pair[1]).contains(&((index + 1) as f64 * FRAME.as_secs_f64())))
                    .map(|(_, frame)| frame.segments[0][2]).min().unwrap();
                assert!(lowest <= 50, "rules {as_rule}: only dimmed to {lowest} after the beat at {}", pair[0]);
            }
        }
    }

    #[test]
    fn testing_a_rule_does_not_make_later_smooth_color_changes_jump() {
        let mut tested = settings(MusicStyle::Pulse);
        tested.strength = 0.0;
        tested.rules = Some(vec![
            LightRule { sound: RuleSound::Beat, effect: RuleEffect::Flash, ..LightRule::default() },
            LightRule { sound: RuleSound::Beat, effect: RuleEffect::NextColor, every_beats: 2, smoothness: Some(100), ..LightRule::default() },
        ]);
        let mut source = MusicSource::new_for_test();
        let (start, standard_start) = (Instant::now(), std::time::Instant::now());
        let mut from = start;
        let mut hues = Vec::new();
        for number in 1..=100u32 {
            if number == 40 {
                source.pending_test_rule = Some(0);
            }
            let until = start + FRAME * number;
            let sound = steady_tempo_music((until - start).as_secs_f64(), standard_start, 120.0);
            let frame = source.frame_from(&sound, &tested, &blocks(), &SoundSource::ThisComputer, from, until);
            from = until;
            if number > 50 {
                hues.push(frame.segments[0][0]);
            }
        }
        // A change every second takes 600 of the 1000 milliseconds, so about 4 of its 8 frames are mixed
        let mixed = hues.iter().filter(|hue| ![0, 240].contains(*hue)).count();
        assert!(mixed >= 18, "only {mixed} mixed frames, so the colors jumped after Test: {hues:?}");
        assert!(hues.contains(&0) && hues.contains(&240), "the colors never finished changing: {hues:?}");
    }

    #[test]
    fn a_smooth_color_change_on_slow_hits_is_short_and_finishes() {
        let mut slow = settings(MusicStyle::Pulse);
        slow.strength = 0.0;
        slow.rules = Some(vec![LightRule { sound: RuleSound::BassHit, effect: RuleEffect::NextColor, smoothness: Some(100), ..LightRule::default() }]);
        let frames = frames_for(slow, &blocks(), &SoundSource::ThisComputer, 130, |seconds, start| {
            let count = (seconds / 5.0) as u64;
            LiveSound {
                levels: SoundLevels { volume: 0.8, bass: 0.8, middle: 0.8, high: 0.8 },
                hits: [SoundHit { count, last_at: (count > 0).then(|| start + Duration::from_secs(count * 5)), strength: 1.0 }, SoundHit::default(), SoundHit::default()],
                silent: false,
                above_noise: 8.0,
                ..Default::default()
            }
        });
        // The change to blue at 15 seconds, when the time between hits is known
        let hues: Vec<u16> = frames[115..].iter().map(|frame| frame.segments[0][0]).collect();
        let mixed: Vec<u16> = hues.iter().copied().filter(|hue| ![0, 240].contains(hue)).collect();
        assert!((3..=7).contains(&mixed.len()), "the change was not short and smooth: {hues:?}");
        assert!((240..=290).contains(mixed.last().unwrap()), "the change was cut off: {hues:?}");
        assert_eq!(hues.last(), Some(&240));
    }

    #[test]
    fn pulse_and_its_rules_show_the_same_colors_and_brightness_for_every_timing() {
        let shape = |rise_milliseconds, hold_milliseconds, fade_milliseconds| Some(FlashShape { rise_milliseconds, hold_milliseconds, fade_milliseconds });
        let timings = [
            (Some(0), None), (Some(50), None), (Some(100), None),
            (None, None), (None, shape(0, 500, 300)), (None, shape(0, 100, 2000)), (None, shape(500, 100, 300)),
        ];
        for (smoothness, flash_shape) in timings {
            for white_flash in [false, true] {
                for beats_per_flash in [1u8, 2, 4] {
                    for predicted in [false, true] {
                        let mut original = settings(MusicStyle::Pulse);
                        original.strength = 1.0;
                        original.color_reaction = ColorReaction::NextColorOnBeat;
                        (original.smoothness, original.flash_shape) = (smoothness, flash_shape);
                        (original.white_flash, original.beats_per_flash) = (white_flash, beats_per_flash);
                        let mut converted = original.clone();
                        converted.rules = Some(rules_from_style(&original).rules);
                        let (start, standard_start) = (Instant::now(), std::time::Instant::now());
                        let play = |settings| frames_from(settings, &blocks(), &SoundSource::ThisComputer, 60, start, standard_start, |seconds, start| {
                            let sound = steady_tempo_music(seconds, start, 120.0);
                            LiveSound { tempo: sound.tempo.filter(|_| predicted), ..sound }
                        });
                        for (number, (one, two)) in play(original).iter().zip(&play(converted)).enumerate() {
                            for (position, (one, two)) in one.segments.iter().zip(&two.segments).enumerate() {
                                assert!(one[..2] == two[..2] && one[2].abs_diff(two[2]) <= 5,
                                    "smoothness {smoothness:?}, shape {flash_shape:?}, white {white_flash}, every {beats_per_flash}, predicted {predicted}, frame {number}, segment {position}: {one:?} vs {two:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn rules_flash_on_drums_drops_and_bars_and_only_on_theirs() {
        let palette = vec![[0, 100, 100, 0]; 50];
        for (number, sound) in [RuleSound::Kick, RuleSound::Snare, RuleSound::HiHat, RuleSound::BarStart, RuleSound::Drop, RuleSound::OwnHit, RuleSound::LoudJump].into_iter().enumerate() {
            let mut chosen = settings(MusicStyle::Pulse);
            chosen.strength = 1.0;
            chosen.rules = Some(vec![LightRule { sound, effect: RuleEffect::Flash, ..LightRule::default() }]);
            for played in 0..7 {
                let frames = frames_for(chosen.clone(), &palette, &SoundSource::ThisComputer, 30, |seconds, start| {
                    let hit = |index: usize| if index == played && seconds > 2.0 {
                        SoundHit { count: 1, last_at: Some(start + Duration::from_secs(2)), strength: 1.0 }
                    } else {
                        SoundHit::default()
                    };
                    LiveSound {
                        levels: SoundLevels { volume: 0.8, ..Default::default() },
                        silent: false,
                        above_noise: 8.0,
                        drum_hits: [hit(0), hit(1), hit(2)],
                        bar_start: hit(3),
                        drop: hit(4),
                        own_range_hit: hit(5),
                        loud_jump: hit(6),
                        ..Default::default()
                    }
                });
                let brightest = frames.iter().map(|frame| frame.segments[25][2]).max().unwrap();
                assert_eq!(brightest > 60, played == number, "{sound:?} while {played} plays gave {brightest}");
            }
        }
    }

    #[test]
    fn build_ups_glow_and_chords_and_bass_notes_choose_the_color() {
        let quiet_music = |seconds: f64| LiveSound {
            levels: SoundLevels { volume: 0.5, ..Default::default() },
            silent: false,
            above_noise: 8.0,
            build_up: (seconds / 4.0).min(1.0) as f32,
            ..Default::default()
        };
        let mut chosen = settings(MusicStyle::Pulse);
        chosen.strength = 1.0;
        chosen.rules = Some(vec![LightRule { sound: RuleSound::BuildUp, effect: RuleEffect::Glow, ..LightRule::default() }]);
        let frames = frames_for(chosen.clone(), &blocks(), &SoundSource::ThisComputer, 40, |seconds, _| quiet_music(seconds));
        let level = |frame: usize| frames[frame].segments[25][2];
        assert!(level(39) > 90 && level(10) < level(20) && level(20) < level(39), "{} {} {}", level(10), level(20), level(39));

        let color_with = |sound: RuleSound, heard: LiveSound| {
            let mut chosen = chosen.clone();
            chosen.rules = Some(vec![LightRule { sound, effect: RuleEffect::FollowColor, amount: 1.0, ..LightRule::default() }]);
            let frames = frames_for(chosen, &blocks(), &SoundSource::ThisComputer, 40, |_, _| heard.clone());
            (frames[39].segments[0][0], frames[39].segments[49][0])
        };
        // C is at the start of the colors and F at their end
        let with_bass = |note| LiveSound { bass_note: note, bass_note_level: 0.9, ..quiet_music(0.0) };
        assert_eq!(color_with(RuleSound::BassNote, with_bass(Some(0))), (0, 0));
        assert_eq!(color_with(RuleSound::BassNote, with_bass(Some(5))), (240, 240));
        assert_eq!(color_with(RuleSound::BassNote, with_bass(None)), (0, 240), "without a note the colors stay");
        let with_chord = |root, minor| LiveSound { chord: Some(Chord { root, minor }), chord_level: 0.9, ..quiet_music(0.0) };
        assert_eq!(color_with(RuleSound::Chord, with_chord(9, true)), (0, 0));
        assert_eq!(color_with(RuleSound::Chord, with_chord(5, false)), (240, 240));
    }

    #[test]
    fn with_less_sensitivity_a_steady_song_flashes_only_on_its_strong_beats() {
        for (beat_sensitivity, expected) in [(0.2, 10), (0.5, 20)] {
            let mut chosen = settings(MusicStyle::Pulse);
            chosen.strength = 1.0;
            chosen.detect.beat_sensitivity = beat_sensitivity;
            // Every second beat is strong enough to be heard, and the tempo stays at 120
            let frames = frames_for(chosen, &[[0, 100, 100, 0]; 50], &SoundSource::ThisComputer, 154, |seconds, start| {
                LiveSound { tempo: Some(Tempo { beats_per_minute: 120.0, steady: true }), ..steady_tempo_music(seconds, start, 60.0) }
            });
            let light: Vec<u16> = frames[77..].iter().map(|frame| frame.segments[25][2]).collect();
            let flashes = light.windows(2).filter(|two| two[0] < 60 && two[1] >= 60).count();
            assert!(flashes.abs_diff(expected) <= 1, "{beat_sensitivity}: {flashes} flashes in {light:?}");
        }
    }

    #[test]
    fn each_side_of_the_sound_lights_its_side_of_the_strip() {
        let side = |sound, from_percent, to_percent| LightRule {
            sound, effect: RuleEffect::Glow, area: RuleArea { from_percent, to_percent, mirrored: false }, ..LightRule::default()
        };
        let mut chosen = settings(MusicStyle::Pulse);
        chosen.strength = 1.0;
        chosen.rules = Some(vec![side(RuleSound::Left, 0.0, 50.0), side(RuleSound::Right, 50.0, 100.0)]);
        let frames = frames_for(chosen, &[[0, 100, 100, 0]; 50], &SoundSource::ThisComputer, 40, |_, _| LiveSound {
            silent: false, above_noise: 8.0, sides: [1.0, 0.1], ..Default::default()
        });
        let shown = &frames[39].segments;
        assert!(shown[..25].iter().all(|segment| segment[2] > 85) && shown[25..].iter().all(|segment| segment[2] < 35), "{shown:?}");
    }

    #[test]
    fn the_lights_go_out_in_a_pause_only_when_chosen_and_come_back_at_once() {
        for dark_in_pauses in [true, false] {
            let mut chosen = settings(MusicStyle::Level);
            chosen.detect.dark_in_pauses = dark_in_pauses;
            let frames = frames_for(chosen, &blocks(), &SoundSource::ThisComputer, 60, |seconds, _| {
                let paused = (2.0..5.0).contains(&seconds);
                LiveSound {
                    levels: SoundLevels { volume: if paused { 0.0 } else { 0.9 }, ..Default::default() },
                    silent: paused, above_noise: 8.0, paused, ..Default::default()
                }
            });
            let brightest: Vec<u16> = frames.iter().map(|frame| frame.segments.iter().map(|segment| segment[2]).max().unwrap()).collect();
            assert_eq!(brightest.contains(&0), dark_in_pauses, "{brightest:?}");
            assert!(*brightest.last().unwrap() > 50, "{brightest:?}");
        }
    }

    #[test]
    fn the_test_button_works_for_every_sound() {
        let quiet = LiveSound { silent: false, above_noise: 8.0, ..Default::default() };
        for sound in [
            RuleSound::Kick, RuleSound::Snare, RuleSound::HiHat, RuleSound::BarStart, RuleSound::Drop,
            RuleSound::BuildUp, RuleSound::QuietBreak, RuleSound::BassNote, RuleSound::Chord,
            RuleSound::OwnHit, RuleSound::OwnRange, RuleSound::LoudJump, RuleSound::Energy, RuleSound::Left, RuleSound::Right,
        ] {
            let mut tested = settings(MusicStyle::Pulse);
            tested.strength = 1.0;
            let effect = if HitRange::of_sound(sound).is_some() { RuleEffect::Flash } else { RuleEffect::Glow };
            tested.rules = Some(vec![LightRule { sound, effect, ..LightRule::default() }]);
            let mut source = MusicSource::new_for_test();
            let start = Instant::now();
            let mut brightest_after = |test: Option<usize>, from: u32| {
                source.pending_test_rule = test;
                (from..from + 8).map(|number| {
                    let at = start + FRAME * number;
                    source.frame_from(&quiet, &tested, &blocks(), &SoundSource::ThisComputer, at, at + FRAME).segments[25][2]
                }).max().unwrap()
            };
            let before = brightest_after(None, 0);
            let during = brightest_after(Some(0), 8);
            assert!(during > before + 40, "{sound:?}: {before} then {during}");
        }
    }

    #[test]
    fn older_settings_detect_as_before_and_new_ones_are_kept() {
        let mut stored = serde_json::to_value(settings(MusicStyle::Pulse)).unwrap();
        stored.as_object_mut().unwrap().remove("detect");
        let old: MusicSettings = serde_json::from_value(stored).unwrap();
        assert_eq!(old.listening(), ListenSettings::default());

        let mut new = settings(MusicStyle::Pulse);
        new.detect.snare.threshold = 6.5;
        new.detect.only_key_notes = true;
        new.rules = Some(vec![LightRule { sound: RuleSound::HiHat, effect: RuleEffect::Sparkle, ..LightRule::default() }]);
        let kept: MusicSettings = serde_json::from_value(serde_json::to_value(&new).unwrap()).unwrap();
        assert_eq!(kept.corrected(), new.corrected());
    }
}
