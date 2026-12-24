use std::time::Duration;
use serde::{Deserialize, Deserializer, Serialize};
use tokio::time::Instant;

use super::beat_clock::{automatic_flash_level, fade_level_limited, shaped_flash_level, smooth_flash_level};
use super::color_reaction::{color_change_progress, follow as follow_colors, next_on_beat, next_on_beat_transition};
use super::held_notes::HeldNote;
use super::music_rules::{LightRule, RuleArea, RuleColor, RuleEffect, RuleRanges, RuleSound, MAXIMUM_LIGHT_RULES};
use super::note_analysis::{circle_of_fifths_target, note_light};
use super::bass_and_chords::Chord;
use super::sound_analysis::SoundLevels;
use crate::live_scenes::color_mixing::mix;
use crate::segments::SegmentState;

/// How bright the calm version of the colors is in silence, as a share of their brightness.
pub const CALM_BRIGHTNESS: f32 = 0.15;
/// A broad glow keeps the moving wave below the strip's brightness-change limit.
pub(crate) const WAVE_FRONT_WIDTH_SEGMENTS: f32 = 24.0;
/// The time a sparkle or a drum hit takes to fade in the older styles.
const SPARKLE_FADE_MILLISECONDS: u16 = 400;
const DRUM_FADE_MILLISECONDS: u16 = 200;
/// Hits are remembered for a second, so a smooth flash on a hit must be nearly gone by then.
const LONGEST_SMOOTH_HIT_INTERVAL: Duration = Duration::from_millis(500);
const RIPPLE_GAP: Duration = Duration::from_millis(1200);
const WHITE: SegmentState = [0, 0, 100, 0];
/// Above this share of the beat flash, White flash shows white.
const WHITE_FLASH_FROM: f32 = 0.65;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicStyle {
    /// Colors brighten on the beat and fade until the next.
    Pulse,
    /// The strip fills from the center as the music gets louder.
    Level,
    /// Colors drift, faster with livelier music.
    Flow,
    /// Bass at one end, high sounds at the other.
    Spectrum,
    /// Beat-launched color fronts travel along the strip.
    Wave,
    /// A beat sends a bright ring along the strip.
    Ripple,
    /// Recent sound levels travel along the strip.
    Trail,
    /// High hits light repeatable random segments.
    Sparkle,
    /// Bass, middle and high hits light separate parts.
    Drums,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WaveStart {
    #[default]
    Center,
    Ends,
    Start,
    End,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrailSounds {
    #[default]
    Volume,
    Bass,
    Middle,
    High,
}

pub fn deserialize_wave_start<'de, D>(deserializer: D) -> Result<WaveStart, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match serde_json::Value::deserialize(deserializer).ok().as_ref().and_then(|value| value.as_str()) {
        Some("ends") => WaveStart::Ends,
        Some("start") => WaveStart::Start,
        Some("end") => WaveStart::End,
        _ => WaveStart::Center,
    })
}

pub fn deserialize_trail_sounds<'de, D>(deserializer: D) -> Result<TrailSounds, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(match serde_json::Value::deserialize(deserializer).ok().as_ref().and_then(|value| value.as_str()) {
        Some("bass") => TrailSounds::Bass,
        Some("middle") => TrailSounds::Middle,
        Some("high") => TrailSounds::High,
        _ => TrailSounds::Volume,
    })
}

#[derive(Debug, Clone, Copy)]
pub struct StylePulse {
    pub started_at: Instant,
    pub pulse_count: u64,
    /// From 0 to 1, how strong the beat is.
    pub strength: f32,
}

/// What was hit. The styles only use the first three.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitRange {
    Bass,
    Middle,
    High,
    Kick,
    Snare,
    HiHat,
    BarStart,
    Drop,
    OwnRange,
    LoudJump,
    /// A hit in the range of a rule, at its place in `RuleRanges`.
    RuleRange(u8),
}

impl HitRange {
    const SHARED: [Self; 10] = [
        Self::Bass, Self::Middle, Self::High, Self::Kick, Self::Snare, Self::HiHat, Self::BarStart, Self::Drop,
        Self::OwnRange, Self::LoudJump,
    ];

    /// The one at this place in every list with one value for each.
    pub fn at(index: usize) -> Self {
        Self::SHARED.get(index).copied().unwrap_or_else(|| Self::RuleRange((index - Self::SHARED.len()) as u8))
    }

    pub fn index(self) -> usize {
        match self {
            Self::RuleRange(place) => Self::SHARED.len() + usize::from(place),
            shared => Self::SHARED.iter().position(|&listed| listed == shared).unwrap_or_default(),
        }
    }

    pub fn of_rule(rule: &LightRule, ranges: &RuleRanges) -> Option<Self> {
        let own = ranges.place(rule).filter(|_| rule.sound == RuleSound::OwnHit).map(|place| Self::RuleRange(place as u8));
        own.or_else(|| Self::of_sound(rule.sound))
    }

    /// What a rule without a range of its own follows.
    pub fn of_sound(sound: RuleSound) -> Option<Self> {
        match sound {
            RuleSound::BassHit => Some(Self::Bass),
            RuleSound::MiddleHit => Some(Self::Middle),
            RuleSound::HighHit => Some(Self::High),
            RuleSound::Kick => Some(Self::Kick),
            RuleSound::Snare => Some(Self::Snare),
            RuleSound::HiHat => Some(Self::HiHat),
            RuleSound::BarStart => Some(Self::BarStart),
            RuleSound::Drop => Some(Self::Drop),
            RuleSound::OwnHit => Some(Self::OwnRange),
            RuleSound::LoudJump => Some(Self::LoudJump),
            _ => None,
        }
    }
}

pub const HIT_RANGE_COUNT: usize = HitRange::SHARED.len() + MAXIMUM_LIGHT_RULES;
/// The sounds with a level that can travel along the strip.
pub const TRAIL_COUNT: usize = SHARED_TRAILS + MAXIMUM_LIGHT_RULES;
/// After these come the ranges of the rules.
const SHARED_TRAILS: usize = 16;

#[derive(Debug, Clone, Copy)]
pub struct StyleHit {
    pub started_at: Instant,
    pub range: HitRange,
    pub seed: u64,
    /// From 0 to 1, compared with the strongest recent one.
    pub strength: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct TrailSample {
    pub at: Instant,
    pub level: f32,
}

#[derive(Clone, Copy)]
/// What a style needs for one moment.
pub struct StyleMoment<'moment> {
    pub palette: &'moment [SegmentState],
    pub levels: SoundLevels,
    pub spectrum: &'moment [f32; 16],
    pub spectrum_bands: u8,
    pub at: Instant,
    pub wave_start: WaveStart,
    pub wave_speed: u8,
    pub ripple_tail: u8,
    pub trail_speed: u8,
    pub trail_samples: &'moment [TrailSample],
    pub sparkle_count: u8,
    pub beats_per_color: u8,
    /// From 0 sharp to 100 smooth. `None` keeps the older timing.
    pub smoothness: Option<u8>,
    /// The measured time between pulses and between hits of each range.
    pub pulse_interval: Option<Duration>,
    /// How long a beat flash without any chosen timing takes to fade to about a third.
    pub automatic_fade: Duration,
    pub hit_intervals: [Option<Duration>; HIT_RANGE_COUNT],
    pub pulses: &'moment [StylePulse],
    pub hits: &'moment [StyleHit],
    /// Cumulative counts that never go down during a music session, for next-color rules.
    pub pulse_count: u64,
    pub hit_counts: [u64; HIT_RANGE_COUNT],
    /// From 1 at a beat to 0 before the next.
    pub pulse: f32,
    /// From 0 in silence to 1 while music plays.
    pub presence: f32,
    /// From 0 (gentle) to 1 (strong).
    pub strength: f32,
    /// Whether places without light may be fully dark, instead of dim.
    pub goes_dark: bool,
    /// Flash beat flashes white.
    pub white_flash: bool,
    /// Keep all colors within the selected palette.
    pub strict_colors: bool,
    /// How many segments the colors have drifted, for Flow.
    pub drift: f32,
    /// From 0 to 1, low for deep sounds and high for bright ones.
    pub tone: f32,
    /// The strongest note, C = 0, and its place in the circle of fifths.
    pub note: Option<u8>,
    pub note_level: f32,
    /// The drum and melody levels.
    pub drums: f32,
    pub melody: f32,
    /// From 0 to 1, how clearly the music rises, and whether its bass went away.
    pub build_up: f32,
    pub quiet_break: f32,
    /// The deepest note and the chord, and from 0 to 1 how strongly they sound.
    pub bass_note: Option<u8>,
    pub bass_note_level: f32,
    pub chord: Option<Chord>,
    pub chord_level: f32,
    /// The range that the user picked, how lively the music is, and the left and right channel.
    pub own_range: f32,
    pub energy: f32,
    pub sides: [f32; 2],
    /// The ranges of the rules, with the level and the held note in each.
    pub rule_ranges: RuleRanges,
    pub range_levels: [f32; MAXIMUM_LIGHT_RULES],
    pub held_notes: [HeldNote; MAXIMUM_LIGHT_RULES],
    /// The time that patches have wandered.
    pub wandered_seconds: f32,
    /// Recent trail samples for volume, bass, middle, high, tone, note, drums, melody, build-up,
    /// break, bass note, chord, own range, energy, left, right and the ranges of the rules.
    pub sound_trails: [&'moment [TrailSample]; TRAIL_COUNT],
}

/// Returns the color of every segment.
pub fn render(style: MusicStyle, moment: &StyleMoment) -> Vec<SegmentState> {
    let segment_count = moment.palette.len();
    let lowest = lowest_level(moment);
    let wave_colors = if style == MusicStyle::Wave { distinct_lit_colors(moment.palette) } else { Vec::new() };
    let wave_launches = if style == MusicStyle::Wave {
        wave_launches_from_pulses(moment.pulses, moment.beats_per_color)
    } else {
        Vec::new()
    };
    let ripple_launches = if style == MusicStyle::Ripple { ripple_launches(moment.pulses, moment.at) } else { Vec::new() };
    (0..segment_count)
        .map(|position| {
            let (color, raw_share) = match style {
                MusicStyle::Pulse => {
                    let pulse = moment.pulse.clamp(0.0, 1.0);
                    let color = if moment.white_flash && pulse >= WHITE_FLASH_FROM { WHITE } else { moment.palette[position] };
                    (color, pulse)
                }
                MusicStyle::Level => (moment.palette[position], fill_share(moment.levels.volume, position, segment_count, WaveStart::Center)),
                MusicStyle::Flow => {
                    let shift = moment.drift.rem_euclid(segment_count.max(1) as f32) as usize;
                    let color = moment.palette[(position + segment_count - shift) % segment_count.max(1)];
                    (color, 0.5 + 0.5 * moment.levels.volume.clamp(0.0, 1.0))
                }
                MusicStyle::Spectrum => {
                    let along = position as f32 / (segment_count.max(2) - 1) as f32;
                    let level = spectrum_level(moment.spectrum, moment.spectrum_bands, along, moment.levels);
                    (moment.palette[position], level)
                }
                MusicStyle::Wave => {
                    if wave_colors.is_empty() || wave_launches.is_empty() {
                        (moment.palette[position], 0.0)
                    } else {
                        let speed = f32::from(moment.wave_speed.max(1));
                        let along = distance_from_start(position, segment_count, moment.wave_start);
                        let color = wave_color_from_launches(
                            &wave_launches, &wave_colors, along, speed, moment.at, moment.palette[position],
                        );
                        let share = wave_front_from_launches(
                            &wave_launches, along, speed, moment.at, WAVE_FRONT_WIDTH_SEGMENTS,
                        );
                        (color, share)
                    }
                }
                MusicStyle::Ripple => {
                    let along = distance_from_start(position, segment_count, moment.wave_start);
                    let share = ripple_share(along, ripple_launches.iter().map(|&at| (at, 1.0)), moment.at, moment.wave_speed, moment.ripple_tail);
                    (moment.palette[position], share)
                }
                MusicStyle::Trail => {
                    let along = distance_from_start(position, segment_count, moment.wave_start);
                    let share = trail_share(along, moment.trail_samples, moment.at, moment.trail_speed);
                    (moment.palette[position], share)
                }
                MusicStyle::Sparkle => {
                    let share = moment.hits.iter()
                        .filter(|hit| hit.range == HitRange::High && hit.started_at <= moment.at)
                        .filter(|hit| sparkle_positions(hit.seed, segment_count, moment.sparkle_count).contains(&position))
                        .map(|hit| {
                            let age = moment.at.saturating_duration_since(hit.started_at);
                            hit_flash_level(moment.smoothness, SPARKLE_FADE_MILLISECONDS, age, sparkle_interval(moment.smoothness, moment.hit_intervals[HitRange::High.index()]))
                        })
                        .fold(0.0f32, f32::max);
                    (moment.palette[position], share)
                }
                MusicStyle::Drums => {
                    let share = moment.hits.iter()
                        .filter(|hit| hit.started_at <= moment.at && hit_lights_position(hit.range, position, segment_count))
                        .map(|hit| {
                            let age = moment.at.saturating_duration_since(hit.started_at);
                            hit_flash_level(moment.smoothness, DRUM_FADE_MILLISECONDS, age, moment.hit_intervals[hit.range.index()])
                        })
                        .fold(0.0f32, f32::max);
                    (moment.palette[position], share)
                }
            };
            finish_segment(moment.palette[position], color, raw_share, moment, lowest)
        })
        .collect()
}

/// Returns the color of every segment when the rules replace the style.
pub fn render_rules(rules: &[LightRule], moment: &StyleMoment) -> Vec<SegmentState> {
    let segment_count = moment.palette.len();
    let lowest = lowest_level(moment);
    let frames: Vec<RuleFrame> = rules.iter()
        .map(|rule| RuleFrame::new(rule, moment, segment_count))
        .collect();
    let mut colors = moment.palette.to_vec();

    // Color first, in list order, so a later color rule wins where areas overlap.
    for (rule, frame) in rules.iter().zip(&frames) {
        if !rule.enabled {
            continue;
        }
        match rule.effect {
            RuleEffect::NextColor => {
                let steps = next_color_steps(rule, moment);
                if steps == 0 {
                    continue;
                }
                let progress = next_color_progress(rule, moment, steps);
                for copy in &frame.copies {
                    let sub: Vec<SegmentState> = copy.segments.iter().map(|&(position, _)| colors[position]).collect();
                    let changed = match progress {
                        Some(progress) => next_on_beat_transition(&sub, steps, progress, moment.strict_colors),
                        None => next_on_beat(&sub, steps),
                    };
                    for (&(position, _), color) in copy.segments.iter().zip(changed) {
                        colors[position] = color;
                    }
                }
            }
            RuleEffect::ColorWave => {
                let wave_colors = distinct_lit_colors(&colors);
                if wave_colors.is_empty() || frame.wave_launches.is_empty() {
                    continue;
                }
                let speed = f32::from(rule.speed.max(1));
                for copy in &frame.copies {
                    for &(position, local) in &copy.segments {
                        let along = distance_from_start(local, copy.length, rule.start);
                        colors[position] = wave_color_from_launches(
                            &frame.wave_launches, &wave_colors, along, speed, moment.at, colors[position],
                        );
                    }
                }
            }
            RuleEffect::FollowColor => {
                let Some(target) = color_place(rule, moment) else { continue };
                let amount = rule.amount.clamp(0.0, 1.0) * moment.presence.clamp(0.0, 1.0);
                if amount <= 0.0 {
                    continue;
                }
                for copy in &frame.copies {
                    let sub: Vec<SegmentState> = copy.segments.iter().map(|&(position, _)| colors[position]).collect();
                    let changed = follow_colors(&sub, target, amount);
                    for (&(position, _), color) in copy.segments.iter().zip(changed) {
                        colors[position] = color;
                    }
                }
            }
            RuleEffect::Drift => {
                for copy in &frame.copies {
                    let mut sub: Vec<SegmentState> = copy.segments.iter().map(|&(position, _)| colors[position]).collect();
                    drift_colors(&mut sub, moment.drift);
                    for (&(position, _), color) in copy.segments.iter().zip(sub) {
                        colors[position] = color;
                    }
                }
            }
            _ => {}
        }
    }

    let palette_colors = distinct_lit_colors(moment.palette);
    (0..segment_count)
        .map(|position| {
            let mut brightest = 0.0f32;
            let mut best_color = colors[position];
            let mut patches: Vec<(SegmentState, f32)> = Vec::new();
            let mut patch_wins = false;
            for (rule, frame) in rules.iter().zip(&frames) {
                if !rule.enabled || !is_light_effect(rule.effect) {
                    continue;
                }
                let Some(area_position) = frame.lookup[position] else { continue };
                let raw = light_rule_share(rule, frame, moment, area_position.local, area_position.length);
                let intensity = (raw * rule.brightness).clamp(0.0, 1.0);
                let is_patch = rule.effect == RuleEffect::Patches;
                if intensity > brightest || (is_patch && intensity > 0.0) {
                    let color = match rule.color {
                        RuleColor::Own => {
                            let is_white = !rule.flashes_like_pulse() || raw >= WHITE_FLASH_FROM;
                            if moment.white_flash && is_white && rule.effect == RuleEffect::Flash && rule.sound == RuleSound::Beat {
                                WHITE
                            } else {
                                colors[position]
                            }
                        }
                        RuleColor::White => if moment.strict_colors && !moment.white_flash { colors[position] } else { WHITE },
                        RuleColor::NoteLight => if moment.strict_colors {
                            colors[position]
                        } else {
                            note_light_color(note_of_sound(rule.sound, moment)).unwrap_or(colors[position])
                        },
                        RuleColor::SetColor(index) => palette_colors.get(index)
                            .or_else(|| palette_colors.last())
                            .copied()
                            .unwrap_or(colors[position]),
                    };
                    if is_patch {
                        patches.push((color, intensity * intensity));
                    }
                    if intensity > brightest {
                        (brightest, best_color, patch_wins) = (intensity, color, is_patch);
                    }
                }
            }
            if patch_wins && patches.len() > 1 {
                best_color = mix(&patches);
            }
            finish_segment(moment.palette[position], best_color, brightest, moment, lowest)
        })
        .collect()
}

fn calm_brightness(moment: &StyleMoment) -> f32 {
    if moment.goes_dark { 0.0 } else { CALM_BRIGHTNESS }
}

fn lowest_level(moment: &StyleMoment) -> f32 {
    1.0 - (1.0 - calm_brightness(moment)) * moment.strength.clamp(0.0, 1.0)
}

fn between(lowest: f32, share: f32) -> f32 {
    let share = if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 };
    lowest + (1.0 - lowest) * share
}

