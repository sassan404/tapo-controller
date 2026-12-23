use std::collections::VecDeque;
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use super::beat_detection::Tempo;

/// Above this tempo every second beat pulses, as the strip takes about 7.6 frames per second and a
/// pulse needs about 3 of them. This also keeps whole-strip pulses below 3 flashes per second.
const FASTEST_PULSED_TEMPO: f32 = 160.0;
/// How long a pulse takes to fade to about a third, as a share of the time between pulses.
const PREDICTED_FADE_SHARE: f32 = 0.25;
/// How long a pulse that follows a beat directly takes to fade to about a third.
const DIRECT_FADE_SECONDS: f32 = 0.15;
/// How many pulses without a beat a prediction lasts, as in a break.
const PREDICTED_PULSES_WITHOUT_BEAT: u32 = 4;
const REMEMBERED_BEATS: usize = 8;
/// Strong beats repeat every one, two or four beats if this share of them is in its place, and this
/// share of the places has one.
const LEAST_REPEATING_SHARE: f64 = 0.75;
const REPEATS: [i64; 3] = [1, 2, 4];
const LEAST_REPEATED_BEATS: usize = 4;
/// Flashes are kept this long, which covers the longest custom shape.
const REMEMBERED_FLASH_SECONDS: u64 = 4;
const REMEMBERED_FLASHES: usize = 32;
/// One frame on the strip. A flash must have dimmed this long before the next one, so that a frame
/// shows it.
const FRAME_MILLISECONDS: f32 = 130.0;
/// The most a flash may still show by then: at full strength this is just below half the light.
const MOST_BEFORE_NEXT_FLASH: f32 = 0.4;
/// The smoothest flash falls further. A slower fade makes the flash limiter hold back many frames
/// from 120 beats per minute, which looks worse than a slightly shorter fade.
const SMOOTHEST_BEFORE_NEXT_FLASH: f32 = 0.12;
/// Used until the time between flashes is known.
const DEFAULT_FLASH_INTERVAL_MILLISECONDS: f32 = 500.0;
/// How long the sharpest flash takes to fade to about a third.
const SHARPEST_FADE_MILLISECONDS: f32 = 70.0;
/// Heard beats come unevenly, so the shortest of the last few gaps counts.
pub const REMEMBERED_GAPS: usize = 3;

pub const LOWEST_RISE_MILLISECONDS: u16 = 0;
pub const HIGHEST_RISE_MILLISECONDS: u16 = 500;
pub const LOWEST_HOLD_MILLISECONDS: u16 = 0;
pub const HIGHEST_HOLD_MILLISECONDS: u16 = 500;
pub const LOWEST_FADE_MILLISECONDS: u16 = 100;
pub const HIGHEST_FADE_MILLISECONDS: u16 = 2000;

fn default_rise_milliseconds() -> u16 { 0 }
fn default_hold_milliseconds() -> u16 { 100 }
fn default_fade_milliseconds() -> u16 { 300 }

/// The rise, hold and fall of a flash, with the time in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct FlashShape {
    #[serde(default = "default_rise_milliseconds")]
    pub rise_milliseconds: u16,
    #[serde(default = "default_hold_milliseconds")]
    pub hold_milliseconds: u16,
    #[serde(default = "default_fade_milliseconds")]
    pub fade_milliseconds: u16,
}

impl Default for FlashShape {
    fn default() -> Self {
        Self {
            rise_milliseconds: default_rise_milliseconds(),
            hold_milliseconds: default_hold_milliseconds(),
            fade_milliseconds: default_fade_milliseconds(),
        }
    }
}

impl FlashShape {
    pub fn corrected(self) -> Self {
        Self {
            rise_milliseconds: self.rise_milliseconds.clamp(LOWEST_RISE_MILLISECONDS, HIGHEST_RISE_MILLISECONDS),
            hold_milliseconds: self.hold_milliseconds.clamp(LOWEST_HOLD_MILLISECONDS, HIGHEST_HOLD_MILLISECONDS),
            fade_milliseconds: self.fade_milliseconds.clamp(LOWEST_FADE_MILLISECONDS, HIGHEST_FADE_MILLISECONDS),
        }
    }

}

fn automatic_fade(predicted_period: Option<Duration>) -> Duration {
    predicted_period.map_or(Duration::from_secs_f32(DIRECT_FADE_SECONDS), |period| period.mul_f32(PREDICTED_FADE_SHARE))
}

