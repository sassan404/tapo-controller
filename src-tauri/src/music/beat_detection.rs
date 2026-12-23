use std::collections::VecDeque;
use serde::{Deserialize, Serialize};

/// The fastest and slowest tempo that is looked for, in beats per minute.
const FASTEST_TEMPO: f32 = 200.0;
const SLOWEST_TEMPO: f32 = 60.0;
const SHORTEST_BEAT_SECONDS: f64 = 0.25;
/// How far back the threshold for a beat looks.
const THRESHOLD_SECONDS: f64 = 2.0;
/// How far back the tempo looks.
const TEMPO_SECONDS: f64 = 8.0;
const TEMPO_UPDATE_SECONDS: f64 = 0.25;
/// A shorter beat wins when its pattern is almost as strong, as every other beat repeats as well.
const SHORTER_BEAT_PREFERENCE: f32 = 0.8;
/// How strongly the pattern has to repeat, compared with the onsets themselves, for a steady tempo.
const STEADY_STRENGTH: f32 = 0.25;
/// How much the last tempos may differ for a steady tempo.
const STEADY_DIFFERENCE: f32 = 0.03;

pub const LOWEST_THRESHOLD: f32 = 1.5;
pub const HIGHEST_THRESHOLD: f32 = 12.0;
pub const LOWEST_SHORTEST_GAP_MILLISECONDS: u16 = 400;
pub const HIGHEST_SHORTEST_GAP_MILLISECONDS: u16 = 2000;
const HIT_LOOKBACK_SECONDS: f64 = 2.0;

/// What the automatic line needs at the lowest, middle and highest sensitivity: how many times the
/// recent average, and which share of the strongest recent growth.
const AUTOMATIC_LINE: [(f32, f32); 3] = [(2.5, 0.8), (2.0, 0.3), (1.5, 0.12)];
/// A beat that only counts with more sensitivity fills a gap, and does not come between two beats.
const SOFT_BEAT_GAP: f64 = 0.75;

fn default_threshold() -> f32 { 2.0 }
fn default_shortest_gap_milliseconds() -> u16 { 400 }

/// Which growth a beat is looked for in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BeatSounds {
    #[default]
    All,
    Bass,
    Middle,
    High,
}

impl BeatSounds {
    /// The index in the four growth values, all first.
    pub fn index(self) -> usize {
        match self {
            BeatSounds::All => 0,
            BeatSounds::Bass => 1,
            BeatSounds::Middle => 2,
            BeatSounds::High => 3,
        }
    }
}

/// A beat line that the user sets, instead of the automatic one.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct BeatLine {
    /// How many times the recent average a hit has to be.
    #[serde(default = "default_threshold")]
    pub threshold: f32,
    /// At least this long after the last beat.
    #[serde(default = "default_shortest_gap_milliseconds")]
    pub shortest_gap_milliseconds: u16,
    /// What is measured.
    #[serde(default)]
    pub sounds: BeatSounds,
}

impl Default for BeatLine {
    fn default() -> Self {
        Self { threshold: default_threshold(), shortest_gap_milliseconds: default_shortest_gap_milliseconds(), sounds: BeatSounds::All }
    }
}

impl BeatLine {
    pub fn corrected(self) -> Self {
        let threshold = if self.threshold.is_finite() {
            (self.threshold.clamp(LOWEST_THRESHOLD, HIGHEST_THRESHOLD) * 10.0).round() / 10.0
        } else {
            default_threshold()
        };
        Self {
            threshold,
            shortest_gap_milliseconds: self.shortest_gap_milliseconds.clamp(LOWEST_SHORTEST_GAP_MILLISECONDS, HIGHEST_SHORTEST_GAP_MILLISECONDS),
            sounds: self.sounds,
        }
    }
}

/// One step of the live beat graph. All three values belong to the same step.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct GraphStep {
    /// How many times the recent average the growth was.
    pub strength: f32,
    /// The strength the step needed to be a beat.
    pub needed: f32,
    pub is_beat: bool,
}

/// This step's beat and the graph step of the one before, which is known now.
pub struct BeatStep {
    pub is_beat: bool,
    pub graph: GraphStep,
}

