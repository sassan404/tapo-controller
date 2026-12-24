use std::collections::VecDeque;
use std::sync::Arc;
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use serde::Serialize;

use super::detect_settings::SoundRange;
use super::music_rules::MAXIMUM_LIGHT_RULES;
use super::beat_detection::{BeatDetector, BeatLine, GraphStep, Tempo};
use super::drum_detection::DrumGrowth;
use super::note_analysis::median;

pub(crate) const WINDOW_LENGTH: usize = 1024;
pub const STEP_LENGTH: usize = 512;
/// Quieter sound counts as silence: about -60 dB.
pub const SILENCE: f32 = 0.001;
/// How long a silence has to last to end the tempo, as there can be quiet moments between beats.
const TEMPO_SILENCE_SECONDS: f64 = 2.0;
/// The background noise is the quietest moment of this long.
const NOISE_SECONDS: f64 = 4.0;
/// How fast the background noise may grow per second, so that dense music does not count as noise.
const NOISE_GROWTH_PER_SECOND: f32 = 1.01;
/// How far back the loudest moment counts, as music is quieter between its beats.
const LOUDEST_SECONDS: f64 = 0.5;
/// How long the loudest recent level takes to halve, so that quiet and loud music both fill the meter.
const PEAK_HALVING_SECONDS: f32 = 8.0;
/// How far back the quiet and loud recent levels reach, for stretching the volume and tone.
const RECENT_RANGE_SECONDS: f64 = 4.0;
/// The volume is not stretched further than this share of its recent loudest level, so that a steady
/// sound does not become a big change.
const MINIMUM_VOLUME_RANGE_SHARE: f32 = 0.3;
/// The tone is not stretched when its recent range is narrower than this, so that a steady sound
/// keeps its own pitch instead of jumping between the ends.
const MINIMUM_TONE_RANGE: f32 = 0.08;
/// The ends of the logarithmic frequency scale of the tone.
const LOWEST_TONE_FREQUENCY: f32 = 20.0;
/// How fast the volume follows louder and quieter sound, before its range is stretched.
const RISING_VOLUME_SECONDS: f32 = 0.03;
const FALLING_VOLUME_SECONDS: f32 = 0.25;

/// How many frames the harmonic part of a bin looks back for the harmonic/percussive split.
pub(crate) const HPSS_FRAMES: usize = 17;
/// Half the width of the frequency neighbourhood of the percussive estimate.
const HPSS_NEIGHBORHOOD: usize = 8;

/// Smooths one sound level, rising faster than it falls.
pub fn smooth_level(shown: f32, heard: f32, step_seconds: f32) -> f32 {
    let seconds = if heard > shown { RISING_VOLUME_SECONDS } else { FALLING_VOLUME_SECONDS };
    shown + (heard - shown) * (1.0 - (-step_seconds / seconds).exp())
}
/// The recent quiet and loud values of one measure.
struct RecentRange {
    values: VecDeque<f32>,
    longest_seconds: f64,
    step_seconds: f64,
}

impl RecentRange {
    fn new(step_seconds: f64, longest_seconds: f64) -> Self {
        Self { values: VecDeque::new(), longest_seconds, step_seconds }
    }

    fn push(&mut self, value: f32) {
        self.values.push_back(value);
        let keep = (self.longest_seconds / self.step_seconds).round().max(1.0) as usize;
        while self.values.len() > keep {
            self.values.pop_front();
        }
    }

    fn bounds(&self) -> (f32, f32) {
        self.values.iter().copied().fold((f32::MAX, f32::MIN), |(lowest, highest), value| {
            (lowest.min(value), highest.max(value))
        })
    }

    /// Between the recent quiet and loud values, with a minimum range below which the value is
    /// left close to what it was instead of being blown up.
    fn stretched(&mut self, value: f32, minimum_range: f32) -> f32 {
        self.push(value);
        let (lowest, highest) = self.bounds();
        let range = highest - lowest;
        if range >= minimum_range {
            ((value - lowest) / range).clamp(0.0, 1.0)
        } else {
            value.clamp(0.0, 1.0)
        }
    }

    /// Stretches a volume between the recent quiet and loud levels. A steady sound stays near 1
    /// instead of jumping, and silence stays 0. The range never shrinks below a share of the
    /// highest level, measured down from it, so there is no jump where that minimum begins.
    fn stretched_volume(&mut self, value: f32) -> f32 {
        self.push(value);
        if value < SILENCE {
            return 0.0;
        }
        let (lowest, highest) = self.bounds();
        let peak = highest.max(SILENCE);
        let range = (highest - lowest).max(peak * MINIMUM_VOLUME_RANGE_SHARE);
        ((value - (highest - range)) / range).clamp(0.0, 1.0)
    }
}

/// Upper ends of the bass and middle in Hz. The high sounds end at the upper end of hearing.
const BASS_END: f32 = 250.0;
const MIDDLE_END: f32 = 2000.0;
const HIGH_END: f32 = 16000.0;

/// From 0 to 1, compared with the loudest recent sound.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct SoundLevels {
    pub volume: f32,
    pub bass: f32,
    pub middle: f32,
    pub high: f32,
}

pub struct AnalysisStep {
    /// End of this analysis window, for live hit timing.
    pub seconds: f64,
    pub levels: SoundLevels,
    pub silent: bool,
    /// When the beat was, if one was found. It can lie one step back.
    pub beat_seconds: Option<f64>,
    pub tempo: Option<Tempo>,
    /// How many times louder than the background noise the loudest recent moment was.
    pub above_noise: f32,
    /// The levels before scaling, as the average amplitude of the sound.
    pub loudness: SoundLevels,
    /// The stretched spectral centroid, low for deep sounds and high for bright ones.
    pub tone: f32,
    /// How suddenly the sound grew.
    pub onset: f32,
    /// The growth in the bass, middle and high ranges.
    #[allow(dead_code)] // for callers that analyze the ranges themselves
    pub bass_onset: f32,
    #[allow(dead_code)]
    pub middle_onset: f32,
    #[allow(dead_code)]
    pub high_onset: f32,
    /// How the graph shows the step one before this one, which is known now.
    pub graph: GraphStep,
    /// The harmonic and percussive (drum) levels, scaled like the bass, middle and high.
    pub drums: f32,
    pub melody: f32,
    /// The growth of the drum-only sound: all, bass, middle and high.
    pub drum_onsets: [f32; 4],
    /// The growth where a kick, snare and hi-hat sound.
    pub drum_growth: DrumGrowth,
    /// The level and the growth of the range that the user picked, if any.
    pub own_level: f32,
    pub own_onset: f32,
    /// The same for the range of each rule.
    pub rule_ranges: [(f32, f32); MAXIMUM_LIGHT_RULES],
}

