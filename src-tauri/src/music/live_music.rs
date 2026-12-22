use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use super::beat_clock::BeatClock;
pub use super::beat_clock::FlashShape;
pub use super::beat_detection::BeatLine;
use super::color_reaction::{
    apply as apply_reaction, corrected_beats_per_color, follow_mood_in_palette, notes_as_light,
    notes_as_light_in_palette, ColorReaction, ReactionMoment,
};
use super::color_sets::{corrected_custom_colors, CUSTOM_COLORS, RANDOM_COLORS};
use super::note_analysis::circle_of_fifths_target;
use super::frame::{keep_short_flashes, Frame};
use super::frame_writer::FrameSource;
use super::live_activity::{ActivityReader, LiveActivity, LiveSource};
use super::music_rules::{LightRule, RuleSound, MAXIMUM_LIGHT_RULES};
pub use super::music_styles::{TrailSounds, WaveStart};
use super::music_styles::{render, render_rules, HitRange, MusicStyle, StyleHit, StyleMoment, StylePulse, TrailSample};
use super::sound_analysis::SoundLevels;
use super::sound_input::{LiveSound, SoundInput, SoundSource};
use crate::segments::{SegmentColor, SegmentState};


/// How fast the lights settle in silence and wake up with music.
const WAKING_SECONDS: f32 = 0.3;
const SETTLING_SECONDS: f32 = 2.0;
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

fn default_beats_per_color() -> u8 { 1 }
fn default_color_amount() -> f32 { 0.7 }
fn default_beats_per_flash() -> u8 { 1 }
fn default_wave_speed() -> u8 { 25 }
fn default_ripple_tail() -> u8 { 12 }
fn default_sparkle_count() -> u8 { 4 }
fn default_hit_threshold() -> f32 { 3.0 }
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
            beats_per_flash: match self.beats_per_flash {
                1 | 2 | 4 => self.beats_per_flash,
                _ => 1,
            },
            wave_start: self.wave_start,
            wave_speed: self.wave_speed.clamp(10, 45),
            ripple_tail: self.ripple_tail.clamp(6, 20),
            trail_sounds: self.trail_sounds,
            sparkle_count: self.sparkle_count.clamp(1, 6),
            hit_threshold: if self.hit_threshold.is_finite() {
                (self.hit_threshold.clamp(1.5, 12.0) * 10.0).round() / 10.0
            } else {
                default_hit_threshold()
            },
            spectrum_bands: match self.spectrum_bands {
                3 | 8 | 16 => self.spectrum_bands,
                _ => default_spectrum_bands(),
            },
            rules: self.rules.map(|rules| rules.into_iter().take(MAXIMUM_LIGHT_RULES).map(LightRule::corrected).collect()),
            ..self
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
}

