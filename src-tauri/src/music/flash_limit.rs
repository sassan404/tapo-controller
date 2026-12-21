use std::collections::{HashSet, VecDeque};
use std::time::Duration;
use tokio::time::Instant;

use crate::segments::SegmentState;

/// How far the light of a segment has to rise or fall, from 0 to 1.
const LARGE_CHANGE: f32 = 0.2;
/// A flash is a large change and the change back, so this allows 3 flashes.
const MAXIMUM_LARGE_CHANGES: usize = 6;
/// Slightly more than a second, as a frame does not always take equally long to appear.
const LIMITED_PERIOD: Duration = Duration::from_millis(1100);
/// Changes of a few segments each that follow closer than this count as one.
const JOINED_PERIOD: Duration = Duration::from_millis(350);
/// How far back the held back share looks.
const SHARE_PERIOD: Duration = Duration::from_secs(5);

/// Follows one value and notices when it turns around by a large amount.
#[derive(Clone)]
struct Swing {
    lowest: f32,
    highest: f32,
    rose_last: Option<bool>,
}

impl Swing {
    fn new(value: f32) -> Self {
        Self { lowest: value, highest: value, rose_last: None }
    }

    /// Returns the direction if moving to this value is a large change.
    fn turn(&self, value: f32) -> Option<bool> {
        // Rounding must not let a change of exactly the limit pass
        let is_large = |difference: f32| difference >= LARGE_CHANGE - 0.0001;
        if self.rose_last != Some(true) && is_large(value - self.lowest) {
            Some(true)
        } else if self.rose_last != Some(false) && is_large(self.highest - value) {
            Some(false)
        } else {
            None
        }
    }

    fn follow(&mut self, value: f32) {
        if let Some(rose) = self.turn(value) {
            *self = Self { lowest: value, highest: value, rose_last: Some(rose) };
        }
        self.lowest = self.lowest.min(value);
        self.highest = self.highest.max(value);
    }
}

/// Half how bright the segment is set and half how bright that color looks, as blue is much darker
/// than white.
fn light_level([hue, saturation, brightness, _]: SegmentState) -> f32 {
    let brightness = f32::from(brightness) / 100.0;
    let saturation = f32::from(saturation) / 100.0;
    let channel = |offset: f32| {
        let position = (offset + f32::from(hue) / 60.0) % 6.0;
        brightness * (1.0 - saturation * position.min(4.0 - position).clamp(0.0, 1.0))
    };
    (brightness + 0.2126 * channel(5.0) + 0.7152 * channel(3.0) + 0.0722 * channel(1.0)) / 2.0
}

/// Holds back changes, so that a quarter of the strip or more never flashes over 3 times per second.
#[derive(Default)]
pub struct FlashLimiter {
    shown_segments: Vec<SegmentState>,
    swings: Vec<Swing>,
    /// When a quarter of the strip or more changed.
    large_changes: VecDeque<Instant>,
    /// Segments that changed while too few others did, and when.
    single_changes: Vec<(Instant, usize)>,
    /// Every frame it saw in the last few seconds, and whether it changed it.
    seen_frames: VecDeque<(Instant, bool)>,
}

