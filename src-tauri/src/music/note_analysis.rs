//! Notes, key, mood and the harmonic/percussive split, worked out from the sound itself.
use std::f32::consts::TAU;
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use serde::{Deserialize, Serialize};

use super::sound_analysis::SILENCE;

pub const CHROMA_WINDOW_LENGTH: usize = 4096;
pub const CHROMA_STEP_LENGTH: usize = 2048;
/// How many frames the harmonic estimate of a bin looks back.
const CHROMA_HISTORY_FRAMES: usize = 5;
const CHROMA_LOWEST_BIN_MULTIPLE: f32 = 16.8;
const CHROMA_HIGHEST_FREQUENCY: f32 = 5000.0;
const CHROMA_SMOOTH_SECONDS: f32 = 0.3;
/// Below this clarity, a note is not clear enough to show, so the previous one stays.
pub const NOTE_CLARITY: f32 = 0.25;

const KEY_AVERAGE_SECONDS: f32 = 8.0;
const MOOD_SMOOTH_SECONDS: f32 = 3.0;
const MINIMUM_KEY_CORRELATION: f32 = 0.5;
const KEY_CHANGE_MARGIN: f32 = 0.05;
const KEY_CHANGE_SECONDS: f32 = 2.0;
const MOOD_SPREAD: f32 = 0.2;

const MAJOR_PROFILE: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR_PROFILE: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

const LOWEST_AUDIBLE_FREQUENCY: f64 = 400.0e12;
const SPEED_OF_LIGHT: f64 = 299_792_458.0;

/// A key that was found: the tonic pitch class, C = 0, and whether it is minor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedKey {
    pub tonic: u8,
    pub minor: bool,
}

/// What the chroma analyzer gives for one step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChromaStep {
    pub chroma: [f32; 12],
    pub note: Option<u8>,
    pub clarity: f32,
    pub seconds: f64,
    pub silent: bool,
}

impl Default for ChromaStep {
    fn default() -> Self {
        Self { chroma: [0.0; 12], note: None, clarity: 0.0, seconds: 0.0, silent: true }
    }
}

/// The median of a small list of values, without allocating.
pub(crate) fn median(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_unstable_by(|first, second| first.total_cmp(second));
    let middle = values.len() / 2;
    if values.len() % 2 == 1 {
        values[middle]
    } else {
        (values[middle - 1] + values[middle]) * 0.5
    }
}

/// Turns mono samples into a smoothed 12-note chroma and the strongest note.
pub struct ChromaAnalyzer {
    sample_rate: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    samples: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    magnitudes: Vec<f32>,
    /// Magnitudes of the last five frames per bin, slot-major inside each bin.
    history: Vec<f32>,
    history_slot: usize,
    history_frames: usize,
    smoothed: [f32; 12],
    last_note: Option<u8>,
    analyzed_sample_count: u64,
    step_seconds: f32,
}

