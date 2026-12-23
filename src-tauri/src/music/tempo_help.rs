//! What the user knows better than the app about the tempo.
use super::beat_detection::Tempo;
use super::detect_settings::{DetectSettings, TempoSpeed};

/// A silence this long ends the tapped tempo, as it does for a tempo that is found.
const TEMPO_SILENCE_SECONDS: f64 = 2.0;
/// How far from its place a beat may be, as a share of the time between beats.
const FARTHEST_FROM_PLACE: f64 = 0.25;
/// After this many beats without one in its place, the places begin again.
const BEATS_WITHOUT_ONE: f64 = 6.0;

#[derive(Default)]
pub struct TempoHelper {
    silent_seconds: f64,
    last_beat: Option<f64>,
}

impl TempoHelper {
    /// The tempo with the help of the user.
    pub fn tempo(&mut self, found: Option<Tempo>, silent: bool, step_seconds: f64, settings: &DetectSettings) -> Option<Tempo> {
        self.silent_seconds = if silent { self.silent_seconds + step_seconds } else { 0.0 };
        if let Some(beats_per_minute) = settings.own_tempo {
            return (self.silent_seconds < TEMPO_SILENCE_SECONDS).then_some(Tempo { beats_per_minute, steady: true });
        }
        let times = match settings.tempo_speed {
            TempoSpeed::Half => 0.5,
            TempoSpeed::AsFound => 1.0,
            TempoSpeed::Double => 2.0,
        };
        found.map(|tempo| Tempo { beats_per_minute: tempo.beats_per_minute * times, ..tempo })
    }

    /// Whether a beat that was heard belongs to the tempo. At half the speed, every other does not.
    pub fn counts(&mut self, beat: f64, tempo: Option<Tempo>, settings: &DetectSettings) -> bool {
        let has_help = settings.own_tempo.is_some() || settings.tempo_speed == TempoSpeed::Half;
        let Some(tempo) = tempo.filter(|tempo| has_help && tempo.steady && tempo.beats_per_minute > 0.0) else {
            self.last_beat = Some(beat);
            return true;
        };
        let beats = self.last_beat.map_or(BEATS_WITHOUT_ONE, |last| (beat - last) * f64::from(tempo.beats_per_minute) / 60.0);
        let counts = beats.abs() >= BEATS_WITHOUT_ONE || (beats.round() >= 1.0 && (beats - beats.round()).abs() <= FARTHEST_FROM_PLACE);
        if counts {
            self.last_beat = Some(beat);
        }
        counts
    }

    /// The user says that a beat was here.
    pub fn mark_beat(&mut self, at: f64) {
        self.last_beat = Some(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOUND: Option<Tempo> = Some(Tempo { beats_per_minute: 120.0, steady: true });

    #[test]
    fn half_and_double_change_the_tempo_and_a_tapped_one_replaces_it() {
        let mut helper = TempoHelper::default();
        let bpm = |helper: &mut TempoHelper, found, silent, settings: DetectSettings| {
            helper.tempo(found, silent, 0.5, &settings).map(|tempo| tempo.beats_per_minute)
        };
        let speed = |tempo_speed| DetectSettings { tempo_speed, ..Default::default() };
        assert_eq!(bpm(&mut helper, FOUND, false, speed(TempoSpeed::AsFound)), Some(120.0));
        assert_eq!(bpm(&mut helper, FOUND, false, speed(TempoSpeed::Half)), Some(60.0));
        assert_eq!(bpm(&mut helper, FOUND, false, speed(TempoSpeed::Double)), Some(240.0));
        let tapped = DetectSettings { own_tempo: Some(93.0), ..Default::default() };
        assert_eq!(bpm(&mut helper, None, false, tapped), Some(93.0));
        assert!((0..4).map(|_| bpm(&mut helper, None, true, tapped)).last().unwrap().is_none(), "silence ends it");
    }

    #[test]
    fn at_half_the_speed_every_other_beat_counts() {
        let settings = DetectSettings { tempo_speed: TempoSpeed::Half, ..Default::default() };
        let half = Some(Tempo { beats_per_minute: 60.0, steady: true });
        let mut helper = TempoHelper::default();
        let count = |helper: &mut TempoHelper, beats: std::ops::Range<usize>| -> Vec<usize> {
            beats.filter(|&beat| helper.counts(beat as f64 * 0.5 + (beat % 3) as f64 * 0.01, half, &settings)).collect()
        };
        assert_eq!(count(&mut helper, 0..10), [0, 2, 4, 6, 8]);
        // The user moves it to the other beats
        helper.mark_beat(5.55);
        assert_eq!(count(&mut helper, 12..18), [13, 15, 17]);
        assert!((0..9).all(|beat| helper.counts(20.0 + beat as f64 * 0.3, FOUND, &DetectSettings::default())), "without help all count");
    }
}
