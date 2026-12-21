use std::collections::VecDeque;
use std::time::Duration;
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

/// Turns beats into a pulse from 0 to 1, which also lasts until moments that are still to come.
#[derive(Default)]
pub struct BeatClock {
    /// When the beats were heard, the newest last.
    beats: VecDeque<Instant>,
    /// Beats far enough apart to pulse on their own, the newest last.
    direct_pulses: VecDeque<Instant>,
    /// The start of the newest pulse that was counted, and how many pulses were seen.
    last_counted_pulse: Option<Instant>,
    pulses_seen: u64,
}

impl BeatClock {
    pub fn add_beat(&mut self, heard_at: Instant) {
        self.beats.push_back(heard_at);
        if self.beats.len() > REMEMBERED_BEATS {
            self.beats.pop_front();
        }
        let shortest_gap = Duration::from_secs_f32(60.0 / FASTEST_PULSED_TEMPO);
        if self.direct_pulses.back().is_none_or(|&last| heard_at.saturating_duration_since(last) >= shortest_gap) {
            self.direct_pulses.push_back(heard_at);
            if self.direct_pulses.len() > 2 {
                self.direct_pulses.pop_front();
            }
        }
    }

    pub fn forget(&mut self) {
        self.beats.clear();
        self.direct_pulses.clear();
    }

    /// Returns when a predicted pulse lies, and the time between pulses.
    fn prediction(&self, tempo: Option<Tempo>) -> Option<(Instant, Duration)> {
        let tempo = tempo.filter(|tempo| tempo.steady)?;
        let &last_beat = self.beats.back()?;
        if self.beats.len() < 4 {
            return None;
        }
        let beat_seconds = 60.0 / f64::from(tempo.beats_per_minute);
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

    /// From 1 at a pulse down to 0 before the next one.
    pub fn pulse(&self, moment: Instant, tempo: Option<Tempo>) -> f32 {
        if let Some((anchor, pulse_length)) = self.prediction(tempo) {
            let since_anchor = moment.saturating_duration_since(anchor);
            if moment >= anchor && since_anchor < pulse_length * PREDICTED_PULSES_WITHOUT_BEAT {
                let since_pulse = since_anchor.as_secs_f32() % pulse_length.as_secs_f32();
                return (-since_pulse / (PREDICTED_FADE_SHARE * pulse_length.as_secs_f32())).exp();
            }
        }
        // The newest pulse that has started at this moment
        self.direct_pulses.iter().rev().find(|&&pulse| pulse <= moment)
            .map_or(0.0, |&pulse| (-(moment - pulse).as_secs_f32() / DIRECT_FADE_SECONDS).exp())
    }

    /// When the pulse that is showing at this moment started, if there is one.
    fn current_pulse_start(&self, moment: Instant, tempo: Option<Tempo>) -> Option<Instant> {
        if let Some((anchor, pulse_length)) = self.prediction(tempo) {
            let since_anchor = moment.saturating_duration_since(anchor);
            if moment >= anchor && since_anchor < pulse_length * PREDICTED_PULSES_WITHOUT_BEAT {
                let pulse_seconds = pulse_length.as_secs_f64();
                let number = (since_anchor.as_secs_f64() / pulse_seconds).floor();
                return Some(anchor + Duration::from_secs_f64(number * pulse_seconds));
            }
        }
        self.direct_pulses.iter().rev().find(|&&pulse| pulse <= moment).copied()
    }

    /// Counts every visible pulse once, also when the clock switches between predicted and heard
    /// beats, and never goes back.
    pub fn pulse_and_count(&mut self, moment: Instant, tempo: Option<Tempo>) -> (f32, u64) {
        let pulse = self.pulse(moment, tempo);
        if let Some(start) = self.current_pulse_start(moment, tempo) {
            let shortest_gap = Duration::from_secs_f32(60.0 / FASTEST_PULSED_TEMPO);
            let same_pulse_window = shortest_gap / 2;
            match self.last_counted_pulse {
                None => {
                    self.last_counted_pulse = Some(start);
                    self.pulses_seen = 1;
                }
                Some(last) if start > last + same_pulse_window => {
                    self.last_counted_pulse = Some(start);
                    self.pulses_seen += 1;
                }
                Some(_) => {}
            }
        }
        (pulse, self.pulses_seen)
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
}
