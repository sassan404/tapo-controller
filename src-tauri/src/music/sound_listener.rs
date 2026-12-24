//! Turns the samples of a sound input into everything the app knows about the sound.
use std::collections::VecDeque;
use std::time::Instant;

use super::bar_tracking::{BarClue, BarTracker};
use super::bass_and_chords::{BassNoteAnalyzer, BassNoteStep, Chord, ChordDetector, ChordStep, BASS_NOTE_DELAY_SECONDS, CHORD_DELAY_SECONDS};
use super::beat_detection::{GraphStep, HitDetector, Tempo};
use super::detect_settings::{DetectSettings, ListenSettings};
use super::drum_detection::DrumDetector;
use super::held_notes::{HeldNote, HeldNoteFinder};
use super::hit_strength::HitStrength;
use super::music_rules::{RuleRanges, MAXIMUM_LIGHT_RULES};
use super::loudness_changes::LoudnessWatcher;
use super::loudness_range::fixed_loudness;
use super::note_analysis::{strongest_allowed_note, ChromaAnalyzer, ChromaStep, DetectedKey, KeyTracker, CHROMA_STEP_LENGTH, NOTE_CLARITY};
use super::section_detection::SectionDetector;
use super::sound_analysis::{smooth_level, SoundAnalyzer, SoundLevels, SpectrumAnalyzer, STEP_LENGTH, WINDOW_LENGTH};
use super::stereo::{SideLevels, Sides};
use super::tempo_help::TempoHelper;

/// Hits below this share of the loudest recent one in the user's range are not hits.
const SMALLEST_OWN_HIT_SHARE: f32 = 0.3;
/// What the graph can show: beats, kick, snare, hi-hat, bass, middle and high hits, and hits in
/// the user's range.
pub const GRAPH_COUNT: usize = 8;

/// The graph steps are kept only until the next report, with a limit in case none is read.
const MAXIMUM_BUFFERED_STEPS: usize = 256;

/// What the sound is like now. Holds no sound.
#[derive(Debug, Clone)]
pub struct LiveSound {
    pub levels: SoundLevels,
    pub spectrum: [f32; 16],
    pub hits: [SoundHit; 3],
    pub silent: bool,
    pub beat_count: u64,
    /// When the sound of the last beat was taken.
    pub last_beat_at: Option<Instant>,
    /// From 0 to 1, compared with the strongest recent beat.
    pub last_beat_strength: f32,
    pub tempo: Option<Tempo>,
    /// How many times louder than the background noise the sound is.
    pub above_noise: f32,
    /// From 0 to 1, low for deep sounds and high for bright ones.
    pub tone: f32,
    /// The strongest note, C = 0, and how clear it is.
    pub note: Option<u8>,
    pub note_clarity: f32,
    pub chroma: [f32; 12],
    /// The key the music is in, and from -1 (cool) to 1 (warm).
    pub key: Option<DetectedKey>,
    pub mood: f32,
    /// The drum and melody levels, scaled like the bass, middle and high.
    pub drums: f32,
    pub melody: f32,
    /// Kick, snare and hi-hat.
    pub drum_hits: [SoundHit; 3],
    /// The bass coming back after a while without it.
    pub drop: SoundHit,
    /// From 0 to 1, how clearly the music rises, and whether its bass went away.
    pub build_up: f32,
    pub quiet_break: f32,
    /// The first beats of the bars, and from 1 to 4 the beat that was last.
    pub bar_start: SoundHit,
    pub beat_in_bar: Option<u8>,
    /// The deepest note, C = 0, and from 0 to 1 how strongly it sounds.
    pub bass_note: Option<u8>,
    pub bass_note_level: f32,
    pub chord: Option<Chord>,
    pub chord_level: f32,
    /// The level and the hits of the range that the user picked.
    pub own_range: f32,
    pub own_range_hit: SoundHit,
    /// The music stopped for a while, or suddenly got louder.
    pub paused: bool,
    pub loud_jump: SoundHit,
    /// From 0 (calm) to 1 (lively), compared with the last minutes.
    pub energy: f32,
    /// How loud the left and the right channel are, from 0 to 1.
    pub sides: [f32; 2],
    /// From 0 to 1 and not compared with the song, as `fixed_loudness` measures.
    pub loudness: f32,
    /// The sound in the range of each rule that has one.
    pub rule_ranges: [RangeSound; MAXIMUM_LIGHT_RULES],
    /// Why nothing can be heard, if so.
    pub problem: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SoundHit {
    pub count: u64,
    pub last_at: Option<Instant>,
    /// From 0 to 1, compared with the strongest recent one. It can still grow just after the hit.
    pub strength: f32,
}

impl SoundHit {
    fn add(&mut self, at: Instant) {
        self.count += 1;
        self.last_at = Some(at);
    }