fn interval_milliseconds(interval: Option<Duration>) -> f32 {
    interval
        .map(|duration| duration.as_secs_f32() * 1000.0)
        .filter(|milliseconds| milliseconds.is_finite() && *milliseconds > 0.0)
        .unwrap_or(DEFAULT_FLASH_INTERVAL_MILLISECONDS)
}

/// How long after a flash the light must have dimmed, whenever the last frame before the next flash
/// comes.
fn low_time_milliseconds(interval_milliseconds: f32) -> f32 {
    (interval_milliseconds - FRAME_MILLISECONDS).max(interval_milliseconds * 0.5)
}

/// The shortest time between flashes to expect after a new gap between heard sounds. A heard sound
/// shows up to one frame late, so the light may have one frame less than the gap.
pub fn shortest_recent_gap(gaps: &mut VecDeque<Duration>, gap: Duration) -> Duration {
    gaps.push_back(gap.saturating_sub(Duration::from_millis(FRAME_MILLISECONDS as u64)).max(gap / 2));
    while gaps.len() > REMEMBERED_GAPS {
        gaps.pop_front();
    }
    gaps.iter().copied().min().unwrap_or(gap)
}

/// The flash for a Sharp to Smooth value. 0 fades quickly at any tempo, and 100 as slowly as the
/// time between flashes allows.
pub fn smooth_flash_level(smoothness: u8, since: Duration, interval: Option<Duration>) -> f32 {
    let share = f32::from(smoothness.min(100)) / 100.0;
    let slowest = low_time_milliseconds(interval_milliseconds(interval)) / -SMOOTHEST_BEFORE_NEXT_FLASH.ln();
    let sharpest = SHARPEST_FADE_MILLISECONDS.min(slowest);
    let fade = (sharpest + (slowest - sharpest) * share).max(1.0);
    (-since.as_secs_f32() * 1000.0 / fade).exp()
}

/// An older Rise, Hold and Fade. The rise is left out, as the light has to peak within one frame of
/// the beat. Hold and Fade are shortened together only if the light would still be too bright before
/// the next flash.
pub fn shaped_flash_level(shape: FlashShape, since: Duration, interval: Option<Duration>) -> f32 {
    let shape = shape.corrected();
    let low = low_time_milliseconds(interval_milliseconds(interval));
    let (hold, fade) = (f32::from(shape.hold_milliseconds), f32::from(shape.fade_milliseconds));
    let level_at = |milliseconds: f32, scale: f32| {
        let (hold, fade) = (hold * scale, fade * scale);
        if milliseconds <= hold {
            1.0
        } else if milliseconds <= hold + fade {
            1.0 - 0.9 * (milliseconds - hold) / fade
        } else {
            0.0
        }
    };
    let scale = if level_at(low, 1.0) > MOST_BEFORE_NEXT_FLASH { low / (hold + fade) } else { 1.0 };
    level_at(since.as_secs_f32() * 1000.0, scale)
}

/// An older even fade, shortened if the light would still be too bright before the next flash.
pub fn fade_level_limited(fade_milliseconds: u16, since: Duration, interval: Option<Duration>) -> f32 {
    let low = low_time_milliseconds(interval_milliseconds(interval));
    let longest = low / (1.0 - MOST_BEFORE_NEXT_FLASH);
    let fade = f32::from(fade_milliseconds).min(longest).max(1.0);
    (1.0 - since.as_secs_f32() * 1000.0 / fade).clamp(0.0, 1.0)
}

/// Pulse without any chosen timing: about a third is left after this time.
pub fn automatic_flash_level(fade: Duration, since: Duration) -> f32 {
    (-since.as_secs_f32() / fade.as_secs_f32().max(f32::EPSILON)).exp()
}

/// How the pulse turns from its bright peak back to calm.
#[derive(Debug, Clone, Copy)]
pub enum FlashStyle {
    /// The older ordinary fade or custom Rise, Hold and Fade.
    Legacy(Option<FlashShape>),
    /// 0 sharp to 100 smooth, limited by the time between flashes.
    Smooth(u8),
}

#[derive(Clone, Copy)]
struct DirectPulse {
    /// When it was heard, which counts pulses and predicts the next one.
    heard_at: Instant,
    /// When the first frame that can show it appears.
    shown_at: Option<Instant>,
}