/// Long notes seem to grow and shrink a little. Real hits grow by more of their level.
const LEAST_OWN_GROWTH: f32 = 0.25;

/// Scales a level by the loudest recent one.
struct LevelScale {
    peak: f32,
    decay: f32,
}

impl LevelScale {
    fn new(step_seconds: f32) -> Self {
        Self { peak: 0.0, decay: 0.5f32.powf(step_seconds / PEAK_HALVING_SECONDS) }
    }

    fn scale(&mut self, level: f32) -> f32 {
        self.peak = (self.peak * self.decay).max(level);
        (level / self.peak.max(SILENCE)).min(1.0)
    }
}

/// Measures the sound between two frequencies in Hz.
struct MeasuredRange {
    range: Option<(f32, f32)>,
    scale: LevelScale,
}

impl MeasuredRange {
    fn new(step_seconds: f32) -> Self {
        Self { range: None, scale: LevelScale::new(step_seconds) }
    }

    fn set(&mut self, range: Option<(f32, f32)>) {
        if self.range != range {
            self.range = range;
            self.scale.peak = 0.0;
        }
    }

    /// Its level, and how suddenly it grew.
    fn measure(&mut self, magnitudes: &[f32], last_magnitudes: &[f32], bin_width: f32, power_scale: f32) -> (f32, f32) {
        let Some((lowest, highest)) = self.range else { return (0.0, 0.0) };
        // Deep ranges are narrower than a bin, so those that they touch count too
        let first = ((lowest / bin_width).round() as usize).clamp(1, magnitudes.len() - 1);
        let end = ((highest / bin_width).round() as usize + 1).clamp(first + 1, magnitudes.len());
        let own = &magnitudes[first..end];
        let level = (own.iter().map(|magnitude| magnitude * magnitude).sum::<f32>() * power_scale).sqrt();
        let growth: f32 = own.iter().zip(&last_magnitudes[first..end]).map(|(now, last)| (now - last).max(0.0)).sum();
        let is_hit = growth >= LEAST_OWN_GROWTH * own.iter().sum::<f32>();
        (self.scale.scale(level), if is_hit { growth } else { 0.0 })
    }
}

/// Turns mono sound into levels, beats and the tempo, one step of about 10 milliseconds at a time.
pub struct SoundAnalyzer {
    sample_rate: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// Turns the summed power of some frequencies into their share of the sound's average power.
    power_scale: f32,
    samples: Vec<f32>,
    analyzed_sample_count: u64,
    last_magnitudes: Vec<f32>,
    scales: [LevelScale; 5],
    /// Recent magnitudes for the harmonic estimate of each bin.
    hpss_history: Vec<f32>,
    hpss_slot: usize,
    hpss_frames: usize,
    drum_magnitudes: Vec<f32>,
    melody_magnitudes: Vec<f32>,
    last_drum_magnitudes: Vec<f32>,
    drum_beats: bool,
    own_range: MeasuredRange,
    rule_ranges: [MeasuredRange; MAXIMUM_LIGHT_RULES],
    volume_range: RecentRange,
    tone_range: RecentRange,
    last_tone: f32,
    smoothed_volume: f32,
    beats: BeatDetector,
    beat_line: Option<BeatLine>,
    silent_seconds: f64,
    /// The unscaled volume of each step, the newest last.
    recent_volumes: VecDeque<f32>,
    noise: f32,
    noise_growth: f32,
    recent_above_noise: VecDeque<f32>,
}

