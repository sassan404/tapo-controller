//! Finds how a song builds up, breaks down and drops, from its loudness over several seconds.
use std::collections::VecDeque;

use super::sound_analysis::SoundLevels;

const RISING_BASS_SECONDS: f32 = 0.04;
const FALLING_BASS_SECONDS: f32 = 0.25;
/// How long the bass has to be away before its return is a drop.
const WITHOUT_BASS_SECONDS: f32 = 3.0;
/// The newest moment is the return itself.
const RETURN_SECONDS: f32 = 0.25;
/// How many times stronger the bass has to return, at the lowest and highest sensitivity.
const LEAST_SENSITIVE_RETURN: f32 = 4.0;
const MOST_SENSITIVE_RETURN: f32 = 1.7;
/// How much of the usual bass, and of the whole sound now, the return has to have.
const RETURN_SHARE_OF_USUAL: f32 = 0.5;
const RETURN_SHARE_OF_SOUND: f32 = 0.3;
/// After a pause between songs the bass does not return but begins.
const LONGEST_SILENT_SHARE: f32 = 0.4;
/// How long the bass is away before it is a break.
const BREAK_SECONDS: f32 = 1.5;
const USUAL_BASS_HALVING_SECONDS: f32 = 20.0;
/// Longer than this without bass is not a break but another kind of music.
const LONGEST_BREAK_SECONDS: f32 = 60.0;
const BREAK_SMOOTH_SECONDS: f32 = 0.3;

/// A build-up is looked for in this many blocks, in four equal parts that each have to be louder.
const BLOCK_SECONDS: f32 = 0.25;
const BLOCK_COUNT: usize = 16;
/// How many times louder the middle and high sounds get in that time, for a full build-up.
const LEAST_SENSITIVE_RISE: f32 = 2.4;
const MOST_SENSITIVE_RISE: f32 = 1.2;
const BUILD_UP_SMOOTH_SECONDS: f32 = 0.4;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SectionStep {
    /// From 0 to 1, how clearly the music rises.
    pub build_up: f32,
    /// From 0 to 1, whether the bass went away while the music goes on.
    pub quiet_break: f32,
    pub dropped: bool,
}

pub struct SectionDetector {
    step_seconds: f32,
    bass: f32,
    /// The bass of the last seconds and whether the step was silent, the newest last.
    recent_bass: VecDeque<(f32, bool)>,
    usual_bass: f32,
    break_seconds: f32,
    /// The logarithm of the middle and high loudness, the newest last.
    blocks: VecDeque<f32>,
    block_sum: f32,
    block_steps: usize,
    build_up_target: f32,
    shown: SectionStep,
}

impl SectionDetector {
    pub fn new(step_seconds: f32) -> Self {
        Self {
            step_seconds,
            bass: 0.0,
            recent_bass: VecDeque::new(),
            usual_bass: 0.0,
            break_seconds: 0.0,
            blocks: VecDeque::new(),
            block_sum: 0.0,
            block_steps: 0,
            build_up_target: 0.0,
            shown: SectionStep::default(),
        }
    }

    /// `loudness` is not scaled to the recent sound, as that would hide what changes slowly.
    pub fn add(&mut self, loudness: SoundLevels, silent: bool, sensitivity: f32) -> SectionStep {
        let sensitivity = sensitivity.clamp(0.0, 1.0);
        let between = |least: f32, most: f32| least * (most / least).powf(sensitivity);
        let share = |seconds: f32| 1.0 - (-self.step_seconds / seconds).exp();
        let heard_bass = if silent { 0.0 } else { loudness.bass };
        let bass_seconds = if heard_bass > self.bass { RISING_BASS_SECONDS } else { FALLING_BASS_SECONDS };
        self.bass += (heard_bass - self.bass) * share(bass_seconds);

        let steps_in = |seconds: f32| (seconds / self.step_seconds).round().max(1.0) as usize;
        let (window, newest) = (steps_in(WITHOUT_BASS_SECONDS), steps_in(RETURN_SECONDS));
        let needed_return = between(LEAST_SENSITIVE_RETURN, MOST_SENSITIVE_RETURN);
        let dropped = !silent && self.recent_bass.len() >= window && {
            let before = self.recent_bass.iter().take(window - newest);
            let strongest = before.clone().map(|&(bass, _)| bass).fold(0.0f32, f32::max);
            let silent_steps = before.filter(|(_, silent)| *silent).count();
            self.bass >= needed_return * strongest
                && self.bass >= RETURN_SHARE_OF_USUAL * self.usual_bass
                && self.bass >= RETURN_SHARE_OF_SOUND * loudness.volume
                && (silent_steps as f32) < LONGEST_SILENT_SHARE * window as f32
        };
        self.recent_bass.push_back((self.bass, silent));
        while self.recent_bass.len() > window {
            self.recent_bass.pop_front();
        }
        if dropped {
            // The bass that is back must not drop again a moment later
            self.recent_bass.iter_mut().for_each(|(bass, _)| *bass = self.bass);
            self.blocks.clear();
            self.build_up_target = 0.0;
            self.shown.build_up = 0.0;
        }

        let recent_strongest = self.recent_bass.iter().rev().take(steps_in(BREAK_SECONDS)).map(|&(bass, _)| bass).fold(0.0f32, f32::max);
        let is_break = !silent && self.break_seconds < LONGEST_BREAK_SECONDS && recent_strongest * needed_return < self.usual_bass;
        if is_break {
            self.break_seconds += self.step_seconds;
        } else {
            self.break_seconds = 0.0;
            self.usual_bass = (self.usual_bass * 0.5f32.powf(self.step_seconds / USUAL_BASS_HALVING_SECONDS)).max(self.bass);
        }

        self.block_sum += if silent { 0.0 } else { loudness.middle + loudness.high };
        self.block_steps += 1;
        if self.block_steps >= steps_in(BLOCK_SECONDS) {
            self.blocks.push_back((self.block_sum / self.block_steps as f32).max(super::sound_analysis::SILENCE).ln());
            (self.block_sum, self.block_steps) = (0.0, 0);
            while self.blocks.len() > BLOCK_COUNT {
                self.blocks.pop_front();
            }
            self.build_up_target = self.rise(between(LEAST_SENSITIVE_RISE, MOST_SENSITIVE_RISE));
        }

        let build_up_target = if silent { 0.0 } else { self.build_up_target };
        self.shown.build_up += (build_up_target - self.shown.build_up) * share(BUILD_UP_SMOOTH_SECONDS);
        self.shown.quiet_break += (f32::from(u8::from(is_break)) - self.shown.quiet_break) * share(BREAK_SMOOTH_SECONDS);
        SectionStep { dropped, ..self.shown }
    }