impl DirectPulse {
    fn display_start(&self) -> Instant {
        self.shown_at.unwrap_or(self.heard_at)
    }
}

#[derive(Clone, Copy)]
struct FlashStart {
    started_at: Instant,
    /// Set for a predicted pulse, to keep its own fade.
    predicted_period: Option<Duration>,
    /// The time between this flash and the next one, when known.
    interval: Option<Duration>,
}

struct PulseInfo {
    counted_start: Instant,
    display_start: Instant,
    predicted_period: Option<Duration>,
}

#[derive(Debug, Clone, Copy)]
pub struct PulseStart {
    pub started_at: Instant,
}

/// Turns beats into a pulse from 0 to 1, which also lasts until moments that are still to come.
#[derive(Default)]
pub struct BeatClock {
    /// When the beats were heard, the newest last.
    beats: VecDeque<Instant>,
    /// Beats far enough apart to pulse on their own, the newest last.
    direct_pulses: VecDeque<DirectPulse>,
    /// The start of the newest pulse that was counted, and how many pulses were seen.
    last_counted_pulse: Option<Instant>,
    pulses_seen: u64,
    /// The flashes that started, for the fade or the shape.
    flashes: VecDeque<FlashStart>,
    /// The time between visible pulses, kept across breaks.
    pulse_interval: Option<Duration>,
    /// The last few gaps between heard pulses, the newest last.
    heard_gaps: VecDeque<Duration>,
    /// The time between pulses if the newest one was predicted.
    predicted_period: Option<Duration>,
    /// Predicts only the beats where strong ones repeat, and otherwise follows those that are heard.
    only_strong: bool,
}

impl BeatClock {
    pub fn set_only_strong(&mut self, only_strong: bool) {
        self.only_strong = only_strong;
    }

    pub fn add_beat(&mut self, heard_at: Instant) {
        self.beats.push_back(heard_at);
        if self.beats.len() > REMEMBERED_BEATS {
            self.beats.pop_front();
        }
        let shortest_gap = Duration::from_secs_f32(60.0 / FASTEST_PULSED_TEMPO);
        if self.direct_pulses.back().is_none_or(|last| heard_at.saturating_duration_since(last.heard_at) >= shortest_gap) {
            self.direct_pulses.push_back(DirectPulse { heard_at, shown_at: None });
            if self.direct_pulses.len() > 2 {
                self.direct_pulses.pop_front();
            }
        }
    }

    /// Marks a heard pulse that could not be shown from its start to begin at full strength in
    /// this frame.
    pub fn start_frame(&mut self, moment: Instant) {
        for pulse in &mut self.direct_pulses {
            if pulse.shown_at.is_none() {
                pulse.shown_at = Some(moment);
            }
        }
    }

    pub fn forget(&mut self) {
        self.beats.clear();
        self.direct_pulses.clear();
        self.flashes.clear();
    }

    pub fn pulse_interval(&self) -> Option<Duration> {
        self.pulse_interval
    }

    /// How long the newest pulse takes to fade to about a third without any chosen timing.
    pub fn automatic_fade(&self) -> Duration {
        automatic_fade(self.predicted_period)
    }

    /// Returns when a predicted pulse lies, and the time between pulses.
    fn prediction(&self, tempo: Option<Tempo>) -> Option<(Instant, Duration)> {
        let tempo = tempo.filter(|tempo| tempo.steady)?;
        let &last_beat = self.beats.back()?;
        if self.beats.len() < 4 {
            return None;
        }
        let beat_seconds = 60.0 / f64::from(tempo.beats_per_minute);
        if self.only_strong {
            let (anchor, beats_apart) = self.strong_prediction(beat_seconds)?;
            let beats_apart = if tempo.beats_per_minute > FASTEST_PULSED_TEMPO { beats_apart.max(2.0) } else { beats_apart };
            return Some((anchor, Duration::from_secs_f64(beat_seconds * beats_apart)));
        }
        // The beats moved to the nearest whole number of beats from the last one, then averaged
        let average_offset = self.beats.iter()
            .map(|&beat| {
                let seconds_before = (last_beat - beat).as_secs_f64();
                (seconds_before / beat_seconds).round() * beat_seconds - seconds_before
            })
            .sum::<f64>() / self.beats.len() as f64;
        let anchor = if average_offset >= 0.0 {
            last_beat + Duration::from_secs_f64(average_offset)
        } else {
            last_beat - Duration::from_secs_f64(-average_offset)
        };
        let pulses_per_beat = if tempo.beats_per_minute > FASTEST_PULSED_TEMPO { 2.0 } else { 1.0 };
        Some((anchor, Duration::from_secs_f64(beat_seconds * pulses_per_beat)))
    }