/// Finds beats and the tempo in the onset strength, which is how suddenly the sound grew.
pub struct BeatDetector {
    step_seconds: f64,
    /// The recent growth of all sounds, the newest last, for the tempo and the automatic line.
    recent_onsets: VecDeque<f32>,
    /// The recent growth of the bass, middle and high ranges, the newest last.
    recent_band_onsets: [VecDeque<f32>; 3],
    /// The growth of the last step and the one before, for all sounds and the three ranges.
    last_onsets: [[f32; 2]; 4],
    last_beat_seconds: f64,
    seconds_since_tempo: f64,
    /// The newest last.
    tempos: VecDeque<f32>,
    /// The times average and the share of the strongest that a beat needs.
    automatic_line: (f32, f32),
}

/// Looks for bass, middle and high hits without estimating another tempo.
pub struct HitDetector {
    step_seconds: f64,
    histories: [VecDeque<f32>; 3],
    last_onsets: [[f32; 2]; 3],
    last_hit_seconds: [f64; 3],
    graph: [GraphStep; 3],
}

/// Whether the middle value is a local peak, shared by beat and range-hit detection.
pub fn is_local_peak(before: f32, value: f32, after: f32) -> bool {
    value > before && value >= after
}

impl HitDetector {
    pub fn new(step_seconds: f64) -> Self {
        Self {
            step_seconds,
            histories: std::array::from_fn(|_| VecDeque::new()),
            last_onsets: [[0.0; 2]; 3],
            last_hit_seconds: [f64::MIN; 3],
            graph: [GraphStep::default(); 3],
        }
    }

    /// How the graph shows the step before the last one, which is known now.
    pub fn graph(&self) -> [GraphStep; 3] {
        self.graph
    }

    /// Returns the times of newly found bass, middle and high hits. `seconds` is the end of this
    /// analysis step.
    pub fn add(&mut self, onsets: [f32; 3], seconds: f64, threshold: f32, shortest_gap_seconds: f64) -> [Option<f64>; 3] {
        // FFT window leakage leaves tiny peaks in other ranges; ignore those next to a real hit.
        let recent_loudest = (0..3).map(|band| self.recent_loudest(band, onsets[band])).fold(0.0f32, f32::max);
        self.find(onsets, seconds, [threshold; 3], shortest_gap_seconds, [recent_loudest * 0.01; 3])
    }

    /// The same for three drums with a threshold each, which are only compared with themselves.
    pub fn add_drums(&mut self, onsets: [f32; 3], seconds: f64, thresholds: [f32; 3], shortest_gap_seconds: f64, smallest_shares: [f32; 3]) -> [Option<f64>; 3] {
        let smallest = std::array::from_fn(|drum| self.recent_loudest(drum, onsets[drum]) * smallest_shares[drum]);
        self.find(onsets, seconds, thresholds, shortest_gap_seconds, smallest)
    }

    fn recent_loudest(&self, band: usize, newest: f32) -> f32 {
        self.histories[band].iter().copied().fold(newest.max(self.last_onsets[band][1]), f32::max)
    }

    fn find(&mut self, onsets: [f32; 3], seconds: f64, thresholds: [f32; 3], shortest_gap_seconds: f64, smallest: [f32; 3]) -> [Option<f64>; 3] {
        let keep = (HIT_LOOKBACK_SECONDS / self.step_seconds).round().max(1.0) as usize;
        let mut hits = [None; 3];
        for band in 0..3 {
            let [before, value] = self.last_onsets[band];
            let threshold = if thresholds[band].is_finite() { thresholds[band].clamp(1.5, 12.0) } else { 3.0 };
            let history = &mut self.histories[band];
            let average = history.iter().sum::<f32>() / history.len().max(1) as f32;
            let hit_seconds = seconds - self.step_seconds;
            if is_local_peak(before, value, onsets[band])
                && value > threshold * average
                && value >= smallest[band]
                && hit_seconds - self.last_hit_seconds[band] >= shortest_gap_seconds - 1e-9
            {
                self.last_hit_seconds[band] = hit_seconds;
                hits[band] = Some(hit_seconds);
            }
            let times_average = |value: f32| if average > 0.0 { (value / average * 100.0).round() / 100.0 } else { 0.0 };
            self.graph[band] = GraphStep {
                strength: times_average(value),
                needed: threshold.max(times_average(smallest[band])),
                is_beat: hits[band].is_some(),
            };
            self.last_onsets[band] = [value, onsets[band]];
            history.push_back(onsets[band]);
            if history.len() > keep {
                history.pop_front();
            }
        }
        hits
    }
}