impl ChromaAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let sample_rate = sample_rate.max(1);
        let window: Vec<f32> = (0..CHROMA_WINDOW_LENGTH)
            .map(|position| 0.5 - 0.5 * (TAU * position as f32 / CHROMA_WINDOW_LENGTH as f32).cos())
            .collect();
        let bin_count = CHROMA_WINDOW_LENGTH / 2;
        Self {
            sample_rate: sample_rate as f32,
            fft: FftPlanner::new().plan_fft_forward(CHROMA_WINDOW_LENGTH),
            window,
            samples: Vec::with_capacity(CHROMA_WINDOW_LENGTH + CHROMA_STEP_LENGTH),
            spectrum: vec![Complex::default(); CHROMA_WINDOW_LENGTH],
            magnitudes: vec![0.0; bin_count],
            history: vec![0.0; bin_count * CHROMA_HISTORY_FRAMES],
            history_slot: CHROMA_HISTORY_FRAMES - 1,
            history_frames: 0,
            smoothed: [0.0; 12],
            last_note: None,
            analyzed_sample_count: 0,
            step_seconds: CHROMA_STEP_LENGTH as f32 / sample_rate as f32,
        }
    }

    pub fn push(&mut self, mono: &[f32], mut on_step: impl FnMut(ChromaStep)) {
        for &sample in mono {
            self.samples.push(if sample.is_finite() { sample } else { 0.0 });
            if self.samples.len() == CHROMA_WINDOW_LENGTH {
                on_step(self.analyze());
                self.samples.drain(..CHROMA_STEP_LENGTH);
                self.analyzed_sample_count += CHROMA_STEP_LENGTH as u64;
            }
        }
    }

    fn analyze(&mut self) -> ChromaStep {
        let mut energy = 0.0f32;
        for (position, sample) in self.samples.iter().enumerate() {
            energy += sample * sample;
            self.spectrum[position] = Complex::new(sample * self.window[position], 0.0);
        }
        self.fft.process(&mut self.spectrum);
        let bin_width = self.sample_rate / CHROMA_WINDOW_LENGTH as f32;
        let bin_count = self.magnitudes.len();
        for bin in 0..bin_count {
            self.magnitudes[bin] = self.spectrum[bin].norm();
        }
        let silent = (energy / CHROMA_WINDOW_LENGTH as f32).sqrt() < SILENCE;

        self.history_slot = (self.history_slot + 1) % CHROMA_HISTORY_FRAMES;
        self.history_frames = (self.history_frames + 1).min(CHROMA_HISTORY_FRAMES);
        for bin in 0..bin_count {
            self.history[bin * CHROMA_HISTORY_FRAMES + self.history_slot] = self.magnitudes[bin];
        }

        let mut raw = [0.0f32; 12];
        if !silent {
            for bin in 0..bin_count {
                let frequency = bin as f32 * bin_width;
                if frequency < CHROMA_LOWEST_BIN_MULTIPLE * bin_width || frequency > CHROMA_HIGHEST_FREQUENCY {
                    continue;
                }
                let base = bin * CHROMA_HISTORY_FRAMES;
                let frames = self.history_frames;
                let mut values = [0.0f32; CHROMA_HISTORY_FRAMES];
                values[..frames].copy_from_slice(&self.history[base..base + frames]);
                let harmonic = median(&mut values[..frames]);
                let midi = (12.0 * (frequency / 440.0).log2() + 69.0).round() as i64;
                let pitch_class = midi.rem_euclid(12) as usize;
                raw[pitch_class] += harmonic * harmonic;
            }
            let max = raw.iter().copied().fold(0.0f32, f32::max);
            if max > 0.0 {
                for value in &mut raw {
                    *value /= max;
                }
            }
        }
        let smoothing = 1.0 - (-self.step_seconds / CHROMA_SMOOTH_SECONDS).exp();
        for (smoothed, target) in self.smoothed.iter_mut().zip(raw) {
            *smoothed += (target - *smoothed) * smoothing;
        }
        let (clarity, strongest) = chroma_peak(&self.smoothed);
        let note = if silent || clarity < NOTE_CLARITY {
            self.last_note
        } else {
            self.last_note = strongest;
            strongest
        };
        let clarity = if silent { 0.0 } else { clarity };
        ChromaStep {
            chroma: self.smoothed,
            note,
            clarity,
            seconds: (self.analyzed_sample_count + CHROMA_WINDOW_LENGTH as u64) as f64 / f64::from(self.sample_rate),
            silent,
        }
    }
}

fn chroma_peak(chroma: &[f32; 12]) -> (f32, Option<u8>) {
    let mut strongest = 0usize;
    let mut max = f32::MIN;
    let mut sum = 0.0f32;
    for (index, &value) in chroma.iter().enumerate() {
        if value > max {
            max = value;
            strongest = index;
        }
        sum += value;
    }
    if max <= 0.0 {
        return (0.0, None);
    }
    let mean = sum / 12.0;
    ((max - mean) / max, Some(strongest as u8))
}