    /// When a strong beat lies and how many beats apart they are, if they repeat clearly.
    fn strong_prediction(&self, beat_seconds: f64) -> Option<(Instant, f64)> {
        // Counted back from the newest beat, from one to the next, as a tempo is never exact
        let mut places: Vec<(i64, Instant)> = Vec::new();
        for &beat in self.beats.iter().rev() {
            let place = places.last().map_or(0, |&(place, next)| place + ((next - beat).as_secs_f64() / beat_seconds).round() as i64);
            places.push((place, beat));
        }
        REPEATS.into_iter().find_map(|every| {
            let on = |first: i64| places.iter().copied().filter(move |(place, _)| place.rem_euclid(every) == first);
            let first = (0..every).max_by_key(|&first| (on(first).count(), -first))?;
            let repeated: Vec<(i64, Instant)> = on(first).collect();
            let (&(newest, anchor), &(oldest, _)) = (repeated.first()?, repeated.last()?);
            let places_between = (oldest - newest) / every + 1;
            let repeats = repeated.len() >= LEAST_REPEATED_BEATS
                && repeated.len() as f64 >= LEAST_REPEATING_SHARE * places.len() as f64
                && repeated.len() as f64 >= LEAST_REPEATING_SHARE * places_between as f64;
            repeats.then_some((anchor, every as f64))
        })
    }

    /// From 1 at a pulse down to 0 before the next one.
    #[allow(dead_code)] // used directly by tests
    pub fn pulse(&self, moment: Instant, tempo: Option<Tempo>) -> f32 {
        if let Some((anchor, pulse_length)) = self.prediction(tempo) {
            let since_anchor = moment.saturating_duration_since(anchor);
            if moment >= anchor && since_anchor < pulse_length * PREDICTED_PULSES_WITHOUT_BEAT {
                let since_pulse = since_anchor.as_secs_f32() % pulse_length.as_secs_f32();
                return (-since_pulse / (PREDICTED_FADE_SHARE * pulse_length.as_secs_f32())).exp();
            }
        }
        // The newest pulse that has started at this moment
        self.direct_pulses.iter().rev().find(|pulse| pulse.display_start() <= moment)
            .map_or(0.0, |pulse| {
                (-moment.saturating_duration_since(pulse.display_start()).as_secs_f32() / DIRECT_FADE_SECONDS).exp()
            })
    }

    /// The pulse showing at this moment: its start for counting, its display start and whether
    /// it is predicted.
    fn current_pulse(&self, moment: Instant, tempo: Option<Tempo>) -> Option<PulseInfo> {
        if let Some((anchor, pulse_length)) = self.prediction(tempo) {
            let since_anchor = moment.saturating_duration_since(anchor);
            if moment >= anchor && since_anchor < pulse_length * PREDICTED_PULSES_WITHOUT_BEAT {
                let pulse_seconds = pulse_length.as_secs_f64();
                let number = (since_anchor.as_secs_f64() / pulse_seconds).floor();
                let start = anchor + Duration::from_secs_f64(number * pulse_seconds);
                return Some(PulseInfo { counted_start: start, display_start: start, predicted_period: Some(pulse_length) });
            }
        }
        self.direct_pulses.iter().rev().find(|pulse| pulse.heard_at <= moment).map(|pulse| PulseInfo {
            counted_start: pulse.heard_at,
            display_start: pulse.display_start(),
            predicted_period: None,
        })
    }

    /// Counts every visible pulse once, also when the clock switches between predicted and heard
    /// beats, and never goes back. Only a pulse every `beats_per_flash` starts a flash.
    pub fn flash_and_count(&mut self, moment: Instant, tempo: Option<Tempo>, beats_per_flash: u32, shape: Option<FlashShape>) -> (f32, u64) {
        let (pulse, count, _) = self.flash_and_count_with_style(moment, tempo, beats_per_flash, FlashStyle::Legacy(shape));
        (pulse, count)
    }