fn finish_segment(original: SegmentState, color: SegmentState, raw_share: f32, moment: &StyleMoment, lowest: f32) -> SegmentState {
    let share = between(lowest, raw_share);
    let calm = calm_brightness(moment);
    let share = calm + (share - calm) * moment.presence.clamp(0.0, 1.0);
    let [hue, saturation, brightness, _] = color;
    // A lit color stays at 1 or more, as 0 means off
    let least = if moment.goes_dark { 0 } else { 1 };
    let scaled = (f32::from(brightness) * share).round() as u16;
    let is_dark = original[2] == 0;
    [hue, saturation, if is_dark || brightness == 0 { 0 } else { scaled.max(least) }, 0]
}

#[derive(Clone, Copy)]
struct AreaPosition {
    local: usize,
    length: usize,
}

struct AreaCopy {
    length: usize,
    /// Strip position and local position in this copy, in local order.
    segments: Vec<(usize, usize)>,
}

fn area_copies(segment_count: usize, area: RuleArea) -> Vec<AreaCopy> {
    let area = area.corrected();
    if segment_count == 0 || area.from_percent >= area.to_percent {
        return Vec::new();
    }
    let base: Vec<usize> = (0..segment_count)
        .filter(|&position| {
            let percent = (position as f32 + 0.5) * 100.0 / segment_count as f32;
            percent >= area.from_percent && percent <= area.to_percent
        })
        .collect();
    if base.is_empty() {
        return Vec::new();
    }
    let length = base.len();
    let mut copies = vec![AreaCopy {
        length,
        segments: base.iter().copied().enumerate().map(|(local, position)| (position, local)).collect(),
    }];
    if area.mirrored {
        let mirrored: Vec<(usize, usize)> = base.iter().copied().enumerate()
            .map(|(local, position)| (segment_count.saturating_sub(1).saturating_sub(position), local))
            .filter(|(position, _)| !base.contains(position))
            .collect();
        if !mirrored.is_empty() {
            copies.push(AreaCopy { length, segments: mirrored });
        }
    }
    copies
}

fn area_lookup(segment_count: usize, copies: &[AreaCopy]) -> Vec<Option<AreaPosition>> {
    let mut lookup = vec![None; segment_count];
    for copy in copies {
        for &(position, local) in &copy.segments {
            if lookup[position].is_none() {
                lookup[position] = Some(AreaPosition { local, length: copy.length });
            }
        }
    }
    lookup
}

struct RuleFrame {
    copies: Vec<AreaCopy>,
    lookup: Vec<Option<AreaPosition>>,
    events: Vec<RuleEvent>,
    wave_launches: Vec<WaveLaunch>,
    /// With the share of its light that each ring gets.
    ripple_launches: Vec<(Instant, f32)>,
}

#[derive(Clone, Copy)]
struct RuleEvent {
    started_at: Instant,
    seed: u64,
    color_index: u64,
    /// The share of its light that this hit gets.
    light: f32,
}

impl RuleFrame {
    fn new(rule: &LightRule, moment: &StyleMoment, segment_count: usize) -> Self {
        let copies = area_copies(segment_count, rule.area);
        let lookup = area_lookup(segment_count, &copies);
        let events = rule_events(rule, moment);
        let wave_launches = events.iter()
            .map(|event| WaveLaunch { started_at: event.started_at, color_index: event.color_index, light: event.light })
            .collect();
        let ripple_launches = if rule.effect == RuleEffect::Ripple {
            ripple_launches_from_events(&events, moment.at)
        } else {
            Vec::new()
        };
        Self { copies, lookup, events, wave_launches, ripple_launches }
    }
}

fn rule_events(rule: &LightRule, moment: &StyleMoment) -> Vec<RuleEvent> {
    match rule.sound {
        RuleSound::Beat => {
            let every = u64::from(rule.every_beats.max(1));
            moment.pulses.iter()
                .filter(|pulse| pulse.pulse_count % every == 0)
                .map(|pulse| RuleEvent {
                    started_at: pulse.started_at,
                    seed: pulse.pulse_count,
                    color_index: (pulse.pulse_count / every).saturating_sub(1),
                    light: rule.hit_light(pulse.strength),
                })
                .collect()
        }
        _ => match HitRange::of_rule(rule, &moment.rule_ranges) {
            Some(range) => moment.hits.iter()
                .filter(|hit| hit.range == range)
                .map(|hit| RuleEvent {
                    started_at: hit.started_at,
                    seed: hit.seed,
                    color_index: hit.seed.saturating_sub(1),
                    light: rule.hit_light(hit.strength),
                })
                .collect(),
            None => Vec::new(),
        },
    }
}

fn note_light_color(note: Option<u8>) -> Option<SegmentState> {
    note.map(|note| {
        let light = note_light(note);
        [light.hue, light.saturation, 100, 0]
    })
}

fn sound_level(sound: RuleSound, moment: &StyleMoment) -> f32 {
    match sound {
        RuleSound::Volume => moment.levels.volume,
        RuleSound::Bass => moment.levels.bass,
        RuleSound::Middle => moment.levels.middle,
        RuleSound::High => moment.levels.high,
        RuleSound::Tone => moment.tone,
        RuleSound::Note => moment.note_level,
        RuleSound::Drums => moment.drums,
        RuleSound::Melody => moment.melody,
        RuleSound::BuildUp => moment.build_up,
        RuleSound::QuietBreak => moment.quiet_break,
        RuleSound::BassNote => moment.bass_note_level,
        RuleSound::Chord => moment.chord_level,
        RuleSound::OwnRange => moment.own_range,
        RuleSound::Energy => moment.energy,
        RuleSound::Left => moment.sides[0],
        RuleSound::Right => moment.sides[1],
        _ => 0.0,
    }
}

/// Where in the palette a sound moves the colors, or `None` while it leaves them alone.
fn color_place(rule: &LightRule, moment: &StyleMoment) -> Option<f32> {
    match rule.sound {
        RuleSound::BassNote => moment.bass_note.map(circle_of_fifths_target),
        RuleSound::Chord => moment.chord.map(Chord::place),
        _ => Some(rule_level(rule, moment)),
    }
}

/// How strong the sound of a rule is, in its own range if it has one.
fn rule_level(rule: &LightRule, moment: &StyleMoment) -> f32 {
    match (moment.rule_ranges.place(rule), rule.sound) {
        (Some(place), RuleSound::HeldNote) => moment.held_notes[place].level(rule.grow_seconds),
        (Some(place), _) => moment.range_levels[place],
        (None, sound) => sound_level(sound, moment),
    }
}