/// The strongest note of a chroma, or `None` when it is not clear enough.
pub fn strongest_note(chroma: &[f32; 12]) -> Option<u8> {
    let (clarity, note) = chroma_peak(chroma);
    if clarity >= NOTE_CLARITY { note } else { None }
}

/// The strongest of the notes that count, if it is clear enough among all notes.
pub fn strongest_allowed_note(chroma: &[f32; 12], allowed: &[bool; 12], needed_clarity: f32) -> Option<(u8, f32)> {
    let (_, Some(loudest)) = chroma_peak(chroma) else { return None };
    let average = chroma.iter().sum::<f32>() / 12.0;
    let strongest = (0..12u8).filter(|&note| allowed[usize::from(note)])
        .max_by(|&first, &second| chroma[usize::from(first)].total_cmp(&chroma[usize::from(second)]))?;
    let clarity = (chroma[usize::from(strongest)] - average) / chroma[usize::from(loudest)];
    (clarity >= needed_clarity).then_some((strongest, clarity))
}

/// The circle-of-fifths place of a note, from 0 to 1.
pub fn circle_of_fifths_target(pitch_class: u8) -> f32 {
    (((u16::from(pitch_class % 12) * 7) % 12) as f32) / 11.0
}

/// Signed shortest turn from one hue to another, in degrees.
pub fn shortest_hue_delta(from: u16, to: u16) -> f32 {
    (f32::from(to) - f32::from(from) + 540.0).rem_euclid(360.0) - 180.0
}

/// Moves a hue along the shortest arc by a share of the distance.
pub fn move_hue(from: u16, to: u16, share: f32) -> u16 {
    let hue = (f32::from(from) + shortest_hue_delta(from, to) * share).rem_euclid(360.0);
    (hue.round() as u16) % 360
}

/// The physical colour of a note: hue and saturation of its light.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteLight {
    pub frequency_hz: f64,
    pub wavelength_nm: f32,
    pub hue: u16,
    pub saturation: u16,
}

fn wavelength_to_rgb(wavelength_nm: f32) -> (f32, f32, f32) {
    let wavelength = wavelength_nm;
    if !(380.0..=780.0).contains(&wavelength) {
        return (0.0, 0.0, 0.0);
    }
    if wavelength < 440.0 {
        (-(wavelength - 440.0) / (440.0 - 380.0), 0.0, 1.0)
    } else if wavelength < 490.0 {
        (0.0, (wavelength - 440.0) / (490.0 - 440.0), 1.0)
    } else if wavelength < 510.0 {
        (0.0, 1.0, -(wavelength - 510.0) / (510.0 - 490.0))
    } else if wavelength < 580.0 {
        ((wavelength - 510.0) / (580.0 - 510.0), 1.0, 0.0)
    } else if wavelength < 645.0 {
        (1.0, -(wavelength - 645.0) / (645.0 - 580.0), 0.0)
    } else {
        (1.0, 0.0, 0.0)
    }
}

fn rgb_to_hue_saturation(red: f32, green: f32, blue: f32) -> (u16, u16) {
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let delta = max - min;
    let saturation = if max > 0.0 { delta / max * 100.0 } else { 0.0 };
    let hue = if delta <= f32::EPSILON {
        0.0
    } else if max == red {
        60.0 * ((green - blue) / delta).rem_euclid(6.0)
    } else if max == green {
        60.0 * ((blue - red) / delta + 2.0)
    } else {
        60.0 * ((red - green) / delta + 4.0)
    };
    let hue = (hue.rem_euclid(360.0).round() as u16) % 360;
    let saturation = saturation.round().clamp(0.0, 100.0) as u16;
    (hue, saturation)
}