pub enum BeatLength {
    /// Too few onsets to tell.
    TooShort,
    /// The onsets do not repeat clearly.
    Unclear,
    /// In seconds.
    Clear(f64),
}

/// Finds the beat length at which onsets, one per step, repeat most clearly.
pub fn strongest_beat_length(onsets: &[f32], step_seconds: f64) -> BeatLength {
    let shortest_lag = (60.0 / FASTEST_TEMPO as f64 / step_seconds).floor() as usize;
    let longest_lag = (60.0 / SLOWEST_TEMPO as f64 / step_seconds).ceil() as usize;
    if onsets.len() < 2 * longest_lag || shortest_lag < 2 {
        return BeatLength::TooShort;
    }
    let average = onsets.iter().sum::<f32>() / onsets.len() as f32;
    // Over three steps, as a beat can fall between two of them
    let onsets: Vec<f32> = onsets.windows(3).map(|three| three.iter().sum::<f32>() / 3.0 - average).collect();
    let similarity = |lag: usize| {
        onsets.iter().zip(&onsets[lag..]).map(|(first, second)| first * second).sum::<f32>() / (onsets.len() - lag) as f32
    };
    let similarities: Vec<f32> = (0..=longest_lag + 1).map(similarity).collect();
    let Some(mut best_lag) = (shortest_lag..=longest_lag)
        .max_by(|&first, &second| similarities[first].total_cmp(&similarities[second])) else { return BeatLength::Unclear };
    for divisor in [2, 3] {
        let shorter_lag = (best_lag as f32 / divisor as f32).round() as usize;
        let shorter_best = (shorter_lag.saturating_sub(1)..=shorter_lag + 1)
            .filter(|&lag| lag >= shortest_lag)
            .max_by(|&first, &second| similarities[first].total_cmp(&similarities[second]));
        if let Some(lag) = shorter_best.filter(|&lag| similarities[lag] >= SHORTER_BEAT_PREFERENCE * similarities[best_lag]) {
            best_lag = lag;
            break;
        }
    }
    if !(similarities[best_lag] >= STEADY_STRENGTH * similarities[0]) {
        return BeatLength::Unclear;
    }

    // Between two steps, from a parabola through the neighbors
    let (before, at, after) = (similarities[best_lag - 1], similarities[best_lag], similarities[best_lag + 1]);
    let curvature = before - 2.0 * at + after;
    let shift = if curvature < 0.0 { (0.5 * (before - after) / curvature).clamp(-0.5, 0.5) } else { 0.0 };
    BeatLength::Clear((best_lag as f64 + f64::from(shift)) * step_seconds)
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Tempo {
    pub beats_per_minute: f32,
    pub steady: bool,
}

impl BeatDetector {
    pub fn new(step_seconds: f64) -> Self {
        Self {
            step_seconds,
            recent_onsets: VecDeque::new(),
            recent_band_onsets: std::array::from_fn(|_| VecDeque::new()),
            last_onsets: [[0.0; 2]; 4],
            last_beat_seconds: f64::MIN,
            seconds_since_tempo: 0.0,
            tempos: VecDeque::new(),
            automatic_line: AUTOMATIC_LINE[1],
        }
    }

    /// From 0 (only strong beats) to 1 (soft ones too). It does not change the tempo.
    pub fn set_sensitivity(&mut self, sensitivity: f32) {
        let [strict, usual, soft] = AUTOMATIC_LINE;
        let (end, share) = if sensitivity < 0.5 { (strict, 1.0 - 2.0 * sensitivity) } else { (soft, 2.0 * sensitivity - 1.0) };
        let share = if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 };
        self.automatic_line = (usual.0 + (end.0 - usual.0) * share, usual.1 + (end.1 - usual.1) * share);
    }

    /// The shortest time to a beat that the usual line would leave out.
    fn soft_beat_gap(&self) -> f64 {
        self.tempo().filter(|tempo| tempo.steady)
            .map_or(SHORTEST_BEAT_SECONDS, |tempo| (SOFT_BEAT_GAP * 60.0 / f64::from(tempo.beats_per_minute)).max(SHORTEST_BEAT_SECONDS))
    }

    fn steps(&self, seconds: f64) -> usize {
        (seconds / self.step_seconds).round() as usize
    }

    /// Returns whether the step before this one was a beat. `onsets` are this step's growth for
    /// all sounds, bass, middle and high. `seconds` is when this step ends.
    pub fn add(&mut self, onsets: [f32; 4], seconds: f64, beat_line: Option<BeatLine>) -> BeatStep {
        let beat_line = beat_line.map(BeatLine::corrected);
        let selected = beat_line.map_or(0, |line| line.sounds.index());
        let [before_last, last] = self.last_onsets[selected];
        let following = onsets[selected];
        for sound in 0..4 {
            self.last_onsets[sound] = [self.last_onsets[sound][1], onsets[sound]];
        }

        let threshold_steps = self.steps(THRESHOLD_SECONDS);
        let (sum, strongest, count) = if selected == 0 {
            let (sum, strongest, count) = self.recent_onsets.iter().rev().take(threshold_steps)
                .fold((0.0, 0.0f32, 0usize), |(sum, strongest, count), &value| (sum + value, strongest.max(value), count + 1));
            (sum, strongest, count)
        } else {
            let history = &self.recent_band_onsets[selected - 1];
            history.iter().rev().take(threshold_steps)
                .fold((0.0, 0.0f32, 0usize), |(sum, strongest, count), &value| (sum + value, strongest.max(value), count + 1))
        };
        // The automatic line keeps its fixed two-second divisor; a set line uses what was heard so far.
        let divisor = if beat_line.is_some() { count.max(1) } else { threshold_steps };
        let average = sum / divisor as f32;
        let strength = if average > 0.0 { last / average } else { 0.0 };
        let (times_average, share_of_strongest) = self.automatic_line;
        let needed = match beat_line {
            Some(line) => line.threshold,
            None => if average > 0.0 { times_average.max(share_of_strongest * strongest / average) } else { times_average },
        };
        let is_peak = is_local_peak(before_last, last, following);
        let beat_seconds = seconds - self.step_seconds;
        // A hit is spread differently over the steps each time, so strong ones are compared whole
        let is_strong_enough = share_of_strongest <= AUTOMATIC_LINE[1].1 || beat_line.is_some() || !is_peak || {
            let recent: Vec<f32> = self.recent_onsets.iter().rev().take(threshold_steps).copied().collect();
            let strongest_hit = recent.windows(3).map(|steps| steps.iter().sum::<f32>()).fold(0.0f32, f32::max);
            before_last + last + following > share_of_strongest * strongest_hit
        };
        let is_beat = match beat_line {
            Some(line) => is_peak
                && last > line.threshold * average
                && beat_seconds - self.last_beat_seconds >= f64::from(line.shortest_gap_milliseconds) / 1000.0,
            None => is_peak
                && last > times_average * average && last > share_of_strongest.min(AUTOMATIC_LINE[1].1) * strongest && is_strong_enough
                && beat_seconds - self.last_beat_seconds >= if last > AUTOMATIC_LINE[1].0 * average && last > AUTOMATIC_LINE[1].1 * strongest {
                    SHORTEST_BEAT_SECONDS
                } else {
                    self.soft_beat_gap()
                },
        };
        if is_beat {
            self.last_beat_seconds = beat_seconds;
        }

        self.recent_onsets.push_back(onsets[0]);
        if self.recent_onsets.len() > self.steps(TEMPO_SECONDS) {
            self.recent_onsets.pop_front();
        }
        for band in 0..3 {
            let history = &mut self.recent_band_onsets[band];
            history.push_back(onsets[band + 1]);
            if history.len() > threshold_steps {
                history.pop_front();
            }
        }
        self.seconds_since_tempo += self.step_seconds;
        if self.seconds_since_tempo >= TEMPO_UPDATE_SECONDS {
            self.seconds_since_tempo = 0.0;
            self.update_tempo();
        }
        BeatStep { is_beat, graph: GraphStep { strength, needed, is_beat } }
    }

    /// Clears the tempo, for example in silence.
    pub fn forget_tempo(&mut self) {
        self.tempos.clear();
    }

    pub fn tempo(&self) -> Option<Tempo> {
        let &beats_per_minute = self.tempos.back()?;
        let steady = self.tempos.len() >= 3
            && self.tempos.iter().all(|tempo| (tempo / beats_per_minute - 1.0).abs() <= STEADY_DIFFERENCE);
        Some(Tempo { beats_per_minute, steady })
    }

    fn update_tempo(&mut self) {
        let onsets: Vec<f32> = self.recent_onsets.iter().copied().collect();
        match strongest_beat_length(&onsets, self.step_seconds) {
            BeatLength::TooShort => {}
            BeatLength::Unclear => self.forget_tempo(),
            BeatLength::Clear(beat_seconds) => {
                self.tempos.push_back(60.0 / beat_seconds as f32);
                if self.tempos.len() > 3 {
                    self.tempos.pop_front();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(threshold: f32, sounds: BeatSounds) -> Option<BeatLine> {
        Some(BeatLine { threshold, shortest_gap_milliseconds: 400, sounds })
    }

    fn feed(detector: &mut BeatDetector, onsets: &[[f32; 4]], beat_line: Option<BeatLine>) -> Vec<BeatStep> {
        let step_seconds = detector.step_seconds;
        onsets.iter().enumerate()
            .map(|(number, &onsets)| detector.add(onsets, number as f64 * step_seconds + step_seconds, beat_line))
            .collect()
    }

    /// 20 steps per second, a steady background and hits at chosen steps.
    fn background_and_hits(steps: usize, hits: &[(usize, f32)]) -> Vec<[f32; 4]> {
        (0..steps).map(|step| {
            let growth = hits.iter().find(|&&(at, _)| at == step).map_or(0.1, |&(_, value)| value);
            [growth; 4]
        }).collect()
    }

    fn beat_steps(steps: &[BeatStep]) -> Vec<usize> {
        steps.iter().enumerate().filter(|(_, step)| step.is_beat).map(|(number, _)| number).collect()
    }

    #[test]
    fn sensitivity_leaves_out_weaker_beats_or_adds_soft_ones() {
        // Strong and weaker hits in turn, then only very soft ones
        let hits: Vec<(usize, f32)> = (2..12).map(|number| (number * 10, if number % 2 == 0 { 1.0 } else { 0.6 }))
            .chain((12..16).map(|number| (number * 10, 0.24)))
            .collect();
        let sound = background_and_hits(170, &hits);
        let beats_at = |sensitivity: f32| -> Vec<usize> {
            let mut detector = BeatDetector::new(0.05);
            detector.set_sensitivity(sensitivity);
            beat_steps(&feed(&mut detector, &sound, None)).into_iter().filter(|&step| step > 35).map(|step| step - 1).collect()
        };
        assert_eq!(beats_at(0.5), beat_steps(&feed(&mut BeatDetector::new(0.05), &sound, None)).into_iter()
            .filter(|&step| step > 35).map(|step| step - 1).collect::<Vec<usize>>(), "the middle is how it always was");
        assert!(beats_at(0.0).iter().all(|step| step % 20 == 0) && beats_at(0.0).len() >= 4, "{:?}", beats_at(0.0));
        assert!(beats_at(0.5).len() > beats_at(0.0).len() && beats_at(1.0).len() > beats_at(0.5).len(),
            "{:?} {:?} {:?}", beats_at(0.0), beats_at(0.5), beats_at(1.0));
        assert!(beats_at(1.0).iter().all(|step| step % 10 == 0), "{:?}", beats_at(1.0));
    }

    #[test]
    fn a_higher_line_gives_fewer_beats_and_weak_hits_between_strong_ones_are_left_out() {
        let hits: Vec<(usize, f32)> = vec![(20, 1.0), (32, 0.35), (44, 1.0), (56, 0.35), (68, 1.0)];
        let sound = background_and_hits(80, &hits);
        let mut low = BeatDetector::new(0.05);
        let low_beats: Vec<usize> = beat_steps(&feed(&mut low, &sound, line(2.0, BeatSounds::All))).into_iter().filter(|&step| step > 5).collect();
        let mut high = BeatDetector::new(0.05);
        let high_beats: Vec<usize> = beat_steps(&feed(&mut high, &sound, line(4.0, BeatSounds::All))).into_iter().filter(|&step| step > 5).collect();
        assert!(!low_beats.is_empty() && high_beats.len() < low_beats.len(), "low {low_beats:?}, high {high_beats:?}");
        assert!(high_beats.len() >= 2, "the strong hits should still count: {high_beats:?}");
        // The weak hits between the strong ones do not count above the higher line
        for &beat in &high_beats {
            assert_ne!(beat, 33, "weak hit at step 32 counted above the higher line");
        }
        for &beat in &low_beats {
            assert!(hits.iter().any(|&(at, _)| at + 1 == beat), "beat at step {beat} is not a hit");
        }
    }

    #[test]
    fn the_shortest_gap_is_kept() {
        let sound = background_and_hits(50, &[(5, 1.0), (9, 1.0), (20, 1.0), (29, 1.0)]);
        let mut detector = BeatDetector::new(0.05);
        let beats = beat_steps(&feed(&mut detector, &sound, line(2.0, BeatSounds::All)));
        for pair in beats.windows(2) {
            assert!(pair[1] - pair[0] >= 8, "beats at {pair:?} are closer than 400 ms");
        }
        assert!(beats.len() >= 3, "{beats:?}");
    }

    #[test]
    fn bass_ignores_high_clicks_and_high_ignores_low_ones_and_switching_adds_no_false_beats() {
        let mut onsets = Vec::new();
        for step in 0..80 {
            let bass: f32 = if step % 20 == 10 { 1.0 } else { 0.05 };
            let high: f32 = if step % 20 == 15 { 1.0 } else { 0.05 };
            onsets.push([bass.max(high), bass, 0.05, high]);
        }
        let mut bass_detector = BeatDetector::new(0.05);
        let bass_beats = beat_steps(&feed(&mut bass_detector, &onsets[..60], line(2.0, BeatSounds::Bass)));
        assert!(bass_beats.windows(2).all(|pair| pair[1] - pair[0] >= 15), "bass caught a high click: {bass_beats:?}");
        assert!(bass_beats.len() >= 3, "{bass_beats:?}");

        let mut high_detector = BeatDetector::new(0.05);
        let high_beats = beat_steps(&feed(&mut high_detector, &onsets[..60], line(2.0, BeatSounds::High)));
        assert!(high_beats.windows(2).all(|pair| pair[1] - pair[0] >= 15), "high caught a bass click: {high_beats:?}");
        assert!(high_beats.len() >= 3, "{high_beats:?}");

        // Switching halfway through the same detector gives no burst of false beats
        let mut switching = BeatDetector::new(0.05);
        let first = feed(&mut switching, &onsets[..31], line(2.0, BeatSounds::Bass));
        let second = feed(&mut switching, &onsets[31..50], line(2.0, BeatSounds::High));
        let all: Vec<BeatStep> = first.into_iter().chain(second).collect();
        let beats = beat_steps(&all);
        assert!(beats.len() <= 6, "switching gave {beats:?}");
        assert!(beats.windows(2).all(|pair| pair[1] - pair[0] >= 5), "{beats:?}");
    }

    #[test]
    fn the_graph_mark_sits_on_the_peak_step() {
        let sound = background_and_hits(40, &[(15, 1.0)]);
        let mut detector = BeatDetector::new(0.05);
        let steps = feed(&mut detector, &sound, line(2.0, BeatSounds::All));
        let marked: Vec<usize> = steps.iter().enumerate().filter(|&(number, step)| number > 5 && step.graph.is_beat).map(|(number, _)| number).collect();
        assert_eq!(marked, [16], "the mark is one step after the peak it found");
        let number = marked[0];
        let beat = steps[number].graph;
        let before = steps[number - 1].graph;
        assert!(beat.strength > before.strength * 2.0, "mark on {} is not on the peak, neighbor {}", beat.strength, before.strength);
        assert!(beat.strength > beat.needed, "mark {} needed {}", beat.strength, beat.needed);
        assert!((beat.needed - 2.0).abs() < 0.0001, "automatic needed {}", beat.needed);
    }

    #[test]
    fn range_hits_are_separate_and_a_stronger_threshold_finds_fewer() {
        let mut detector = HitDetector::new(0.05);
        let mut hits = Vec::new();
        for step in 0..100 {
            let bass = if step == 20 || step == 60 { 1.0 } else { 0.05 };
            let middle = if step == 30 || step == 70 { 1.0 } else { 0.05 };
            let high = if step == 40 || step == 80 { 1.0 } else { 0.05 };
            hits.push(detector.add([bass, middle, high], (step + 1) as f64 * 0.05, 2.0, 0.15));
        }
        let ranges = std::array::from_fn::<_, 3, _>(|band| {
            hits.iter().enumerate()
                .filter(|(_, found)| found[band].is_some())
                .map(|(step, _)| step)
                .collect::<Vec<_>>()
        });
        assert_eq!(ranges[0], [21, 61]);
        assert_eq!(ranges[1], [31, 71]);
        assert_eq!(ranges[2], [41, 81]);

        let mut low_threshold = HitDetector::new(0.05);
        let mut high_threshold = HitDetector::new(0.05);
        let mut low_count = 0;
        let mut high_count = 0;
        for step in 0..100 {
            let onset = match step {
                20 | 44 | 68 => 1.0,
                32 | 56 | 80 => 0.35,
                _ => 0.1,
            };
            low_count += low_threshold.add([onset; 3], (step + 1) as f64 * 0.05, 2.0, 0.15)[0].is_some() as usize;
            high_count += high_threshold.add([onset; 3], (step + 1) as f64 * 0.05, 4.0, 0.15)[0].is_some() as usize;
        }
        assert!(high_count < low_count, "threshold 2: {low_count}, threshold 4: {high_count}");
    }

    #[test]
    fn range_hits_keep_the_150_millisecond_minimum_gap() {
        let feed = |hit_steps: &[usize]| {
            let mut detector = HitDetector::new(0.05);
            (0..40).filter_map(|step| {
                let onset = if hit_steps.contains(&step) { 1.0 } else { 0.05 };
                detector.add([onset, 0.05, 0.05], (step + 1) as f64 * 0.05, 1.5, 0.15)[0]
            }).collect::<Vec<_>>()
        };
        assert_eq!(feed(&[10, 12]).len(), 1, "100 ms is too soon");
        assert_eq!(feed(&[10, 13]).len(), 2, "150 ms is allowed");
    }

    #[test]
    fn automatic_keeps_its_two_times_average_and_rounded_line() {
        let sound = background_and_hits(80, &[(20, 0.5), (40, 0.5), (60, 0.5)]);
        let mut detector = BeatDetector::new(0.05);
        let steps = feed(&mut detector, &sound, None);
        let beats = beat_steps(&steps);
        assert!(beats.len() >= 2, "{beats:?}");
        for &number in &beats {
            let graph = steps[number].graph;
            assert!(graph.strength > 2.0, "{}", graph.strength);
            assert!(graph.needed >= 2.0);
        }
        let rounded = BeatLine { threshold: 2.04, shortest_gap_milliseconds: 100, sounds: BeatSounds::Middle }.corrected();
        assert_eq!((rounded.threshold, rounded.shortest_gap_milliseconds, rounded.sounds), (2.0, 400, BeatSounds::Middle));
    }
}
