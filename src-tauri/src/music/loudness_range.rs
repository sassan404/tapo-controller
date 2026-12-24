//! Lets the lights go dark in quiet moments and white in loud ones, at the levels that the user sets.
use serde::{Deserialize, Serialize};

use crate::segments::SegmentState;

/// The quietest loudness that is told apart from silence.
const QUIETEST_DECIBELS: f32 = -60.0;
/// Dark and white are at least this far apart, so that there is room for the colors.
const SMALLEST_GAP: f32 = 0.1;
/// The colors turn white over this much of the loudness, below the level where they are white.
const TURNING_WHITE: f32 = 0.1;

/// How loud a sound is, from 0 (silence) to 1 (as loud as a computer can play). It is not compared
/// with the rest of the song, so the same song played louder gives more.
pub fn fixed_loudness(amplitude: f32) -> f32 {
    if amplitude <= 0.0 || !amplitude.is_finite() {
        return 0.0;
    }
    (1.0 - 20.0 * amplitude.log10() / QUIETEST_DECIBELS).clamp(0.0, 1.0)
}

/// Both from 0 to 1, as `fixed_loudness` measures.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct LoudnessRange {
    pub dark_below: f32,
    /// At 1 the lights never turn white.
    pub white_above: f32,
}

impl Default for LoudnessRange {
    fn default() -> Self {
        Self { dark_below: 0.4, white_above: 0.85 }
    }
}

impl LoudnessRange {
    pub fn corrected(self) -> Self {
        let usual = Self::default();
        let finite = |value: f32, fallback: f32| if value.is_finite() { value } else { fallback };
        let dark_below = finite(self.dark_below, usual.dark_below).clamp(0.0, 1.0 - SMALLEST_GAP);
        let white_above = finite(self.white_above, usual.white_above).clamp(dark_below + SMALLEST_GAP, 1.0);
        Self { dark_below, white_above }
    }

    /// From 0 (dark) to 1. The colors are at their full brightness from halfway on.
    fn light(&self, loudness: f32) -> f32 {
        (2.0 * (loudness - self.dark_below) / (self.white_above - self.dark_below)).clamp(0.0, 1.0)
    }

    /// From 0 (the colors) to 1 (white).
    fn white(&self, loudness: f32) -> f32 {
        if self.white_above >= 1.0 {
            return 0.0;
        }
        ((loudness - self.white_above) / TURNING_WHITE + 1.0).clamp(0.0, 1.0)
    }

    /// Dims or whitens the lights. Segments that the palette leaves off stay off.
    pub fn apply(&self, segments: &mut [SegmentState], palette: &[SegmentState], loudness: f32) {
        let (light, white) = (self.light(loudness), self.white(loudness));
        for (segment, own) in segments.iter_mut().zip(palette) {
            if own[2] == 0 {
                continue;
            }
            let [_, saturation, brightness, _] = segment;
            let dimmed = f32::from(*brightness) * light;
            *brightness = (dimmed + (100.0 - dimmed) * white).round() as u16;
            *saturation = (f32::from(*saturation) * (1.0 - white)).round() as u16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: SegmentState = [0, 100, 80, 0];

    fn shown(range: LoudnessRange, loudness: f32) -> SegmentState {
        let mut segments = [RED];
        range.apply(&mut segments, &[RED], loudness);
        segments[0]
    }

    #[test]
    fn loudness_is_not_compared_with_the_song() {
        assert_eq!((fixed_loudness(0.0), fixed_loudness(f32::NAN), fixed_loudness(1.0), fixed_loudness(3.0)), (0.0, 0.0, 1.0, 1.0));
        // Half as loud is 6 of the 60 decibels less
        assert!((fixed_loudness(0.2) - fixed_loudness(0.1) - 0.1).abs() < 0.01);
    }

    #[test]
    fn quiet_is_dark_loud_is_white_and_the_colors_are_between() {
        let range = LoudnessRange { dark_below: 0.4, white_above: 0.8 };
        assert_eq!((shown(range, 0.0)[2], shown(range, 0.4)[2]), (0, 0));
        assert_eq!(shown(range, 0.5), [0, 100, 40, 0]);
        assert_eq!(shown(range, 0.65), RED);
        assert_eq!((shown(range, 0.8), shown(range, 1.0)), ([0, 0, 100, 0], [0, 0, 100, 0]));
        let lights: Vec<u16> = (0..=100).map(|step| shown(range, step as f32 / 100.0)[2]).collect();
        assert!(lights.windows(2).all(|pair| pair[1] >= pair[0]), "louder is never darker: {lights:?}");
    }

    #[test]
    fn a_limit_above_the_song_or_at_the_top_never_shows_white() {
        assert_eq!(shown(LoudnessRange { dark_below: 0.4, white_above: 0.95 }, 0.8), RED);
        assert_eq!(shown(LoudnessRange { dark_below: 0.4, white_above: 1.0 }, 1.0), RED);
    }

    #[test]
    fn segments_that_are_off_stay_off_and_wrong_limits_are_put_right() {
        let mut segments = [[0, 0, 0, 0]];
        LoudnessRange::default().apply(&mut segments, &[[0, 0, 0, 0]], 1.0);
        assert_eq!(segments, [[0, 0, 0, 0]]);
        let crossed = LoudnessRange { dark_below: 0.9, white_above: 0.2 }.corrected();
        assert!(crossed.white_above - crossed.dark_below >= SMALLEST_GAP - 0.001);
        assert_eq!(LoudnessRange { dark_below: f32::NAN, white_above: f32::NAN }.corrected(), LoudnessRange::default());
        let top = LoudnessRange { dark_below: 5.0, white_above: 5.0 }.corrected();
        assert_eq!((top.dark_below, top.white_above), (0.9, 1.0));
    }
}