    fn set_strength(&mut self, strength: Option<f32>) {
        self.strength = strength.unwrap_or(self.strength);
    }
}

/// What is heard in the range of one rule.
#[derive(Debug, Clone, Copy, Default)]
pub struct RangeSound {
    pub level: f32,
    pub hit: SoundHit,
    pub held: HeldNote,
}

impl Default for LiveSound {
    fn default() -> Self {
        Self {
            levels: SoundLevels::default(),
            spectrum: [0.0; 16],
            hits: [SoundHit::default(); 3],
            silent: true,
            beat_count: 0,
            last_beat_at: None,
            last_beat_strength: 0.0,
            tempo: None,
            above_noise: 0.0,
            tone: 0.0,
            note: None,
            note_clarity: 0.0,
            chroma: [0.0; 12],
            key: None,
            mood: 0.0,
            drums: 0.0,
            melody: 0.0,
            drum_hits: [SoundHit::default(); 3],
            drop: SoundHit::default(),
            build_up: 0.0,
            quiet_break: 0.0,
            bar_start: SoundHit::default(),
            beat_in_bar: None,
            bass_note: None,
            bass_note_level: 0.0,
            chord: None,
            chord_level: 0.0,
            own_range: 0.0,
            own_range_hit: SoundHit::default(),
            paused: false,
            loud_jump: SoundHit::default(),
            energy: 0.0,
            sides: [0.0; 2],
            loudness: 0.0,
            rule_ranges: Default::default(),
            problem: String::new(),
        }
    }
}

/// The graph steps since the last report, beside `LiveSound` so that copying the sound stays small.
#[derive(Default)]
pub struct SoundStepBuffer {
    steps: VecDeque<[GraphStep; GRAPH_COUNT]>,
    step_milliseconds: f32,
}

impl SoundStepBuffer {
    pub fn push(&mut self, step: [GraphStep; GRAPH_COUNT], step_milliseconds: f32) {
        self.step_milliseconds = step_milliseconds;
        if self.steps.len() >= MAXIMUM_BUFFERED_STEPS {
            self.steps.pop_front();
        }
        self.steps.push_back(step);
    }

    /// Takes every step since the last call, and the length of one step.
    pub fn take(&mut self) -> (Vec<[GraphStep; GRAPH_COUNT]>, f32) {
        (self.steps.drain(..).collect(), self.step_milliseconds)
    }
}

/// How strong the newest hit of each kind is.
struct HitStrengths {
    beat: HitStrength,
    hits: [HitStrength; 3],
    drums: [HitStrength; 3],
    own: HitStrength,
    rules: [HitStrength; MAXIMUM_LIGHT_RULES],
}

impl HitStrengths {
    fn new(step_seconds: f32) -> Self {
        let new = |_| HitStrength::new(step_seconds);
        Self {
            beat: new(0),
            hits: std::array::from_fn(new),
            drums: std::array::from_fn(new),
            own: new(0),
            rules: std::array::from_fn(new),
        }
    }
}

/// Analyzes the sound of one open stream.
pub struct SoundListener {
    sample_rate: f64,
    analyzer: SoundAnalyzer,
    spectrum_analyzer: SpectrumAnalyzer,
    chroma_analyzer: ChromaAnalyzer,
    key_tracker: KeyTracker,
    bass_note_analyzer: BassNoteAnalyzer,
    chord_detector: ChordDetector,
    hits: HitDetector,
    drums: DrumDetector,
    sections: SectionDetector,
    bars: BarTracker,
    tempo_helper: TempoHelper,
    own_hits: HitDetector,
    heard_own_range: (u16, u16),
    rule_ranges: RuleRanges,
    rule_hits: [HitDetector; MAXIMUM_LIGHT_RULES],
    held_notes: HeldNoteFinder,
    strengths: HitStrengths,
    loudness: LoudnessWatcher,
    sides: SideLevels,
    spectrum: [f32; 16],
    chroma: ChromaStep,
    /// The strongest of the notes that count, and how clear it is.
    note: Option<u8>,
    note_clarity: f32,
    found_key: Option<DetectedKey>,
    mood: f32,
    bass_note: BassNoteStep,
    chord: ChordStep,
}

impl SoundListener {
    pub fn new(sample_rate: u32) -> Self {
        let step_seconds = STEP_LENGTH as f64 / f64::from(sample_rate);
        Self {
            sample_rate: f64::from(sample_rate),
            analyzer: SoundAnalyzer::new(sample_rate),
            spectrum_analyzer: SpectrumAnalyzer::new(sample_rate),
            chroma_analyzer: ChromaAnalyzer::new(sample_rate),
            key_tracker: KeyTracker::new(sample_rate),
            bass_note_analyzer: BassNoteAnalyzer::new(sample_rate),
            chord_detector: ChordDetector::new(CHROMA_STEP_LENGTH as f32 / sample_rate as f32),
            hits: HitDetector::new(step_seconds),
            drums: DrumDetector::new(step_seconds),
            sections: SectionDetector::new(step_seconds as f32),
            bars: BarTracker::default(),
            tempo_helper: TempoHelper::default(),
            own_hits: HitDetector::new(step_seconds),
            heard_own_range: (0, 0),
            rule_ranges: RuleRanges::default(),
            rule_hits: std::array::from_fn(|_| HitDetector::new(step_seconds)),
            held_notes: HeldNoteFinder::new(sample_rate),
            strengths: HitStrengths::new(step_seconds as f32),
            loudness: LoudnessWatcher::new(step_seconds as f32),
            sides: SideLevels::new(sample_rate),
            spectrum: [0.0; 16],
            chroma: ChromaStep::default(),
            note: None,
            note_clarity: 0.0,
            found_key: None,
            mood: 0.0,
            bass_note: BassNoteStep::default(),
            chord: ChordStep::default(),
        }
    }

    /// How many seconds of sound have been heard.
    pub fn seconds(&self) -> f64 {
        self.analyzer.sample_count() as f64 / self.sample_rate
    }

    /// The user says that a beat was at this moment, in seconds of sound.
    pub fn mark_beat(&mut self, seconds: f64, is_first_of_bar: bool) {
        self.tempo_helper.mark_beat(seconds);
        if is_first_of_bar {
            self.bars.mark_first(seconds);
        }
    }

