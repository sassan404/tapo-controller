use std::time::Duration;
use serde::{Deserialize, Deserializer, Serialize};
use tokio::time::Instant;

use super::sound_analysis::SoundLevels;
use crate::segments::SegmentState;

/// How bright the calm version of the colors is in silence, as a share of their brightness.
pub const CALM_BRIGHTNESS: f32 = 0.15;
/// A broad glow keeps the moving wave below the strip's brightness-change limit.
const WAVE_FRONT_WIDTH_SEGMENTS: f32 = 24.0;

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitRange {
    Bass,
    Middle,
    High,
}

#[derive(Debug, Clone, Copy)]
pub struct StyleHit {
    pub started_at: Instant,
    pub range: HitRange,
    pub seed: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct TrailSample {
    pub at: Instant,
    pub level: f32,
}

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
    pub pulses: &'moment [StylePulse],
    pub hits: &'moment [StyleHit],
    /// From 1 at a beat to 0 before the next.
    pub pulse: f32,
    /// From 0 in silence to 1 while music plays.
    pub presence: f32,
    /// From 0 (gentle) to 1 (strong).
    pub strength: f32,
    /// How many segments the colors have drifted, for Flow.
    pub drift: f32,
}

/// Returns the color of every segment.
pub fn render(style: MusicStyle, moment: &StyleMoment) -> Vec<SegmentState> {
    let segment_count = moment.palette.len();
    // How bright the quiet parts stay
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
    let ripple_launches = if style == MusicStyle::Ripple { ripple_launches(moment.pulses, moment.at) } else { Vec::new() };
    (0..segment_count)
        .map(|position| {
            let (color, share) = match style {
                MusicStyle::Pulse => (moment.palette[position], between(moment.pulse)),
                MusicStyle::Level => {
                    let half = segment_count as f32 / 2.0;
                    let distance = (position as f32 + 0.5 - half).abs() / half;
                    // The segment at the edge of the filled part is partly lit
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
                MusicStyle::Wave => wave_segment(position, moment, lowest, &wave_colors),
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
                    // A softer peak keeps fast changes below the strip's flash limiter.
                    (moment.palette[position], between(level * 0.7))
                }
                MusicStyle::Sparkle => {
                    let sparkle = sparkle_lights.iter()
                        .filter(|(hit, positions)| hit.started_at <= moment.at && positions.contains(&position))
                        .filter_map(|hit| {
                            let age = moment.at.saturating_duration_since(hit.0.started_at).as_secs_f32();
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
            // A lit color stays at 1 or more, as 0 means off
            let scaled = (f32::from(brightness) * share).round() as u16;
            let is_dark = moment.palette[position][2] == 0;
            [hue, saturation, if is_dark || brightness == 0 { 0 } else { scaled.max(1) }, 0]
        })
        .collect()
}

fn ripple_launches(pulses: &[StylePulse], moment: Instant) -> Vec<Instant> {
    let mut starts: Vec<Instant> = pulses.iter()
        .map(|pulse| pulse.started_at)
        .filter(|&started_at| started_at <= moment)
        .collect();
    starts.sort_unstable();
    let mut launches = Vec::new();
    for started_at in starts {
        if launches.last().is_none_or(|last| {
            started_at.saturating_duration_since(*last) >= Duration::from_millis(1200)
        }) {
            launches.push(started_at);
        }
    }
    launches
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

fn wave_segment(position: usize, moment: &StyleMoment, lowest: f32, colors: &[SegmentState]) -> (SegmentState, f32) {
    if colors.is_empty() || moment.pulses.is_empty() {
        return (moment.palette[position], lowest);
    }
    let speed = f32::from(moment.wave_speed.max(1));
    let distance = distance_from_start(position, moment.palette.len(), moment.wave_start);
    let beats_per_color = u64::from(moment.beats_per_color.max(1));
    let waves = moment.pulses.iter().filter(|pulse| pulse.pulse_count % beats_per_color == 0);
    let arriving = waves.clone()
        .filter(|pulse| pulse.started_at + Duration::from_secs_f32(distance / speed) <= moment.at)
        .max_by_key(|pulse| pulse.started_at);
    let color = arriving.map_or(moment.palette[position], |pulse| {
        colors[((pulse.pulse_count / beats_per_color).saturating_sub(1) as usize) % colors.len()]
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

fn distinct_lit_colors(palette: &[SegmentState]) -> Vec<SegmentState> {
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
            pulses: &EMPTY_PULSES,
            hits: &EMPTY_HITS,
            pulse,
            presence: 1.0,
            strength: 1.0,
            drift: 0.0,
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
            StylePulse { started_at: start, pulse_count: 1 },
            StylePulse { started_at: start + Duration::from_secs(1), pulse_count: 2 },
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
            pulse_count,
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
            StylePulse { started_at: start, pulse_count: 1 },
            StylePulse { started_at: start + Duration::from_millis(500), pulse_count: 2 },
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
        let pulses = [StylePulse { started_at: start, pulse_count: 1 }];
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
        let hit = [StyleHit { started_at: start, range: HitRange::High, seed: 42 }];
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
        let bass_hit = [StyleHit { started_at: start, range: HitRange::Bass, seed: 1 }];
        let middle_hit = [StyleHit { started_at: start, range: HitRange::Middle, seed: 1 }];
        let high_hit = [StyleHit { started_at: start, range: HitRange::High, seed: 1 }];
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
                HitRange::High => assert_eq!(bright, (0..8).chain(42..50).collect::<Vec<_>>()),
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
        let pulses = [StylePulse { started_at: start, pulse_count: 1 }];
        let hits = [StyleHit { started_at: start, range: HitRange::High, seed: 1 }];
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
}