/// The light colour of a pitch class, from its frequency raised into the visible range.
pub fn note_light(pitch_class: u8) -> NoteLight {
    let pitch_class = pitch_class % 12;
    let mut frequency = 440.0f64 * 2.0f64.powf((f64::from(pitch_class) - 9.0) / 12.0);
    while frequency < LOWEST_AUDIBLE_FREQUENCY {
        frequency *= 2.0;
    }
    let wavelength_nm = (SPEED_OF_LIGHT / frequency * 1.0e9) as f32;
    let (red, green, blue) = wavelength_to_rgb(wavelength_nm);
    let (hue, saturation) = rgb_to_hue_saturation(red, green, blue);
    NoteLight { frequency_hz: frequency, wavelength_nm, hue, saturation }
}

fn pearson(first: &[f32; 12], second: &[f32; 12]) -> f32 {
    let mut first_sum = 0.0f32;
    let mut second_sum = 0.0f32;
    for index in 0..12 {
        first_sum += first[index];
        second_sum += second[index];
    }
    let first_mean = first_sum / 12.0;
    let second_mean = second_sum / 12.0;
    let mut covariance = 0.0f32;
    let mut first_variance = 0.0f32;
    let mut second_variance = 0.0f32;
    for index in 0..12 {
        let first_value = first[index] - first_mean;
        let second_value = second[index] - second_mean;
        covariance += first_value * second_value;
        first_variance += first_value * first_value;
        second_variance += second_value * second_value;
    }
    if first_variance <= f32::EPSILON || second_variance <= f32::EPSILON {
        return 0.0;
    }
    covariance / (first_variance * second_variance).sqrt()
}

fn correlation_for_profile(chroma: &[f32; 12], profile: &[f32; 12], tonic: usize) -> f32 {
    let mut rotated = [0.0f32; 12];
    for pitch_class in 0..12 {
        rotated[pitch_class] = profile[(pitch_class + 12 - tonic) % 12];
    }
    pearson(chroma, &rotated)
}

fn best_correlation(chroma: &[f32; 12], profile: &[f32; 12]) -> (f32, usize) {
    let mut best_value = f32::MIN;
    let mut best_tonic = 0usize;
    for tonic in 0..12 {
        let value = correlation_for_profile(chroma, profile, tonic);
        if value > best_value {
            best_value = value;
            best_tonic = tonic;
        }
    }
    (best_value, best_tonic)
}

struct KeyAnalysis {
    key: Option<DetectedKey>,
    mood: f32,
    best_correlation: f32,
}

fn analyse_key(chroma: &[f32; 12]) -> KeyAnalysis {
    let energy: f32 = chroma.iter().map(|value| value.abs()).sum();
    if energy <= 1.0e-6 {
        return KeyAnalysis { key: None, mood: 0.0, best_correlation: 0.0 };
    }
    let (major_correlation, major_tonic) = best_correlation(chroma, &MAJOR_PROFILE);
    let (minor_correlation, minor_tonic) = best_correlation(chroma, &MINOR_PROFILE);
    let key = if major_correlation >= minor_correlation {
        DetectedKey { tonic: major_tonic as u8, minor: false }
    } else {
        DetectedKey { tonic: minor_tonic as u8, minor: true }
    };
    let best_correlation = major_correlation.max(minor_correlation);
    let raw_mood = ((major_correlation - minor_correlation) / MOOD_SPREAD).clamp(-1.0, 1.0);
    let mood = if best_correlation < MINIMUM_KEY_CORRELATION {
        raw_mood * (best_correlation.max(0.0) / MINIMUM_KEY_CORRELATION)
    } else {
        raw_mood
    };
    KeyAnalysis { key: Some(key), mood, best_correlation }
}

/// The key and mood of a chroma, without any time smoothing.
pub fn key_and_mood(chroma: &[f32; 12]) -> (Option<DetectedKey>, f32) {
    let analysis = analyse_key(chroma);
    (analysis.key, analysis.mood)
}

fn key_correlation(chroma: &[f32; 12], key: DetectedKey) -> f32 {
    let profile = if key.minor { &MINOR_PROFILE } else { &MAJOR_PROFILE };
    correlation_for_profile(chroma, profile, key.tonic as usize)
}