    #[allow(dead_code)] // used directly by tests
    pub fn flash_and_count_with_start(
        &mut self,
        moment: Instant,
        tempo: Option<Tempo>,
        beats_per_flash: u32,
        shape: Option<FlashShape>,
    ) -> (f32, u64, Option<PulseStart>) {
        self.flash_and_count_with_style(moment, tempo, beats_per_flash, FlashStyle::Legacy(shape))
    }

    /// Also reports the start of a newly counted pulse for effects that move over time.
    pub fn flash_and_count_with_style(
        &mut self,
        moment: Instant,
        tempo: Option<Tempo>,
        beats_per_flash: u32,
        style: FlashStyle,
    ) -> (f32, u64, Option<PulseStart>) {
        let beats_per_flash = beats_per_flash.max(1);
        let mut started = None;
        if let Some(pulse) = self.current_pulse(moment, tempo) {
            let previous_pulse = self.last_counted_pulse;
            let shortest_gap = Duration::from_secs_f32(60.0 / FASTEST_PULSED_TEMPO);
            let same_pulse_window = shortest_gap / 2;
            let is_new = match self.last_counted_pulse {
                None => {
                    self.last_counted_pulse = Some(pulse.counted_start);
                    self.pulses_seen = 1;
                    true
                }
                Some(last) if pulse.counted_start > last + same_pulse_window => {
                    self.last_counted_pulse = Some(pulse.counted_start);
                    self.pulses_seen += 1;
                    true
                }
                Some(_) => false,
            };
            if is_new {
                started = Some(PulseStart { started_at: pulse.display_start });
                self.predicted_period = pulse.predicted_period;
                if let Some(period) = pulse.predicted_period {
                    self.heard_gaps.clear();
                    self.pulse_interval = Some(period);
                } else if let Some(gap) = previous_pulse
                    .and_then(|previous| pulse.counted_start.checked_duration_since(previous))
                    .filter(|gap| *gap <= Duration::from_secs(4)) {
                    self.pulse_interval = Some(shortest_recent_gap(&mut self.heard_gaps, gap));
                }
            }
            if is_new && self.pulses_seen % u64::from(beats_per_flash) == 0 {
                let interval = self.pulse_interval.map(|interval| interval * beats_per_flash);
                if let (Some(interval), Some(previous)) = (interval, self.flashes.back_mut()) {
                    if previous.interval.is_none() && previous.started_at < pulse.display_start {
                        previous.interval = Some(interval);
                    }
                }
                self.flashes.push_back(FlashStart {
                    started_at: pulse.display_start,
                    predicted_period: pulse.predicted_period,
                    interval,
                });
                self.prune_flashes(moment);
            }
        }
        (self.flash_pulse(moment, style), self.pulses_seen, started)
    }

    /// Counts every visible pulse once, also when the clock switches between predicted and heard
    /// beats, and never goes back.
    #[allow(dead_code)] // used directly by tests
    pub fn pulse_and_count(&mut self, moment: Instant, tempo: Option<Tempo>) -> (f32, u64) {
        self.flash_and_count(moment, tempo, 1, None)
    }

    fn prune_flashes(&mut self, moment: Instant) {
        let keep_after = moment.checked_sub(Duration::from_secs(REMEMBERED_FLASH_SECONDS)).unwrap_or(moment);
        self.flashes.retain(|flash| flash.started_at > keep_after || flash.started_at > moment);
        while self.flashes.len() > REMEMBERED_FLASHES {
            self.flashes.pop_front();
        }
    }

