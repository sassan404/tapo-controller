//! Finds pauses, sudden loud moments and how lively the music is, from its loudness over time.
use std::collections::VecDeque;

use super::detect_settings::DetectSettings;
use super::sound_analysis::SILENCE;

/// Sound below this share of the usual loudness is a pause: about -30 dB.
const PAUSE_SHARE: f32 = 0.03;
/// The usual loudness halves in this time, so that a quiet song after a loud one is not a pause.
const USUAL_HALVING_SECONDS: f32 = 8.0;
/// During a pause it halves more slowly, as the noise of a room must not end the pause.
const USUAL_HALVING_IN_PAUSE_SECONDS: f32 = 60.0;
/// Only music that was louder than this can pause.
const LEAST_USUAL: f32 = 5.0 * SILENCE;

const JUMP_SMOOTH_SECONDS: f32 = 0.05;
/// A jump is louder than everything in this time before it.
const BEFORE_JUMP_SECONDS: f32 = 2.0;
/// The newest moment is the jump itself.
const JUMP_SECONDS: f32 = 0.15;
/// How many times louder, at the lowest and highest sensitivity.
const LEAST_SENSITIVE_JUMP: f32 = 3.5;
const MOST_SENSITIVE_JUMP: f32 = 1.25;
/// Music that begins after a silence did not jump.
const LONGEST_SILENT_SHARE: f32 = 0.5;

const ENERGY_SECONDS: f32 = 2.5;
/// The liveliest moment to compare with halves in this time.
const LIVELIEST_HALVING_SECONDS: f32 = 60.0;
/// This many times quieter than the liveliest moment is calm: about -18 dB.
const CALM_SHARE: f32 = 0.125;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LoudnessStep {
    /// The music stopped for as long as the user set, and has not come back.
    pub paused: bool,
    pub jumped: bool,
    /// From 0 (calm) to 1 (lively), compared with the last minutes.
    pub energy: f32,
}

/// Averages a value over the last seconds and compares it with its highest recent average.
#[derive(Default)]
struct Liveliness {
    average: f32,
    highest: f32,
}

impl Liveliness {
    fn add(&mut self, value: f32, step_seconds: f32) -> f32 {
        self.average += (value - self.average) * (1.0 - (-step_seconds / ENERGY_SECONDS).exp());
        self.highest = (self.highest * 0.5f32.powf(step_seconds / LIVELIEST_HALVING_SECONDS)).max(self.average);
        if self.average <= f32::EPSILON {
            return 0.0;
        }
        (1.0 - (self.highest / self.average).ln() / (1.0 / CALM_SHARE).ln()).clamp(0.0, 1.0)
    }
}

pub struct LoudnessWatcher {
    step_seconds: f32,
    usual: f32,
    quiet_seconds: f32,
    paused: bool,
    smoothed: f32,
    /// The smoothed loudness and whether the step was silent, the newest last.
    recent: VecDeque<(f32, bool)>,
    loudness: Liveliness,
    onsets: Liveliness,
}

impl LoudnessWatcher {
    pub fn new(step_seconds: f32) -> Self {
        Self {
            step_seconds,
            usual: 0.0,
            quiet_seconds: 0.0,
            paused: false,
            smoothed: 0.0,
            recent: VecDeque::new(),
            loudness: Liveliness::default(),
            onsets: Liveliness::default(),
        }
    }

    /// `volume` is not scaled to the recent sound. `onset` is how suddenly the sound grew.
    pub fn add(&mut self, volume: f32, onset: f32, silent: bool, settings: &DetectSettings) -> LoudnessStep {
        let heard = if silent { 0.0 } else { volume };
        LoudnessStep {
            paused: self.pause(heard, f32::from(settings.pause_milliseconds) / 1000.0),
            jumped: self.jump(heard, silent, settings.jump_sensitivity.clamp(0.0, 1.0)),
            energy: (self.loudness.add(heard, self.step_seconds) + self.onsets.add(if silent { 0.0 } else { onset }, self.step_seconds)) / 2.0,
        }
    }

    fn pause(&mut self, heard: f32, needed_seconds: f32) -> bool {
        let halving = if self.paused { USUAL_HALVING_IN_PAUSE_SECONDS } else { USUAL_HALVING_SECONDS };
        let is_quiet = heard < SILENCE.max(PAUSE_SHARE * self.usual);
        self.quiet_seconds = if is_quiet { self.quiet_seconds + self.step_seconds } else { 0.0 };
        // In a pause the music was already found to be loud enough
        self.paused = self.quiet_seconds >= needed_seconds && (self.paused || self.usual >= LEAST_USUAL);
        self.usual = (self.usual * 0.5f32.powf(self.step_seconds / halving)).max(heard);
        self.paused
    }

