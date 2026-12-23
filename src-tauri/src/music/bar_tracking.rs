//! Finds the first beat of each bar, for music that counts to three or four.
use super::beat_detection::Tempo;

const MOST_BEATS: usize = 4;
/// How long the last steady tempo is kept while the tempo is unclear.
const KEEP_TEMPO_SECONDS: f64 = 6.0;
/// A tempo that differs more than this starts the search again.
const TEMPO_CHANGE: f64 = 0.15;
/// How many beats are heard before one of them is called the first.
const BEATS_BEFORE_FIRST: u32 = 8;
/// How much of what was learned stays with each beat, so that the last eight bars count most.
const KEPT_PER_BEAT: f32 = 0.97;
/// How much better another beat has to fit before the first beat moves there.
const CHANGE_MARGIN: f32 = 2.0;
/// A beat that was not heard is added when it is this late, but only so many in a row.
const LATE_BEAT: f64 = 1.12;
const MAXIMUM_ADDED_BEATS: u32 = 6;

/// What says where the bar begins. The snare usually plays on the second and fourth beat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BarClue {
    Kick,
    Snare,
    BassNoteChange,
    ChordChange,
    Drop,
}

impl BarClue {
    /// How much it counts, and how far from a beat it may be as a share of the time between beats.
    fn weight(self) -> (f32, f64) {
        match self {
            BarClue::Kick => (0.7, 0.15),
            BarClue::Snare => (-1.0, 0.15),
            BarClue::BassNoteChange => (0.8, 0.35),
            BarClue::ChordChange => (2.0, 0.45),
            BarClue::Drop => (8.0, 0.35),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BarStep {
    /// From 1 to 4, once the bar is known.
    pub beat_in_bar: Option<u8>,
    /// When a bar just began.
    pub started_at: Option<f64>,
}

pub struct BarTracker {
    beats: usize,
    beat_seconds: f64,
    last_steady_at: f64,
    last_beat_at: Option<f64>,
    /// Counts the beats of a bar, from an arbitrary one.
    place: usize,
    scores: [f32; MOST_BEATS],
    beats_heard: u32,
    added_beats: u32,
    first: Option<usize>,
    /// The user said which beat is the first, until the tempo is lost.
    is_first_set: bool,
}

impl Default for BarTracker {
    fn default() -> Self {
        Self::new(MOST_BEATS)
    }
}

impl BarTracker {
    fn new(beats: usize) -> Self {
        Self {
            beats,
            beat_seconds: 0.0,
            last_steady_at: 0.0,
            last_beat_at: None,
            place: 0,
            scores: [0.0; MOST_BEATS],
            beats_heard: 0,
            added_beats: 0,
            first: None,
            is_first_set: false,
        }
    }

    pub fn set_beats_per_bar(&mut self, beats: u8) {
        let beats = usize::from(beats).clamp(2, MOST_BEATS);
        if beats != self.beats {
            *self = Self::new(beats);
        }
    }

    /// The user says that the beat nearest to this moment is the first of a bar.
    pub fn mark_first(&mut self, at: f64) {
        if let Some(last_beat_at) = self.last_beat_at {
            self.first = Some(self.place_after((at - last_beat_at) / self.beat_seconds));
            self.is_first_set = true;
        }
    }

    fn place_after(&self, beats: f64) -> usize {
        (self.place as i64 + beats.round() as i64).rem_euclid(self.beats as i64) as usize
    }

    pub fn add_clue(&mut self, clue: BarClue, at: f64) {
        let Some(last_beat_at) = self.last_beat_at else { return };
        let (weight, farthest) = clue.weight();
        let beats = (at - last_beat_at) / self.beat_seconds;
        if (beats - beats.round()).abs() <= farthest && beats.abs() <= self.beats as f64 {
            self.scores[self.place_after(beats)] += weight;
        }
    }

    /// `seconds` is the time of this step, and `beat` the time of a beat that was found in it.
    pub fn add(&mut self, seconds: f64, beat: Option<f64>, tempo: Option<Tempo>) -> BarStep {
        if let Some(tempo) = tempo.filter(|tempo| tempo.steady && tempo.beats_per_minute > 0.0) {
            let beat_seconds = 60.0 / f64::from(tempo.beats_per_minute);
            if (beat_seconds / self.beat_seconds - 1.0).abs() > TEMPO_CHANGE || self.last_beat_at.is_none() {
                *self = Self::new(self.beats);
            }
            self.beat_seconds = beat_seconds;
            self.last_steady_at = seconds;
        } else if self.beat_seconds > 0.0 && (tempo.is_none() || seconds - self.last_steady_at > KEEP_TEMPO_SECONDS) {
            *self = Self::new(self.beats);
        }
        if self.beat_seconds <= 0.0 {
            return BarStep::default();
        }
        let Some(last_beat_at) = self.last_beat_at else {
            self.last_beat_at = beat;
            return BarStep::default();
        };

        let mut counted = None;
        if let Some(beat) = beat {
            let beats = (beat - last_beat_at) / self.beat_seconds;
            let is_on_time = (beats - beats.round()).abs() <= 0.25;
            if is_on_time {
                // Also when it was already added, to follow the music
                self.last_beat_at = Some(beat);
                self.added_beats = 0;
                if beats.round() >= 1.0 {
                    counted = Some((beats.round() as usize, beat));
                }
            }
        }
        let expected_at = last_beat_at + self.beat_seconds;
        if counted.is_none() && self.last_beat_at == Some(last_beat_at) && self.added_beats < MAXIMUM_ADDED_BEATS
            && seconds - last_beat_at >= LATE_BEAT * self.beat_seconds
        {
            self.last_beat_at = Some(expected_at);
            self.added_beats += 1;
            counted = Some((1, expected_at));
        }

        let mut started_at = None;
        if let Some((beats, at)) = counted {
            self.place = (self.place + beats) % self.beats;
            self.beats_heard = self.beats_heard.saturating_add(1);
            self.scores.iter_mut().for_each(|score| *score *= KEPT_PER_BEAT);
            self.choose_first();
            started_at = (self.first == Some(self.place)).then_some(at);
        }
        BarStep {
            beat_in_bar: self.first.map(|first| ((self.place + self.beats - first) % self.beats) as u8 + 1),
            started_at,
        }
    }

    fn choose_first(&mut self) {
        if self.is_first_set || self.beats_heard < BEATS_BEFORE_FIRST {
            return;
        }
        let best = (0..self.beats).fold(0, |best, place| if self.scores[place] > self.scores[best] { place } else { best });
        if self.first.is_none_or(|first| self.scores[best] > self.scores[first] + CHANGE_MARGIN) {
            self.first = Some(best);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPO: Option<Tempo> = Some(Tempo { beats_per_minute: 120.0, steady: true });

    /// Plays beats twice a second, of which the third is the first of a bar.
    fn play(tracker: &mut BarTracker, beats: std::ops::Range<usize>, is_heard: impl Fn(usize) -> bool) -> Vec<(usize, BarStep)> {
        let mut steps = Vec::new();
        for step in beats.start * 50..beats.end * 50 {
            let (beat, seconds) = (step / 50, step as f64 * 0.01);
            let starts = step % 50 == 0;
            if starts {
                match beat % 4 {
                    2 => { tracker.add_clue(BarClue::Kick, seconds); tracker.add_clue(BarClue::ChordChange, seconds + 0.05); }
                    0 => tracker.add_clue(BarClue::Kick, seconds),
                    _ => tracker.add_clue(BarClue::Snare, seconds),
                }
            }
            steps.push((beat, tracker.add(seconds, (starts && is_heard(beat)).then_some(seconds), TEMPO)));
        }
        steps
    }

    #[test]
    fn the_chord_changes_and_drums_tell_where_the_bar_begins() {
        let mut tracker = BarTracker::default();
        let steps = play(&mut tracker, 0..40, |_| true);
        let starts: Vec<usize> = steps.iter().filter(|(beat, step)| *beat >= 16 && step.started_at.is_some()).map(|(beat, _)| *beat).collect();
        assert_eq!(starts, [18, 22, 26, 30, 34, 38]);
        assert_eq!(steps.last().unwrap().1.beat_in_bar, Some(2));
    }

    #[test]
    fn beats_that_are_missed_or_too_many_do_not_move_the_bar() {
        let mut tracker = BarTracker::default();
        play(&mut tracker, 0..24, |_| true);
        let steps = play(&mut tracker, 24..48, |beat| beat % 3 != 0);
        let starts: Vec<usize> = steps.iter().filter(|(_, step)| step.started_at.is_some()).map(|(beat, _)| *beat).collect();
        assert_eq!(starts, [26, 30, 34, 38, 42, 46]);
        // An extra beat between two others
        let step = tracker.add(24.0 + 0.22, Some(24.22), TEMPO);
        assert_eq!(step.started_at, None);
    }

    #[test]
    fn the_user_can_say_which_beat_is_the_first_and_how_many_there_are() {
        let mut tracker = BarTracker::default();
        play(&mut tracker, 0..21, |_| true);
        // Pressed a little after beat 20
        tracker.mark_first(10.1);
        let starts = |steps: Vec<(usize, BarStep)>| -> Vec<usize> {
            steps.iter().filter(|(_, step)| step.started_at.is_some()).map(|(beat, _)| *beat).collect()
        };
        assert_eq!(starts(play(&mut tracker, 21..36, |_| true)), [24, 28, 32], "the drums do not move it back");

        tracker.set_beats_per_bar(3);
        play(&mut tracker, 36..50, |_| true);
        tracker.mark_first(24.6);
        assert_eq!(starts(play(&mut tracker, 50..60, |_| true)), [52, 55, 58]);
    }

    #[test]
    fn without_a_steady_tempo_there_is_no_bar() {
        let mut tracker = BarTracker::default();
        play(&mut tracker, 0..24, |_| true);
        assert_eq!(tracker.add(12.5, Some(12.5), None), BarStep::default());
        let unsteady = Some(Tempo { beats_per_minute: 120.0, steady: false });
        let mut tracker = BarTracker::default();
        assert!((0..100).all(|beat| tracker.add(beat as f64 * 0.5, Some(beat as f64 * 0.5), unsteady) == BarStep::default()));
    }
}