/// How bright a place is that several wandering spots may cover. They grow with the sound.
fn patches_share(rule: &LightRule, level: f32, local: usize, length: usize, seconds: f32) -> f32 {
    if level <= 0.0 {
        return 0.0;
    }
    let half_width = f32::from(rule.size.max(3)) * (0.5 + level) / 2.0;
    // Rules in other colors wander elsewhere
    let color = match rule.color {
        RuleColor::SetColor(index) => index as f32,
        _ => 5.0,
    };
    let count = f32::from(rule.count);
    let nearest = (0..rule.count).map(f32::from).map(|spot| {
        let turn = spot * 2.4 + color * 1.9;
        let wander = 0.15 * (seconds * (0.21 + 0.04 * (turn.sin())) + turn).sin() + 0.1 * (seconds * 0.37 + turn * 1.7).sin();
        let along = (spot + 0.5) / count + wander + 0.25 * (color * 2.4).sin();
        // Turns around at the ends
        let place = (along.rem_euclid(2.0) - 1.0).abs();
        let center = (1.0 - place) * length.saturating_sub(1) as f32;
        (local as f32 - center).abs()
    }).fold(f32::MAX, f32::min);
    let near = nearest / half_width;
    level.clamp(0.0, 1.0).powf(0.7) * (-near * near).exp()
}

/// How much of a sparkle reaches a place, which is all of it over the size of the sparkle.
fn sparkle_share(event: &RuleEvent, rule: &LightRule, local: usize, length: usize) -> f32 {
    let half_size = f32::from(rule.size.max(1) - 1) / 2.0;
    sparkle_positions(event.seed, length, rule.count).into_iter()
        .map(|center| (1.0 - (local.abs_diff(center) as f32 - half_size)).clamp(0.0, 1.0))
        .fold(0.0, f32::max)
}

/// The note that gives a rule the color of its light.
fn note_of_sound(sound: RuleSound, moment: &StyleMoment) -> Option<u8> {
    match sound {
        RuleSound::BassNote => moment.bass_note,
        RuleSound::Chord => moment.chord.map(|chord| chord.root),
        _ => moment.note,
    }
}

fn is_light_effect(effect: RuleEffect) -> bool {
    !matches!(effect, RuleEffect::NextColor | RuleEffect::FollowColor)
}

fn hit_flash_level(smoothness: Option<u8>, legacy_fade_milliseconds: u16, age: Duration, interval: Option<Duration>) -> f32 {
    match smoothness {
        Some(smoothness) => smooth_hit_level(smoothness, age, interval),
        None => fade_level_limited(legacy_fade_milliseconds, age, interval),
    }
}

/// The time that a sparkle has to fade. The next hit lights other places, so a smooth sparkle can
/// fade on after it. Without this, fast hi-hats would leave Sharp and Smooth the same.
fn sparkle_interval(smoothness: Option<u8>, between_hits: Option<Duration>) -> Option<Duration> {
    if smoothness.is_some() { Some(LONGEST_SMOOTH_HIT_INTERVAL) } else { between_hits }
}

fn smooth_hit_level(smoothness: u8, age: Duration, interval: Option<Duration>) -> f32 {
    smooth_flash_level(smoothness, age, interval.map(|interval| interval.min(LONGEST_SMOOTH_HIT_INTERVAL)))
}

fn rule_interval(rule: &LightRule, moment: &StyleMoment) -> Option<Duration> {
    match rule.sound {
        RuleSound::Beat => moment.pulse_interval.map(|interval| interval * u32::from(rule.every_beats.max(1))),
        _ => HitRange::of_rule(rule, &moment.rule_ranges).and_then(|range| moment.hit_intervals[range.index()]),
    }
}

fn rule_flash_level(rule: &LightRule, age: Duration, interval: Option<Duration>, moment: &StyleMoment) -> f32 {
    if let Some(smoothness) = rule.smoothness {
        if rule.sound == RuleSound::Beat {
            smooth_flash_level(smoothness, age, interval)
        } else {
            smooth_hit_level(smoothness, age, interval)
        }
    } else if let Some(shape) = rule.flash_shape {
        shaped_flash_level(shape, age, interval)
    } else if rule.automatic_fade {
        automatic_flash_level(moment.automatic_fade, age)
    } else {
        fade_level_limited(rule.fade_milliseconds, age, interval)
    }
}

fn light_rule_share(rule: &LightRule, frame: &RuleFrame, moment: &StyleMoment, local: usize, length: usize) -> f32 {
    match rule.effect {
        RuleEffect::Flash => {
            let interval = rule_interval(rule, moment);
            frame.events.iter()
                .filter(|event| event.started_at <= moment.at)
                .map(|event| {
                    let age = moment.at.saturating_duration_since(event.started_at);
                    event.light * rule_flash_level(rule, age, interval, moment)
                })
                .fold(0.0f32, f32::max)
        }
        RuleEffect::Ripple => {
            let along = distance_from_start(local, length, rule.start);
            ripple_share(along, frame.ripple_launches.iter().copied(), moment.at, rule.speed, rule.tail)
        }
        RuleEffect::ColorWave => {
            if frame.wave_launches.is_empty() {
                return 0.0;
            }
            let speed = f32::from(rule.speed.max(1));
            let along = distance_from_start(local, length, rule.start);
            let width = speed * f32::from(rule.fade_milliseconds.max(1)) / 1000.0;
            wave_front_from_launches(&frame.wave_launches, along, speed, moment.at, width)
        }
        RuleEffect::Sparkle => {
            let between = rule_interval(rule, moment);
            let interval = if rule.sound == RuleSound::Beat { between } else { sparkle_interval(rule.smoothness, between) };
            frame.events.iter()
                .filter(|event| event.started_at <= moment.at)
                .map(|event| {
                    let share = sparkle_share(event, rule, local, length);
                    if share <= 0.0 {
                        return 0.0;
                    }
                    let age = moment.at.saturating_duration_since(event.started_at);
                    share * event.light * rule_flash_level(rule, age, interval, moment)
                })
                .fold(0.0f32, f32::max)
        }
        RuleEffect::Fill => fill_share(rule_level(rule, moment), local, length, rule.start),
        RuleEffect::Glow => rule_level(rule, moment),
        RuleEffect::Patches => patches_share(rule, rule_level(rule, moment), local, length, moment.wandered_seconds),
        RuleEffect::Trail => {
            let along = distance_from_start(local, length, rule.start);
            let samples = trail_samples_for(rule, moment);
            trail_share(along, samples, moment.at, rule.speed)
        }
        RuleEffect::Drift => 0.5 + 0.5 * rule_level(rule, moment),
        RuleEffect::Spectrum => {
            let along = local as f32 / (length.max(2) - 1) as f32;
            spectrum_level(moment.spectrum, rule.bands, along, moment.levels)
        }
        RuleEffect::NextColor | RuleEffect::FollowColor => 0.0,
    }
}

fn trail_samples_for<'a>(rule: &LightRule, moment: &'a StyleMoment<'_>) -> &'a [TrailSample] {
    if let Some(place) = moment.rule_ranges.place(rule) {
        return moment.sound_trails[SHARED_TRAILS + place];
    }
    let index = match rule.sound {
        RuleSound::Volume => 0,
        RuleSound::Bass => 1,
        RuleSound::Middle => 2,
        RuleSound::High => 3,
        RuleSound::Tone => 4,
        RuleSound::Note => 5,
        RuleSound::Drums => 6,
        RuleSound::Melody => 7,
        RuleSound::BuildUp => 8,
        RuleSound::QuietBreak => 9,
        RuleSound::BassNote => 10,
        RuleSound::Chord => 11,
        RuleSound::OwnRange => 12,
        RuleSound::Energy => 13,
        RuleSound::Left => 14,
        RuleSound::Right => 15,
        _ => return &[],
    };
    moment.sound_trails[index]
}

fn next_color_steps(rule: &LightRule, moment: &StyleMoment) -> u64 {
    match rule.sound {
        RuleSound::Beat => {
            let every = u64::from(rule.every_beats.max(1));
            let count = if moment.pulse_count > 0 {
                moment.pulse_count
            } else {
                moment.pulses.iter()
                    .filter(|pulse| pulse.started_at <= moment.at)
                    .map(|pulse| pulse.pulse_count)
                    .max()
                    .unwrap_or(0)
            };
            count / every
        }
        _ => match HitRange::of_rule(rule, &moment.rule_ranges) {
            Some(range) => {
                let count = moment.hit_counts[range.index()];
                if count > 0 {
                    count
                } else {
                    moment.hits.iter()
                        .filter(|hit| hit.range == range && hit.started_at <= moment.at)
                        .count() as u64
                }
            }
            None => 0,
        },
    }
}

/// How far the newest color change of a rule has come. `None` changes at once, as older rules do.
fn next_color_progress(rule: &LightRule, moment: &StyleMoment, steps: u64) -> Option<f32> {
    let smoothness = rule.smoothness?;
    let every = u64::from(rule.every_beats.max(1));
    let newest_change = match rule.sound {
        RuleSound::Beat => moment.pulses.iter().rev()
            .find(|pulse| pulse.pulse_count == steps * every)
            .map(|pulse| pulse.started_at),
        _ => HitRange::of_rule(rule, &moment.rule_ranges).and_then(|range| {
            moment.hits.iter().rev().find(|hit| hit.range == range).map(|hit| hit.started_at)
        }),
    };
    // A change that is no longer remembered finished long ago
    let Some(started_at) = newest_change else { return Some(1.0) };
    let interval = rule_interval(rule, moment)
        .unwrap_or_else(|| Duration::from_millis(500) * u32::from(rule.every_beats.max(1)));
    Some(color_change_progress(smoothness, moment.at.saturating_duration_since(started_at), interval))
}

fn fill_share(level: f32, local: usize, length: usize, start: WaveStart) -> f32 {
    if length == 0 {
        return 0.0;
    }
    let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
    if length == 1 {
        return level;
    }
    let position = local as f32;
    let last = length.saturating_sub(1) as f32;
    let (raw_distance, reference) = match start {
        WaveStart::Center => ((position + 0.5 - length as f32 / 2.0).abs(), length as f32 / 2.0),
        WaveStart::Ends => (position.min(last - position), length as f32 / 2.0),
        WaveStart::Start => (position, length as f32),
        WaveStart::End => (last - position, length as f32),
    };
    (level * reference - raw_distance).clamp(0.0, 1.0)
}

fn spectrum_level(spectrum: &[f32; 16], spectrum_bands: u8, along: f32, levels: SoundLevels) -> f32 {
    match spectrum_bands {
        8 | 16 => {
            let band_count = usize::from(spectrum_bands);
            let band_position = along * (band_count - 1) as f32;
            let lower = band_position.floor() as usize;
            let upper = (lower + 1).min(band_count - 1);
            let band = |number: usize| {
                if band_count == 8 {
                    (spectrum[number * 2] + spectrum[number * 2 + 1]) / 2.0
                } else {
                    spectrum[number]
                }
            };
            let lower_level = band(lower);
            lower_level + (band(upper) - lower_level) * band_position.fract()
        }
        _ => {
            let SoundLevels { bass, middle, high, .. } = levels;
            if along < 0.5 {
                bass + (middle - bass) * along * 2.0
            } else {
                middle + (high - middle) * (along - 0.5) * 2.0
            }
        }
    }
}

fn drift_colors(colors: &mut [SegmentState], drift: f32) {
    let length = colors.len();
    if length == 0 {
        return;
    }
    let shift = drift.rem_euclid(length as f32) as usize;
    let original = colors.to_vec();
    for (position, color) in colors.iter_mut().enumerate() {
        *color = original[(position + length - shift) % length];
    }
}

fn ripple_launches_from_events(events: &[RuleEvent], moment: Instant) -> Vec<(Instant, f32)> {
    let mut starts: Vec<Instant> = events.iter()
        .map(|event| event.started_at)
        .filter(|&started_at| started_at <= moment)
        .collect();
    ripple_launches_from_starts(&mut starts).into_iter()
        .map(|started_at| (started_at, events.iter().find(|event| event.started_at == started_at).map_or(1.0, |event| event.light)))
        .collect()
}

fn ripple_launches(pulses: &[StylePulse], moment: Instant) -> Vec<Instant> {
    let mut starts: Vec<Instant> = pulses.iter()
        .map(|pulse| pulse.started_at)
        .filter(|&started_at| started_at <= moment)
        .collect();
    ripple_launches_from_starts(&mut starts)
}

fn ripple_launches_from_starts(starts: &mut Vec<Instant>) -> Vec<Instant> {
    starts.sort_unstable();
    let mut launches = Vec::new();
    for &started_at in starts.iter() {
        if launches.last().is_none_or(|last| started_at.saturating_duration_since(*last) >= RIPPLE_GAP) {
            launches.push(started_at);
        }
    }
    launches
}