impl FlashLimiter {
    /// Call it with every frame that is sent. Segments that would flash too often keep their color.
    pub fn limit(&mut self, segments: &mut [SegmentState], now: Instant) {
        if self.shown_segments.len() != segments.len() {
            self.swings = segments.iter().map(|&segment| Swing::new(light_level(segment))).collect();
            self.shown_segments = segments.to_vec();
            self.record_frame(now, false);
            return;
        }

        let changing: Vec<usize> = segments.iter().zip(&self.swings).enumerate()
            .filter(|(_, (&segment, swing))| swing.turn(light_level(segment)).is_some())
            .map(|(position, _)| position)
            .collect();
        self.single_changes.retain(|&(changed_at, _)| now - changed_at < JOINED_PERIOD);
        self.large_changes.retain(|&changed_at| now - changed_at < LIMITED_PERIOD);

        let joined: HashSet<usize> = self.single_changes.iter().map(|&(_, position)| position)
            .chain(changing.iter().copied())
            .collect();
        let is_large = !changing.is_empty() && joined.len() * 4 >= segments.len();
        let mut held_back = false;
        if is_large && self.large_changes.len() >= MAXIMUM_LARGE_CHANGES {
            for &position in &changing {
                if segments[position] != self.shown_segments[position] {
                    held_back = true;
                }
                segments[position] = self.shown_segments[position];
            }
        } else if is_large {
            self.large_changes.push_back(now);
            self.single_changes.clear();
        } else {
            self.single_changes.extend(changing.iter().map(|&position| (now, position)));
        }

        for (swing, &segment) in self.swings.iter_mut().zip(segments.iter()) {
            swing.follow(light_level(segment));
        }
        self.shown_segments.copy_from_slice(segments);
        self.record_frame(now, held_back);
    }

    /// The share of the last five seconds of frames that it changed.
    pub fn held_back_share(&self) -> f32 {
        if self.seen_frames.is_empty() {
            return 0.0;
        }
        let changed = self.seen_frames.iter().filter(|(_, changed)| *changed).count();
        changed as f32 / self.seen_frames.len() as f32
    }