    /// Adds newly recorded sound, and returns whether any of it was not silent. `time_of` tells
    /// when a moment was recorded, in seconds of sound.
    pub fn hear(
        &mut self,
        mono: &[f32],
        sides: &Sides,
        settings: &ListenSettings,
        time_of: impl Fn(f64) -> Instant,
        sound: &mut LiveSound,
        steps: &mut SoundStepBuffer,
    ) -> bool {
        self.hear_notes(mono, &settings.detect);
        sound.sides = self.sides.push(sides);
        self.use_rule_ranges(settings.rule_ranges);
        let held_ranges = std::array::from_fn(|place| settings.rule_ranges.ranges[place].filter(|_| settings.rule_ranges.held[place]));
        for (heard, held) in sound.rule_ranges.iter_mut().zip(self.held_notes.push(sides, held_ranges)) {
            heard.held = held;
        }
        let own_range = settings.detect.own_range;
        if self.heard_own_range != (own_range.lowest, own_range.highest) {
            // What was usual in the last range says nothing about this one
            self.heard_own_range = (own_range.lowest, own_range.highest);
            self.own_hits = HitDetector::new(STEP_LENGTH as f64 / self.sample_rate);
        }
        self.bars.set_beats_per_bar(settings.detect.beats_per_bar);
        let Self { analyzer, hits, drums, sections, bars, tempo_helper, own_hits, loudness, rule_hits, strengths, .. } = self;
        let step_seconds = (STEP_LENGTH as f64 / self.sample_rate) as f32;
        // A hit lies in the middle of the window that it was found in
        let half_window = WINDOW_LENGTH as f64 / 2.0 / self.sample_rate;
        let middle_of = |seconds: f64| (seconds - half_window).max(0.0);

        sound.spectrum = self.spectrum;
        (sound.note, sound.note_clarity) = (self.note, self.note_clarity);
        sound.chroma = self.chroma.chroma;
        sound.key = settings.detect.key.or(self.found_key);
        sound.mood = self.mood;
        (sound.bass_note, sound.bass_note_level) = (self.bass_note.note, self.bass_note.level);
        (sound.chord, sound.chord_level) = (self.chord.chord, self.chord.level);

        let mut heard = false;
        analyzer.set_beat_line(settings.beat_line);
        analyzer.set_beat_sensitivity(settings.detect.beat_sensitivity);
        analyzer.set_drum_beats(settings.drum_beats);
        analyzer.set_own_range(f32::from(own_range.lowest), f32::from(own_range.highest));
        analyzer.set_rule_ranges(settings.rule_ranges.ranges);
        analyzer.push(mono, |mut step| {
            heard |= !step.silent;
            let shown = sound.levels;
            sound.levels = SoundLevels {
                volume: step.levels.volume,
                bass: smooth_level(shown.bass, step.levels.bass, step_seconds),
                middle: smooth_level(shown.middle, step.levels.middle, step_seconds),
                high: smooth_level(shown.high, step.levels.high, step_seconds),
            };
            sound.above_noise = step.above_noise;
            sound.tone = step.tone;
            sound.drums = smooth_level(sound.drums, step.drums, step_seconds);
            sound.melody = smooth_level(sound.melody, step.melody, step_seconds);
            sound.silent = step.silent;
            let fixed = if step.silent { 0.0 } else { fixed_loudness(step.loudness.volume) };
            sound.loudness = smooth_level(sound.loudness, fixed, step_seconds);
            step.tempo = tempo_helper.tempo(step.tempo, step.silent, f64::from(step_seconds), &settings.detect);
            sound.tempo = step.tempo;
            // Every sound above a line that the user set counts
            if settings.beat_line.is_none() && step.beat_seconds.is_some_and(|beat| !tempo_helper.counts(beat, step.tempo, &settings.detect)) {
                step.beat_seconds = None;
                step.graph.is_beat = false;
            }
            if let Some(beat_seconds) = step.beat_seconds {
                sound.beat_count += 1;
                sound.last_beat_at = Some(time_of(beat_seconds.max(0.0)));
            }
            let SoundLevels { volume, bass, middle, high } = step.loudness;
            if let Some(strength) = strengths.beat.add(volume, step.beat_seconds.is_some()) {
                sound.last_beat_strength = strength;
            }

            let hit_onsets = if settings.drum_beats {
                [step.drum_onsets[1], step.drum_onsets[2], step.drum_onsets[3]]
            } else {
                [step.bass_onset, step.middle_onset, step.high_onset]
            };
            let shortest_gap = f64::from(settings.detect.hit_gap_milliseconds) / 1000.0;
            let new_hits = hits.add(hit_onsets, step.seconds, settings.hit_threshold, shortest_gap);
            for (hit, seconds) in sound.hits.iter_mut().zip(new_hits) {
                if let Some(seconds) = seconds {
                    hit.add(time_of(middle_of(seconds)));
                }
            }
            for (((hit, strength), level), new) in sound.hits.iter_mut().zip(&mut strengths.hits).zip([bass, middle, high]).zip(new_hits) {
                hit.set_strength(strength.add(level, new.is_some()));
            }
            let new_drum_hits = drums.add(step.drum_growth, step.seconds, &settings.detect);
            for (hit, seconds) in sound.drum_hits.iter_mut().zip(new_drum_hits) {
                if let Some(seconds) = seconds {
                    hit.add(time_of(middle_of(seconds)));
                }
            }
            for (((hit, strength), level), new) in sound.drum_hits.iter_mut().zip(&mut strengths.drums).zip([bass, middle, high]).zip(new_drum_hits) {
                hit.set_strength(strength.add(level, new.is_some()));
            }
            sound.own_range = smooth_level(sound.own_range, step.own_level, step_seconds);
            let [new_own_hit, ..] = own_hits.add_drums(
                [step.own_onset, 0.0, 0.0], step.seconds, [own_range.threshold; 3], shortest_gap, [SMALLEST_OWN_HIT_SHARE; 3],
            );
            if let Some(seconds) = new_own_hit {
                sound.own_range_hit.add(time_of(middle_of(seconds)));
            }
            sound.own_range_hit.set_strength(strengths.own.add(step.own_level, new_own_hit.is_some()));
            for (place, (level, onset)) in step.rule_ranges.into_iter().enumerate() {
                let heard = &mut sound.rule_ranges[place];
                heard.level = smooth_level(heard.level, level, step_seconds);
                let [new_hit, ..] = rule_hits[place].add_drums(
                    [onset, 0.0, 0.0], step.seconds, [own_range.threshold; 3], shortest_gap, [SMALLEST_OWN_HIT_SHARE; 3],
                );
                if let Some(seconds) = new_hit {
                    heard.hit.add(time_of(middle_of(seconds)));
                }
                heard.hit.set_strength(strengths.rules[place].add(level, new_hit.is_some()));
            }
            let change = loudness.add(step.loudness.volume, step.onset, step.silent, &settings.detect);
            (sound.paused, sound.energy) = (change.paused, change.energy);
            if change.jumped {
                sound.loud_jump.add(time_of(middle_of(step.seconds)));
                sound.loud_jump.strength = 1.0;
            }

            let section = sections.add(step.loudness, step.silent, settings.detect.section_sensitivity);
            (sound.build_up, sound.quiet_break) = (section.build_up, section.quiet_break);
            if section.dropped {
                sound.drop.add(time_of(middle_of(step.seconds)));
                sound.drop.strength = 1.0;
                bars.add_clue(BarClue::Drop, middle_of(step.seconds));
            }
            if let Some(kick) = new_drum_hits[0] {
                bars.add_clue(BarClue::Kick, middle_of(kick));
            }
            if let Some(snare) = new_drum_hits[1] {
                bars.add_clue(BarClue::Snare, middle_of(snare));
            }
            if std::mem::take(&mut self.bass_note.changed) {
                bars.add_clue(BarClue::BassNoteChange, step.seconds - BASS_NOTE_DELAY_SECONDS);
            }
            if std::mem::take(&mut self.chord.changed) {
                bars.add_clue(BarClue::ChordChange, step.seconds - CHORD_DELAY_SECONDS);
            }
            let bar = bars.add(middle_of(step.seconds), step.beat_seconds, step.tempo);
            sound.beat_in_bar = bar.beat_in_bar;
            if let Some(started_at) = bar.started_at {
                sound.bar_start.add(time_of(started_at.max(0.0)));
            }
            // The bar starts with a beat
            sound.bar_start.strength = sound.last_beat_strength;
            let ([bass, middle, high], [kick, snare, hi_hat], [own, ..]) = (hits.graph(), drums.graph(), own_hits.graph());
            steps.push([step.graph, kick, snare, hi_hat, bass, middle, high, own], step_seconds * 1000.0);
        });
        heard
    }