    fn jump(&mut self, heard: f32, silent: bool, sensitivity: f32) -> bool {
        self.smoothed += (heard - self.smoothed) * (1.0 - (-self.step_seconds / JUMP_SMOOTH_SECONDS).exp());
        let steps_in = |seconds: f32| (seconds / self.step_seconds).round().max(1.0) as usize;
        let (window, newest) = (steps_in(BEFORE_JUMP_SECONDS), steps_in(JUMP_SECONDS));
        let needed = LEAST_SENSITIVE_JUMP * (MOST_SENSITIVE_JUMP / LEAST_SENSITIVE_JUMP).powf(sensitivity);
        let jumped = !silent && self.recent.len() >= window && {
            let before = self.recent.iter().take(window - newest);
            let loudest = before.clone().map(|&(loudness, _)| loudness).fold(SILENCE, f32::max);
            let silent_steps = before.filter(|(_, silent)| *silent).count();
            self.smoothed >= needed * loudest && (silent_steps as f32) < LONGEST_SILENT_SHARE * window as f32
        };
        self.recent.push_back((self.smoothed, silent));
        while self.recent.len() > window {
            self.recent.pop_front();
        }
        if jumped {
            // The sound that jumped must not jump again a moment later
            self.recent.iter_mut().for_each(|(loudness, _)| *loudness = loudness.max(self.smoothed));
        }
        jumped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f32 = 0.01;

    /// Hears each loudness for some seconds, and returns every step with its time.
    fn watch(watcher: &mut LoudnessWatcher, parts: &[(f32, f32)], settings: &DetectSettings) -> Vec<(f32, LoudnessStep)> {
        let mut heard = Vec::new();
        for &(volume, seconds) in parts {
            for _ in 0..(seconds / STEP).round() as usize {
                let step = watcher.add(volume, volume * 10.0, volume < SILENCE, settings);
                heard.push((heard.len() as f32 * STEP, step));
            }
        }
        heard
    }

    #[test]
    fn a_pause_begins_after_the_set_time_and_ends_with_the_music() {
        let settings = DetectSettings { pause_milliseconds: 400, ..Default::default() };
        let heard = watch(&mut LoudnessWatcher::new(STEP), &[(0.2, 5.0), (0.0, 2.0), (0.2, 1.0)], &settings);
        let paused: Vec<f32> = heard.iter().filter(|(_, step)| step.paused).map(|(at, _)| *at).collect();
        assert!((paused[0] - 5.39).abs() < 0.03 && (paused.last().unwrap() - 6.99).abs() < 0.02, "{} to {}", paused[0], paused.last().unwrap());

        // Short gaps between beats, noise after the music, and silence before any music
        let gaps = watch(&mut LoudnessWatcher::new(STEP), &[(0.2, 1.0), (0.0, 0.3), (0.2, 1.0)], &settings);
        assert!(gaps.iter().all(|(_, step)| !step.paused));
        let noise = watch(&mut LoudnessWatcher::new(STEP), &[(0.3, 5.0), (0.004, 10.0)], &settings);
        assert!(noise.last().unwrap().1.paused, "the noise of a room keeps the pause");
        assert!(watch(&mut LoudnessWatcher::new(STEP), &[(0.0, 5.0)], &settings).iter().all(|(_, step)| !step.paused));
        let quiet_song = watch(&mut LoudnessWatcher::new(STEP), &[(0.3, 5.0), (0.03, 10.0)], &settings);
        assert!(quiet_song.iter().all(|(_, step)| !step.paused), "a quieter song is not a pause");
    }

    #[test]
    fn a_sudden_loud_moment_is_found_once_and_a_slow_rise_or_a_start_is_not() {
        let settings = DetectSettings::default();
        let jumps = |parts: &[(f32, f32)]| -> Vec<f32> {
            watch(&mut LoudnessWatcher::new(STEP), parts, &settings).iter().filter(|(_, step)| step.jumped).map(|(at, _)| *at).collect()
        };
        let found = jumps(&[(0.05, 4.0), (0.2, 4.0)]);
        assert!(found.len() == 1 && (found[0] - 4.0).abs() < 0.15, "{found:?}");
        assert!(jumps(&[(0.0, 4.0), (0.2, 4.0)]).is_empty(), "the music only began");
        let rise: Vec<(f32, f32)> = (0..40).map(|step| (0.05 * 1.04f32.powi(step), 0.2)).collect();
        assert!(jumps(&rise).is_empty());

        let small = [(0.1, 4.0), (0.15, 2.0)];
        assert!(jumps(&small).is_empty());
        let sensitive = DetectSettings { jump_sensitivity: 1.0, ..settings };
        assert!(watch(&mut LoudnessWatcher::new(STEP), &small, &sensitive).iter().any(|(_, step)| step.jumped));
    }

    #[test]
    fn energy_falls_in_calm_parts_and_comes_back() {
        let heard = watch(&mut LoudnessWatcher::new(STEP), &[(0.3, 20.0), (0.05, 15.0), (0.3, 15.0)], &DetectSettings::default());
        let energy_at = |seconds: f32| heard[(seconds / STEP) as usize].1.energy;
        assert!(energy_at(19.0) > 0.95 && energy_at(34.0) < 0.35 && energy_at(49.0) > 0.85,
            "{} {} {}", energy_at(19.0), energy_at(34.0), energy_at(49.0));
        assert!((energy_at(20.5) - energy_at(20.0)).abs() < 0.2, "it changes slowly");
    }
}
