//! Finds a note that goes on, such as a long sung "aaa", and how long it has been held.
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::Arc;
use rustfft::{num_complex::Complex, Fft, FftPlanner};

use super::detect_settings::SoundRange;
use super::music_rules::MAXIMUM_LIGHT_RULES;
use super::stereo::Sides;

const WINDOW: usize = 2048;
const STEP: usize = 512;
/// The notes that are looked for, in Hz, which are those that people sing.
const LOWEST_NOTE: f32 = 85.0;
const HIGHEST_NOTE: f32 = 1400.0;
/// A third of a semitone apart.
const NOTES_PER_OCTAVE: f32 = 36.0;
const OVERTONES: usize = 6;
/// How much of the sound in the range has to belong to the note.
const LEAST_SHARE: f32 = 0.22;
/// Below this the range counts as silent.
const LEAST_SOUND: f32 = 3.0;
/// A voice trembles by up to this many semitones around its note.
const TREMBLE: f32 = 1.3;
/// A drum may cover the note for this long.
const LONGEST_GAP_SECONDS: f32 = 0.12;
/// Shorter notes are not held notes.
const SHORTEST_HELD_SECONDS: f32 = 0.4;
/// How fast the light goes after the note has ended.
const FADE_SECONDS: f32 = 0.5;

/// How long the note in a range has been held, and what is left of the one before.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HeldNote {
    pub seconds: f32,
    pub last_seconds: f32,
    pub since_last: f32,
}

impl HeldNote {
    /// From 0 to 1, reached after the note was held for `grow_seconds`.
    pub fn level(&self, grow_seconds: f32) -> f32 {
        let grown = |seconds: f32| ((seconds - SHORTEST_HELD_SECONDS) / grow_seconds.max(0.1)).clamp(0.0, 1.0);
        grown(self.seconds).max(grown(self.last_seconds) * (-self.since_last / FADE_SECONDS).exp())
    }

    fn end(&mut self) {
        if self.seconds > SHORTEST_HELD_SECONDS {
            (self.last_seconds, self.since_last) = (self.seconds, 0.0);
        }
        self.seconds = 0.0;
    }
}

#[derive(Clone, Copy, Default)]
struct Follower {
    /// In semitones.
    pitch: f32,
    missing_seconds: f32,
    held: HeldNote,
}

pub struct HeldNoteFinder {
    sample_rate: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    samples: [VecDeque<f32>; 2],
    followers: [Follower; MAXIMUM_LIGHT_RULES],
    ranges: [Option<SoundRange>; MAXIMUM_LIGHT_RULES],
}