    /// What was usual in the last range of a rule says nothing about another one.
    fn use_rule_ranges(&mut self, ranges: RuleRanges) {
        let step_seconds = STEP_LENGTH as f64 / self.sample_rate;
        for place in 0..MAXIMUM_LIGHT_RULES {
            if self.rule_ranges.ranges[place] != ranges.ranges[place] {
                self.rule_hits[place] = HitDetector::new(step_seconds);
                self.strengths.rules[place] = HitStrength::new(step_seconds as f32);
            }
        }
        self.rule_ranges = ranges;
    }

    fn hear_notes(&mut self, mono: &[f32], detect: &DetectSettings) {
        self.spectrum_analyzer.push(mono, |spectrum| self.spectrum = spectrum);
        self.bass_note_analyzer.push(mono, |step| {
            // A change is kept until the bars have counted it
            self.bass_note = BassNoteStep { changed: step.changed || self.bass_note.changed, ..step };
        });
        self.chroma_analyzer.push(mono, |step| {
            (self.found_key, self.mood) = self.key_tracker.add(&step.chroma);
            let chord = self.chord_detector.add(&step.chroma, step.silent, self.bass_note.note);
            self.chord = ChordStep { changed: chord.changed || self.chord.changed, ..chord };
            self.chroma = step;
        });
        let allowed = detect.allowed_notes(detect.key.or(self.found_key));
        (self.note, self.note_clarity) = if allowed == [true; 12] && detect.note_clarity == NOTE_CLARITY {
            (self.chroma.note, self.chroma.clarity)
        } else if self.chroma.silent {
            (None, 0.0)
        } else {
            strongest_allowed_note(&self.chroma.chroma, &allowed, detect.note_clarity)
                .map_or((None, 0.0), |(note, clarity)| (Some(note), clarity))
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::detect_settings::{OwnRange, SoundRange, TempoSpeed};
    use crate::music::music_rules::{LightRule, RuleSound};

    #[test]
    fn the_step_buffer_sends_every_step_once_and_stays_limited() {
        let mut buffer = SoundStepBuffer::default();
        let steps: Vec<[GraphStep; GRAPH_COUNT]> = (0..10).map(|number| [GraphStep {
            strength: number as f32, needed: 2.0, is_beat: number % 3 == 0,
        }; GRAPH_COUNT]).collect();
        for &step in &steps {
            buffer.push(step, 10.5);
        }
        let (taken, step_milliseconds) = buffer.take();
        assert_eq!(taken, steps);
        assert_eq!(step_milliseconds, 10.5);
        let (empty, _) = buffer.take();
        assert!(empty.is_empty());

        for number in 0..1000 {
            buffer.push([GraphStep { strength: number as f32, needed: 2.0, is_beat: false }; GRAPH_COUNT], 10.5);
        }
        let (taken, _) = buffer.take();
        assert_eq!(taken.len(), MAXIMUM_BUFFERED_STEPS);
        assert_eq!(taken.last().unwrap()[0].strength, 999.0);
        assert_eq!(taken[0][0].strength, (1000 - MAXIMUM_BUFFERED_STEPS) as f32);
    }

    const SAMPLE_RATE: u32 = 48_000;
    /// Twice a second.
    const BEAT: f32 = 0.5;

    fn seconds_of(index: usize) -> f32 {
        index as f32 / SAMPLE_RATE as f32
    }

    fn drum(seconds: f32, mut sample: impl FnMut(f32, f32) -> f32) -> Vec<f32> {
        let mut seed = 7u32;
        (0..(seconds * SAMPLE_RATE as f32) as usize).map(|index| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            sample(seconds_of(index), (seed >> 8) as f32 / 8_388_608.0 - 1.0)
        }).collect()
    }

    fn kick() -> Vec<f32> {
        let (mut turn, mut click) = (0.0f32, 0.0f32);
        drum(0.3, |seconds, noise| {
            turn += (50.0 + 90.0 * (-seconds * 30.0).exp()) / SAMPLE_RATE as f32;
            click += (noise - click) * 0.35;
            0.5 * (turn * std::f32::consts::TAU).sin() * (-seconds * 14.0).exp() + 0.12 * click * (-seconds * 400.0).exp()
        })
    }

    fn snare() -> Vec<f32> {
        let mut rattle = 0.0f32;
        drum(0.25, |seconds, noise| {
            rattle += (noise - rattle) * 0.5;
            let turn = seconds * std::f32::consts::TAU;
            0.2 * ((turn * 190.0).sin() + 0.6 * (turn * 330.0).sin()) * (-seconds * 22.0).exp() + 0.3 * rattle * (-seconds * 18.0).exp()
        })
    }

    fn hi_hat() -> Vec<f32> {
        let (mut last, mut last_change) = (0.0f32, 0.0f32);
        drum(0.08, |seconds, noise| {
            let change = noise - last;
            let hiss = change - last_change;
            (last, last_change) = (noise, change);
            0.04 * hiss * (-seconds * 60.0).exp()
        })
    }

    fn tone(midi: u8, seconds: f32, volume: f32) -> Vec<f32> {
        let turn = 440.0 * 2.0f32.powf((f32::from(midi) - 69.0) / 12.0) * std::f32::consts::TAU;
        (0..(seconds * SAMPLE_RATE as f32) as usize).map(|index| {
            let at = seconds_of(index);
            let edges = (at * 80.0).min(1.0) * ((seconds - at) * 40.0).min(1.0);
            volume * edges * [1.0, 0.5, 0.3, 0.15].iter().enumerate()
                .map(|(multiple, share)| share * (turn * at * (multiple + 1) as f32).sin()).sum::<f32>()
        }).collect()
    }

    fn mix(song: &mut [f32], at: f32, sound: &[f32]) {
        let start = (at * SAMPLE_RATE as f32) as usize;
        song.iter_mut().skip(start).zip(sound).for_each(|(mixed, sample)| *mixed += sample);
    }

    /// C major, A minor, F major and G major, a bar each, with the bass note of each.
    const CHORDS: [([u8; 3], u8); 4] = [([60, 64, 67], 36), ([57, 60, 64], 33), ([53, 57, 60], 41), ([55, 59, 62], 31)];

    /// Kick on 1 and 3, snare on 2 and 4 and hi-hats twice a beat, over the chords.
    fn song(bars: usize, has_drums: bool, has_chords: bool) -> Vec<f32> {
        let bar = 4.0 * BEAT;
        let mut song = vec![0.0; (bars as f32 * bar * SAMPLE_RATE as f32) as usize];
        let (kick, snare, hi_hat) = (kick(), snare(), hi_hat());
        for number in 0..bars {
            let start = number as f32 * bar;
            if has_drums {
                [0.0, 2.0].iter().for_each(|beat| mix(&mut song, start + beat * BEAT, &kick));
                [1.0, 3.0].iter().for_each(|beat| mix(&mut song, start + beat * BEAT, &snare));
                (0..8).for_each(|half| mix(&mut song, start + half as f32 * BEAT / 2.0, &hi_hat));
            }
            if has_chords {
                let (notes, bass) = CHORDS[number % 4];
                notes.iter().for_each(|&note| mix(&mut song, start, &tone(note, bar * 0.99, 0.04)));
                (0..4).for_each(|beat| mix(&mut song, start + beat as f32 * BEAT, &tone(bass, BEAT * 0.95, 0.12)));
            }
        }
        song
    }

    struct Heard {
        /// The last state in every tenth of a second.
        states: Vec<LiveSound>,
        /// When each kick, snare, hi-hat and bar was, in seconds.
        drums: [Vec<f32>; 3],
        bars: Vec<f32>,
        /// When each hit in the picked range was.
        own: Vec<f32>,
    }

    fn listen(song: &[f32], settings: ListenSettings) -> Heard {
        let start = Instant::now();
        let mut listener = SoundListener::new(SAMPLE_RATE);
        let (mut sound, mut steps) = (LiveSound::default(), SoundStepBuffer::default());
        let mut heard = Heard { states: Vec::new(), drums: Default::default(), bars: Vec::new(), own: Vec::new() };
        for (number, samples) in song.chunks(480).enumerate() {
            let before = sound.clone();
            listener.hear(samples, &Sides { left: samples, right: samples, has_center: true }, &settings, |seconds| start + std::time::Duration::from_secs_f64(seconds), &mut sound, &mut steps);
            let at = |hit: SoundHit| (hit.last_at.unwrap() - start).as_secs_f32();
            for drum in 0..3 {
                if sound.drum_hits[drum].count > before.drum_hits[drum].count {
                    heard.drums[drum].push(at(sound.drum_hits[drum]));
                }
            }
            if sound.bar_start.count > before.bar_start.count {
                heard.bars.push(at(sound.bar_start));
            }
            if sound.own_range_hit.count > before.own_range_hit.count {
                heard.own.push(at(sound.own_range_hit));
            }
            if number % 10 == 9 {
                heard.states.push(sound.clone());
            }
        }
        heard
    }

    /// Whether the times are exactly these, give or take 40 ms, from a moment on.
    fn assert_times(times: &[f32], expected: impl Iterator<Item = f32>, from: f32, name: &str) {
        let times: Vec<f32> = times.iter().copied().filter(|&time| time > from - 0.04).collect();
        let expected: Vec<f32> = expected.filter(|&time| time > from - 0.04).collect();
        assert!(times.len() == expected.len() && times.iter().zip(&expected).all(|(time, expected)| (time - expected).abs() < 0.04),
            "{name}: {times:?} instead of {expected:?}");
    }

    #[test]
    fn the_same_song_played_quieter_has_less_loudness_but_the_same_volume() {
        let at_volume = |volume: f32| {
            let music: Vec<f32> = song(4, true, true).iter().map(|sample| sample * volume).collect();
            let (mut listener, mut sound, mut steps) = (SoundListener::new(SAMPLE_RATE), LiveSound::default(), SoundStepBuffer::default());
            let mut loudest = (0.0f32, 0.0f32);
            for part in music.chunks(480) {
                listener.hear(part, &Sides { left: part, right: part, has_center: true }, &ListenSettings::default(), |_| Instant::now(), &mut sound, &mut steps);
                loudest = (loudest.0.max(sound.loudness), loudest.1.max(sound.levels.volume));
            }
            loudest
        };
        let (loud, quiet) = (at_volume(1.0), at_volume(0.1));
        assert!((loud.0 - quiet.0 - 1.0 / 3.0).abs() < 0.03, "a tenth is 20 of the 60 decibels less: {loud:?} {quiet:?}");
        assert!((loud.1 - quiet.1).abs() < 0.05, "{loud:?} {quiet:?}");
    }

    /// Hears a stereo song, and tells what `read` finds after each hundredth of a second.
    fn hear_all<Found>(left: &[f32], right: &[f32], settings: &ListenSettings, mut read: impl FnMut(f32, &LiveSound) -> Found) -> Vec<Found> {
        let (mut listener, mut sound, mut steps) = (SoundListener::new(SAMPLE_RATE), LiveSound::default(), SoundStepBuffer::default());
        let start = Instant::now();
        left.chunks(480).zip(right.chunks(480)).enumerate().map(|(number, (left, right))| {
            let mono: Vec<f32> = left.iter().zip(right).map(|(left, right)| (left + right) / 2.0).collect();
            let time_of = |seconds| start + std::time::Duration::from_secs_f64(seconds);
            listener.hear(&mono, &Sides { left, right, has_center: true }, settings, time_of, &mut sound, &mut steps);
            read((number + 1) as f32 / 100.0, &sound)
        }).collect()
    }

    fn with_rules(rules: &[LightRule]) -> ListenSettings {
        ListenSettings { rule_ranges: RuleRanges::of(rules), ..Default::default() }
    }

    /// A held "aaa" with a trembling pitch and the resonances of an open mouth.
    fn sung(midi: f32, seconds: f32, volume: f32) -> Vec<f32> {
        let mut turn = 0.0f32;
        (0..(seconds * SAMPLE_RATE as f32) as usize).map(|index| {
            let at = seconds_of(index);
            let bend = 0.5 * (std::f32::consts::TAU * 5.5 * at).sin() * (at * 2.0).min(1.0) - (-at * 25.0).exp();
            let pitch = 440.0 * 2f32.powf((midi + bend - 69.0) / 12.0);
            turn += pitch / SAMPLE_RATE as f32;
            let edges = (at * 20.0).min(1.0) * ((seconds - at) * 12.0).clamp(0.0, 1.0);
            volume * edges * (1..=14).map(|overtone| {
                let mouth: f32 = [(750.0, 130.0), (1150.0, 150.0), (2800.0, 250.0)].iter()
                    .map(|(center, width)| 1.0 / (1.0 + ((pitch * overtone as f32 - center) / width).powi(2))).sum();
                mouth / (overtone as f32).sqrt() * (std::f32::consts::TAU * turn * overtone as f32).sin()
            }).sum::<f32>()
        }).collect()
    }

    /// How long a note is held at most outside 4 to 7.7 seconds, and in it.
    fn longest_held(left: &[f32], right: &[f32]) -> (f32, f32) {
        let settings = with_rules(&[LightRule { sound: RuleSound::HeldNote, ..LightRule::default() }]);
        let held = hear_all(left, right, &settings, |at, sound| (at, sound.rule_ranges[0].held.seconds));
        let longest = |is_wanted: fn(f32) -> bool| held.iter().filter(|(at, _)| is_wanted(*at)).map(|(_, held)| *held).fold(0.0, f32::max);
        (longest(|at| !(4.0..7.7).contains(&at)), longest(|at| (4.0..7.3).contains(&at)))
    }

    /// Held for 3.2 seconds from second 4, with short sung notes after it.
    fn with_voice(midi: f32, left: &mut [f32], right: &mut [f32]) {
        for side in [left, right] {
            mix(side, 4.0, &sung(midi, 3.2, 0.12));
            for (number, step) in [-5.0, -2.0, 2.0, 3.0, -2.0, -5.0, -7.0].into_iter().enumerate() {
                mix(side, 8.5 + 0.5 * number as f32, &sung(midi + step, 0.3, 0.12));
            }
        }
    }

    fn held_note_is_found(midi: f32, has_drums: bool, has_chords: bool) {
        let length = 13 * SAMPLE_RATE as usize;
        let (mut left, mut right) = (vec![0.0; length], vec![0.0; length]);
        if has_drums {
            for side in [&mut left, &mut right] { mix(side, 0.0, &song(6, true, false)); }
        }
        if has_chords {
            // An instrument at the left, a little later and quieter at the right
            let chords = song(6, false, true);
            mix(&mut left, 0.0, &chords);
            mix(&mut right, 0.008, &chords.iter().map(|sample| sample * 0.3).collect::<Vec<_>>());
        }
        with_voice(midi, &mut left, &mut right);
        let (outside, during) = longest_held(&left, &right);
        println!("{midi}, drums {has_drums}, chords {has_chords}: outside {outside}, during {during}");
        assert!(during > 2.0, "a held {midi} counts for only {during} s");
        assert!(outside < 0.8, "without a held note it counts {outside} s");
    }

    #[test]
    fn a_long_sung_note_is_held_and_short_ones_are_not() {
        held_note_is_found(69.0, false, false);
    }

    #[test]
    fn a_deep_voice_is_held_over_drums() {
        held_note_is_found(52.0, true, false);
    }

    #[test]
    fn a_high_voice_is_held_over_drums() {
        held_note_is_found(69.0, true, false);
    }

    #[test]
    fn a_voice_in_the_center_is_held_over_drums_and_an_instrument_at_the_side() {
        held_note_is_found(67.0, true, true);
    }

    #[test]
    fn an_instrument_at_one_side_is_not_a_held_voice() {
        let mut left = vec![0.0; 9 * SAMPLE_RATE as usize];
        mix(&mut left, 4.0, &sung(69.0, 3.2, 0.12));
        let right: Vec<f32> = left.iter().map(|sample| sample * 0.25).collect();
        let (_, during) = longest_held(&left, &right);
        assert!(during < 0.4, "{during}");
    }

    #[test]
    fn louder_kicks_are_stronger_hits_and_beats() {
        for (under, close) in [(0.0, 0.12), (1.0, 0.3)] {
            let levels = [1.0f32, 0.4, 0.7, 0.55];
            let mut music: Vec<f32> = song(8, false, true).iter().map(|sample| sample * under * 0.5).collect();
            for number in 0..32 {
                mix(&mut music, number as f32 * BEAT, &kick().iter().map(|sample| sample * levels[number % 4]).collect::<Vec<_>>());
            }
            let mut found = [(0u64, Vec::new()), (0u64, Vec::new())];
            hear_all(&music, &music, &ListenSettings::default(), |at, sound| {
                let heard = [(sound.hits[0].count, sound.hits[0].strength), (sound.beat_count, sound.last_beat_strength)];
                for ((count, strengths), (new_count, strength)) in found.iter_mut().zip(heard) {
                    let number = (at / BEAT) as usize;
                    // Late enough that the hit is at its loudest
                    if (at % BEAT - 0.2).abs() < 0.005 {
                        if new_count > *count && number >= 8 {
                            strengths.push((levels[number % 4], strength));
                        }
                        *count = new_count;
                    }
                }
            });
            for (kind, (_, strengths)) in ["bass hit", "beat"].into_iter().zip(&found) {
                println!("{kind} over {under}: {strengths:?}");
                assert!(strengths.len() >= 12, "{kind} over {under}: only {} found", strengths.len());
                let off = strengths.iter().map(|(level, strength)| (level - strength).abs()).sum::<f32>() / strengths.len() as f32;
                assert!(off < close, "{kind} over {under} is off by {off}: {strengths:?}");
            }
        }
    }

    #[test]
    fn every_rule_hears_its_own_range() {
        let ranged = |sound, lowest, highest| LightRule { sound, range: Some(SoundRange { lowest, highest }), ..LightRule::default() };
        let rules = [
            ranged(RuleSound::OwnRange, 40, 120),
            LightRule::default(),
            ranged(RuleSound::OwnRange, 6000, 16_000),
            ranged(RuleSound::OwnHit, 40, 120),
            ranged(RuleSound::OwnRange, 600, 1500),
        ];
        let ranges = RuleRanges::of(&rules);
        assert_eq!(rules.map(|rule| ranges.place(&rule)), [Some(0), None, Some(1), Some(0), Some(2)], "the same range is measured once");
        let mut music = vec![0.0; 8 * SAMPLE_RATE as usize];
        for number in 0..16 {
            if number % 2 == 0 { mix(&mut music, number as f32 * BEAT, &kick()) } else { mix(&mut music, number as f32 * BEAT, &hi_hat()) }
        }
        let heard = hear_all(&music, &music, &with_rules(&rules), |_, sound| sound.rule_ranges);
        let last = heard.last().unwrap();
        assert!((7..=9).contains(&last[0].hit.count), "{} kicks", last[0].hit.count);
        let high_hits = |place: usize| heard.windows(2).enumerate()
            .filter(|(_, pair)| pair[1][place].hit.count > pair[0][place].hit.count)
            .filter(|(at, _)| (*at as f32 / 100.0 / BEAT) as usize % 2 == 1).count();
        assert!(high_hits(0) == 0 && high_hits(1) >= 7, "{} {}", high_hits(0), high_hits(1));
        assert!(last[3].hit.count == 0 && last[3].level == 0.0, "a place without a range hears nothing");
    }

    #[test]
    fn a_kick_a_snare_and_a_hi_hat_are_told_apart() {
        let song = song(6, true, false);
        let heard = listen(&song, ListenSettings::default());
        assert_times(&heard.drums[0], (0..12).map(|number| number as f32), 4.0, "kick");
        assert_times(&heard.drums[1], (0..12).map(|number| number as f32 + 0.5), 4.0, "snare");
        // The snare hides the hi-hat that plays with it
        assert_times(&heard.drums[2], (0..48).filter(|number| number % 4 != 2).map(|number| number as f32 * 0.25), 4.0, "hi-hat");

        let mut settings = ListenSettings::default();
        settings.detect.kick.enabled = false;
        settings.detect.hit_gap_milliseconds = 400;
        let heard = listen(&song, settings);
        assert!(heard.drums[0].is_empty(), "the kick is off");
        assert!(heard.drums[2].windows(2).all(|two| two[1] - two[0] > 0.38), "hits keep the shortest gap");
    }

    #[test]
    fn a_whole_song_gives_its_bars_chords_and_bass_notes() {
        let heard = listen(&song(12, true, true), ListenSettings::default());
        // Bars start every 2 seconds, and are known after some of them
        assert_times(&heard.bars, (0..12).map(|bar| bar as f32 * 2.0), 12.0, "bars");
        for bar in 6..12 {
            // Near the end of the bar
            let state = &heard.states[bar * 20 + 17];
            let (notes, bass) = CHORDS[bar % 4];
            let expected = Chord { root: bass % 12, minor: (notes[1] - notes[0]) == 3 };
            assert_eq!((state.chord, state.bass_note), (Some(expected), Some(bass % 12)), "bar {bar}");
        }
        assert_eq!(heard.states.last().unwrap().drop.count, 0);
        assert_eq!(heard.states.last().unwrap().key, Some(DetectedKey { tonic: 0, minor: false }));
    }

    #[test]
    fn a_picked_range_hears_only_what_lies_in_it() {
        let song = song(6, true, false);
        let heard_in = |lowest, highest| {
            let mut settings = ListenSettings::default();
            settings.detect.own_range = OwnRange { lowest, highest, threshold: 3.0 };
            listen(&song, settings)
        };
        let deep = heard_in(30, 110);
        let near_a_kick = |time: f32| (time - time.round()).abs() < 0.04;
        let kicks = deep.own.iter().filter(|&&time| time > 3.9 && near_a_kick(time)).count();
        let others = deep.own.iter().filter(|&&time| time > 3.9 && !near_a_kick(time)).count();
        // The noise of a snare reaches down to the deepest sounds now and then
        assert!(kicks == 8 && others <= 2, "{:?}", deep.own);
        // Right after a kick, and right before the next sound
        assert!(deep.states[81].own_range > 0.5 && deep.states[78].own_range < 0.2, "{} {}", deep.states[81].own_range, deep.states[78].own_range);
        assert_times(&heard_in(9000, 16000).own, (0..48).map(|number| number as f32 * 0.25), 4.0, "bright hit");
    }

    #[test]
    fn the_tempo_and_the_bar_take_help() {
        let song = song(12, true, true);
        let mut settings = ListenSettings::default();
        let last = |settings| listen(&song, settings).states.pop().unwrap();
        let found = last(settings);
        assert!((found.tempo.unwrap().beats_per_minute - 120.0).abs() < 2.0);
        settings.detect.tempo_speed = TempoSpeed::Half;
        let half = last(settings);
        assert!((half.tempo.unwrap().beats_per_minute - 60.0).abs() < 1.0);
        assert!(half.beat_count * 10 < found.beat_count * 7, "{} of {} beats", half.beat_count, found.beat_count);
        settings.detect.tempo_speed = TempoSpeed::AsFound;
        settings.detect.beats_per_bar = 3;
        let bars = listen(&song, settings).bars;
        // This song has four beats in a bar, so the first beat may move
        let long_enough = bars.windows(2).filter(|two| (two[1] - two[0] - 1.5).abs() < 0.06).count();
        assert!(bars.len() > 5 && long_enough * 2 > bars.len(), "{bars:?}");
    }

    #[test]
    fn beat_sensitivity_leaves_out_or_adds_the_weaker_beats_of_a_song() {
        // Beats 2 and 4 are quieter
        let quieter = |times: f32| {
            let mut song = song(8, true, false);
            for (number, sample) in song.iter_mut().enumerate() {
                if (number as f32 / SAMPLE_RATE as f32 / BEAT) as usize % 2 == 1 {
                    *sample *= times;
                }
            }
            song
        };
        let count = |song: &[f32], beat_sensitivity: f32| {
            let mut settings = ListenSettings::default();
            settings.detect.beat_sensitivity = beat_sensitivity;
            let last = listen(song, settings).states.pop().unwrap();
            (last.beat_count, last.tempo.unwrap().beats_per_minute)
        };
        let clear = quieter(0.4);
        let ((strong, strong_tempo), (usual, usual_tempo)) = (count(&clear, 0.0), count(&clear, 0.5));
        assert_eq!(strong_tempo, usual_tempo, "the tempo stays");
        assert!((14..=19).contains(&strong) && usual >= 28, "{strong} strong of {usual} beats");
        let faint = quieter(0.15);
        let ((usual, _), (soft, _)) = (count(&faint, 0.5), count(&faint, 1.0));
        assert!(soft > usual, "{soft} with soft beats, {usual} without");
    }

    #[test]
    fn only_the_chosen_notes_and_key_count() {
        let c_major = song(1, false, true);
        let mut settings = ListenSettings::default();
        settings.detect.notes = std::array::from_fn(|note| note == 7);
        settings.detect.key = Some(DetectedKey { tonic: 2, minor: true });
        let last = listen(&c_major, settings).states.pop().unwrap();
        assert_eq!((last.note, last.key), (Some(7), Some(DetectedKey { tonic: 2, minor: true })));

        // F# does not sound, so nothing is left
        settings.detect.notes = std::array::from_fn(|note| note == 6);
        assert_eq!(listen(&c_major, settings).states.pop().unwrap().note, None);
        // Of C, E and G only E is in B major
        settings.detect.notes = [true; 12];
        settings.detect.key = Some(DetectedKey { tonic: 11, minor: false });
        settings.detect.only_key_notes = true;
        assert_eq!(listen(&c_major, settings).states.pop().unwrap().note, Some(4));
    }
}
