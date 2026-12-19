use std::collections::VecDeque;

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

/// Finds beats and the tempo in the onset strength, which is how suddenly the sound grew.
pub struct BeatDetector {
    step_seconds: f64,
    recent_onsets: VecDeque<f32>,
    /// The onsets of the last step and the one before, to find a peak.
    last_onsets: [f32; 2],
    last_beat_seconds: f64,
    seconds_since_tempo: f64,
    /// The newest last.
    tempos: VecDeque<f32>,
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
            last_onsets: [0.0; 2],
            last_beat_seconds: f64::MIN,
            seconds_since_tempo: 0.0,
            tempos: VecDeque::new(),
        }
    }

    fn steps(&self, seconds: f64) -> usize {
        (seconds / self.step_seconds).round() as usize
    }

    /// Returns whether the step before this one was a beat. `seconds` is when this step ends.
    pub fn add(&mut self, onset: f32, seconds: f64) -> bool {
        let [before_last, last] = self.last_onsets;
        self.last_onsets = [last, onset];

        let threshold_steps = self.steps(THRESHOLD_SECONDS);
        let threshold_onsets = self.recent_onsets.iter().rev().take(threshold_steps);
        let (sum, strongest) = threshold_onsets.fold((0.0, 0.0f32), |(sum, strongest), &value| (sum + value, strongest.max(value)));
        let average = sum / threshold_steps as f32;
        let beat_seconds = seconds - self.step_seconds;
        let is_beat = last > before_last && last >= onset
            && last > 2.0 * average && last > 0.3 * strongest
            && beat_seconds - self.last_beat_seconds >= SHORTEST_BEAT_SECONDS;
        if is_beat {
            self.last_beat_seconds = beat_seconds;
        }

        self.recent_onsets.push_back(onset);
        if self.recent_onsets.len() > self.steps(TEMPO_SECONDS) {
            self.recent_onsets.pop_front();
        }
        self.seconds_since_tempo += self.step_seconds;
        if self.seconds_since_tempo >= TEMPO_UPDATE_SECONDS {
            self.seconds_since_tempo = 0.0;
            self.update_tempo();
        }
        is_beat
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
