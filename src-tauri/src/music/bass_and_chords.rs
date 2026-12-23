//! Finds the bass note and the chord, more slowly than the beats, as deep notes need a longer look.
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::Arc;
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use serde::Serialize;

use super::note_analysis::circle_of_fifths_target;
use super::sound_analysis::SILENCE;

/// The bass is looked at with far fewer samples, so that a short analysis still tells deep notes apart.
const BASS_SAMPLE_RATE: f32 = 3000.0;
const BASS_WINDOW_LENGTH: usize = 1024;
const BASS_STEP_LENGTH: usize = 128;
const BASS_FILTER_FREQUENCY: f32 = 300.0;
/// E of a bass guitar, and the G above its highest open string.
const LOWEST_BASS_NOTE: u8 = 28;
const HIGHEST_BASS_NOTE: u8 = 55;
/// How much each multiple of a note's frequency says about it.
const HARMONIC_WEIGHTS: [f32; 4] = [1.0, 0.6, 0.4, 0.25];
/// How far the bass note has to stand out from the other notes.
const BASS_NOTE_CLARITY: f32 = 0.45;
/// The note itself must sound this much compared with the loudest deep tone, and not only its multiples.
const LEAST_OWN_SHARE: f32 = 0.2;
/// How often in a row a new note has to be the strongest, as a kick also has a pitch for a moment.
const BASS_NOTE_STEPS: usize = 3;
/// How long the last note stays without a clear new one.
const FORGET_SECONDS: f32 = 2.0;

/// The bass note is measured this long after it began, which is the middle of the analysis and the
/// steps it has to last.
pub const BASS_NOTE_DELAY_SECONDS: f64 = 0.2;
/// The same for a chord, whose notes are smoothed as well.
pub const CHORD_DELAY_SECONDS: f64 = 0.35;

const CHORD_SCORE: f32 = 0.72;
const CHORD_CHANGE_MARGIN: f32 = 0.03;
/// How much the bass says about which note a chord is built on.
const CHORD_ROOT_BONUS: f32 = 0.04;
const CHORD_SECONDS: f32 = 0.17;

/// A major or minor chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Chord {
    /// The note it is built on, C = 0.
    pub root: u8,
    pub minor: bool,
}

impl Chord {
    fn notes(self) -> [usize; 3] {
        let root = usize::from(self.root);
        [root, (root + if self.minor { 3 } else { 4 }) % 12, (root + 7) % 12]
    }

    /// Its place from 0 to 1, where chords that sound related are close to each other. A minor
    /// chord comes right after the major chord with which it shares two notes.
    pub fn place(self) -> f32 {
        let major_root = if self.minor { (self.root + 3) % 12 } else { self.root };
        let step = circle_of_fifths_target(major_root) * 11.0;
        (step + if self.minor { 0.5 } else { 0.0 }) / 11.5
    }
}