fn ripple_share(along: f32, launches: impl Iterator<Item = (Instant, f32)>, at: Instant, speed: u8, tail: u8) -> f32 {
    let travel = f32::from(speed.max(1));
    let tail = f32::from(tail.max(1));
    launches
        .map(|(started_at, light)| {
            let distance = at.saturating_duration_since(started_at).as_secs_f32() * travel;
            let difference = (distance - along).abs();
            if difference <= tail * 3.0 { light * (-difference / tail).exp() } else { 0.0 }
        })
        .fold(0.0f32, f32::max)
}

fn trail_share(along: f32, samples: &[TrailSample], at: Instant, speed: u8) -> f32 {
    let target = at.checked_sub(Duration::from_secs_f32(along / f32::from(speed.max(1))));
    let level = target.map_or(0.0, |target| trail_level(samples, target));
    // A softer peak keeps fast changes below the strip's flash limiter.
    level * 0.7
}

fn distance_from_start(position: usize, segment_count: usize, start: WaveStart) -> f32 {
    match start {
        WaveStart::Center => (position as f32 - (segment_count.saturating_sub(1) as f32 / 2.0)).abs(),
        WaveStart::Ends => position.min(segment_count.saturating_sub(1).saturating_sub(position)) as f32,
        WaveStart::Start => position as f32,
        WaveStart::End => segment_count.saturating_sub(1).saturating_sub(position) as f32,
    }
}

fn trail_level(samples: &[TrailSample], target: Instant) -> f32 {
    let Some(first) = samples.first() else { return 0.0 };
    if target <= first.at {
        return first.level;
    }
    for pair in samples.windows(2) {
        if target <= pair[1].at {
            let span = pair[1].at.saturating_duration_since(pair[0].at).as_secs_f32();
            let part = target.saturating_duration_since(pair[0].at).as_secs_f32() / span.max(f32::EPSILON);
            return pair[0].level + (pair[1].level - pair[0].level) * part;
        }
    }
    samples.last().map_or(0.0, |sample| sample.level)
}

#[derive(Clone, Copy)]
struct WaveLaunch {
    started_at: Instant,
    color_index: u64,
    light: f32,
}

fn wave_launches_from_pulses(pulses: &[StylePulse], beats_per_color: u8) -> Vec<WaveLaunch> {
    let every = u64::from(beats_per_color.max(1));
    pulses.iter()
        .filter(|pulse| pulse.pulse_count % every == 0)
        .map(|pulse| WaveLaunch {
            started_at: pulse.started_at,
            color_index: (pulse.pulse_count / every).saturating_sub(1),
            light: 1.0,
        })
        .collect()
}

fn wave_color_from_launches(
    launches: &[WaveLaunch],
    colors: &[SegmentState],
    along: f32,
    speed: f32,
    at: Instant,
    current: SegmentState,
) -> SegmentState {
    if colors.is_empty() || launches.is_empty() {
        return current;
    }
    let speed = speed.max(f32::EPSILON);
    let arriving = launches.iter()
        .filter(|launch| launch.started_at + Duration::from_secs_f32(along / speed) <= at)
        .max_by_key(|launch| launch.started_at);
    arriving.map_or(current, |launch| colors[(launch.color_index as usize) % colors.len()])
}

fn wave_front_from_launches(launches: &[WaveLaunch], along: f32, speed: f32, at: Instant, width: f32) -> f32 {
    let speed = speed.max(f32::EPSILON);
    let width = width.max(f32::EPSILON);
    launches.iter()
        .filter(|launch| launch.started_at <= at)
        .map(|launch| {
            let front = at.saturating_duration_since(launch.started_at).as_secs_f32() * speed;
            let behind_front = front - along;
            if behind_front >= 0.0 { launch.light * (-behind_front / width).exp() } else { 0.0 }
        })
        .fold(0.0f32, f32::max)
}

pub fn distinct_lit_colors(palette: &[SegmentState]) -> Vec<SegmentState> {
    let mut colors = Vec::new();
    for &color in palette.iter().filter(|color| color[2] > 0) {
        if !colors.contains(&color) {
            colors.push(color);
        }
    }
    if colors.len() > 8 {
        (0..8).map(|number| colors[number * (colors.len() - 1) / 7]).collect()
    } else {
        colors
    }
}

/// Repeatably chooses distinct positions for one hit, even when the strip has few segments.
pub fn sparkle_positions(seed: u64, segment_count: usize, count: u8) -> Vec<usize> {
    let mut state = seed.wrapping_add(0x9e3779b97f4a7c15);
    let mut positions = Vec::new();
    while positions.len() < usize::from(count).min(segment_count) {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let position = (state >> 32) as usize % segment_count.max(1);
        if !positions.contains(&position) {
            positions.push(position);
        }
    }
    positions
}