    fn flash_pulse(&self, moment: Instant, style: FlashStyle) -> f32 {
        self.flashes.iter()
            .filter(|flash| flash.started_at <= moment)
            .map(|flash| {
                let elapsed = moment.saturating_duration_since(flash.started_at);
                match style {
                    FlashStyle::Legacy(Some(shape)) => shaped_flash_level(shape, elapsed, flash.interval),
                    FlashStyle::Smooth(smoothness) => smooth_flash_level(smoothness, elapsed, flash.interval),
                    FlashStyle::Legacy(None) => automatic_flash_level(automatic_fade(flash.predicted_period), elapsed),
                }
            })
            .fold(0.0f32, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steady(beats_per_minute: f32) -> Option<Tempo> {
        Some(Tempo { beats_per_minute, steady: true })
    }

    fn seconds(count: f64) -> Duration {
        Duration::from_secs_f64(count)
    }

    /// Beats at 120 BPM, heard slightly early or late.
    fn clock_with_beats(start: Instant, beat_seconds: f64, count: usize) -> BeatClock {
        let mut clock = BeatClock::default();
        for number in 0..count {
            let wobble = [0.0, 0.01, -0.01, 0.005][number % 4];
            clock.add_beat(start + seconds(number as f64 * beat_seconds + 0.02 + wobble));
        }
        clock
    }

    #[test]
    fn a_steady_tempo_pulses_on_the_next_beat_before_it_is_heard() {
        let start = Instant::now();
        let clock = clock_with_beats(start, 0.5, 8);
        // Beat 8, at about 4.02 s, has not been heard yet
        assert!(clock.pulse(start + seconds(4.03), steady(120.0)) > 0.9);
        assert!(clock.pulse(start + seconds(4.4), steady(120.0)) < 0.1);
        // Without a steady tempo, the strip waits for the beat
        assert!(clock.pulse(start + seconds(4.03), None) < 0.1);
    }

    #[test]
    fn fast_songs_pulse_on_every_second_beat() {
        let start = Instant::now();
        let beat_seconds = 60.0 / 180.0;
        let clock = clock_with_beats(start, beat_seconds, 8);
        let pulse_count = (0..200)
            .map(|step| clock.pulse(start + seconds(8.0 * beat_seconds + step as f64 * 0.01), steady(180.0)))
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|pair| pair[1] > pair[0] + 0.3)
            .count();
        // 2 seconds at 180 BPM are 6 beats
        assert_eq!(pulse_count, 3);
    }

    #[test]
    fn without_a_tempo_close_beats_pulse_once() {
        let start = Instant::now();
        let mut clock = BeatClock::default();
        clock.add_beat(start);
        clock.add_beat(start + seconds(0.25));
        assert!(clock.pulse(start + seconds(0.26), None) < 0.25);
        clock.add_beat(start + seconds(0.5));
        assert!(clock.pulse(start + seconds(0.5), None) > 0.99);
        assert_eq!(clock.pulse(start - seconds(1.0), None), 0.0);
    }

    #[test]
    fn a_long_break_ends_the_prediction() {
        let start = Instant::now();
        let clock = clock_with_beats(start, 0.5, 8);
        let pulses_late = (0..100).map(|step| clock.pulse(start + seconds(10.0 + step as f64 * 0.01), steady(120.0)));
        assert!(pulses_late.fold(0.0, f32::max) < 0.01);
    }

    #[test]
    fn pulse_count_counts_each_visible_pulse_once_through_prediction_direct_and_switching() {
        let start = Instant::now();
        let mut clock = BeatClock::default();
        let beat_seconds = 0.5;
        let wobble = [0.0, 0.004, -0.004, 0.002];
        let mut beats_added = 0usize;
        let mut next_beat_seconds = 0.1;
        let mut last_count = 0u64;
        for step in 0..(10_000 / 20) {
            let now_seconds = step as f64 * 0.02;
            while next_beat_seconds <= now_seconds {
                let beat_time = next_beat_seconds + wobble[beats_added % wobble.len()];
                clock.add_beat(start + seconds(beat_time));
                beats_added += 1;
                next_beat_seconds += beat_seconds;
            }
            let tempo = (2.0..4.5).contains(&now_seconds).then(|| Tempo { beats_per_minute: 120.0, steady: true });
            let (_, count) = clock.pulse_and_count(start + seconds(now_seconds), tempo);
            assert!(count >= last_count, "the pulse count went back");
            assert!(count <= last_count + 1, "more than one pulse counted at once");
            last_count = count;
        }
        // 10 seconds at 120 BPM: beats at 0.1, 0.6, ..., 9.6
        assert_eq!(last_count, 20, "{last_count} pulses");
    }

    #[test]
    fn pulse_count_does_not_count_the_same_pulse_again_when_the_prediction_moves_or_switches() {
        let start = Instant::now();
        let mut clock = BeatClock::default();
        for number in 0..8 {
            clock.add_beat(start + seconds(number as f64 * 0.5 + 0.02));
        }
        let predicted_at = start + seconds(4.02);
        let (_, before) = clock.pulse_and_count(predicted_at, steady(120.0));
        assert_eq!(before, 1);
        // The estimate moves a few milliseconds later
        clock.add_beat(predicted_at + Duration::from_millis(5));
        let (_, moved) = clock.pulse_and_count(predicted_at + Duration::from_millis(5), steady(120.0));
        assert_eq!(moved, before, "moving the estimate counted the same pulse again");
        // Switching to heard beats right after counts the same pulse only once
        let (_, switched) = clock.pulse_and_count(predicted_at + Duration::from_millis(10), None);
        assert_eq!(switched, before);
        // The next pulse, half a second later, counts once
        clock.add_beat(predicted_at + Duration::from_millis(500));
        let (_, next) = clock.pulse_and_count(predicted_at + Duration::from_millis(510), None);
        assert_eq!(next, before + 1);
    }

    #[test]
    fn a_new_pulse_reports_its_display_start_for_heard_and_predicted_beats() {
        let start = Instant::now();
        let mut heard = BeatClock::default();
        heard.add_beat(start);
        let shown_at = start + seconds(0.2);
        heard.start_frame(shown_at);
        let (_, _, direct) = heard.flash_and_count_with_start(shown_at, None, 1, None);
        assert_eq!(direct.unwrap().started_at, shown_at, "a late heard pulse starts at the first visible frame");
        assert!(heard.flash_and_count_with_start(shown_at, None, 1, None).2.is_none());

        let mut predicted = clock_with_beats(start, 0.5, 8);
        let (_, _, predicted_start) = predicted.flash_and_count_with_start(start + seconds(4.03), steady(120.0), 1, None);
        let expected = start + seconds(4.02);
        assert!(predicted_start.is_some_and(|pulse| {
            pulse.started_at.saturating_duration_since(expected) < seconds(0.02)
                && expected.saturating_duration_since(pulse.started_at) < seconds(0.02)
        }));
    }

    #[test]
    fn a_heard_flash_reaches_full_strength_at_any_light_delay() {
        for delay_milliseconds in [0u64, 100, 200, 500] {
            let start = Instant::now();
            let heard_at = start + Duration::from_secs(1);
            let appears_at = heard_at + Duration::from_millis(delay_milliseconds);
            let mut clock = BeatClock::default();
            clock.add_beat(heard_at);
            clock.start_frame(appears_at);
            if delay_milliseconds >= 100 {
                let earlier = appears_at - Duration::from_millis(50);
                let (pulse, count) = clock.flash_and_count(earlier, None, 1, None);
                assert!(pulse < 0.1, "the flash showed before its frame at {delay_milliseconds} ms: {pulse}");
                assert_eq!(count, 1);
            }
            let (pulse, count) = clock.flash_and_count(appears_at, None, 1, None);
            assert!(pulse >= 0.9, "at {delay_milliseconds} ms delay only {pulse} was left");
            assert_eq!(count, 1, "the pulse counted more than once at {delay_milliseconds} ms");
        }
    }

    #[test]
    fn a_heard_flash_counts_once_when_switching_between_predicted_and_heard_beats() {
        let start = Instant::now();
        let mut clock = clock_with_beats(start, 0.5, 8);
        let predicted_at = start + seconds(4.03);
        let (_, predicted_count) = clock.flash_and_count(predicted_at, steady(120.0), 1, None);
        assert_eq!(predicted_count, 1);
        let heard_at = predicted_at + Duration::from_millis(20);
        let appears_at = heard_at + Duration::from_millis(200);
        clock.add_beat(heard_at);
        clock.start_frame(appears_at);
        clock.flash_and_count(appears_at - Duration::from_millis(50), None, 1, None);
        let (pulse, count) = clock.flash_and_count(appears_at, None, 1, None);
        assert_eq!(count, predicted_count, "the same pulse was counted twice");
        assert!((0.0..=1.0).contains(&pulse), "the switched pulse was {pulse}");
    }

    #[test]
    fn a_flash_shape_peaks_at_once_holds_fades_and_overlaps_without_a_dip() {
        let shape = FlashShape { rise_milliseconds: 200, hold_milliseconds: 100, fade_milliseconds: 400 };
        // With enough time between flashes Hold and Fade are not shortened
        let level = |milliseconds| shaped_flash_level(shape, Duration::from_millis(milliseconds), Some(Duration::from_secs(1)));
        assert_eq!(level(0), 1.0, "the rise is left out, so it peaks on the beat");
        assert_eq!(level(100), 1.0);
        assert!((level(300) - 0.55).abs() < 0.01);
        assert!((level(500) - 0.1).abs() < 0.01);
        assert_eq!(level(501), 0.0);

        let start = Instant::now();
        let mut clock = BeatClock::default();
        clock.add_beat(start);
        clock.start_frame(start);
        let (first, _) = clock.flash_and_count(start, None, 1, Some(shape));
        assert_eq!(first, 1.0, "the limited shape peaks on the beat");
        let (later, _) = clock.flash_and_count(start + Duration::from_millis(200), None, 1, Some(shape));
        assert!(later < 1.0 && later > 0.4, "the limited shape fades slowly at 200 ms: {later}");

        let second_at = start + Duration::from_millis(400);
        clock.add_beat(second_at);
        clock.start_frame(second_at);
        let (before_overlap, _) = clock.flash_and_count(second_at - Duration::from_millis(1), None, 1, Some(shape));
        let (overlap, count) = clock.flash_and_count(second_at, None, 1, Some(shape));
        assert_eq!(count, 2);
        assert!(overlap > 0.7 && overlap + 0.01 >= before_overlap, "the new flash dipped to {overlap} from {before_overlap}");
        assert_eq!(overlap, 1.0);
    }

    #[test]
    fn flashes_every_two_and_four_beats_show_the_right_ones_without_cutting_the_fade() {
        let shape = FlashShape { rise_milliseconds: 0, hold_milliseconds: 200, fade_milliseconds: 800 };
        for (beats_per_flash, expected_flashes) in [(2u32, 4u64), (4, 2)] {
            let start = Instant::now();
            let mut clock = BeatClock::default();
            let mut next_beat = 0.5;
            let mut flashes = 0;
            let mut last_pulse = 0.0f32;
            let mut previous_at_skipped_beat = 0.0f32;
            for step in 0..=200 {
                let seconds_now = step as f64 * 0.02;
                while next_beat <= seconds_now + 1e-9 {
                    let at = start + seconds(next_beat);
                    clock.add_beat(at);
                    clock.start_frame(at);
                    next_beat += 0.5;
                }
                let moment = start + seconds(seconds_now);
                let (pulse, count) = clock.flash_and_count(moment, None, beats_per_flash, Some(shape));
                if count != 0 && pulse > last_pulse + 0.5 {
                    flashes += 1;
                }
                // Just after a skipped beat, half a second after a flash, the fade keeps going down
                if beats_per_flash == 2 && (1.51..1.53).contains(&seconds_now) {
                    previous_at_skipped_beat = pulse;
                }
                if beats_per_flash == 2 && (1.53..1.55).contains(&seconds_now) {
                    assert!(pulse <= previous_at_skipped_beat + 0.001, "a skipped beat cut the fade from {previous_at_skipped_beat} to {pulse}");
                }
                last_pulse = pulse;
            }
            assert_eq!(flashes, expected_flashes, "every {beats_per_flash} beats showed {flashes} flashes");
        }
    }

    #[test]
    fn strong_beats_are_predicted_where_they_repeat() {
        let start = Instant::now();
        let clock_with = |beats: &[u32]| {
            let mut clock = BeatClock::default();
            clock.set_only_strong(true);
            for (number, &beat) in beats.iter().enumerate() {
                clock.add_beat(start + seconds(f64::from(beat) * 0.5) + Duration::from_millis(number as u64 % 3 * 8));
            }
            clock
        };
        let period = |beats: &[u32]| clock_with(beats).prediction(steady(121.0)).map(|(_, period)| (period.as_secs_f64() / 0.5).round() as u32);
        assert_eq!(period(&[0, 1, 2, 3, 4, 5, 6, 7]), Some(1));
        assert_eq!(period(&[0, 2, 4, 6, 8, 10, 12, 14]), Some(2));
        assert_eq!(period(&[0, 4, 8, 12, 16, 20, 24, 28]), Some(4));
        assert_eq!(period(&[0, 2, 4, 6, 8, 9, 10, 12]), Some(2), "one stray beat changes nothing");
        assert_eq!(period(&[0, 3, 4, 9, 15, 16, 22, 27]), None);
        // A stray beat at the end does not move the prediction to its place
        let (anchor, _) = clock_with(&[0, 2, 4, 6, 8, 10, 12, 13]).prediction(steady(120.0)).unwrap();
        assert!((anchor - start).as_secs_f64() < 6.1);
    }
}