/// Finds the deepest note that is played.
pub struct BassNoteAnalyzer {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    sample_rate: f32,
    samples_per_kept: usize,
    filter_share: f32,
    filtered: [f32; 2],
    kept_sum: f32,
    kept_count: usize,
    samples: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    note: Option<u8>,
    candidate: Option<u8>,
    candidate_steps: usize,
    unclear_seconds: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BassNoteStep {
    pub note: Option<u8>,
    /// From 0 to 1, how strongly it sounds now.
    pub level: f32,
    pub changed: bool,
}

impl BassNoteAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let sample_rate = sample_rate.max(1) as f32;
        let samples_per_kept = (sample_rate / BASS_SAMPLE_RATE).round().max(1.0) as usize;
        Self {
            fft: FftPlanner::new().plan_fft_forward(BASS_WINDOW_LENGTH),
            window: (0..BASS_WINDOW_LENGTH)
                .map(|position| 0.5 - 0.5 * (TAU * position as f32 / BASS_WINDOW_LENGTH as f32).cos())
                .collect(),
            sample_rate: sample_rate / samples_per_kept as f32,
            samples_per_kept,
            filter_share: 1.0 - (-TAU * BASS_FILTER_FREQUENCY / sample_rate).exp(),
            filtered: [0.0; 2],
            kept_sum: 0.0,
            kept_count: 0,
            samples: Vec::with_capacity(BASS_WINDOW_LENGTH),
            spectrum: vec![Complex::default(); BASS_WINDOW_LENGTH],
            note: None,
            candidate: None,
            candidate_steps: 0,
            unclear_seconds: 0.0,
        }
    }

    pub fn push(&mut self, mono: &[f32], mut on_step: impl FnMut(BassNoteStep)) {
        for &sample in mono {
            let sample = if sample.is_finite() { sample } else { 0.0 };
            // Twice, so that high sounds do not fold down into the bass
            self.filtered[0] += (sample - self.filtered[0]) * self.filter_share;
            self.filtered[1] += (self.filtered[0] - self.filtered[1]) * self.filter_share;
            self.kept_sum += self.filtered[1];
            self.kept_count += 1;
            if self.kept_count < self.samples_per_kept {
                continue;
            }
            self.samples.push(self.kept_sum / self.kept_count as f32);
            (self.kept_sum, self.kept_count) = (0.0, 0);
            if self.samples.len() == BASS_WINDOW_LENGTH {
                on_step(self.analyze());
                self.samples.drain(..BASS_STEP_LENGTH);
            }
        }
    }

    fn analyze(&mut self) -> BassNoteStep {
        let energy = self.samples.iter().map(|sample| sample * sample).sum::<f32>() / BASS_WINDOW_LENGTH as f32;
        let found = if energy.sqrt() < SILENCE { None } else { self.strongest_note() };
        let step_seconds = BASS_STEP_LENGTH as f32 / self.sample_rate;
        let Some((note, clarity)) = found else {
            self.candidate = None;
            self.unclear_seconds += step_seconds;
            if self.unclear_seconds >= FORGET_SECONDS {
                self.note = None;
            }
            return BassNoteStep { note: self.note, level: 0.0, changed: false };
        };
        self.unclear_seconds = 0.0;
        if self.candidate == Some(note) {
            self.candidate_steps += 1;
        } else {
            (self.candidate, self.candidate_steps) = (Some(note), 1);
        }
        let changed = self.candidate_steps >= BASS_NOTE_STEPS && self.note != Some(note);
        if changed {
            self.note = Some(note);
        }
        BassNoteStep { note: self.note, level: clarity, changed }
    }

    /// The strongest bass note without its octave, and how clear it is from 0 to 1.
    fn strongest_note(&mut self) -> Option<(u8, f32)> {
        for ((bin, sample), weight) in self.spectrum.iter_mut().zip(&self.samples).zip(&self.window) {
            *bin = Complex::new(sample * weight, 0.0);
        }
        self.fft.process(&mut self.spectrum);
        let bin_width = self.sample_rate / BASS_WINDOW_LENGTH as f32;
        // Between two bins, so that neighboring deep notes differ
        let magnitude = |frequency: f32| {
            let place = frequency / bin_width;
            let bin = place as usize;
            let share = place - bin as f32;
            self.spectrum[bin].norm() * (1.0 - share) + self.spectrum[bin + 1].norm() * share
        };
        let loudest = self.spectrum[1..BASS_WINDOW_LENGTH / 2].iter().map(|bin| bin.norm()).fold(0.0f32, f32::max);
        let strengths: Vec<f32> = (LOWEST_BASS_NOTE..=HIGHEST_BASS_NOTE).map(|midi| {
            let frequency = 440.0 * 2.0f32.powf((f32::from(midi) - 69.0) / 12.0);
            if magnitude(frequency) < LEAST_OWN_SHARE * loudest {
                return 0.0;
            }
            HARMONIC_WEIGHTS.iter().enumerate()
                .map(|(index, weight)| weight * magnitude(frequency * (index + 1) as f32))
                .sum()
        }).collect();
        let (strongest, &strength) = strengths.iter().enumerate().max_by(|first, second| first.1.total_cmp(second.1))?;
        let average = strengths.iter().sum::<f32>() / strengths.len() as f32;
        let clarity = (strength - average) / strength.max(f32::EPSILON);
        (clarity >= BASS_NOTE_CLARITY).then_some(((LOWEST_BASS_NOTE + strongest as u8) % 12, clarity.min(1.0)))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ChordStep {
    pub chord: Option<Chord>,
    /// From 0 to 1, how well the notes fit the chord now.
    pub level: f32,
    pub changed: bool,
}

/// Compares the notes that sound with every major and minor chord.
pub struct ChordDetector {
    step_seconds: f32,
    chord: Option<Chord>,
    candidate: Option<Chord>,
    candidate_seconds: f32,
    unclear_seconds: f32,
    /// The scores of the last steps, for a level that does not flicker.
    recent_scores: VecDeque<f32>,
}

impl ChordDetector {
    pub fn new(step_seconds: f32) -> Self {
        Self { step_seconds, chord: None, candidate: None, candidate_seconds: 0.0, unclear_seconds: 0.0, recent_scores: VecDeque::new() }
    }

    pub fn add(&mut self, chroma: &[f32; 12], silent: bool, bass_note: Option<u8>) -> ChordStep {
        let length = chroma.iter().map(|value| value * value).sum::<f32>().sqrt();
        let score = |chord: Chord| {
            let fit = chord.notes().iter().map(|&note| chroma[note]).sum::<f32>() / (3.0f32.sqrt() * length.max(f32::EPSILON));
            fit + if bass_note == Some(chord.root) { CHORD_ROOT_BONUS } else { 0.0 }
        };
        let best = (0..24u8).map(|index| Chord { root: index % 12, minor: index >= 12 })
            .map(|chord| (chord, score(chord)))
            .max_by(|first, second| first.1.total_cmp(&second.1))
            .filter(|&(_, score)| !silent && length > f32::EPSILON && score >= CHORD_SCORE);

        let shown_score = if silent { 0.0 } else { self.chord.map_or(0.0, score) };
        self.recent_scores.push_back(shown_score);
        if self.recent_scores.len() > 4 {
            self.recent_scores.pop_front();
        }

        let mut changed = false;
        match best {
            None => {
                self.candidate = None;
                self.unclear_seconds += self.step_seconds;
                if self.unclear_seconds >= FORGET_SECONDS {
                    self.chord = None;
                }
            }
            Some((chord, best_score)) => {
                self.unclear_seconds = 0.0;
                if self.chord == Some(chord) || (self.chord.is_some() && best_score < shown_score + CHORD_CHANGE_MARGIN) {
                    self.candidate = None;
                } else {
                    if self.candidate != Some(chord) {
                        (self.candidate, self.candidate_seconds) = (Some(chord), 0.0);
                    }
                    self.candidate_seconds += self.step_seconds;
                    if self.candidate_seconds >= CHORD_SECONDS {
                        (self.chord, self.candidate) = (Some(chord), None);
                        changed = true;
                    }
                }
            }
        }
        let average = self.recent_scores.iter().sum::<f32>() / self.recent_scores.len() as f32;
        let level = if self.chord.is_some() { ((average - 0.5) / 0.4).clamp(0.0, 1.0) } else { 0.0 };
        ChordStep { chord: self.chord, level, changed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RATE: u32 = 48_000;

    fn bass(midi: u8, seconds: f32) -> Vec<f32> {
        let frequency = 440.0 * 2.0f32.powf((f32::from(midi) - 69.0) / 12.0);
        (0..(seconds * SAMPLE_RATE as f32) as usize).map(|index| {
            let phase = TAU * frequency * index as f32 / SAMPLE_RATE as f32;
            0.2 * phase.sin() + 0.1 * (2.0 * phase).sin() + 0.06 * (3.0 * phase).sin()
        }).collect()
    }

    #[test]
    fn every_bass_note_is_told_apart_from_its_neighbors() {
        for midi in 28..=50 {
            let mut analyzer = BassNoteAnalyzer::new(SAMPLE_RATE);
            let mut last = BassNoteStep::default();
            analyzer.push(&bass(midi, 0.8), |step| last = step);
            assert_eq!(last.note, Some(midi % 12), "note {midi}");
            assert!(last.level > 0.5);
        }
    }

    #[test]
    fn a_new_bass_note_is_heard_soon_and_silence_has_none() {
        let mut analyzer = BassNoteAnalyzer::new(SAMPLE_RATE);
        let mut changes = Vec::new();
        let mut steps = 0;
        for midi in [40, 45] {
            let start = steps;
            analyzer.push(&bass(midi, 1.0), |step| {
                steps += 1;
                if step.changed {
                    changes.push((step.note.unwrap(), steps - start));
                }
            });
        }
        assert_eq!(changes.iter().map(|change| change.0).collect::<Vec<_>>(), [4, 9]);
        assert!(changes[1].1 <= 9, "after {} steps of 43 ms", changes[1].1);

        let mut analyzer = BassNoteAnalyzer::new(SAMPLE_RATE);
        analyzer.push(&vec![0.0; SAMPLE_RATE as usize], |step| assert_eq!(step, BassNoteStep::default()));
    }

    fn chroma(notes: &[usize]) -> [f32; 12] {
        let mut chroma = [0.05; 12];
        notes.iter().for_each(|&note| chroma[note] = 1.0);
        chroma
    }

    fn settle(detector: &mut ChordDetector, chroma: &[f32; 12], bass_note: Option<u8>) -> ChordStep {
        (0..12).map(|_| detector.add(chroma, false, bass_note)).last().unwrap()
    }

    #[test]
    fn all_major_and_minor_chords_are_found() {
        for root in 0..12u8 {
            for minor in [false, true] {
                let chord = Chord { root, minor };
                let mut detector = ChordDetector::new(0.043);
                let step = settle(&mut detector, &chroma(&chord.notes()), None);
                assert_eq!(step.chord, Some(chord));
                assert!(step.level > 0.9);
            }
        }
    }

    #[test]
    fn a_chord_needs_three_notes_and_stays_through_a_short_change() {
        let mut detector = ChordDetector::new(0.043);
        assert_eq!(settle(&mut detector, &chroma(&[0]), None).chord, None);
        let c_major = Chord { root: 0, minor: false };
        assert_eq!(settle(&mut detector, &chroma(&c_major.notes()), None).chord, Some(c_major));
        let f_major = chroma(&Chord { root: 5, minor: false }.notes());
        assert_eq!(detector.add(&f_major, false, None).chord, Some(c_major));
        assert_eq!(settle(&mut detector, &chroma(&c_major.notes()), None).chord, Some(c_major));
        // The four notes of C major and A minor fit both, and the bass decides
        let mut detector = ChordDetector::new(0.043);
        assert_eq!(settle(&mut detector, &chroma(&[0, 4, 7, 9]), Some(9)).chord, Some(Chord { root: 9, minor: true }));
    }

    #[test]
    fn each_chord_has_its_own_place_and_relatives_are_neighbors() {
        let mut places: Vec<f32> = (0..24u8).map(|index| Chord { root: index % 12, minor: index >= 12 }.place()).collect();
        places.sort_by(f32::total_cmp);
        assert!(places.windows(2).all(|two| two[1] - two[0] > 0.03));
        assert!(places[0] >= 0.0 && places[23] <= 1.0);
        let c_major = Chord { root: 0, minor: false }.place();
        let a_minor = Chord { root: 9, minor: true }.place();
        assert!((c_major - a_minor).abs() < 0.05);
    }
}
