//! How loud the left and the right channel are, so that the lights can follow the side of a sound.
use super::sound_analysis::{smooth_level, SILENCE, STEP_LENGTH};

const PEAK_HALVING_SECONDS: f32 = 8.0;
/// Deep sounds are in the middle of nearly all music, so they count less.
const KEPT_OF_LAST_SAMPLE: f32 = 0.95;

/// The first two channels of the sound that was recorded.
pub struct Sides<'sound> {
    pub left: &'sound [f32],
    pub right: &'sound [f32],
    /// Whether a leading voice can be told apart by being on both sides, as in a song but not in a room.
    pub has_center: bool,
}

pub struct SideLevels {
    step_seconds: f32,
    last_samples: [f32; 2],
    powers: [f32; 2],
    sample_count: usize,
    /// Shared, so that the levels can be compared.
    peak: f32,
    /// From 0 to 1, the left first.
    levels: [f32; 2],
}

impl SideLevels {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            step_seconds: STEP_LENGTH as f32 / sample_rate as f32,
            last_samples: [0.0; 2],
            powers: [0.0; 2],
            sample_count: 0,
            peak: 0.0,
            levels: [0.0; 2],
        }
    }

    pub fn push(&mut self, sides: &Sides) -> [f32; 2] {
        for (&left, &right) in sides.left.iter().zip(sides.right) {
            for (side, sample) in [left, right].into_iter().enumerate() {
                let sample = if sample.is_finite() { sample } else { 0.0 };
                let change = sample - KEPT_OF_LAST_SAMPLE * self.last_samples[side];
                self.last_samples[side] = sample;
                self.powers[side] += change * change;
            }
            self.sample_count += 1;
            if self.sample_count == STEP_LENGTH {
                self.finish_step();
            }
        }
        self.levels
    }

    fn finish_step(&mut self) {
        let heard = self.powers.map(|power| (power / STEP_LENGTH as f32).sqrt());
        self.peak = (self.peak * 0.5f32.powf(self.step_seconds / PEAK_HALVING_SECONDS)).max(heard[0]).max(heard[1]);
        for (level, heard) in self.levels.iter_mut().zip(heard) {
            *level = smooth_level(*level, heard / self.peak.max(SILENCE), self.step_seconds);
        }
        (self.powers, self.sample_count) = ([0.0; 2], 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_on_one_side_is_louder_there() {
        let tone = |volume: f32| (0..24_000).map(|index| volume * (index as f32 * 0.1).sin()).collect::<Vec<f32>>();
        let (loud, quiet) = (tone(0.4), tone(0.1));
        let mut levels = SideLevels::new(48_000);
        let [left, right] = levels.push(&Sides { left: &loud, right: &quiet, has_center: true });
        assert!(left > 0.95 && (right - 0.25).abs() < 0.03, "{left} {right}");
        levels.push(&Sides { left: &quiet, right: &quiet, has_center: true });
        let [left, right] = levels.push(&Sides { left: &quiet, right: &quiet, has_center: true });
        assert!((left - right).abs() < 0.1, "{left} {right}");
        let silence = vec![0.0; 96_000];
        assert!(levels.push(&Sides { left: &silence, right: &silence, has_center: true }).iter().all(|level| *level < 0.01));
    }
}