impl SoundAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let step_seconds = STEP_LENGTH as f32 / sample_rate as f32;
        let window: Vec<f32> = (0..WINDOW_LENGTH)
            .map(|position| 0.5 - 0.5 * (std::f32::consts::TAU * position as f32 / WINDOW_LENGTH as f32).cos())
            .collect();
        let power_scale = 2.0 / (WINDOW_LENGTH as f32 * window.iter().map(|weight| weight * weight).sum::<f32>());
        Self {
            sample_rate: sample_rate as f32,
            fft: FftPlanner::new().plan_fft_forward(WINDOW_LENGTH),
            window,
            power_scale,
            samples: Vec::with_capacity(2 * WINDOW_LENGTH),
            analyzed_sample_count: 0,
            last_magnitudes: vec![0.0; WINDOW_LENGTH / 2],
            scales: std::array::from_fn(|_| LevelScale::new(step_seconds)),
            hpss_history: vec![0.0; (WINDOW_LENGTH / 2) * HPSS_FRAMES],
            hpss_slot: HPSS_FRAMES - 1,
            hpss_frames: 0,
            drum_magnitudes: vec![0.0; WINDOW_LENGTH / 2],
            melody_magnitudes: vec![0.0; WINDOW_LENGTH / 2],
            last_drum_magnitudes: vec![0.0; WINDOW_LENGTH / 2],
            drum_beats: false,
            own_range: MeasuredRange::new(step_seconds),
            rule_ranges: std::array::from_fn(|_| MeasuredRange::new(step_seconds)),
            volume_range: RecentRange::new(f64::from(step_seconds), RECENT_RANGE_SECONDS),
            tone_range: RecentRange::new(f64::from(step_seconds), RECENT_RANGE_SECONDS),
            last_tone: 0.0,
            smoothed_volume: 0.0,
            beats: BeatDetector::new(f64::from(step_seconds)),
            beat_line: None,
            silent_seconds: 0.0,
            recent_volumes: VecDeque::new(),
            noise: f32::MAX,
            noise_growth: NOISE_GROWTH_PER_SECOND.powf(step_seconds),
            recent_above_noise: VecDeque::new(),
        }
    }

    pub fn set_beat_line(&mut self, beat_line: Option<BeatLine>) {
        self.beat_line = beat_line;
    }

    /// From 0 (only strong beats) to 1 (soft ones too), without a beat line.
    pub fn set_beat_sensitivity(&mut self, sensitivity: f32) {
        self.beats.set_sensitivity(sensitivity);
    }

    /// When on, beats are found from the drum (percussive) part only.
    pub fn set_drum_beats(&mut self, drum_beats: bool) {
        self.drum_beats = drum_beats;
    }

    /// Also measures the sound between these frequencies in Hz.
    pub fn set_own_range(&mut self, lowest: f32, highest: f32) {
        self.own_range.set(Some((lowest, highest)));
    }

    /// Also measures the sound in the range of each rule that has one.
    pub fn set_rule_ranges(&mut self, ranges: [Option<SoundRange>; MAXIMUM_LIGHT_RULES]) {
        for (measured, range) in self.rule_ranges.iter_mut().zip(ranges) {
            measured.set(range.map(|range| (f32::from(range.lowest), f32::from(range.highest))));
        }
    }

    /// Returns how many samples have been taken, so that the caller can tell their time.
    pub fn sample_count(&self) -> u64 {
        self.analyzed_sample_count + self.samples.len() as u64
    }

    pub fn push(&mut self, mono: &[f32], mut on_step: impl FnMut(AnalysisStep)) {
        for &sample in mono {
            self.samples.push(if sample.is_finite() { sample } else { 0.0 });
            if self.samples.len() == WINDOW_LENGTH {
                on_step(self.analyze());
                self.samples.drain(..STEP_LENGTH);
                self.analyzed_sample_count += STEP_LENGTH as u64;
            }
        }
    }

    fn analyze(&mut self) -> AnalysisStep {
        let mut spectrum: Vec<Complex<f32>> = self.samples.iter().zip(&self.window)
            .map(|(sample, weight)| Complex::new(sample * weight, 0.0))
            .collect();
        self.fft.process(&mut spectrum);
        let magnitudes: Vec<f32> = spectrum[..WINDOW_LENGTH / 2].iter().map(|bin| bin.norm()).collect();

        let bin_width = self.sample_rate / WINDOW_LENGTH as f32;
        let band_level = |lowest: f32, highest: f32| {
            let power: f32 = magnitudes.iter().enumerate()
                .filter(|&(bin, _)| (lowest..highest).contains(&(bin as f32 * bin_width)))
                .map(|(_, magnitude)| magnitude * magnitude)
                .sum();
            (power * self.power_scale).sqrt()
        };
        let volume_raw = band_level(bin_width, HIGH_END);
        let unscaled = [volume_raw, band_level(bin_width, BASS_END), band_level(BASS_END, MIDDLE_END), band_level(MIDDLE_END, HIGH_END)];
        let silent = unscaled[0] < SILENCE;
        let step_seconds_f32 = STEP_LENGTH as f32 / self.sample_rate;
        let raw_volume = if silent { 0.0 } else { unscaled[0] };
        self.smoothed_volume = smooth_level(self.smoothed_volume, raw_volume, step_seconds_f32);
        let volume = self.volume_range.stretched_volume(self.smoothed_volume);
        let bass = self.scales[0].scale(unscaled[1]);
        let middle = self.scales[1].scale(unscaled[2]);
        let high = self.scales[2].scale(unscaled[3]);

        let bin_count = magnitudes.len();
        self.hpss_slot = (self.hpss_slot + 1) % HPSS_FRAMES;
        self.hpss_frames = (self.hpss_frames + 1).min(HPSS_FRAMES);
        for (bin, &magnitude) in magnitudes.iter().enumerate() {
            self.hpss_history[bin * HPSS_FRAMES + self.hpss_slot] = magnitude;
        }
        let frames = self.hpss_frames;
        let mut drum_power = 0.0f32;
        let mut melody_power = 0.0f32;
        for bin in 0..bin_count {
            let base = bin * HPSS_FRAMES;
            let mut harmonic_values = [0.0f32; HPSS_FRAMES];
            harmonic_values[..frames].copy_from_slice(&self.hpss_history[base..base + frames]);
            let harmonic = median(&mut harmonic_values[..frames]);
            let lowest_bin = bin.saturating_sub(HPSS_NEIGHBORHOOD);
            let highest_bin = (bin + HPSS_NEIGHBORHOOD).min(bin_count - 1);
            let neighbor_count = highest_bin - lowest_bin + 1;
            let mut neighbor_values = [0.0f32; 2 * HPSS_NEIGHBORHOOD + 1];
            for (slot, source) in (lowest_bin..=highest_bin).enumerate() {
                neighbor_values[slot] = magnitudes[source];
            }
            let percussive = median(&mut neighbor_values[..neighbor_count]);
            let harmonic_power = harmonic * harmonic;
            let percussive_power = percussive * percussive;
            let percussive_mask = percussive_power / (percussive_power + harmonic_power + f32::EPSILON);
            let harmonic_mask = 1.0 - percussive_mask;
            let magnitude = magnitudes[bin];
            let drum_magnitude = magnitude * percussive_mask;
            let melody_magnitude = magnitude * harmonic_mask;
            self.drum_magnitudes[bin] = drum_magnitude;
            self.melody_magnitudes[bin] = melody_magnitude;
            let frequency = bin as f32 * bin_width;
            if (bin_width..HIGH_END).contains(&frequency) {
                drum_power += drum_magnitude * drum_magnitude;
                melody_power += melody_magnitude * melody_magnitude;
            }
        }
        let drum_level = (drum_power * self.power_scale).sqrt();
        let melody_level = (melody_power * self.power_scale).sqrt();
        let drums = self.scales[3].scale(drum_level);
        let melody = self.scales[4].scale(melody_level);

        let (tone_weight, tone_weight_total) = magnitudes.iter().enumerate().skip(1)
            .fold((0.0f32, 0.0f32), |(weight, total), (bin, magnitude)| {
                let frequency = bin as f32 * bin_width;
                (weight + magnitude * frequency.log2(), total + magnitude)
            });
        let raw_tone = if tone_weight_total > f32::EPSILON {
            let mean_log_frequency = tone_weight / tone_weight_total;
            ((mean_log_frequency - LOWEST_TONE_FREQUENCY.log2())
                / (HIGH_END.log2() - LOWEST_TONE_FREQUENCY.log2())).clamp(0.0, 1.0)
        } else {
            self.last_tone
        };
        let tone = if silent || tone_weight_total <= f32::EPSILON {
            self.last_tone
        } else {
            self.last_tone = self.tone_range.stretched(raw_tone, MINIMUM_TONE_RANGE);
            self.last_tone
        };

        let onset: f32 = magnitudes.iter().zip(&self.last_magnitudes)
            .map(|(magnitude, last)| (magnitude - last).max(0.0))
            .sum();
        let mut bass_growth = 0.0f32;
        let mut middle_growth = 0.0f32;
        let mut high_growth = 0.0f32;
        for (bin, (magnitude, last)) in magnitudes.iter().zip(&self.last_magnitudes).enumerate() {
            let frequency = bin as f32 * bin_width;
            let growth = (magnitude - last).max(0.0);
            if (bin_width..BASS_END).contains(&frequency) {
                bass_growth += growth;
            } else if (BASS_END..MIDDLE_END).contains(&frequency) {
                middle_growth += growth;
            } else if (MIDDLE_END..HIGH_END).contains(&frequency) {
                high_growth += growth;
            }
        }
        let mut drum_total_growth = 0.0f32;
        let mut drum_bass_growth = 0.0f32;
        let mut drum_middle_growth = 0.0f32;
        let mut drum_high_growth = 0.0f32;
        for (bin, (magnitude, last)) in self.drum_magnitudes.iter().zip(&self.last_drum_magnitudes).enumerate() {
            let frequency = bin as f32 * bin_width;
            let growth = (magnitude - last).max(0.0);
            drum_total_growth += growth;
            if (bin_width..BASS_END).contains(&frequency) {
                drum_bass_growth += growth;
            } else if (BASS_END..MIDDLE_END).contains(&frequency) {
                drum_middle_growth += growth;
            } else if (MIDDLE_END..HIGH_END).contains(&frequency) {
                drum_high_growth += growth;
            }
        }
        let drum_growth = if silent {
            DrumGrowth::default()
        } else {
            DrumGrowth::between(&self.last_magnitudes, &magnitudes, &self.last_drum_magnitudes, &self.drum_magnitudes, bin_width)
        };
        let measure = |measured: &mut MeasuredRange| {
            if silent { (0.0, 0.0) } else { measured.measure(&magnitudes, &self.last_magnitudes, bin_width, self.power_scale) }
        };
        let (own_level, own_onset) = measure(&mut self.own_range);
        let rule_ranges = self.rule_ranges.each_mut().map(measure);
        self.last_drum_magnitudes.copy_from_slice(&self.drum_magnitudes);
        self.last_magnitudes = magnitudes;

        let seconds = (self.analyzed_sample_count + WINDOW_LENGTH as u64) as f64 / f64::from(self.sample_rate);
        let growth = if silent {
            [0.0; 4]
        } else {
            [onset, bass_growth, middle_growth, high_growth]
        };
        let drum_onsets = if silent {
            [0.0; 4]
        } else {
            [drum_total_growth, drum_bass_growth, drum_middle_growth, drum_high_growth]
        };
        let beat_step = self.beats.add(if self.drum_beats { drum_onsets } else { growth }, seconds, self.beat_line);
        let is_beat = beat_step.is_beat;
        let step_seconds = STEP_LENGTH as f64 / f64::from(self.sample_rate);
        self.silent_seconds = if silent { self.silent_seconds + step_seconds } else { 0.0 };
        if self.silent_seconds >= TEMPO_SILENCE_SECONDS {
            self.beats.forget_tempo();
        }
        let above_noise = self.compare_with_noise(unscaled[0], step_seconds);
        // The middle of the window that found the beat
        let half_window_seconds = (WINDOW_LENGTH / 2) as f64 / f64::from(self.sample_rate);
        AnalysisStep {
            seconds,
            levels: if silent { SoundLevels::default() } else { SoundLevels { volume, bass, middle, high } },
            silent,
            beat_seconds: is_beat.then(|| seconds - step_seconds - half_window_seconds),
            tempo: self.beats.tempo(),
            above_noise,
            loudness: SoundLevels { volume: unscaled[0], bass: unscaled[1], middle: unscaled[2], high: unscaled[3] },
            tone,
            onset: if silent { 0.0 } else { onset },
            bass_onset: growth[1],
            middle_onset: growth[2],
            high_onset: growth[3],
            graph: beat_step.graph,
            drums: if silent { 0.0 } else { drums },
            melody: if silent { 0.0 } else { melody },
            drum_onsets,
            drum_growth,
            own_level,
            own_onset,
            rule_ranges,
        }
    }

    fn compare_with_noise(&mut self, volume: f32, step_seconds: f64) -> f32 {
        let keep = |history: &mut VecDeque<f32>, value: f32, seconds: f64| {
            history.push_back(value);
            if history.len() as f64 > seconds / step_seconds {
                history.pop_front();
            }
        };
        keep(&mut self.recent_volumes, volume, NOISE_SECONDS);
        let quietest = self.recent_volumes.iter().copied().fold(f32::MAX, f32::min);
        self.noise = (self.noise * self.noise_growth).min(quietest);
        keep(&mut self.recent_above_noise, volume / self.noise.max(SILENCE), LOUDEST_SECONDS);
        self.recent_above_noise.iter().copied().fold(0.0, f32::max)
    }
}