impl HeldNoteFinder {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate as f32,
            fft: FftPlanner::new().plan_fft_forward(WINDOW),
            window: (0..WINDOW).map(|index| 0.5 - 0.5 * (TAU * index as f32 / WINDOW as f32).cos()).collect(),
            samples: [VecDeque::new(), VecDeque::new()],
            followers: [Follower::default(); MAXIMUM_LIGHT_RULES],
            ranges: [None; MAXIMUM_LIGHT_RULES],
        }
    }

    /// Listens for a held note in each of these ranges, and does nothing without any.
    pub fn push(&mut self, sides: &Sides, ranges: [Option<SoundRange>; MAXIMUM_LIGHT_RULES]) -> [HeldNote; MAXIMUM_LIGHT_RULES] {
        for ((known, wanted), follower) in self.ranges.iter_mut().zip(ranges).zip(&mut self.followers) {
            if *known != wanted {
                (*known, *follower) = (wanted, Follower::default());
            }
        }
        if ranges.iter().all(Option::is_none) {
            self.samples.iter_mut().for_each(VecDeque::clear);
            return [HeldNote::default(); MAXIMUM_LIGHT_RULES];
        }
        for (&left, &right) in sides.left.iter().zip(sides.right) {
            for (samples, sample) in self.samples.iter_mut().zip([left, right]) {
                samples.push_back(if sample.is_finite() { sample } else { 0.0 });
            }
            if self.samples[0].len() == WINDOW {
                self.follow(sides.has_center);
                self.samples.iter_mut().for_each(|samples| drop(samples.drain(..STEP)));
            }
        }
        self.followers.map(|follower| follower.held)
    }

    fn follow(&mut self, has_center: bool) {
        let mut spectra = [0, 1].map(|side| -> Vec<Complex<f32>> {
            self.samples[side].iter().zip(&self.window).map(|(sample, weight)| Complex::new(sample * weight, 0.0)).collect()
        });
        spectra.iter_mut().for_each(|spectrum| self.fft.process(spectrum));
        let [left, right] = &spectra;
        let magnitudes: Vec<f32> = left[..WINDOW / 2].iter().zip(right).map(|(left, right)| {
            let middle = (left + right).norm() / 2.0;
            // The leading voice is nearly always in the center, and many instruments are not
            if has_center { (middle - (left - right).norm()).max(0.0) } else { middle }
        }).collect();
        let bin_width = self.sample_rate / WINDOW as f32;
        let seconds = STEP as f32 / self.sample_rate;
        for (follower, range) in self.followers.iter_mut().zip(self.ranges) {
            let Some(range) = range else { continue };
            let note = strongest_note(&magnitudes, bin_width, range);
            follower.held.since_last += seconds;
            let is_same = |pitch: f32| {
                let away = (pitch - follower.pitch).abs();
                // The overtones can make it look an octave higher or lower for a moment
                away <= TREMBLE || (away - 12.0).abs() <= TREMBLE
            };
            match note {
                Some(pitch) if follower.held.seconds > 0.0 && is_same(pitch) => {
                    if (pitch - follower.pitch).abs() <= TREMBLE {
                        follower.pitch += (pitch - follower.pitch) * 0.05;
                    }
                    follower.held.seconds += seconds + follower.missing_seconds;
                    follower.missing_seconds = 0.0;
                }
                _ => {
                    follower.missing_seconds += seconds;
                    if follower.held.seconds == 0.0 || follower.missing_seconds > LONGEST_GAP_SECONDS {
                        follower.held.end();
                        follower.missing_seconds = 0.0;
                        if let Some(pitch) = note {
                            (follower.pitch, follower.held.seconds) = (pitch, seconds);
                        }
                    }
                }
            }
        }
    }
}

/// The note that most of the sound in the range belongs to, in semitones, or `None` without a clear one.
fn strongest_note(magnitudes: &[f32], bin_width: f32, range: SoundRange) -> Option<f32> {
    let (lowest, highest) = (f32::from(range.lowest), f32::from(range.highest));
    let first = ((lowest / bin_width).round() as usize).clamp(1, magnitudes.len() - 2);
    let last = ((highest / bin_width).round() as usize).clamp(first, magnitudes.len() - 2);
    let total: f32 = magnitudes[first..=last].iter().sum();
    if total < LEAST_SOUND {
        return None;
    }
    let highest_note = highest.min(HIGHEST_NOTE);
    let mut best = (0.0f32, 0.0f32);
    for number in 0.. {
        let note = LOWEST_NOTE * (number as f32 / NOTES_PER_OCTAVE).exp2();
        if note > highest_note {
            break;
        }
        let share = (1..=OVERTONES)
            .map(|overtone| (note * overtone as f32 / bin_width).round() as usize)
            .filter(|bin| (first..=last).contains(bin))
            .map(|bin| magnitudes[bin - 1].max(magnitudes[bin]).max(magnitudes[bin + 1]))
            .sum::<f32>() / total;
        if share > best.1 {
            best = (note, share);
        }
    }
    (best.1 > LEAST_SHARE).then(|| 12.0 * best.0.log2())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_grows_with_the_note_and_fades_after_it() {
        let held = |seconds| HeldNote { seconds, ..Default::default() };
        assert_eq!((held(0.3).level(2.0), held(1.4).level(2.0), held(9.0).level(2.0)), (0.0, 0.5, 1.0));
        let mut ended = held(9.0);
        ended.end();
        assert_eq!(ended.level(2.0), 1.0, "it does not jump to dark");
        ended.since_last = 3.0;
        assert!(ended.level(2.0) < 0.01);
        let mut short = held(0.2);
        short.end();
        assert_eq!(short, HeldNote::default(), "a short note leaves nothing");
    }
}