fn hit_lights_position(range: HitRange, position: usize, segment_count: usize) -> bool {
    let sixth = segment_count / 6;
    let third = segment_count / 3;
    match range {
        HitRange::Bass => position >= third && position < segment_count - third,
        HitRange::Middle => (position >= sixth && position < third) || (position >= segment_count - third && position < segment_count - sixth),
        HitRange::High => position < sixth || position >= segment_count - sixth,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLES: [MusicStyle; 9] = [
        MusicStyle::Pulse, MusicStyle::Level, MusicStyle::Flow, MusicStyle::Spectrum,
        MusicStyle::Wave, MusicStyle::Ripple, MusicStyle::Trail, MusicStyle::Sparkle, MusicStyle::Drums,
    ];
    const EMPTY_SPECTRUM: [f32; 16] = [0.0; 16];
    const EMPTY_PULSES: [StylePulse; 0] = [];
    const EMPTY_HITS: [StyleHit; 0] = [];

    fn rainbow() -> Vec<SegmentState> {
        (0..50).map(|position| [(position * 7) as u16, 100, 100, 0]).collect()
    }

    fn moment(palette: &[SegmentState], levels: SoundLevels, pulse: f32) -> StyleMoment<'_> {
        StyleMoment {
            palette,
            levels,
            spectrum: &EMPTY_SPECTRUM,
            spectrum_bands: 3,
            at: Instant::now(),
            wave_start: WaveStart::Center,
            wave_speed: 25,
            ripple_tail: 12,
            trail_speed: 25,
            trail_samples: &[],
            sparkle_count: 4,
            beats_per_color: 1,
            smoothness: None,
            pulse_interval: None,
            automatic_fade: Duration::from_millis(150),
            hit_intervals: [None; HIT_RANGE_COUNT],
            pulses: &EMPTY_PULSES,
            hits: &EMPTY_HITS,
            pulse_count: 0,
            hit_counts: [0; HIT_RANGE_COUNT],
            pulse,
            presence: 1.0,
            strength: 1.0,
            goes_dark: false,
            white_flash: false,
            strict_colors: false,
            drift: 0.0,
            tone: 0.0,
            note: None,
            note_level: 0.0,
            drums: 0.0,
            melody: 0.0,
            build_up: 0.0,
            quiet_break: 0.0,
            bass_note: None,
            bass_note_level: 0.0,
            chord: None,
            chord_level: 0.0,
            own_range: 0.0,
            energy: 0.0,
            sides: [0.0; 2],
            rule_ranges: RuleRanges::default(),
            range_levels: [0.0; MAXIMUM_LIGHT_RULES],
            held_notes: [HeldNote::default(); MAXIMUM_LIGHT_RULES],
            wandered_seconds: 0.0,
            sound_trails: [&[]; TRAIL_COUNT],
        }
    }

    fn brightness(colors: &[SegmentState]) -> Vec<u16> {
        colors.iter().map(|color| color[2]).collect()
    }

    #[test]
    fn pulse_brightens_on_the_beat_and_fades() {
        let palette = rainbow();
        let levels = SoundLevels::default();
        assert_eq!(render(MusicStyle::Pulse, &moment(&palette, levels, 1.0)), palette);
        assert!(brightness(&render(MusicStyle::Pulse, &moment(&palette, levels, 0.0))).iter().all(|&level| level == 15));
    }

    #[test]
    fn white_flash_turns_the_beat_flash_white_only_at_the_peak() {
        let palette = rainbow();
        let levels = SoundLevels::default();
        let mut flashing = moment(&palette, levels, 1.0);
        flashing.white_flash = true;
        let peak = render(MusicStyle::Pulse, &flashing);
        assert!(peak.iter().all(|color| color[..3] == [0, 0, 100]), "{peak:?}");
        flashing.pulse = 0.2;
        let faded = render(MusicStyle::Pulse, &flashing);
        assert!(faded.iter().zip(&palette).all(|(color, original)| color[..2] == original[..2]), "fades back to the palette colors");
    }

    #[test]
    fn level_fills_from_the_center() {
        let palette = rainbow();
        let lit_count = |volume| brightness(&render(MusicStyle::Level, &moment(&palette, SoundLevels { volume, ..Default::default() }, 0.0)))
            .iter().filter(|&&level| level > 50).count();
        assert_eq!([0.0, 0.2, 0.6, 1.0].map(lit_count), [0, 10, 30, 50]);
        let half_full = brightness(&render(MusicStyle::Level, &moment(&palette, SoundLevels { volume: 0.5, ..Default::default() }, 0.0)));
        assert!(half_full[24] == 100 && half_full[25] == 100 && half_full[0] == 15 && half_full[49] == 15);
    }

    #[test]
    fn spectrum_puts_the_bass_at_the_start() {
        let palette = rainbow();
        let only_bass = SoundLevels { bass: 1.0, ..Default::default() };
        let levels = brightness(&render(MusicStyle::Spectrum, &moment(&palette, only_bass, 0.0)));
        assert!(levels[0] == 100 && levels[49] == 15 && levels[10] > levels[20], "{levels:?}");
    }

    #[test]
    fn three_band_spectrum_keeps_its_original_frames() {
        let palette = rainbow();
        let levels = SoundLevels { bass: 0.9, middle: 0.4, high: 0.8, ..Default::default() };
        let moment = moment(&palette, levels, 0.0);
        let actual = render(MusicStyle::Spectrum, &moment);
        let expected: Vec<_> = (0..palette.len()).map(|position| {
            let along = position as f32 / (palette.len() - 1) as f32;
            let level = if along < 0.5 {
                levels.bass + (levels.middle - levels.bass) * along * 2.0
            } else {
                levels.middle + (levels.high - levels.middle) * (along - 0.5) * 2.0
            };
            let share = CALM_BRIGHTNESS + (0.15 + 0.85 * level - CALM_BRIGHTNESS);
            let [hue, saturation, brightness, _] = palette[position];
            [hue, saturation, (f32::from(brightness) * share).round() as u16, 0]
        }).collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn flow_moves_the_colors_along() {
        let palette = rainbow();
        let mut drifted = moment(&palette, SoundLevels { volume: 1.0, ..Default::default() }, 0.0);
        drifted.drift = 3.7;
        let colors = render(MusicStyle::Flow, &drifted);
        assert_eq!((colors[3], colors[0]), (palette[0], palette[47]));
    }

    #[test]
    fn waves_launch_the_next_distinct_color_from_each_start_and_follow_their_timing() {
        let palette = vec![[0, 100, 100, 0]; 25].into_iter()
            .chain(vec![[120, 100, 100, 0]; 25])
            .collect::<Vec<_>>();
        let start = Instant::now();
        let pulses = [
            StylePulse { started_at: start, pulse_count: 1, strength: 1.0 },
            StylePulse { started_at: start + Duration::from_secs(1), pulse_count: 2, strength: 1.0 },
        ];
        let origins = [
            (WaveStart::Center, [24, 25]),
            (WaveStart::Ends, [0, 49]),
            (WaveStart::Start, [0, 0]),
            (WaveStart::End, [49, 49]),
        ];
        for (wave_start, positions) in origins {
            let mut wave = moment(&palette, SoundLevels::default(), 0.0);
            wave.at = start + Duration::from_millis(20);
            wave.wave_start = wave_start;
            wave.pulses = &pulses[..1];
            for position in positions {
                assert_eq!(render(MusicStyle::Wave, &wave)[position][0], 0, "{wave_start:?}, {position}");
            }
        }

        let mut wave = moment(&palette, SoundLevels::default(), 0.0);
        wave.at = start + Duration::from_secs(1);
        wave.wave_start = WaveStart::Start;
        wave.wave_speed = 10;
        wave.pulses = &pulses;
        assert_eq!(render(MusicStyle::Wave, &wave)[0][0], 120, "the second wave brought the next color");
        assert_eq!(render(MusicStyle::Wave, &wave)[10][0], 0, "the first wave still colours its front");
        wave.at = start + Duration::from_secs(2);
        assert_eq!(render(MusicStyle::Wave, &wave)[10][0], 120, "the second wave followed the first");
        assert_eq!(render(MusicStyle::Wave, &wave)[20][0], 0, "the first wave travelled twenty segments");
    }

    #[test]
    fn waves_can_wait_one_two_or_four_pulses_before_the_next_color() {
        let palette = [[0, 100, 100, 0], [120, 100, 100, 0], [240, 100, 100, 0]].repeat(17);
        let start = Instant::now();
        let pulses: Vec<_> = (1..=4).map(|pulse_count| StylePulse {
            started_at: start + Duration::from_secs(pulse_count),
            strength: 1.0, pulse_count,
        }).collect();
        for (beats_per_color, expected_hue) in [(1, 0), (2, 120), (4, 0)] {
            let mut wave = moment(&palette, SoundLevels::default(), 0.0);
            wave.at = start + Duration::from_secs(4);
            wave.wave_start = WaveStart::Start;
            wave.wave_speed = 45;
            wave.beats_per_color = beats_per_color;
            wave.pulses = &pulses;
            assert_eq!(render(MusicStyle::Wave, &wave)[0][0], expected_hue);
        }
    }

    #[test]
    fn ripple_cooldown_and_tail_are_measured_in_time_and_segments() {
        let palette = rainbow();
        let start = Instant::now();
        let pulses = [
            StylePulse { started_at: start, pulse_count: 1, strength: 1.0 },
            StylePulse { started_at: start + Duration::from_millis(500), pulse_count: 2, strength: 1.0 },
        ];
        let mut ripple = moment(&palette, SoundLevels::default(), 0.0);
        ripple.wave_start = WaveStart::Start;
        ripple.wave_speed = 10;
        ripple.ripple_tail = 12;
        ripple.pulses = &pulses;
        ripple.at = start + Duration::from_millis(500);
        assert!(render(MusicStyle::Ripple, &ripple)[0][2] < 100, "the second beat launched too soon");
        ripple.at = start + Duration::from_millis(1200);
        let frame = render(MusicStyle::Ripple, &ripple);
        assert!(frame[12][2] > frame[18][2], "tail did not fade with distance: {} vs {}", frame[12][2], frame[18][2]);
    }

    #[test]
    fn a_fast_ripple_has_no_dark_gaps_between_frames() {
        let palette = rainbow();
        let start = Instant::now();
        let pulses = [StylePulse { started_at: start, pulse_count: 1, strength: 1.0 }];
        for wave_speed in [10, 25, 45] {
            for milliseconds in (0..=650).step_by(130) {
                let mut ripple = moment(&palette, SoundLevels::default(), 0.0);
                ripple.at = start + Duration::from_millis(milliseconds);
                ripple.wave_speed = wave_speed;
                ripple.ripple_tail = 6;
                ripple.pulses = &pulses;
                let brightest = brightness(&render(MusicStyle::Ripple, &ripple)).into_iter().max().unwrap();
                assert!(brightest > 40, "speed {wave_speed}, {milliseconds} ms: brightest segment {brightest}");
            }
        }
    }

    #[test]
    fn trail_moves_a_loud_moment_by_distance_over_speed() {
        let palette = rainbow();
        let start = Instant::now();
        let at = start + Duration::from_secs(2);
        let samples = [
            TrailSample { at: start, level: 0.0 },
            TrailSample { at: start + Duration::from_secs(1), level: 1.0 },
            TrailSample { at: start + Duration::from_millis(1500), level: 0.0 },
        ];
        let mut trail = moment(&palette, SoundLevels::default(), 0.0);
        trail.at = at;
        trail.wave_start = WaveStart::Start;
        trail.trail_speed = 10;
        trail.trail_samples = &samples;
        let frame = render(MusicStyle::Trail, &trail);
        assert!(frame[10][2] > frame[0][2], "the loud moment did not travel ten segments in one second");
        assert!(frame[10][2] > frame[20][2], "the trail did not keep the past shape");
    }

    #[test]
    fn sparkles_have_repeatable_positions_and_fade_after_a_high_hit() {
        let palette = rainbow();
        let start = Instant::now();
        let hit = [StyleHit { started_at: start, range: HitRange::High, seed: 42, strength: 1.0 }];
        let positions = sparkle_positions(42, palette.len(), 4);
        assert_eq!(positions, sparkle_positions(42, palette.len(), 4));
        assert_eq!(positions.len(), 4);
        let mut sparkle = moment(&palette, SoundLevels::default(), 0.0);
        sparkle.at = start;
        sparkle.hits = &hit;
        sparkle.sparkle_count = 4;
        let mut lit: Vec<_> = render(MusicStyle::Sparkle, &sparkle).iter().enumerate()
            .filter(|(_, color)| color[2] == 100)
            .map(|(position, _)| position)
            .collect();
        lit.sort_unstable();
        let mut expected = positions;
        expected.sort_unstable();
        assert_eq!(lit, expected);
        sparkle.at = start + Duration::from_millis(400);
        assert!(brightness(&render(MusicStyle::Sparkle, &sparkle)).iter().all(|&level| level == 15));
    }

    #[test]
    fn drums_keep_bass_middle_and_high_hits_in_separate_parts() {
        let palette = rainbow();
        let start = Instant::now();
        let mut drums = moment(&palette, SoundLevels::default(), 0.0);
        drums.at = start;
        let bass_hit = [StyleHit { started_at: start, range: HitRange::Bass, seed: 1, strength: 1.0 }];
        let middle_hit = [StyleHit { started_at: start, range: HitRange::Middle, seed: 1, strength: 1.0 }];
        let high_hit = [StyleHit { started_at: start, range: HitRange::High, seed: 1, strength: 1.0 }];
        for (range, hit) in [
            (HitRange::Bass, &bass_hit),
            (HitRange::Middle, &middle_hit),
            (HitRange::High, &high_hit),
        ] {
            drums.hits = hit;
            let frame = brightness(&render(MusicStyle::Drums, &drums));
            let bright: Vec<_> = frame.iter().enumerate().filter(|(_, level)| **level == 100).map(|(position, _)| position).collect();
            match range {
                HitRange::Bass => assert_eq!(bright, (16..34).collect::<Vec<_>>()),
                HitRange::Middle => assert_eq!(bright, (8..16).chain(34..42).collect::<Vec<_>>()),
                _ => assert_eq!(bright, (0..8).chain(42..50).collect::<Vec<_>>()),
            }
        }
    }

    #[test]
    fn spectrum_eight_and_sixteen_bands_blend_between_their_levels() {
        let palette = rainbow();
        let mut spectrum = [0.0; 16];
        spectrum[0] = 1.0;
        let mut bands = moment(&palette, SoundLevels::default(), 0.0);
        bands.spectrum = &spectrum;
        bands.spectrum_bands = 16;
        let sixteen = brightness(&render(MusicStyle::Spectrum, &bands));
        bands.spectrum_bands = 8;
        let eight = brightness(&render(MusicStyle::Spectrum, &bands));
        assert!(sixteen[0] > eight[0], "16 bands did not preserve the first peak");
        assert!(eight[0] > eight[10], "8-band pair blending lost the low band");
    }

    #[test]
    fn every_style_is_calm_and_dim_in_silence_and_keeps_dark_segments_dark() {
        let mut palette = rainbow();
        palette[7] = [0, 0, 0, 0];
        let loud = SoundLevels { volume: 1.0, bass: 1.0, middle: 1.0, high: 1.0 };
        for style in STYLES {
            for strength in [0.0, 1.0] {
                let silent = StyleMoment { presence: 0.0, strength, ..moment(&palette, loud, 1.0) };
                let levels = brightness(&render(style, &silent));
                assert_eq!(levels[7], 0, "{style:?}");
                assert!(levels.iter().enumerate().all(|(position, &level)| position == 7 || level == 15), "{style:?}");
            }
        }
    }

    #[test]
    fn all_effect_styles_leave_dark_segments_dark_and_calm_in_silence() {
        let mut palette = rainbow();
        palette[0] = [0, 0, 0, 0];
        let start = Instant::now();
        let pulses = [StylePulse { started_at: start, pulse_count: 1, strength: 1.0 }];
        let hits = [StyleHit { started_at: start, range: HitRange::High, seed: 1, strength: 1.0 }];
        for style in STYLES {
            let mut active = moment(&palette, SoundLevels { volume: 1.0, bass: 1.0, middle: 1.0, high: 1.0 }, 1.0);
            active.at = start + Duration::from_millis(10);
            active.wave_start = WaveStart::Start;
            active.pulses = &pulses;
            active.hits = &hits;
            let lit = brightness(&render(style, &active));
            assert_eq!(lit[0], 0, "{style:?} lit a dark segment while active");
            let mut silent = active;
            silent.presence = 0.0;
            let levels = brightness(&render(style, &silent));
            assert_eq!(levels[0], 0, "{style:?} lit a dark segment in silence");
            assert!(levels.iter().enumerate().all(|(position, &level)| position == 0 || level == 15), "{style:?}");
        }
    }

    #[test]
    fn no_strength_keeps_the_colors_full() {
        let palette = rainbow();
        for style in STYLES {
            let gentle = StyleMoment { strength: 0.0, ..moment(&palette, SoundLevels::default(), 0.0) };
            assert!(brightness(&render(style, &gentle)).iter().all(|&level| level == 100), "{style:?}");
        }
    }

    /// The renderer before the rule engine, kept here to compare the styles with their old frames.
    fn legacy_render(style: MusicStyle, moment: &StyleMoment) -> Vec<SegmentState> {
        let segment_count = moment.palette.len();
        let lowest = 1.0 - 0.85 * moment.strength.clamp(0.0, 1.0);
        let between = |share: f32| lowest + (1.0 - lowest) * share.clamp(0.0, 1.0);
        let wave_colors = if style == MusicStyle::Wave { distinct_lit_colors(moment.palette) } else { Vec::new() };
        let sparkle_lights: Vec<_> = if style == MusicStyle::Sparkle {
            moment.hits.iter()
                .filter(|hit| hit.range == HitRange::High)
                .map(|hit| (hit, sparkle_positions(hit.seed, segment_count, moment.sparkle_count)))
                .collect()
        } else {
            Vec::new()
        };
        let ripple_launches = if style == MusicStyle::Ripple {
            let mut starts: Vec<Instant> = moment.pulses.iter()
                .map(|pulse| pulse.started_at)
                .filter(|&started_at| started_at <= moment.at)
                .collect();
            starts.sort_unstable();
            let mut launches = Vec::new();
            for started_at in starts {
                if launches.last().is_none_or(|last| started_at.saturating_duration_since(*last) >= Duration::from_millis(1200)) {
                    launches.push(started_at);
                }
            }
            launches
        } else {
            Vec::new()
        };
        (0..segment_count)
            .map(|position| {
                let (color, share) = match style {
                    MusicStyle::Pulse => (moment.palette[position], between(moment.pulse)),
                    MusicStyle::Level => {
                        let half = segment_count as f32 / 2.0;
                        let distance = (position as f32 + 0.5 - half).abs() / half;
                        let filled = ((moment.levels.volume - distance) * half).clamp(0.0, 1.0);
                        (moment.palette[position], between(filled))
                    }
                    MusicStyle::Flow => {
                        let shift = moment.drift.rem_euclid(segment_count as f32) as usize;
                        let color = moment.palette[(position + segment_count - shift) % segment_count];
                        (color, 1.0 - (1.0 - lowest) * 0.5 * (1.0 - moment.levels.volume))
                    }
                    MusicStyle::Spectrum => {
                        let along = position as f32 / (segment_count.max(2) - 1) as f32;
                        let level = match moment.spectrum_bands {
                            8 | 16 => {
                                let band_count = usize::from(moment.spectrum_bands);
                                let band_position = along * (band_count - 1) as f32;
                                let lower = band_position.floor() as usize;
                                let upper = (lower + 1).min(band_count - 1);
                                let band = |number: usize| {
                                    if band_count == 8 {
                                        (moment.spectrum[number * 2] + moment.spectrum[number * 2 + 1]) / 2.0
                                    } else {
                                        moment.spectrum[number]
                                    }
                                };
                                let lower_level = band(lower);
                                lower_level + (band(upper) - lower_level) * band_position.fract()
                            }
                            _ => {
                                let SoundLevels { bass, middle, high, .. } = moment.levels;
                                if along < 0.5 {
                                    bass + (middle - bass) * along * 2.0
                                } else {
                                    middle + (high - middle) * (along - 0.5) * 2.0
                                }
                            }
                        };
                        (moment.palette[position], between(level))
                    }
                    MusicStyle::Wave => {
                        if wave_colors.is_empty() || moment.pulses.is_empty() {
                            (moment.palette[position], lowest)
                        } else {
                            let speed = f32::from(moment.wave_speed.max(1));
                            let distance = distance_from_start(position, segment_count, moment.wave_start);
                            let beats_per_color = u64::from(moment.beats_per_color.max(1));
                            let waves = moment.pulses.iter().filter(|pulse| pulse.pulse_count % beats_per_color == 0);
                            let arriving = waves.clone()
                                .filter(|pulse| pulse.started_at + Duration::from_secs_f32(distance / speed) <= moment.at)
                                .max_by_key(|pulse| pulse.started_at);
                            let color = arriving.map_or(moment.palette[position], |pulse| {
                                wave_colors[((pulse.pulse_count / beats_per_color).saturating_sub(1) as usize) % wave_colors.len()]
                            });
                            let share = waves.filter(|pulse| pulse.started_at <= moment.at)
                                .map(|pulse| {
                                    let front = (moment.at - pulse.started_at).as_secs_f32() * speed;
                                    let behind_front = front - distance;
                                    (behind_front >= 0.0).then(|| (-behind_front / WAVE_FRONT_WIDTH_SEGMENTS).exp()).unwrap_or(0.0)
                                })
                                .fold(0.0f32, f32::max);
                            (color, lowest + (1.0 - lowest) * share)
                        }
                    }
                    MusicStyle::Ripple => {
                        let along = distance_from_start(position, segment_count, moment.wave_start);
                        let travel = f32::from(moment.wave_speed);
                        let tail = f32::from(moment.ripple_tail.max(1));
                        let ripple = ripple_launches.iter()
                            .map(|&started_at| {
                                let distance = moment.at.saturating_duration_since(started_at).as_secs_f32() * travel;
                                let difference = (distance - along).abs();
                                if difference <= tail * 3.0 { (-difference / tail).exp() } else { 0.0 }
                            })
                            .fold(0.0f32, f32::max);
                        (moment.palette[position], between(ripple))
                    }
                    MusicStyle::Trail => {
                        let distance = distance_from_start(position, segment_count, moment.wave_start);
                        let target = moment.at.checked_sub(Duration::from_secs_f32(distance / f32::from(moment.trail_speed.max(1))));
                        let level = target.map_or(0.0, |target| trail_level(moment.trail_samples, target));
                        (moment.palette[position], between(level * 0.7))
                    }
                    MusicStyle::Sparkle => {
                        let sparkle = sparkle_lights.iter()
                            .filter(|(hit, positions)| hit.started_at <= moment.at && positions.contains(&position))
                            .filter_map(|(hit, _)| {
                                let age = moment.at.saturating_duration_since(hit.started_at).as_secs_f32();
                                (age <= 0.4).then(|| (1.0 - age / 0.4).clamp(0.0, 1.0))
                            })
                            .fold(0.0f32, f32::max);
                        (moment.palette[position], between(sparkle))
                    }
                    MusicStyle::Drums => {
                        let hit = moment.hits.iter()
                            .filter(|hit| hit.started_at <= moment.at && hit_lights_position(hit.range, position, segment_count))
                            .filter_map(|hit| {
                                let age = moment.at.saturating_duration_since(hit.started_at).as_secs_f32();
                                (age <= 0.2).then(|| (1.0 - age / 0.2).clamp(0.0, 1.0))
                            })
                            .fold(0.0f32, f32::max);
                        (moment.palette[position], between(hit))
                    }
                };
                let share = CALM_BRIGHTNESS + (share - CALM_BRIGHTNESS) * moment.presence.clamp(0.0, 1.0);
                let [hue, saturation, brightness, _] = color;
                let scaled = (f32::from(brightness) * share).round() as u16;
                let is_dark = moment.palette[position][2] == 0;
                [hue, saturation, if is_dark || brightness == 0 { 0 } else { scaled.max(1) }, 0]
            })
            .collect()
    }

    #[test]
    fn every_style_gives_the_same_frames_as_before_the_change() {
        let mut palette = rainbow();
        palette[7] = [0, 0, 0, 0];
        let start = Instant::now();
        let pulses = [
            StylePulse { started_at: start, pulse_count: 1, strength: 1.0 },
            StylePulse { started_at: start + Duration::from_millis(500), pulse_count: 2, strength: 1.0 },
        ];
        let hits = [
            StyleHit { started_at: start, range: HitRange::Bass, seed: 3, strength: 1.0 },
            StyleHit { started_at: start + Duration::from_millis(100), range: HitRange::Middle, seed: 4, strength: 1.0 },
            StyleHit { started_at: start + Duration::from_millis(200), range: HitRange::High, seed: 5, strength: 1.0 },
        ];
        let trail = [
            TrailSample { at: start, level: 0.0 },
            TrailSample { at: start + Duration::from_millis(200), level: 1.0 },
            TrailSample { at: start + Duration::from_millis(400), level: 0.2 },
        ];
        let mut spectrum = [0.0; 16];
        for (index, value) in spectrum.iter_mut().enumerate() {
            *value = (index % 5) as f32 / 4.0;
        }
        for (number, (wave_start, bands, strength, presence, pulse)) in [
            (WaveStart::Center, 3, 1.0, 1.0, 0.7),
            (WaveStart::Start, 8, 0.4, 0.5, 0.2),
            (WaveStart::Ends, 16, 0.0, 1.0, 1.0),
            (WaveStart::End, 3, 0.8, 0.0, 0.0),
        ].into_iter().enumerate() {
            let mut frame_moment = moment(&palette, SoundLevels { volume: 0.65, bass: 0.9, middle: 0.45, high: 0.75 }, pulse);
            frame_moment.spectrum = &spectrum;
            frame_moment.spectrum_bands = bands;
            frame_moment.at = start + Duration::from_millis(250);
            frame_moment.wave_start = wave_start;
            frame_moment.wave_speed = 30;
            frame_moment.ripple_tail = 10;
            frame_moment.trail_speed = 20;
            frame_moment.trail_samples = &trail;
            frame_moment.sparkle_count = 3;
            frame_moment.beats_per_color = if number % 2 == 0 { 1 } else { 2 };
            frame_moment.pulses = &pulses;
            frame_moment.hits = &hits;
            frame_moment.presence = presence;
            frame_moment.strength = strength;
            frame_moment.drift = 3.7;
            for style in STYLES {
                assert_eq!(render(style, &frame_moment), legacy_render(style, &frame_moment), "{style:?}, moment {number}");
            }
        }
    }

    fn rule(sound: RuleSound, effect: RuleEffect) -> LightRule {
        LightRule { sound, effect, ..LightRule::default() }
    }

    fn lit_positions(frame: &[SegmentState], level: u16) -> Vec<usize> {
        frame.iter().enumerate().filter(|(_, color)| color[2] >= level).map(|(position, _)| position).collect()
    }

    #[test]
    fn areas_measure_inside_the_strip_swap_wrong_order_mirror_and_stay_empty() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let mut base = moment(&palette, SoundLevels { volume: 1.0, ..Default::default() }, 0.0);
        base.strength = 1.0;
        let glow = |area: RuleArea| vec![LightRule { area, ..rule(RuleSound::Volume, RuleEffect::Glow) }];
        assert_eq!(lit_positions(&render_rules(&glow(RuleArea { from_percent: 20.0, to_percent: 40.0, mirrored: false }), &base), 90), (10..20).collect::<Vec<_>>());
        assert_eq!(lit_positions(&render_rules(&glow(RuleArea { from_percent: 40.0, to_percent: 20.0, mirrored: false }), &base), 90), (10..20).collect::<Vec<_>>());
        assert_eq!(lit_positions(&render_rules(&glow(RuleArea { from_percent: 0.0, to_percent: 20.0, mirrored: true }), &base), 90),
            (0..10).chain(40..50).collect::<Vec<_>>());
        let empty = render_rules(&glow(RuleArea { from_percent: 20.0, to_percent: 20.0, mirrored: false }), &base);
        assert!(brightness(&empty).iter().all(|&level| level == 15), "an empty area must not light anything");

        let start = Instant::now();
        let pulses = [StylePulse { started_at: start, pulse_count: 1, strength: 1.0 }];
        let mut ripple_moment = moment(&palette, SoundLevels::default(), 0.0);
        ripple_moment.at = start;
        ripple_moment.pulses = &pulses;
        ripple_moment.strength = 1.0;
        let area = RuleArea { from_percent: 20.0, to_percent: 40.0, mirrored: false };
        let mut from_start = rule(RuleSound::Beat, RuleEffect::Ripple);
        from_start.area = area;
        from_start.start = WaveStart::Start;
        from_start.speed = 10;
        let frame = brightness(&render_rules(&[from_start], &ripple_moment));
        assert!(frame[10] > frame[19], "start must be measured inside the area: {frame:?}");
        let mut from_end = rule(RuleSound::Beat, RuleEffect::Ripple);
        from_end.area = area;
        from_end.start = WaveStart::End;
        from_end.speed = 10;
        let frame = brightness(&render_rules(&[from_end], &ripple_moment));
        assert!(frame[19] > frame[10], "end must be measured inside the area: {frame:?}");
    }

    #[test]
    fn a_later_color_rule_wins_where_areas_overlap_and_the_brightest_rule_shows_its_color() {
        let palette = [vec![[0, 100, 100, 0]; 20], vec![[120, 100, 100, 0]; 15], vec![[240, 100, 100, 0]; 15]].concat();
        let start = Instant::now();
        let pulses = [StylePulse { started_at: start, pulse_count: 1, strength: 1.0 }];
        let mut base = moment(&palette, SoundLevels::default(), 0.0);
        base.at = start;
        base.pulses = &pulses;
        base.strength = 0.0;
        let first = rule(RuleSound::Beat, RuleEffect::NextColor);
        let mut second = rule(RuleSound::Beat, RuleEffect::NextColor);
        second.area = RuleArea { from_percent: 20.0, to_percent: 80.0, mirrored: false };
        let frame = render_rules(&[first, second], &base);
        assert_eq!(frame[0][0], 120, "the earlier rule changed the part outside the overlap");
        assert_eq!(frame[10][0], 240, "the later rule wins where the areas overlap");
        assert_eq!(frame[40][0], 0);

        let white = LightRule { color: RuleColor::White, brightness: 1.0, ..rule(RuleSound::Volume, RuleEffect::Glow) };
        let mut chosen = LightRule {
            area: RuleArea { from_percent: 0.0, to_percent: 50.0, mirrored: false },
            color: RuleColor::SetColor(2),
            brightness: 0.5,
            ..rule(RuleSound::Volume, RuleEffect::Glow)
        };
        let mut bright = moment(&palette, SoundLevels { volume: 1.0, ..Default::default() }, 0.0);
        bright.strength = 0.0;
        bright.white_flash = true;
        let frame = render_rules(&[white, chosen], &bright);
        assert_eq!(frame[0][..3], [0, 0, 100], "white was brightest");
        chosen.brightness = 1.0;
        let mut dim_white = white;
        dim_white.brightness = 0.4;
        let frame = render_rules(&[dim_white, chosen], &bright);
        assert_eq!(frame[0][0], 240, "the chosen color was brightest in its area");
        assert_eq!(frame[40][..3], [0, 0, 100], "white still shows outside");
        bright.white_flash = false;
        let frame = render_rules(&[white], &bright);
        assert_eq!(frame[0][..3], [0, 0, 100], "white shows without White flash on beats");
        bright.strict_colors = true;
        let frame = render_rules(&[white], &bright);
        assert_eq!(frame[0][..3], palette[0][..3], "white waits for Only my colors to be off");
    }

    #[test]
    fn the_brighter_rule_wins_disabled_rules_do_nothing_and_unlit_rest_at_strength() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let mut base = moment(&palette, SoundLevels { volume: 1.0, ..Default::default() }, 0.0);
        base.strength = 1.0;
        let dim = LightRule { color: RuleColor::White, brightness: 0.3, ..rule(RuleSound::Volume, RuleEffect::Glow) };
        let bright = LightRule { color: RuleColor::SetColor(0), brightness: 0.9, ..rule(RuleSound::Volume, RuleEffect::Glow) };
        let frame = render_rules(&[dim, bright], &base);
        assert!(frame.iter().all(|color| color[2] > 70), "the brighter rule did not win");
        let disabled = LightRule { enabled: false, ..bright };
        let frame = render_rules(&[disabled], &base);
        assert!(frame.iter().all(|color| color[2] == 15), "disabled rules lit the strip or it did not rest at Strength");
        let frame = render_rules(&[], &base);
        assert!(frame.iter().all(|color| color[2] == 15));
        let mut gentle = base;
        gentle.strength = 0.0;
        assert!(render_rules(&[], &gentle).iter().all(|color| color[2] == 100));
    }

    #[test]
    fn a_louder_hit_is_brighter_between_the_two_limits_only_if_the_rule_wants_that() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let start = Instant::now();
        for effect in [RuleEffect::Flash, RuleEffect::Sparkle, RuleEffect::Ripple, RuleEffect::ColorWave] {
            let light = |louder_is_brighter, strength| {
                let rules = [LightRule { louder_is_brighter, darkest: 0.2, brightness: 0.8, start: WaveStart::Start, ..rule(RuleSound::Kick, effect) }];
                let hits = [StyleHit { started_at: start, range: HitRange::Kick, seed: 1, strength }];
                let mut shown = moment(&palette, SoundLevels::default(), 0.0);
                (shown.at, shown.hits) = (start, &hits);
                *brightness(&render_rules(&rules, &shown)).iter().max().unwrap()
            };
            assert_eq!(light(false, 0.0), light(false, 1.0), "{effect:?}");
            assert_eq!(light(true, 1.0), light(false, 1.0), "{effect:?}");
            let levels = [0.0, 0.5, 1.0].map(|strength| light(true, strength));
            // At rest 15, and the rest is shared out from 20% to 80%
            assert_eq!(levels, [32, 58, 83], "{effect:?}");
        }
    }

    #[test]
    fn larger_sparkles_cover_more_lights_and_a_size_of_one_is_as_before() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let start = Instant::now();
        let hits = [StyleHit { started_at: start, range: HitRange::High, seed: 9, strength: 1.0 }];
        let lit = |size| {
            let mut shown = moment(&palette, SoundLevels::default(), 0.0);
            (shown.at, shown.hits) = (start, &hits);
            let frame = brightness(&render_rules(&[LightRule { size, count: 2, ..rule(RuleSound::HighHit, RuleEffect::Sparkle) }], &shown));
            (0..50).filter(|&position| frame[position] == 100).collect::<Vec<usize>>()
        };
        let mut single = sparkle_positions(9, 50, 2);
        single.sort_unstable();
        assert_eq!(lit(1), single);
        assert!(lit(5).len() > 5 && single.iter().all(|position| lit(5).contains(position)), "{:?}", lit(5));
    }

    #[test]
    fn patches_grow_with_the_sound_wander_slowly_and_mix_where_they_meet() {
        let palette: Vec<SegmentState> = (0..50).map(|position| if position < 25 { [0, 100, 100, 0] } else { [120, 100, 100, 0] }).collect();
        let patches = |color| LightRule { color: RuleColor::SetColor(color), count: 2, size: 10, ..rule(RuleSound::Volume, RuleEffect::Patches) };
        let frame = |rules: &[LightRule], volume, seconds| {
            let mut shown = moment(&palette, SoundLevels { volume, ..Default::default() }, 0.0);
            shown.wandered_seconds = seconds;
            render_rules(rules, &shown)
        };
        let light = |volume| brightness(&frame(&[patches(0)], volume, 0.0)).iter().map(|light| u32::from(*light)).sum::<u32>();
        assert!(light(0.0) == 50 * 15 && light(0.3) < light(0.6) && light(0.6) < light(1.0));
        let mut mixed = 0;
        let mut last = frame(&[patches(0), patches(1)], 1.0, 0.0);
        let mut places = std::collections::HashSet::new();
        for step in 1..600 {
            let now = frame(&[patches(0), patches(1)], 1.0, step as f32 * 0.1);
            let largest = brightness(&now).iter().zip(brightness(&last)).map(|(now, last)| now.abs_diff(last)).max().unwrap();
            assert!(largest < 20, "a light jumps by {largest}");
            mixed += now.iter().filter(|color| (15..105).contains(&color[0])).count();
            places.insert(brightness(&now).iter().enumerate().max_by_key(|(_, light)| **light).unwrap().0);
            last = now;
        }
        assert!(mixed > 100, "red and green never meet");
        assert!(places.len() > 10, "they stay at {places:?}");
    }

    #[test]
    fn each_sound_reaches_only_its_rules_every_beats_counts_per_rule_and_ripples_keep_their_gap() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let areas = |index: usize| RuleArea { from_percent: index as f32 * 10.0, to_percent: (index + 1) as f32 * 10.0, mirrored: false };
        let continuous = [
            (RuleSound::Volume, RuleEffect::Glow),
            (RuleSound::Bass, RuleEffect::Glow),
            (RuleSound::Middle, RuleEffect::Glow),
            (RuleSound::High, RuleEffect::Glow),
            (RuleSound::Tone, RuleEffect::Glow),
        ];
        let rules: Vec<LightRule> = continuous.iter().enumerate()
            .map(|(index, &(sound, effect))| LightRule { area: areas(index), color: RuleColor::White, ..rule(sound, effect) })
            .collect();
        let mut base = moment(&palette, SoundLevels { volume: 1.0, ..Default::default() }, 0.0);
        base.strength = 1.0;
        for (index, sound) in [RuleSound::Volume, RuleSound::Bass, RuleSound::Middle, RuleSound::High, RuleSound::Tone].into_iter().enumerate() {
            let mut active = base;
            active.levels = SoundLevels::default();
            active.tone = 0.0;
            match sound {
                RuleSound::Volume => active.levels.volume = 1.0,
                RuleSound::Bass => active.levels.bass = 1.0,
                RuleSound::Middle => active.levels.middle = 1.0,
                RuleSound::High => active.levels.high = 1.0,
                RuleSound::Tone => active.tone = 1.0,
                _ => {}
            }
            let frame = brightness(&render_rules(&rules, &active));
            for position in 0..50 {
                let in_area = position / 5 == index;
                assert_eq!(frame[position] > 15, in_area, "{sound:?} at {position}: {}", frame[position]);
            }
        }

        let hit_rules: Vec<LightRule> = [
            (RuleSound::Beat, RuleEffect::Flash),
            (RuleSound::BassHit, RuleEffect::Flash),
            (RuleSound::MiddleHit, RuleEffect::Flash),
            (RuleSound::HighHit, RuleEffect::Flash),
        ].into_iter().enumerate()
            .map(|(index, (sound, effect))| LightRule { area: areas(index), color: RuleColor::White, ..rule(sound, effect) })
            .collect();
        let start = Instant::now();
        let pulses = [StylePulse { started_at: start, pulse_count: 1, strength: 1.0 }];
        let hits = [
            StyleHit { started_at: start, range: HitRange::Bass, seed: 1, strength: 1.0 },
            StyleHit { started_at: start, range: HitRange::Middle, seed: 2, strength: 1.0 },
            StyleHit { started_at: start, range: HitRange::High, seed: 3, strength: 1.0 },
        ];
        let mut active = base;
        active.at = start;
        for (index, sound) in [RuleSound::Beat, RuleSound::BassHit, RuleSound::MiddleHit, RuleSound::HighHit].into_iter().enumerate() {
            match sound {
                RuleSound::Beat => { active.pulses = &pulses; active.hits = &[]; }
                RuleSound::BassHit => { active.pulses = &[]; active.hits = &hits[..1]; }
                RuleSound::MiddleHit => { active.pulses = &[]; active.hits = &hits[1..2]; }
                RuleSound::HighHit => { active.pulses = &[]; active.hits = &hits[2..]; }
                _ => {}
            }
            let frame = brightness(&render_rules(&hit_rules, &active));
            for position in 0..50 {
                let in_area = position / 5 == index;
                assert_eq!(frame[position] > 15, in_area, "{sound:?} at {position}: {}", frame[position]);
            }
        }

        let every_rules = vec![
            LightRule { area: RuleArea { from_percent: 0.0, to_percent: 20.0, mirrored: false }, color: RuleColor::White, fade_milliseconds: 1000, ..rule(RuleSound::Beat, RuleEffect::Flash) },
            LightRule { area: RuleArea { from_percent: 20.0, to_percent: 40.0, mirrored: false }, every_beats: 2, color: RuleColor::White, fade_milliseconds: 1000, ..rule(RuleSound::Beat, RuleEffect::Flash) },
            LightRule { area: RuleArea { from_percent: 40.0, to_percent: 60.0, mirrored: false }, every_beats: 4, color: RuleColor::White, fade_milliseconds: 1000, ..rule(RuleSound::Beat, RuleEffect::Flash) },
        ];
        let one = [StylePulse { started_at: start, pulse_count: 1, strength: 1.0 }];
        let two = [StylePulse { started_at: start, pulse_count: 1, strength: 1.0 }, StylePulse { started_at: start + Duration::from_millis(500), pulse_count: 2, strength: 1.0 }];
        let mut beat = base;
        beat.at = start + Duration::from_millis(100);
        beat.pulses = &one;
        let frame = brightness(&render_rules(&every_rules, &beat));
        assert!(frame[0] > 15 && frame[10] == 15 && frame[20] == 15, "{frame:?}");
        beat.at = start + Duration::from_millis(600);
        beat.pulses = &two;
        let frame = brightness(&render_rules(&every_rules, &beat));
        assert!(frame[0] > 15 && frame[10] > 15 && frame[20] == 15, "{frame:?}");

        let mut ripple = rule(RuleSound::Beat, RuleEffect::Ripple);
        ripple.start = WaveStart::Start;
        ripple.speed = 10;
        let mut ripple_moment = base;
        ripple_moment.at = start + Duration::from_millis(500);
        let first_only = [StylePulse { started_at: start, pulse_count: 1, strength: 1.0 }];
        ripple_moment.pulses = &first_only;
        let without_second = render_rules(&[ripple], &ripple_moment);
        let both = [StylePulse { started_at: start, pulse_count: 1, strength: 1.0 }, StylePulse { started_at: start + Duration::from_millis(500), pulse_count: 2, strength: 1.0 }];
        ripple_moment.pulses = &both;
        let with_second = render_rules(&[ripple], &ripple_moment);
        assert_eq!(with_second, without_second, "a ripple launched sooner than 1.2 seconds");
    }

    #[test]
    fn a_color_wave_rule_matches_the_wave_style() {
        let palette = [vec![[0, 100, 100, 0]; 25], vec![[240, 100, 100, 0]; 25]].concat();
        let start = Instant::now();
        let pulses = [
            StylePulse { started_at: start, pulse_count: 1, strength: 1.0 },
            StylePulse { started_at: start + Duration::from_millis(500), pulse_count: 2, strength: 1.0 },
        ];
        let wave_rule = LightRule {
            sound: RuleSound::Beat,
            effect: RuleEffect::ColorWave,
            every_beats: 2,
            start: WaveStart::Center,
            speed: 25,
            fade_milliseconds: 960,
            ..LightRule::default()
        };
        for milliseconds in [20, 130, 300, 500, 650, 900, 1300] {
            let mut wave = moment(&palette, SoundLevels::default(), 0.0);
            wave.at = start + Duration::from_millis(milliseconds);
            wave.beats_per_color = 2;
            wave.pulses = &pulses;
            assert_eq!(render(MusicStyle::Wave, &wave), render_rules(&[wave_rule], &wave), "{milliseconds} ms");
        }
    }

    #[test]
    fn invalid_rules_are_corrected_and_many_random_rules_never_panic_and_keep_dark_segments_dark() {
        let invalid = LightRule {
            enabled: true,
            sound: RuleSound::Beat,
            effect: RuleEffect::Fill,
            area: RuleArea { from_percent: 90.0, to_percent: 10.0, mirrored: true },
            color: RuleColor::SetColor(99),
            brightness: 5.0,
            every_beats: 3,
            start: WaveStart::Start,
            speed: 2,
            tail: 30,
            count: 9,
            fade_milliseconds: 50,
            bands: 12,
            amount: 5.0,
            smoothness: Some(150),
            flash_shape: None,
            automatic_fade: false,
            ..LightRule::default()
        }.corrected();
        assert_eq!(invalid.effect, RuleEffect::Flash, "an effect that does not fit the sound is replaced");
        assert_eq!((invalid.area.from_percent, invalid.area.to_percent), (10.0, 90.0));
        assert_eq!(invalid.color, RuleColor::SetColor(7));
        assert_eq!((invalid.brightness, invalid.every_beats, invalid.speed, invalid.tail), (1.0, 1, 10, 20));
        assert_eq!((invalid.count, invalid.fade_milliseconds, invalid.bands, invalid.amount), (6, 100, 3, 1.0));
        let bands = LightRule { sound: RuleSound::Bands, effect: RuleEffect::Flash, ..LightRule::default() }.corrected();
        assert_eq!(bands.effect, RuleEffect::Spectrum);
        let continuous = LightRule { sound: RuleSound::Tone, effect: RuleEffect::Flash, ..LightRule::default() }.corrected();
        assert_eq!(continuous.effect, RuleEffect::Fill);
        let nan = LightRule { brightness: f32::NAN, amount: f32::NEG_INFINITY, ..LightRule::default() }.corrected();
        assert_eq!((nan.brightness, nan.amount), (1.0, 0.7));

        let mut palette = rainbow();
        palette[5] = [0, 0, 0, 0];
        palette[30] = [0, 0, 0, 0];
        let mut state = 0x12345678u64;
        let mut next = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            state
        };
        let sounds = [
            RuleSound::Beat, RuleSound::BassHit, RuleSound::MiddleHit, RuleSound::HighHit,
            RuleSound::Volume, RuleSound::Bass, RuleSound::Middle, RuleSound::High, RuleSound::Tone, RuleSound::Bands,
        ];
        let effects = [
            RuleEffect::Flash, RuleEffect::Ripple, RuleEffect::ColorWave, RuleEffect::Sparkle, RuleEffect::NextColor,
            RuleEffect::Fill, RuleEffect::Glow, RuleEffect::Trail, RuleEffect::Drift, RuleEffect::FollowColor, RuleEffect::Spectrum,
        ];
        let starts = [WaveStart::Center, WaveStart::Ends, WaveStart::Start, WaveStart::End];
        for iteration in 0..120 {
            let count = (next() % 12) as usize;
            let rules: Vec<LightRule> = (0..count).map(|_| {
                let random = next();
                let bits = random as u32;
                let area = RuleArea {
                    from_percent: ((bits % 140) as f32) - 20.0,
                    to_percent: (((bits >> 8) % 140) as f32) - 20.0,
                    mirrored: bits & 0x100 != 0,
                };
                let color = match (bits >> 12) % 3 {
                    0 => RuleColor::Own,
                    1 => RuleColor::White,
                    _ => RuleColor::SetColor((bits >> 14) as usize % 20),
                };
                LightRule {
                    enabled: bits & 0x200 == 0,
                    sound: sounds[(bits >> 18) as usize % sounds.len()],
                    effect: effects[(bits >> 22) as usize % effects.len()],
                    area,
                    color,
                    brightness: f32::from((bits % 200) as u16) / 100.0,
                    every_beats: (bits % 7) as u8,
                    start: starts[(bits as usize >> 4) % starts.len()],
                    speed: (bits % 60) as u8,
                    tail: (bits % 30) as u8,
                    count: (bits % 9) as u8,
                    fade_milliseconds: (bits % 3000) as u16,
                    bands: (bits % 20) as u8,
                    amount: f32::from((bits % 200) as u16) / 100.0,
                    smoothness: None,
                    flash_shape: None,
                    automatic_fade: false,
                    ..LightRule::default()
                }.corrected()
            }).collect();
            let start = Instant::now();
            let pulses = [
                StylePulse { started_at: start, pulse_count: 1, strength: 1.0 },
                StylePulse { started_at: start + Duration::from_millis(300), pulse_count: 2, strength: 1.0 },
            ];
            let hits = [
                StyleHit { started_at: start, range: HitRange::Bass, seed: 1, strength: 1.0 },
                StyleHit { started_at: start + Duration::from_millis(200), range: HitRange::Middle, seed: 2, strength: 1.0 },
                StyleHit { started_at: start + Duration::from_millis(400), range: HitRange::High, seed: 3, strength: 1.0 },
            ];
            let samples = [TrailSample { at: start, level: 0.8 }];
            let trails = [samples.as_slice(); TRAIL_COUNT];
            let mut frame_moment = moment(&palette, SoundLevels { volume: 0.7, bass: 0.5, middle: 0.6, high: 0.4 }, 0.5);
            frame_moment.at = start + Duration::from_millis(350);
            frame_moment.pulses = &pulses;
            frame_moment.hits = &hits;
            frame_moment.tone = 0.6;
            frame_moment.sound_trails = trails;
            frame_moment.drift = 4.2;
            frame_moment.presence = 0.8;
            frame_moment.strength = 0.7;
            let frame = render_rules(&rules, &frame_moment);
            assert_eq!(frame.len(), palette.len(), "iteration {iteration}");
            assert_eq!(frame[5][2], 0, "iteration {iteration} lit a dark segment");
            assert_eq!(frame[30][2], 0, "iteration {iteration} lit a dark segment");
        }
    }

    #[test]
    fn a_smooth_sparkle_fades_slowly_also_with_fast_hits() {
        let between = Some(Duration::from_millis(125));
        let level = |smoothness| {
            hit_flash_level(smoothness, SPARKLE_FADE_MILLISECONDS, Duration::from_millis(130), sparkle_interval(smoothness, between))
        };
        assert!(level(Some(100)) > 2.0 * level(Some(0)), "{:?} and {:?}", level(Some(100)), level(Some(0)));
        // Older looks keep the fade that ends before the next hit
        assert_eq!(level(None), fade_level_limited(SPARKLE_FADE_MILLISECONDS, Duration::from_millis(130), between));
    }

    #[test]
    fn smoothness_slows_sparkle_drums_and_rule_flashes_without_changing_old_timing() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let start = Instant::now();
        let high_hit = [StyleHit { started_at: start, range: HitRange::High, seed: 1, strength: 1.0 }];
        let bass_hit = [StyleHit { started_at: start, range: HitRange::Bass, seed: 1, strength: 1.0 }];
        let brightest = |style: MusicStyle, smoothness: Option<u8>, hits: &[StyleHit]| {
            let mut frame_moment = moment(&palette, SoundLevels::default(), 0.0);
            frame_moment.at = start + Duration::from_millis(200);
            frame_moment.strength = 1.0;
            frame_moment.smoothness = smoothness;
            frame_moment.hit_intervals = [Some(Duration::from_millis(500)); HIT_RANGE_COUNT];
            frame_moment.hits = hits;
            brightness(&render(style, &frame_moment)).into_iter().max().unwrap()
        };
        assert!(brightest(MusicStyle::Sparkle, Some(100), &high_hit) > brightest(MusicStyle::Sparkle, Some(0), &high_hit));
        assert!(brightest(MusicStyle::Drums, Some(100), &bass_hit) > brightest(MusicStyle::Drums, Some(0), &bass_hit));

        let rule_at = |smoothness: Option<u8>| {
            let pulses = [StylePulse { started_at: start, pulse_count: 1, strength: 1.0 }];
            let mut frame_moment = moment(&palette, SoundLevels::default(), 0.0);
            frame_moment.at = start + Duration::from_millis(200);
            frame_moment.strength = 1.0;
            frame_moment.pulses = &pulses;
            frame_moment.pulse_interval = Some(Duration::from_millis(500));
            let rules = [
                LightRule { sound: RuleSound::Beat, effect: RuleEffect::Flash, smoothness, ..LightRule::default() },
                LightRule { sound: RuleSound::HighHit, effect: RuleEffect::Sparkle, smoothness, ..LightRule::default() },
            ];
            frame_moment.hits = &high_hit;
            brightness(&render_rules(&rules, &frame_moment)).into_iter().max().unwrap()
        };
        assert!(rule_at(Some(100)) > rule_at(Some(0)));
        assert!(rule_at(None) > 15, "an old rule without the new value still flashes");
    }

    #[test]
    fn a_next_color_rule_blends_or_spreads_over_a_short_time_and_finishes_before_the_next() {
        let palette: Vec<SegmentState> = (0..50)
            .map(|position| if position < 25 { [0, 100, 100, 0] } else { [240, 100, 100, 0] })
            .collect();
        let start = Instant::now();
        let pulses = [StylePulse { started_at: start, pulse_count: 1, strength: 1.0 }];
        let make_rule = |smoothness: Option<u8>| vec![LightRule {
            sound: RuleSound::Beat,
            effect: RuleEffect::NextColor,
            smoothness,
            ..LightRule::default()
        }];
        let moment_at = |at: Duration, strict_colors: bool| {
            let mut frame_moment = moment(&palette, SoundLevels::default(), 0.0);
            frame_moment.at = start + at;
            frame_moment.strength = 0.0;
            frame_moment.pulses = &pulses;
            frame_moment.pulse_count = 1;
            frame_moment.pulse_interval = Some(Duration::from_millis(500));
            frame_moment.strict_colors = strict_colors;
            frame_moment
        };
        let red = [0, 100, 100, 0];
        let blue = [240, 100, 100, 0];
        let blended = render_rules(&make_rule(Some(100)), &moment_at(Duration::from_millis(175), false));
        assert_ne!(blended[0], red, "the color jumped immediately instead of blending");
        assert_ne!(blended[0], blue, "the blend finished too early");
        assert!(!palette.contains(&blended[0]), "blending did not use the light mixing: {:?}", blended[0]);
        let spread = render_rules(&make_rule(Some(100)), &moment_at(Duration::from_millis(175), true));
        assert_eq!(spread[0], red, "the edges had already changed");
        assert_eq!(spread[25], red, "the center had not spread yet");
        assert_eq!(spread[49], blue, "the edges had already changed");
        assert!(spread.iter().all(|color| *color == red || *color == blue), "Only my colors mixed new colors: {spread:?}");
        let finished = render_rules(&make_rule(Some(100)), &moment_at(Duration::from_millis(350), false));
        assert_eq!(finished[0], blue, "the change did not finish before the next one");
        for smoothness in [None, Some(0)] {
            let instant = render_rules(&make_rule(smoothness), &moment_at(Duration::from_millis(1), false));
            assert_eq!(instant[0], blue, "smoothness {smoothness:?} should stay instant");
        }
    }

    #[test]
    fn white_and_note_rules_work_with_only_my_colors_off_and_stay_palette_only_when_on() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let note = Some(9);
        let light = note_light(note.unwrap());
        let white_rule = LightRule { sound: RuleSound::Volume, effect: RuleEffect::Glow, color: RuleColor::White, ..LightRule::default() };
        let note_rule = LightRule { sound: RuleSound::Volume, effect: RuleEffect::Glow, color: RuleColor::NoteLight, ..LightRule::default() };
        let mut base = moment(&palette, SoundLevels { volume: 1.0, ..Default::default() }, 0.0);
        base.note = note;
        base.white_flash = false;
        let white = render_rules(&[white_rule], &base);
        assert_eq!(white[0][..3], [0, 0, 100], "White rule waited for White flash on beats");
        let note_color = render_rules(&[note_rule.clone()], &base);
        assert_eq!((note_color[0][0], note_color[0][1]), (light.hue, light.saturation), "Note rule waited for Tint beats to the note");

        let mut strict = base;
        strict.strict_colors = true;
        let white = render_rules(&[white_rule], &strict);
        assert_eq!(white[0][..2], palette[0][..2], "White rule must not add white with Only my colors on");
        let note_color = render_rules(&[note_rule], &strict);
        assert_eq!(note_color[0][..2], palette[0][..2], "Note rule must not add note colors with Only my colors on");
    }

    #[test]
    fn note_drums_and_melody_rules_use_their_levels_and_the_note_colour() {
        let palette = vec![[0, 100, 100, 0]; 50];
        let mut base = moment(&palette, SoundLevels::default(), 0.0);
        base.note = Some(9);
        base.note_level = 0.5;
        base.drums = 1.0;
        base.melody = 0.25;
        assert_eq!(sound_level(RuleSound::Note, &base), 0.5);
        assert_eq!(sound_level(RuleSound::Drums, &base), 1.0);
        assert_eq!(sound_level(RuleSound::Melody, &base), 0.25);

        let light = note_light(9);
        let note_rule = LightRule {
            sound: RuleSound::Note,
            effect: RuleEffect::Glow,
            color: RuleColor::NoteLight,
            area: RuleArea { from_percent: 0.0, to_percent: 20.0, mirrored: false },
            ..LightRule::default()
        };
        let frame = render_rules(&[note_rule.clone()], &base);
        assert_eq!((frame[0][0], frame[0][1]), (light.hue, light.saturation), "note colour shows without Tint beats");
        let mut strict_base = base;
        strict_base.strict_colors = true;
        let strict_frame = render_rules(&[note_rule.clone()], &strict_base);
        assert_eq!((strict_frame[0][0], strict_frame[0][1]), (palette[0][0], palette[0][1]), "Only my colors blocks the note colour");
        let frame = render_rules(&[note_rule], &base);
        assert_eq!((frame[0][0], frame[0][1]), (light.hue, light.saturation));
        assert!(frame[0][2] > 50 && frame[0][2] < 100, "note level 0.5 brightness {}", frame[0][2]);
        assert!(frame[40][2] < frame[0][2], "outside the area stays calm");

        let drums = LightRule {
            sound: RuleSound::Drums,
            effect: RuleEffect::Glow,
            area: RuleArea { from_percent: 0.0, to_percent: 10.0, mirrored: false },
            ..LightRule::default()
        };
        let melody = LightRule {
            sound: RuleSound::Melody,
            effect: RuleEffect::Glow,
            area: RuleArea { from_percent: 50.0, to_percent: 60.0, mirrored: false },
            ..LightRule::default()
        };
        let frame = render_rules(&[drums, melody], &base);
        assert!(frame[2][2] > frame[25][2], "drums at full level are brighter than melody at a quarter: {:?} {:?}", frame[2], frame[25]);
        assert!(frame[25][2] > 15 || frame[27][2] > 15, "melody level shows");
        let mut dark = base;
        dark.drums = 0.0;
        dark.melody = 0.0;
        let quiet = render_rules(&[drums, melody], &dark);
        assert!(quiet[2][2] <= 15 && quiet[27][2] <= 15, "levels at zero stay calm");
    }
}