/// A live-only 16-band spectrum. Song study keeps using `SoundAnalyzer` and its smaller FFT.
pub struct SpectrumAnalyzer {
    sample_rate: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    power_scale: f32,
    samples: Vec<f32>,
    scales: [LevelScale; 16],
    shown: [f32; 16],
}

impl SpectrumAnalyzer {
    const WINDOW_LENGTH: usize = 4096;
    const STEP_LENGTH: usize = 2048;
    const LOWEST_FREQUENCY: f32 = 40.0;
    const HIGHEST_FREQUENCY: f32 = 16000.0;

    pub fn new(sample_rate: u32) -> Self {
        let step_seconds = Self::STEP_LENGTH as f32 / sample_rate as f32;
        let window: Vec<f32> = (0..Self::WINDOW_LENGTH)
            .map(|position| 0.5 - 0.5 * (std::f32::consts::TAU * position as f32 / Self::WINDOW_LENGTH as f32).cos())
            .collect();
        let power_scale = 2.0 / (Self::WINDOW_LENGTH as f32 * window.iter().map(|weight| weight * weight).sum::<f32>());
        Self {
            sample_rate: sample_rate as f32,
            fft: FftPlanner::new().plan_fft_forward(Self::WINDOW_LENGTH),
            window,
            power_scale,
            samples: Vec::with_capacity(Self::WINDOW_LENGTH + Self::STEP_LENGTH),
            scales: std::array::from_fn(|_| LevelScale::new(step_seconds)),
            shown: [0.0; 16],
        }
    }

