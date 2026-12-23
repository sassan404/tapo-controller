//! Turns the samples of a sound input into everything the app knows about the sound.
use std::collections::VecDeque;
use std::time::Instant;

use super::bar_tracking::{BarClue, BarTracker};
use super::bass_and_chords::{BassNoteAnalyzer, BassNoteStep, Chord, ChordDetector, ChordStep, BASS_NOTE_DELAY_SECONDS, CHORD_DELAY_SECONDS};
use super::beat_detection::{GraphStep, HitDetector, Tempo};
use super::detect_settings::{DetectSettings, ListenSettings};
use super::drum_detection::DrumDetector;
use super::note_analysis::{strongest_allowed_note, ChromaAnalyzer, ChromaStep, DetectedKey, KeyTracker, CHROMA_STEP_LENGTH, NOTE_CLARITY};
use super::section_detection::SectionDetector;
use super::sound_analysis::{smooth_level, SoundAnalyzer, SoundLevels, SpectrumAnalyzer, STEP_LENGTH, WINDOW_LENGTH};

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
    /// Why nothing can be heard, if so.
    pub problem: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SoundHit {
    pub count: u64,
    pub last_at: Option<Instant>,
}

impl SoundHit {
    fn add(&mut self, at: Instant) {
        self.count += 1;
        self.last_at = Some(at);
    }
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
            problem: String::new(),
        }
    }
}

/// The graph steps since the last report, beside `LiveSound` so that copying the sound stays small.
#[derive(Default)]
pub struct SoundStepBuffer {
    steps: VecDeque<GraphStep>,
    step_milliseconds: f32,
}

impl SoundStepBuffer {
    pub fn push(&mut self, step: GraphStep, step_milliseconds: f32) {
        self.step_milliseconds = step_milliseconds;
        if self.steps.len() >= MAXIMUM_BUFFERED_STEPS {
            self.steps.pop_front();
        }
        self.steps.push_back(step);
    }

    /// Takes every step since the last call, and the length of one step.
    pub fn take(&mut self) -> (Vec<GraphStep>, f32) {
        (self.steps.drain(..).collect(), self.step_milliseconds)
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

    /// Adds newly recorded sound, and returns whether any of it was not silent. `time_of` tells
    /// when a moment was recorded, in seconds of sound.
    pub fn hear(
        &mut self,
        mono: &[f32],
        settings: &ListenSettings,
        time_of: impl Fn(f64) -> Instant,
        sound: &mut LiveSound,
        steps: &mut SoundStepBuffer,
    ) -> bool {
        self.hear_notes(mono, &settings.detect);
        let Self { analyzer, hits, drums, sections, bars, .. } = self;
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
        analyzer.set_drum_beats(settings.drum_beats);
        analyzer.push(mono, |step| {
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
            sound.tempo = step.tempo;
            if let Some(beat_seconds) = step.beat_seconds {
                sound.beat_count += 1;
                sound.last_beat_at = Some(time_of(beat_seconds.max(0.0)));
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
            let new_drum_hits = drums.add(step.drum_growth, step.seconds, &settings.detect);
            for (hit, seconds) in sound.drum_hits.iter_mut().zip(new_drum_hits) {
                if let Some(seconds) = seconds {
                    hit.add(time_of(middle_of(seconds)));
                }
            }

            let section = sections.add(step.loudness, step.silent, settings.detect.section_sensitivity);
            (sound.build_up, sound.quiet_break) = (section.build_up, section.quiet_break);
            if section.dropped {
                sound.drop.add(time_of(middle_of(step.seconds)));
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
            steps.push(step.graph, step_seconds * 1000.0);
        });
        heard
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

    #[test]
    fn the_step_buffer_sends_every_step_once_and_stays_limited() {
        let mut buffer = SoundStepBuffer::default();
        let steps: Vec<GraphStep> = (0..10).map(|number| GraphStep {
            strength: number as f32, needed: 2.0, is_beat: number % 3 == 0,
        }).collect();
        for &step in &steps {
            buffer.push(step, 10.5);
        }
        let (taken, step_milliseconds) = buffer.take();
        assert_eq!(taken, steps);
        assert_eq!(step_milliseconds, 10.5);
        let (empty, _) = buffer.take();
        assert!(empty.is_empty());

        for number in 0..1000 {
            buffer.push(GraphStep { strength: number as f32, needed: 2.0, is_beat: false }, 10.5);
        }
        let (taken, _) = buffer.take();
        assert_eq!(taken.len(), MAXIMUM_BUFFERED_STEPS);
        assert_eq!(taken.last().unwrap().strength, 999.0);
        assert_eq!(taken[0].strength, (1000 - MAXIMUM_BUFFERED_STEPS) as f32);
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
    }

    fn listen(song: &[f32], settings: ListenSettings) -> Heard {
        let start = Instant::now();
        let mut listener = SoundListener::new(SAMPLE_RATE);
        let (mut sound, mut steps) = (LiveSound::default(), SoundStepBuffer::default());
        let mut heard = Heard { states: Vec::new(), drums: Default::default(), bars: Vec::new() };
        for (number, samples) in song.chunks(480).enumerate() {
            let before = sound.clone();
            listener.hear(samples, &settings, |seconds| start + std::time::Duration::from_secs_f64(seconds), &mut sound, &mut steps);
            let at = |hit: SoundHit| (hit.last_at.unwrap() - start).as_secs_f32();
            for drum in 0..3 {
                if sound.drum_hits[drum].count > before.drum_hits[drum].count {
                    heard.drums[drum].push(at(sound.drum_hits[drum]));
                }
            }
            if sound.bar_start.count > before.bar_start.count {
                heard.bars.push(at(sound.bar_start));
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