    /// How close the last seconds come to a full build-up. A single step up, such as a voice that
    /// begins, does not count, as the sound has to rise all the time.
    fn rise(&self, needed: f32) -> f32 {
        if self.blocks.len() < BLOCK_COUNT {
            return 0.0;
        }
        let blocks: Vec<f32> = self.blocks.iter().copied().collect();
        let quarters: Vec<f32> = blocks.chunks(BLOCK_COUNT / 4).map(|part| part.iter().sum::<f32>() / part.len() as f32).collect();
        let total = quarters[3] - quarters[0];
        if total <= 0.0 {
            return 0.0;
        }
        let smallest = quarters.windows(2).map(|two| two[1] - two[0]).fold(f32::MAX, f32::min);
        let steadiness = (2.0 * 3.0 * smallest / total).clamp(0.0, 1.0);
        // From the middle of the first quarter to the middle of the last is three quarters of the time
        (total / (0.75 * needed.ln())).min(1.0) * steadiness
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f32 = 0.01;

    fn feed(detector: &mut SectionDetector, seconds: f32, sensitivity: f32, at: impl Fn(f32) -> (f32, f32)) -> Vec<SectionStep> {
        (0..(seconds / STEP) as usize).map(|step| {
            let (bass, rest) = at(step as f32 * STEP);
            let volume = (bass * bass + rest * rest).sqrt();
            detector.add(SoundLevels { volume, bass, middle: rest * 0.7, high: rest * 0.7 }, volume < 0.001, sensitivity)
        }).collect()
    }

    /// A kick twice a second over other sounds.
    fn beat(seconds: f32) -> (f32, f32) {
        (0.3 * (-(seconds % 0.5) * 12.0).exp() + 0.02, 0.1)
    }

    fn drops(steps: &[SectionStep]) -> usize {
        steps.iter().filter(|step| step.dropped).count()
    }

    #[test]
    fn a_break_and_the_drop_after_it_are_found_once_and_at_once() {
        let mut detector = SectionDetector::new(STEP);
        let beats = feed(&mut detector, 10.0, 0.5, beat);
        assert_eq!(drops(&beats), 0, "a steady beat never drops");
        assert!(beats.iter().all(|step| step.quiet_break < 0.05));

        let without_bass = feed(&mut detector, 6.0, 0.5, |_| (0.01, 0.1));
        assert_eq!(drops(&without_bass), 0);
        assert!(without_bass.last().unwrap().quiet_break > 0.9);

        let after = feed(&mut detector, 10.0, 0.5, beat);
        assert_eq!(drops(&after), 1);
        assert!(after.iter().position(|step| step.dropped).unwrap() <= 10, "within a tenth of a second");
        assert!(after.last().unwrap().quiet_break < 0.05);
    }

    #[test]
    fn a_new_song_after_a_pause_and_a_slow_kick_are_no_drops() {
        let mut detector = SectionDetector::new(STEP);
        feed(&mut detector, 8.0, 0.5, beat);
        feed(&mut detector, 5.0, 0.5, |_| (0.0, 0.0));
        assert_eq!(drops(&feed(&mut detector, 5.0, 0.5, beat)), 0);
        let mut detector = SectionDetector::new(STEP);
        let slow = feed(&mut detector, 20.0, 1.0, |seconds| (0.3 * (-(seconds % 2.0) * 12.0).exp() + 0.01, 0.1));
        assert_eq!(drops(&slow), 0);
    }

    #[test]
    fn only_a_sound_that_keeps_rising_is_a_build_up() {
        let mut detector = SectionDetector::new(STEP);
        assert!(feed(&mut detector, 8.0, 0.5, beat).iter().all(|step| step.build_up < 0.1));
        let rising = feed(&mut detector, 6.0, 0.5, |seconds| (0.02, 0.1 * 1.25f32.powf(seconds)));
        assert!(rising.last().unwrap().build_up > 0.8, "{}", rising.last().unwrap().build_up);

        let mut detector = SectionDetector::new(STEP);
        feed(&mut detector, 8.0, 0.5, |_| (0.05, 0.1));
        let stepped = feed(&mut detector, 6.0, 0.5, |_| (0.05, 0.25));
        assert!(stepped.iter().all(|step| step.build_up < 0.3), "a voice that begins is no build-up");
    }

    #[test]
    fn the_sensitivity_decides_how_large_a_drop_has_to_be() {
        let count = |sensitivity: f32| {
            let mut detector = SectionDetector::new(STEP);
            feed(&mut detector, 6.0, sensitivity, |_| (0.1, 0.1));
            feed(&mut detector, 5.0, sensitivity, |_| (0.05, 0.1));
            drops(&feed(&mut detector, 5.0, sensitivity, |_| (0.11, 0.1)))
        };
        assert_eq!((count(0.0), count(1.0)), (0, 1));
    }
}