    pub fn push(&mut self, mono: &[f32], mut on_spectrum: impl FnMut([f32; 16])) {
        for &sample in mono {
            self.samples.push(if sample.is_finite() { sample } else { 0.0 });
            if self.samples.len() == Self::WINDOW_LENGTH {
                on_spectrum(self.analyze());
                self.samples.drain(..Self::STEP_LENGTH);
            }
        }
    }

    fn analyze(&mut self) -> [f32; 16] {
        let mut spectrum: Vec<Complex<f32>> = self.samples.iter().zip(&self.window)
            .map(|(sample, weight)| Complex::new(sample * weight, 0.0))
            .collect();
        self.fft.process(&mut spectrum);
        let bin_width = self.sample_rate / Self::WINDOW_LENGTH as f32;
        let band_edges: [f32; 17] = std::array::from_fn(|edge| {
            Self::LOWEST_FREQUENCY
                * (Self::HIGHEST_FREQUENCY / Self::LOWEST_FREQUENCY).powf(edge as f32 / 16.0)
        });
        let mut levels = [0.0; 16];
        for band in 0..16 {
            let power: f32 = spectrum[..Self::WINDOW_LENGTH / 2].iter().enumerate()
                .filter(|(bin, _)| (band_edges[band]..band_edges[band + 1]).contains(&(*bin as f32 * bin_width)))
                .map(|(_, value)| value.norm_sqr())
                .sum();
            levels[band] = (power * self.power_scale).sqrt();
            self.scales[band].peak = (self.scales[band].peak * self.scales[band].decay).max(levels[band]);
        }
        let loudest_peak = self.scales.iter().map(|scale| scale.peak).fold(0.0f32, f32::max);
        let step_seconds = Self::STEP_LENGTH as f32 / self.sample_rate;
        for band in 0..16 {
            let reference = self.scales[band].peak.max(loudest_peak * 0.05).max(SILENCE);
            let level = (levels[band] / reference).min(1.0);
            self.shown[band] = smooth_level(self.shown[band], level, step_seconds);
        }
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::beat_detection::{BeatSounds, HitDetector};

    const SAMPLE_RATE: u32 = 48000;

    /// Repeatable noise from -1 to 1.
    struct Noise(u32);

    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
            (self.0 >> 8) as f32 / (1 << 23) as f32 - 1.0
        }
    }

    /// Clicks with a low and a high tone, at this tempo and loudness, mixed with noise.
    fn clicks(beats_per_minute: f32, loudness: f32, noise_loudness: f32, seconds: f32) -> Vec<f32> {
        let mut noise = Noise(7);
        let beat_samples = 60.0 / beats_per_minute * SAMPLE_RATE as f32;
        (0..(seconds * SAMPLE_RATE as f32) as usize)
            .map(|position| {
                let since_click = (position as f32 % beat_samples) / SAMPLE_RATE as f32;
                let click = if since_click < 0.04 {
                    let tone = (since_click * 150.0 * std::f32::consts::TAU).sin() + 0.5 * (since_click * 2000.0 * std::f32::consts::TAU).sin();
                    tone * (1.0 - since_click / 0.04)
                } else {
                    0.0
                };
                loudness * click + noise_loudness * noise.next()
            })
            .collect()
    }

    struct Result {
        beat_seconds: Vec<f64>,
        tempo: Option<Tempo>,
        loudest_volume: f32,
        last_above_noise: f32,
    }

    fn analyze(sound: &[f32]) -> Result {
        let mut analyzer = SoundAnalyzer::new(SAMPLE_RATE);
        let mut result = Result { beat_seconds: Vec::new(), tempo: None, loudest_volume: 0.0, last_above_noise: 0.0 };
        // In uneven pieces, as a sound card delivers them
        for piece in sound.chunks(441) {
            analyzer.push(piece, |step| {
                result.beat_seconds.extend(step.beat_seconds);
                result.tempo = step.tempo;
                result.loudest_volume = result.loudest_volume.max(step.levels.volume);
                result.last_above_noise = step.above_noise;
            });
        }
        result
    }

    #[test]
    fn finds_beats_and_tempo_of_clicks_at_any_speed_and_loudness() {
        for beats_per_minute in [70.0, 95.0, 120.0, 140.0, 175.0] {
            for (loudness, noise_loudness) in [(0.9, 0.0), (0.01, 0.0), (0.5, 0.05), (0.02, 0.002)] {
                let case = format!("{beats_per_minute} BPM, loudness {loudness}, noise {noise_loudness}");
                let result = analyze(&clicks(beats_per_minute, loudness, noise_loudness, 20.0));
                let tempo = result.tempo.unwrap_or_else(|| panic!("no tempo at {case}"));
                assert!((tempo.beats_per_minute / beats_per_minute - 1.0).abs() < 0.02, "{tempo:?} at {case}");
                assert!(tempo.steady, "{case}");

                let beat_length = 60.0 / f64::from(beats_per_minute);
                let expected_count = (20.0 / beat_length).ceil() as usize;
                assert!(result.beat_seconds.len().abs_diff(expected_count) <= 1, "{} beats at {case}", result.beat_seconds.len());
                for beat in &result.beat_seconds {
                    let distance = (beat / beat_length).fract().min(1.0 - (beat / beat_length).fract()) * beat_length;
                    assert!(distance < 0.025, "a beat {distance} s away from a click at {case}");
                }
                assert!(result.loudest_volume > 0.9, "the meter only reaches {} at {case}", result.loudest_volume);
            }
        }
    }

    #[test]
    fn noise_alone_has_no_steady_tempo_and_silence_has_no_beats() {
        let noise = analyze(&clicks(120.0, 0.0, 0.3, 20.0));
        assert!(noise.tempo.is_none_or(|tempo| !tempo.steady), "{:?}", noise.tempo);

        let silence = analyze(&clicks(120.0, 0.0, 0.0001, 20.0));
        assert!(silence.beat_seconds.is_empty() && silence.tempo.is_none());
        assert_eq!(silence.loudest_volume, 0.0);
    }

    #[test]
    fn music_stands_out_from_steady_noise() {
        let noise = analyze(&clicks(120.0, 0.0, 0.05, 20.0));
        assert!(noise.last_above_noise < 1.6, "noise is {} times louder than itself", noise.last_above_noise);
        for (loudness, noise_loudness) in [(0.5, 0.05), (0.02, 0.0), (0.9, 0.0)] {
            let music = analyze(&clicks(120.0, loudness, noise_loudness, 20.0));
            assert!(music.last_above_noise > 4.0, "{} at loudness {loudness}", music.last_above_noise);
        }
    }

    fn percentile(values: &mut [f32], share: f32) -> f32 {
        values.sort_by(f32::total_cmp);
        values.get(((values.len() as f32 - 1.0) * share).round() as usize).copied().unwrap_or(0.0)
    }

    fn sine_wave(frequency: f32, seconds: f32, amplitude_at: impl Fn(f32) -> f32) -> Vec<f32> {
        let sample_count = (seconds * SAMPLE_RATE as f32) as usize;
        (0..sample_count)
            .map(|position| {
                let seconds = position as f32 / SAMPLE_RATE as f32;
                (seconds * frequency * std::f32::consts::TAU).sin() * amplitude_at(seconds)
            })
            .collect()
    }

    fn tones_and_volumes(sound: &[f32]) -> Vec<(f32, f32)> {
        let mut analyzer = SoundAnalyzer::new(SAMPLE_RATE);
        let mut measured = Vec::new();
        for piece in sound.chunks(441) {
            analyzer.push(piece, |step| {
                if !step.silent {
                    measured.push((step.tone, step.levels.volume));
                }
            });
        }
        measured
    }

    #[test]
    fn tone_is_low_for_a_deep_sound_and_high_for_a_bright_one() {
        let deep = tones_and_volumes(&sine_wave(100.0, 0.5, |_| 0.5));
        let bright = tones_and_volumes(&sine_wave(5000.0, 0.5, |_| 0.5));
        let deep_tone = deep.last().unwrap().0;
        let bright_tone = bright.last().unwrap().0;
        assert!(deep_tone < 0.4, "deep tone {deep_tone}");
        assert!(bright_tone > 0.6, "bright tone {bright_tone}");
        assert!(deep_tone + 0.3 < bright_tone);
    }

    #[test]
    fn varied_music_uses_most_of_the_volume_range() {
        let varied = sine_wave(440.0, 12.0, |seconds| if (seconds % 1.0) < 0.5 { 0.85 } else { 0.05 });
        let measured = tones_and_volumes(&varied);
        let mut volumes: Vec<f32> = measured.iter().skip(measured.len() / 3).map(|&(_, volume)| volume).collect();
        let low = percentile(&mut volumes, 0.1);
        let high = percentile(&mut volumes, 0.9);
        assert!(high - low > 0.6, "10% to 90% range is only {low} to {high}");
    }

    #[test]
    fn a_steady_tone_or_steady_noise_does_not_jump_around() {
        let steady_tone = tones_and_volumes(&sine_wave(440.0, 8.0, |_| 0.5));
        let volumes: Vec<f32> = steady_tone.iter().skip(steady_tone.len() / 4).map(|&(_, volume)| volume).collect();
        let range = volumes.iter().copied().fold(f32::MIN, f32::max) - volumes.iter().copied().fold(f32::MAX, f32::min);
        assert!(range < 0.15, "steady tone volume moved over {range}");

        let steady_noise = clicks(120.0, 0.0, 0.2, 8.0);
        let measured = tones_and_volumes(&steady_noise);
        let volumes: Vec<f32> = measured.iter().skip(measured.len() / 4).map(|&(_, volume)| volume).collect();
        let range = volumes.iter().copied().fold(f32::MIN, f32::max) - volumes.iter().copied().fold(f32::MAX, f32::min);
        assert!(range < 0.2, "steady noise volume moved over {range}");
    }


    #[test]
    fn smoothed_and_stretched_volume_uses_most_of_its_range_and_stays_steady() {
        let varied = sine_wave(440.0, 12.0, |seconds| if (seconds % 1.0) < 0.5 { 0.85 } else { 0.05 });
        let measured = tones_and_volumes(&varied);
        let mut volumes: Vec<f32> = measured.iter().skip(measured.len() / 3).map(|&(_, volume)| volume).collect();
        let low = percentile(&mut volumes, 0.1);
        let high = percentile(&mut volumes, 0.9);
        assert!(high > 0.85, "the louder half only reaches {high}");
        assert!(low < 0.25, "the quieter half only falls to {low}");
        assert!(high - low > 0.7, "10% to 90% range is only {low} to {high}");

        for steady in [sine_wave(440.0, 8.0, |_| 0.5), clicks(120.0, 0.0, 0.2, 8.0)] {
            let measured = tones_and_volumes(&steady);
            let volumes: Vec<f32> = measured.iter().skip(measured.len() / 4).map(|&(_, volume)| volume).collect();
            let range = volumes.iter().copied().fold(f32::MIN, f32::max) - volumes.iter().copied().fold(f32::MAX, f32::min);
            assert!(range < 0.15, "a steady sound stayed over {range}");
        }
    }

    #[test]
    fn the_volume_range_has_no_jump_where_the_minimum_begins() {
        let mut just_below = RecentRange::new(0.01, RECENT_RANGE_SECONDS);
        just_below.values.extend([1.0, 0.701]);
        let mut just_above = RecentRange::new(0.01, RECENT_RANGE_SECONDS);
        just_above.values.extend([1.0, 0.699]);
        let at_below = just_below.stretched_volume(0.705);
        let at_above = just_above.stretched_volume(0.705);
        assert!((at_below - at_above).abs() < 0.02, "{at_below} against {at_above} across the minimum range");
        // A steady high sound stays near the top instead of jumping between the ends
        let mut steady = RecentRange::new(0.01, RECENT_RANGE_SECONDS);
        assert!(steady.stretched_volume(0.98) > 0.9);
        assert!(steady.stretched_volume(0.99) > 0.9);
    }

    #[test]
    fn a_set_beat_line_takes_effect_while_the_analyzer_runs() {
        let sound = clicks(120.0, 0.6, 0.0, 14.0);
        let mut analyzer = SoundAnalyzer::new(SAMPLE_RATE);
        let mut beat_times = Vec::new();
        let custom = |threshold, shortest_gap_milliseconds| Some(BeatLine {
            threshold, shortest_gap_milliseconds, sounds: BeatSounds::All,
        });
        for (number, piece) in sound.chunks(441).enumerate() {
            let seconds = (number * 441) as f64 / f64::from(SAMPLE_RATE);
            if (5.1..5.2).contains(&seconds) {
                analyzer.set_beat_line(custom(12.0, 2000));
            }
            if (9.1..9.2).contains(&seconds) {
                analyzer.set_beat_line(custom(1.5, 400));
            }
            analyzer.push(piece, |step| {
                if let Some(beat_seconds) = step.beat_seconds {
                    beat_times.push(beat_seconds);
                }
            });
        }
        let before = beat_times.iter().filter(|&&time| time < 5.1).count();
        let during = beat_times.iter().filter(|&&time| time >= 5.2 && time < 9.1).count();
        let after = beat_times.iter().filter(|&&time| time >= 9.2).count();
        assert!(before >= 6, "automatic heard {before} beats before the change");
        assert!(during <= 1, "the high line still heard {during} beats");
        assert!(during * 3 < before, "the high line did not cut the beats");
        assert!(after >= 5, "the lower line heard {after} beats after the change");
    }

    #[test]
    fn damaged_samples_are_ignored() {
        let mut sound = clicks(120.0, 0.5, 0.0, 10.0);
        sound.iter_mut().step_by(100).for_each(|sample| *sample = f32::NAN);
        sound.iter_mut().skip(50).step_by(100).for_each(|sample| *sample = f32::INFINITY);
        let result = analyze(&sound);
        assert!(result.tempo.is_some_and(|tempo| (tempo.beats_per_minute - 120.0).abs() < 2.4));
    }

    fn spectrum_of(frequency: f32, amplitude: f32) -> [f32; 16] {
        spectrum_of_tones(&[(frequency, amplitude)])
    }

    fn spectrum_of_tones(tones: &[(f32, f32)]) -> [f32; 16] {
        let sample_count = (0.5 * SAMPLE_RATE as f32) as usize;
        let sound: Vec<f32> = (0..sample_count).map(|position| {
            let seconds = position as f32 / SAMPLE_RATE as f32;
            tones.iter().map(|(frequency, amplitude)| (seconds * frequency * std::f32::consts::TAU).sin() * amplitude).sum()
        }).collect();
        let mut analyzer = SpectrumAnalyzer::new(SAMPLE_RATE);
        let mut result = [0.0; 16];
        for piece in sound.chunks(441) {
            analyzer.push(piece, |spectrum| result = spectrum);
        }
        result
    }

    fn frequency_clicks(frequencies: &[f32], spacing_seconds: f64, click_seconds: f64, seconds: f64) -> Vec<f32> {
        let sample_count = (seconds * f64::from(SAMPLE_RATE)) as usize;
        let mut sound = vec![0.0; sample_count];
        let click_samples = (click_seconds * SAMPLE_RATE as f64) as usize;
        for (number, &frequency) in frequencies.iter().enumerate() {
            let start = ((0.2 + number as f64 * spacing_seconds) * SAMPLE_RATE as f64) as usize;
            for offset in 0..click_samples.min(sample_count.saturating_sub(start)) {
                let t = offset as f32 / SAMPLE_RATE as f32;
                let envelope = (std::f32::consts::PI * offset as f32 / click_samples as f32).sin().powi(2);
                sound[start + offset] += 0.8 * envelope * (t * frequency * std::f32::consts::TAU).sin();
            }
        }
        sound
    }

    fn detected_hits(sound: &[f32], threshold: f32) -> [[usize; 3]; 2] {
        let mut counts = [[0usize; 3]; 2];
        for (case, beat_line) in [None, Some(BeatLine { threshold: 8.0, shortest_gap_milliseconds: 1500, sounds: BeatSounds::High })].into_iter().enumerate() {
            let mut analyzer = SoundAnalyzer::new(SAMPLE_RATE);
            analyzer.set_beat_line(beat_line);
            let mut detector = HitDetector::new(STEP_LENGTH as f64 / f64::from(SAMPLE_RATE));
            for piece in sound.chunks(441) {
                analyzer.push(piece, |step| {
                    for (band, hit) in detector.add([step.bass_onset, step.middle_onset, step.high_onset], step.seconds, threshold, 0.15).into_iter().enumerate() {
                        counts[case][band] += usize::from(hit.is_some());
                    }
                });
            }
        }
        counts
    }

    #[test]
    fn alternating_tone_clicks_only_hit_their_own_range_and_my_line_does_not_change_them() {
        let sound = frequency_clicks(&[100.0, 800.0, 6000.0, 100.0, 800.0, 6000.0, 100.0], 0.4, 0.05, 3.5);
        let counts = detected_hits(&sound, 3.0);
        assert_eq!(counts[0], counts[1], "My line changed the range hits");
        assert_eq!(counts[0], [3, 2, 2], "{counts:?}");
    }

    #[test]
    fn a_higher_hit_threshold_gives_fewer_hits() {
        let sound = frequency_clicks(&[100.0; 10], 0.16, 0.05, 2.2);
        let low = detected_hits(&sound, 1.5)[0][0];
        let high = detected_hits(&sound, 12.0)[0][0];
        assert!(low > high, "threshold 1.5 heard {low}, threshold 12 heard {high}");
    }

    #[test]
    fn live_spectrum_places_tones_in_logarithmic_bands_without_boosting_empty_bands() {
        for (frequency, expected_band) in [(60.0, 1), (440.0, 6), (8000.0, 14)] {
            let spectrum = spectrum_of(frequency, 0.5);
            let strongest = spectrum.iter().enumerate().max_by(|first, second| first.1.total_cmp(second.1)).unwrap().0;
            assert_eq!(strongest, expected_band, "{frequency} Hz: {spectrum:?}");
        }
        let mixed = spectrum_of_tones(&[(60.0, 0.001), (8000.0, 0.5)]);
        assert!(mixed[1] < 0.1, "an almost empty band was boosted: {mixed:?}");
        assert!(mixed[14] > 0.9);
    }

    fn steady_tone_with_clicks(seconds: f32, beat_seconds: f32) -> Vec<f32> {
        let sample_count = (seconds * SAMPLE_RATE as f32) as usize;
        (0..sample_count).map(|position| {
            let time = position as f32 / SAMPLE_RATE as f32;
            let tone = 0.3 * (time * 440.0 * std::f32::consts::TAU).sin();
            let since_click = time % beat_seconds;
            let click = if since_click < 0.02 {
                0.9 * (1.0 - since_click / 0.02)
                    * ((since_click * 150.0 * std::f32::consts::TAU).sin()
                        + 0.5 * (since_click * 3000.0 * std::f32::consts::TAU).sin())
            } else {
                0.0
            };
            tone + click
        }).collect()
    }

    fn pitched_note_changes(seconds: f32, note_seconds: f32) -> Vec<f32> {
        let sample_count = (seconds * SAMPLE_RATE as f32) as usize;
        let frequencies = [220.0f32, 330.0, 440.0, 550.0, 660.0];
        (0..sample_count).map(|position| {
            let time = position as f32 / SAMPLE_RATE as f32;
            let note_number = (time / note_seconds) as usize;
            let frequency = frequencies[note_number % frequencies.len()];
            let within = time % note_seconds;
            let attack = (within / 0.12).min(1.0);
            let release = ((note_seconds - within) / 0.12).min(1.0);
            let envelope = 0.5 - 0.5 * (std::f32::consts::PI * attack.min(release)).cos();
            0.55 * envelope * (within * frequency * std::f32::consts::TAU).sin()
        }).collect()
    }

    fn steps_of(sound: &[f32], drum_beats: bool) -> Vec<AnalysisStep> {
        let mut analyzer = SoundAnalyzer::new(SAMPLE_RATE);
        analyzer.set_drum_beats(drum_beats);
        let mut steps = Vec::new();
        for piece in sound.chunks(441) {
            analyzer.push(piece, |step| steps.push(step));
        }
        steps
    }

    #[test]
    fn hpss_puts_clicks_in_the_drums_and_keeps_a_steady_tone_in_the_melody() {
        let sound = steady_tone_with_clicks(4.0, 0.5);
        let steps = steps_of(&sound, false);
        let played: Vec<&AnalysisStep> = steps.iter().filter(|step| step.seconds >= 1.0).collect();
        assert!(!played.is_empty());
        let melody_min = played.iter().map(|step| step.melody).fold(f32::MAX, f32::min);
        let melody_mean = played.iter().map(|step| step.melody).sum::<f32>() / played.len() as f32;
        assert!(melody_mean > 0.55, "steady tone melody mean {melody_mean}, min {melody_min}");

        let mut on_click_drums = Vec::new();
        let mut between_clicks_drums = Vec::new();
        for step in &played {
            let since_click = step.seconds % 0.5;
            if since_click < 0.15 || since_click > 0.35 {
                on_click_drums.push(step.drums);
            } else {
                between_clicks_drums.push(step.drums);
            }
        }
        let peak = on_click_drums.iter().copied().fold(0.0f32, f32::max);
        let quiet = between_clicks_drums.iter().copied().fold(f32::MAX, f32::min);
        assert!(peak > 0.5, "drum level never peaked on the clicks: {peak}");
        assert!(peak > quiet + 0.3, "drum peak {peak} against quiet {quiet}");
        assert!(melody_min > 0.35, "melody dipped to {melody_min}");
    }

    #[test]
    fn drum_beats_still_find_clicks_with_a_tone_and_ignore_pitched_note_changes() {
        let clicks = steady_tone_with_clicks(6.0, 0.5);
        let off_beats: Vec<f64> = steps_of(&clicks, false).into_iter().filter_map(|step| step.beat_seconds).collect();
        let on_beats: Vec<f64> = steps_of(&clicks, true).into_iter().filter_map(|step| step.beat_seconds).collect();
        assert!(off_beats.len() >= 6, "off heard {} beats", off_beats.len());
        assert!(on_beats.len() >= 5, "drum-only heard {} beats", on_beats.len());

        let notes = pitched_note_changes(6.0, 0.5);
        let pitched_off: Vec<f64> = steps_of(&notes, false).into_iter().filter_map(|step| step.beat_seconds).collect();
        let pitched_on: Vec<f64> = steps_of(&notes, true).into_iter().filter_map(|step| step.beat_seconds).collect();
        assert!(pitched_off.len() >= 4, "off heard only {} note-change beats", pitched_off.len());
        assert!(pitched_on.len() < pitched_off.len(),
            "drum-only heard {} against {} pitched note-change beats", pitched_on.len(), pitched_off.len());
    }

    #[test]
    fn drum_beats_off_keeps_the_old_beats_and_hit_onsets() {
        let sound = steady_tone_with_clicks(4.0, 0.4);
        let default_steps = steps_of(&sound, false);
        let mut analyzer = SoundAnalyzer::new(SAMPLE_RATE);
        let mut explicit_off = Vec::new();
        for piece in sound.chunks(441) {
            analyzer.push(piece, |step| explicit_off.push(step));
        }
        assert_eq!(default_steps.len(), explicit_off.len());
        for (first, second) in default_steps.iter().zip(&explicit_off) {
            assert_eq!(first.beat_seconds, second.beat_seconds);
            assert_eq!(first.tempo, second.tempo);
            assert_eq!(first.onset.to_bits(), second.onset.to_bits());
            assert_eq!(first.bass_onset.to_bits(), second.bass_onset.to_bits());
            assert_eq!(first.middle_onset.to_bits(), second.middle_onset.to_bits());
            assert_eq!(first.high_onset.to_bits(), second.high_onset.to_bits());
            assert_eq!(first.graph, second.graph);
            assert_eq!(first.levels, second.levels);
        }
        let hits = |steps: &[AnalysisStep]| {
            let mut detector = HitDetector::new(STEP_LENGTH as f64 / f64::from(SAMPLE_RATE));
            let mut found = [[0usize; 3]; 1];
            for step in steps {
                for (band, hit) in detector.add(
                    [step.bass_onset, step.middle_onset, step.high_onset], step.seconds, 3.0, 0.15,
                ).into_iter().enumerate() {
                    found[0][band] += usize::from(hit.is_some());
                }
            }
            found
        };
        assert_eq!(hits(&default_steps), hits(&explicit_off));
    }
}