/// Keeps the live key steady and smooths the mood over time.
pub struct KeyTracker {
    step_seconds: f32,
    average: [f32; 12],
    shown_key: Option<DetectedKey>,
    candidate_key: Option<DetectedKey>,
    candidate_seconds: f32,
    mood: f32,
}

impl KeyTracker {
    pub fn new(sample_rate: u32) -> Self {
        let step_seconds = CHROMA_STEP_LENGTH as f32 / sample_rate.max(1) as f32;
        Self {
            step_seconds,
            average: [0.0; 12],
            shown_key: None,
            candidate_key: None,
            candidate_seconds: 0.0,
            mood: 0.0,
        }
    }

    pub fn add(&mut self, chroma: &[f32; 12]) -> (Option<DetectedKey>, f32) {
        let average_factor = 1.0 - (-self.step_seconds / KEY_AVERAGE_SECONDS).exp();
        for index in 0..12 {
            self.average[index] += (chroma[index] - self.average[index]) * average_factor;
        }
        let analysis = analyse_key(&self.average);
        match analysis.key {
            None => {
                self.shown_key = None;
                self.candidate_key = None;
                self.candidate_seconds = 0.0;
            }
            Some(best_key) => match self.shown_key {
                None => {
                    self.shown_key = Some(best_key);
                    self.candidate_key = None;
                    self.candidate_seconds = 0.0;
                }
                Some(shown_key) if shown_key == best_key => {
                    self.candidate_key = None;
                    self.candidate_seconds = 0.0;
                }
                Some(shown_key) => {
                    let shown_correlation = key_correlation(&self.average, shown_key);
                    if analysis.best_correlation - shown_correlation >= KEY_CHANGE_MARGIN {
                        if self.candidate_key == Some(best_key) {
                            self.candidate_seconds += self.step_seconds;
                        } else {
                            self.candidate_key = Some(best_key);
                            self.candidate_seconds = 0.0;
                        }
                        if self.candidate_seconds >= KEY_CHANGE_SECONDS {
                            self.shown_key = Some(best_key);
                            self.candidate_key = None;
                            self.candidate_seconds = 0.0;
                        }
                    } else {
                        self.candidate_key = None;
                        self.candidate_seconds = 0.0;
                    }
                }
            },
        }
        let mood_factor = 1.0 - (-self.step_seconds / MOOD_SMOOTH_SECONDS).exp();
        self.mood += (analysis.mood - self.mood) * mood_factor;
        (self.shown_key, self.mood.clamp(-1.0, 1.0))
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const SAMPLE_RATE: u32 = 22050;

    fn sine_tones(tones: &[(f32, f32)], seconds: f32) -> Vec<f32> {
        let sample_count = (seconds * SAMPLE_RATE as f32) as usize;
        (0..sample_count).map(|position| {
            let seconds = position as f32 / SAMPLE_RATE as f32;
            tones.iter().map(|&(frequency, amplitude)| (seconds * frequency * TAU).sin() * amplitude).sum()
        }).collect()
    }

    fn analyze_tones(tones: &[(f32, f32)], seconds: f32) -> ChromaStep {
        let mut analyzer = ChromaAnalyzer::new(SAMPLE_RATE);
        let mut last = ChromaStep::default();
        analyzer.push(&sine_tones(tones, seconds), |step| last = step);
        last
    }

    #[test]
    fn a_440_hz_sine_is_note_a_and_silence_has_no_note() {
        let step = analyze_tones(&[(440.0, 0.4)], 1.5);
        assert_eq!(step.note, Some(9), "A is pitch class 9: {:?}", step.chroma);
        assert!(step.clarity >= NOTE_CLARITY, "clarity {}", step.clarity);

        let mut analyzer = ChromaAnalyzer::new(SAMPLE_RATE);
        let mut silent = ChromaStep::default();
        analyzer.push(&vec![0.0; SAMPLE_RATE as usize], |step| silent = step);
        assert_eq!(silent.note, None);
        assert_eq!(silent.chroma, [0.0; 12]);
        assert_eq!(silent.clarity, 0.0);
    }

    #[test]
    fn chords_give_their_major_and_minor_keys_and_mood() {
        let major = analyze_tones(&[(261.63, 0.25), (329.63, 0.25), (392.0, 0.25)], 2.0);
        let (major_key, major_mood) = key_and_mood(&major.chroma);
        assert_eq!(major_key, Some(DetectedKey { tonic: 0, minor: false }), "{:?}", major.chroma);
        assert!(major_mood > 0.0 && major_mood <= 1.0, "major mood {major_mood}");

        let minor = analyze_tones(&[(220.0, 0.25), (261.63, 0.25), (329.63, 0.25)], 2.0);
        let (minor_key, minor_mood) = key_and_mood(&minor.chroma);
        assert_eq!(minor_key, Some(DetectedKey { tonic: 9, minor: true }), "{:?}", minor.chroma);
        assert!(minor_mood < 0.0 && minor_mood >= -1.0, "minor mood {minor_mood}");
    }

    #[test]
    fn an_unclear_note_keeps_the_previous_one() {
        let mut analyzer = ChromaAnalyzer::new(SAMPLE_RATE);
        let mut last = ChromaStep::default();
        analyzer.push(&sine_tones(&[(440.0, 0.4)], 1.5), |step| last = step);
        assert_eq!(last.note, Some(9));
        analyzer.push(&vec![0.0; CHROMA_WINDOW_LENGTH * 2], |step| last = step);
        assert!(last.clarity < NOTE_CLARITY);
        assert_eq!(last.note, Some(9), "silence keeps the note until the next clear one");

        // A flat spectrum has low clarity and must not replace the clear note with a random class
        let all_pitch_classes: Vec<(f32, f32)> = (0..12)
            .map(|pitch_class| (440.0 * 2.0f32.powf((pitch_class as f32 - 9.0) / 12.0) * 2.0, 0.05))
            .collect();
        let unclear = analyze_tones(&all_pitch_classes, 1.5);
        assert!(unclear.clarity < NOTE_CLARITY, "clarity {}", unclear.clarity);
        assert_eq!(unclear.note, None);
    }

    #[test]
    fn note_colours_follow_visible_light() {
        let a = note_light(9);
        assert!((610.0..=630.0).contains(&a.wavelength_nm), "A wavelength {}", a.wavelength_nm);
        assert!((15..=35).contains(&a.hue), "A hue {}", a.hue);
        assert!(a.frequency_hz >= 400.0e12);

        let c = note_light(0);
        assert!((90..=150).contains(&c.hue), "C hue {} at {} nm", c.hue, c.wavelength_nm);

        for pitch_class in 0..12 {
            let light = note_light(pitch_class);
            assert!(light.frequency_hz >= 400.0e12 && light.frequency_hz < 790.0e12,
                "pitch class {pitch_class}: {} Hz", light.frequency_hz);
            assert!(light.hue < 360 && light.saturation <= 100);
        }
    }

    #[test]
    fn circle_of_fifths_positions_go_in_order() {
        let order = [0u8, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10, 5];
        for (position, &pitch_class) in order.iter().enumerate() {
            let expected = position as f32 / 11.0;
            assert!((circle_of_fifths_target(pitch_class) - expected).abs() < 1e-6,
                "pitch class {pitch_class} should be at {position}");
            assert!((circle_of_fifths_target(pitch_class + 12) - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn hue_moves_along_the_shortest_arc_and_wraps() {
        assert_eq!(move_hue(350, 10, 0.5), 0);
        assert_eq!(move_hue(10, 350, 0.5), 0);
        assert_eq!(move_hue(0, 30, 0.5), 15);
        assert_eq!(move_hue(180, 30, 0.5), 105);
    }
}