    fn record_frame(&mut self, now: Instant, held_back: bool) {
        self.seen_frames.push_back((now, held_back));
        while self.seen_frames.front().is_some_and(|(time, _)| now.saturating_duration_since(*time) >= SHARE_PERIOD) {
            self.seen_frames.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEGMENT_COUNT: usize = 50;
    const WHITE: SegmentState = [0, 0, 100, 0];
    const BLUE: SegmentState = [240, 100, 100, 0];
    const DARK: SegmentState = [0, 0, 0, 0];

    /// Counts the flashes in the busiest second, with a simpler rule than the limiter: a flash is
    /// two frames in which a quarter of the strip turns around by a large amount.
    fn most_flashes_per_second(frames: &[(Duration, Vec<SegmentState>)]) -> f32 {
        let mut extremes: Vec<(f32, f32, i8)> = frames[0].1.iter()
            .map(|&segment| (f32::from(segment[2]) / 100.0, f32::from(segment[2]) / 100.0, 0)).collect();
        let mut turns = Vec::new();
        for (time, segments) in frames {
            let mut turned_count = 0;
            for ((lowest, highest, direction), &segment) in extremes.iter_mut().zip(segments) {
                let level = f32::from(segment[2]) / 100.0;
                if *direction <= 0 && level - *lowest >= LARGE_CHANGE {
                    (*lowest, *highest, *direction) = (level, level, 1);
                    turned_count += 1;
                } else if *direction >= 0 && *highest - level >= LARGE_CHANGE {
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

    /// Sends 10 seconds of frames and returns what the strip shows.
    fn limited(interval_milliseconds: u64, frame: impl Fn(usize, usize) -> SegmentState) -> Vec<(Duration, Vec<SegmentState>)> {
        let start = Instant::now();
        let mut limiter = FlashLimiter::default();
        (0..10_000 / interval_milliseconds as usize)
            .map(|number| {
                let time = Duration::from_millis(number as u64 * interval_milliseconds);
                let mut segments: Vec<SegmentState> = (0..SEGMENT_COUNT).map(|position| frame(number, position)).collect();
                limiter.limit(&mut segments, start + time);
                (time, segments)
            })
            .collect()
    }

    #[test]
    fn hostile_flashes_are_limited() {
        let when = |is_bright| if is_bright { WHITE } else { DARK };
        for interval in [20, 50, 100, 150, 180] {
            let whole_strip = limited(interval, |number, _| when(number % 2 == 0));
            let halves = limited(interval, |number, position| when((number + position / 25) % 2 == 0));
            let quarters_in_turn = limited(interval, |number, position| when(number % 4 == position * 4 / SEGMENT_COUNT));
            let uneven = limited(interval, |number, _| when(number % 3 == 0 || number % 7 == 1));
            let half_bright = limited(interval, |number, _| if number % 2 == 0 { WHITE } else { [0, 0, 79, 0] });
            for frames in [whole_strip, halves, quarters_in_turn, uneven, half_bright] {
                let flashes = most_flashes_per_second(&frames);
                assert!(flashes <= 3.0, "{flashes} flashes per second with a frame every {interval} ms");
                assert!(flashes >= 1.0, "nothing flashes any more with a frame every {interval} ms");
            }
        }
    }

    #[test]
    fn a_flash_spread_over_several_frames_is_limited() {
        // Each frame switches 10 segments, which is less than a quarter of the strip
        let frames = limited(20, |number, position| if (number + 5 - position / 10) / 5 % 2 == 0 { WHITE } else { DARK });
        let bright_changes = frames.windows(2).filter(|pair| pair[0].1[0] != pair[1].1[0]).count();
        assert!(bright_changes <= 60, "the first segment changed {bright_changes} times in 10 seconds");
    }

    #[test]
    fn colors_that_look_differently_bright_are_limited() {
        let frames = limited(50, |number, _| if number % 2 == 0 { WHITE } else { BLUE });
        let color_changes = frames.windows(2).filter(|pair| pair[0].1 != pair[1].1).count();
        assert!((40..=60).contains(&color_changes), "{color_changes} changes in 10 seconds");
    }

    #[test]
    fn calm_lights_stay_as_they_are() {
        // 2 pulses per second, a small flickering part, and colors of equal brightness that move along
        let pulses = |number: usize, _| [30, 100, 100 - (number % 10) as u16 * 9, 0];
        let small_part = |number: usize, position: usize| if position < 12 && number % 2 == 0 { WHITE } else { DARK };
        let moving = |number: usize, position: usize| [((number + position) % 12) as u16 * 2, 100, 100, 0];
        let all: [&dyn Fn(usize, usize) -> SegmentState; 3] = [&pulses, &small_part, &moving];
        for (style, frame) in all.into_iter().enumerate() {
            for (number, (_, segments)) in limited(50, frame).into_iter().enumerate() {
                let expected: Vec<_> = (0..SEGMENT_COUNT).map(|position| frame(number, position)).collect();
                assert_eq!(segments, expected, "style {style}, frame {number}");
            }
        }
    }

    #[test]
    fn the_held_back_share_is_right_for_calm_and_hostile_frames() {
        let start = Instant::now();
        let mut calm = FlashLimiter::default();
        for number in 0..100 {
            let mut segments = vec![WHITE; SEGMENT_COUNT];
            calm.limit(&mut segments, start + Duration::from_millis(number * 50));
        }
        assert_eq!(calm.held_back_share(), 0.0);

        let mut hostile = FlashLimiter::default();
        let mut seen: Vec<(Duration, bool)> = Vec::new();
        for number in 0..200u64 {
            let time = Duration::from_millis(number * 50);
            let mut segments = vec![if number % 2 == 0 { WHITE } else { DARK }; SEGMENT_COUNT];
            let before = segments.clone();
            hostile.limit(&mut segments, start + time);
            seen.push((time, segments != before));
        }
        let last_time = seen.last().unwrap().0;
        let recent: Vec<_> = seen.iter()
            .filter(|(time, _)| last_time.saturating_sub(*time) < Duration::from_secs(5))
            .collect();
        let expected = recent.iter().filter(|(_, changed)| *changed).count() as f32 / recent.len() as f32;
        assert!(expected > 0.0);
        assert!((hostile.held_back_share() - expected).abs() < 1e-6, "{} vs {expected}", hostile.held_back_share());

        for number in 1..=120u64 {
            let mut segments = vec![WHITE; SEGMENT_COUNT];
            hostile.limit(&mut segments, start + last_time + Duration::from_millis(number * 50));
        }
        assert_eq!(hostile.held_back_share(), 0.0, "frames older than five seconds must be forgotten");
    }
}