/// Turns what the input hears into frames.
pub struct MusicSource {
    pub choices: Arc<Mutex<MusicChoices>>,
    clock: BeatClock,
    last_beat_count: u64,
    presence: f32,
    drift: f32,
    last_moment: Option<Instant>,
    silence_seconds: f32,
    last_levels: SoundLevels,
    tone_target: f32,
    loudness_target: f32,
    last_hit_counts: [u64; 3],
    style_pulses: VecDeque<StylePulse>,
    style_hits: VecDeque<StyleHit>,
    trails: [TrailHistory; 8],
    pending_test_rule: Option<usize>,
    test_level: Option<TestLevel>,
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
            drift: 0.0,
            last_moment: None,
            silence_seconds: SILENCE_TOLERANCE_SECONDS,
            last_levels: SoundLevels::default(),
            tone_target: 0.0,
            loudness_target: 0.0,
            last_hit_counts: [0; 3],
            style_pulses: VecDeque::new(),
            style_hits: VecDeque::new(),
            trails: Default::default(),
            pending_test_rule: None,
            test_level: None,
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
        if let Some(rule) = tested_rule {
            match rule.sound {
                RuleSound::Beat => {
                    let every = u64::from(rule.every_beats.max(1));
                    let highest = self.style_pulses.iter().map(|pulse| pulse.pulse_count).max().unwrap_or(0);
                    let pulse_count = ((highest / every) + 1) * every;
                    self.style_pulses.push_back(StylePulse { started_at: until, pulse_count });
                }
                RuleSound::BassHit | RuleSound::MiddleHit | RuleSound::HighHit => {
                    let range = match rule.sound {
                        RuleSound::BassHit => HitRange::Bass,
                        RuleSound::MiddleHit => HitRange::Middle,
                        _ => HitRange::High,
                    };
                    let seed = self.style_hits.iter().map(|hit| hit.seed).max().unwrap_or(0) + 1;
                    self.style_hits.push_back(StyleHit { started_at: until, range, seed });
                }
                sound => {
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
        ];
        if active_test_sound == Some(RuleSound::Tone) {
            heard_levels[4] = 1.0;
        }
        for (history, heard) in self.trails.iter_mut().zip(heard_levels) {
            history.push(until, heard);
        }
        let hit_ranges = [HitRange::Bass, HitRange::Middle, HitRange::High];
        for (band, hit) in sound.hits.iter().enumerate() {
            if hears_music && hit.count > self.last_hit_counts[band] && hit.last_at.is_some() {
                let first_new = (self.last_hit_counts[band] + 1).max(hit.count.saturating_sub(7));
                for count in first_new..=hit.count {
                    self.style_hits.push_back(StyleHit { started_at: until, range: hit_ranges[band], seed: count });
                }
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
            if let (true, Some(heard_at)) = (hears_music, sound.last_beat_at) {
                self.clock.add_beat(Instant::from_std(heard_at));
            }
        }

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
        let flash_shape = if !uses_rules && settings.style == MusicStyle::Pulse {
            settings.flash_shape.map(FlashShape::corrected)
        } else {
            None
        };
        let color_amount = settings.color_amount;
        let reaction_target = match reaction {
            ColorReaction::FollowTone => self.tone_target,
            ColorReaction::FollowLoudness => self.loudness_target,
            _ => 0.0,
        };
        self.clock.start_frame(until);
        let clock = &mut self.clock;
        let mut pulses: Vec<StylePulse> = self.style_pulses.iter().copied().collect();
        let selected_trail = match settings.trail_sounds {
            TrailSounds::Volume => 0,
            TrailSounds::Bass => 1,
            TrailSounds::Middle => 2,
            TrailSounds::High => 3,
        };
        let sound_trail_samples: [Vec<TrailSample>; 8] = std::array::from_fn(|index| {
            self.trails[index].samples.iter().copied().collect()
        });
        let sound_trail_slices: [&[TrailSample]; 8] = std::array::from_fn(|index| sound_trail_samples[index].as_slice());
        let trail_samples: Vec<TrailSample> = sound_trail_samples[selected_trail].clone();
        let hits: Vec<StyleHit> = self.style_hits.iter().copied().collect();
        let white_flash = settings.white_flash && !settings.strict_colors;
        let note_tint = settings.note_tint && !settings.strict_colors;
        let colors = keep_short_flashes(from, until, |moment| {
            let (pulse, beat_count, new_pulse) = clock.flash_and_count_with_start(moment, tempo, beats_per_flash as u32, flash_shape);
            if let Some(new_pulse) = new_pulse {
                let started_at = if new_pulse.started_at < from { until } else { new_pulse.started_at };
                pulses.push(StylePulse { started_at, pulse_count: new_pulse.pulse_count });
            }
            let reacted = match (reaction, note_tint) {
                (ColorReaction::NotesAsLight, false) => notes_as_light_in_palette(palette, sound.note, color_amount * presence),
                (ColorReaction::FollowMood, _) => follow_mood_in_palette(palette, sound.mood, color_amount * presence),
                _ => apply_reaction(reaction, palette, &ReactionMoment {
                    pulse_steps: beat_count / color_beats,
                    target: reaction_target,
                    amount: color_amount * presence,
                    note: sound.note,
                    mood: sound.mood,
                }),
            };
            let reacted = if note_tint && reaction != ColorReaction::NotesAsLight {
                notes_as_light(&reacted, sound.note, 0.5 * presence)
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
                pulses: &pulses,
                hits: &hits,
                pulse,
                presence,
                strength: settings.strength,
                white_flash,
                note_tint,
                drift: drift_at_until - drift_speed * seconds_before_until,
                tone: shown_tone,
                note: sound.note,
                note_level,
                drums,
                melody,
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
        self.drift = drift_at_until % palette.len().max(1) as f32;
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
        Some(self.frame_from(&sound, &settings, &palette, &source, from, until))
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
    use crate::music::music_rules::{rules_from_style, LightRule, RuleColor, RuleEffect, RuleSound};
    use crate::music::sound_analysis::SoundLevels;
    use crate::music::sound_input::SoundHit;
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
            beats_per_flash: 1,
            wave_start: WaveStart::Center,
            wave_speed: 25,
            ripple_tail: 12,
            trail_sounds: TrailSounds::Volume,
            sparkle_count: 4,
            hit_threshold: 3.0,
            spectrum_bands: 3,
            drum_beats: false,
            white_flash: false,
            note_tint: false,
            strict_colors: false,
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
            Self {
                choices: Arc::new(Mutex::new(MusicChoices {
                    settings: settings(MusicStyle::Pulse),
                    palette: palette(),
                    input: Arc::new(SoundInput::start_for_test()),
                    test_light_rule: None,
                })),
                clock: BeatClock::default(),
                last_beat_count: 0,
                presence: 0.0,
                drift: 0.0,
                last_moment: None,
                silence_seconds: SILENCE_TOLERANCE_SECONDS,
                last_levels: SoundLevels::default(),
                tone_target: 0.0,
                loudness_target: 0.0,
                last_hit_counts: [0; 3],
                style_pulses: VecDeque::new(),
                style_hits: VecDeque::new(),
                trails: Default::default(),
                pending_test_rule: None,
                test_level: None,
            }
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
            hits: [SoundHit { count: 1, last_at: Some(std::time::Instant::now()) }, SoundHit::default(), SoundHit::default()],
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

    #[test]
    fn a_custom_flash_shape_rises_holds_and_fades_in_pulse() {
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
        let calm = brightness_at(0);
        let holding = brightness_at(300);
        let fading = brightness_at(600);
        let late = brightness_at(1200);
        assert!(calm < holding && holding > fading && fading > late, "shape brightness calm {calm}, hold {holding}, fade {fading}, late {late}");
        assert!(holding > 95 && late < 30, "hold {holding}, late {late}");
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
            hits: [SoundHit { count: beat_count, last_at: Some(hit_at) }; 3],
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
            let hit = SoundHit { count: beat_count, last_at: hit_at };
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
        assert!(frame.segments.iter().all(|segment| segment[0] == 0 && segment[1] == 100), "Only my colors overrides white flash and note tint");
    }
}
