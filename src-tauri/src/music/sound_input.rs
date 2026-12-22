use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, Host};
use serde::{Deserialize, Serialize};

use super::beat_detection::{BeatLine, GraphStep, HitDetector, Tempo};
use super::note_analysis::{ChromaAnalyzer, ChromaStep, DetectedKey, KeyTracker};
use super::sound_analysis::{smooth_level, SoundAnalyzer, SoundLevels, SpectrumAnalyzer, STEP_LENGTH};
use super::sound_devices::{device_id, output_listener, sound_host};

/// How often the default output is checked, and a stream that failed is opened again.
const CHECK_INTERVAL: Duration = Duration::from_secs(2);
/// How long it has to stay silent before the user is told.
const SILENT_MESSAGE_AFTER: Duration = Duration::from_secs(5);
/// The graph steps are kept only until the next report, with a limit in case none is read.
const MAXIMUM_BUFFERED_STEPS: usize = 256;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum SoundSource {
    /// What the default output plays.
    ThisComputer,
    /// A microphone, or the default one without an id.
    Room { microphone_id: Option<String> },
}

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
    /// Why nothing can be heard, if so.
    pub problem: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SoundHit {
    pub count: u64,
    pub last_at: Option<Instant>,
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

/// Listens while it exists. Dropping it closes the sound stream.
pub struct SoundInput {
    pub source: SoundSource,
    pub sound: Arc<Mutex<LiveSound>>,
    steps: Arc<Mutex<SoundStepBuffer>>,
    /// Shared with the audio callback, so a new line takes effect without reopening the stream.
    beat_line: Arc<Mutex<Option<BeatLine>>>,
    hit_threshold: Arc<Mutex<f32>>,
    drum_beats: Arc<Mutex<bool>>,
    _stop: Sender<()>,
}

impl SoundInput {
    #[allow(dead_code)] // kept for callers that use the automatic line
    pub fn start(source: SoundSource) -> Self {
        Self::start_with_beat_line(source, None)
    }

    pub fn start_with_beat_line(source: SoundSource, beat_line: Option<BeatLine>) -> Self {
        Self::start_with_settings(source, beat_line, 3.0, false)
    }

    pub fn start_with_settings(source: SoundSource, beat_line: Option<BeatLine>, hit_threshold: f32, drum_beats: bool) -> Self {
        let sound = Arc::new(Mutex::new(LiveSound::default()));
        let steps = Arc::new(Mutex::new(SoundStepBuffer::default()));
        let beat_line = Arc::new(Mutex::new(beat_line));
        let hit_threshold = Arc::new(Mutex::new(corrected_hit_threshold(hit_threshold)));
        let drum_beats = Arc::new(Mutex::new(drum_beats));
        let (stop, stopped) = channel::<()>();
        let (thread_source, thread_sound) = (source.clone(), sound.clone());
        let (thread_steps, thread_beat_line, thread_hit_threshold, thread_drum_beats) =
            (steps.clone(), beat_line.clone(), hit_threshold.clone(), drum_beats.clone());
        std::thread::spawn(move || {
            let mut listening = None;
            loop {
                listening = keep_listening(
                    listening, &thread_source, &thread_sound, &thread_steps,
                    &thread_beat_line, &thread_hit_threshold, &thread_drum_beats,
                );
                match stopped.recv_timeout(CHECK_INTERVAL) {
                    Err(RecvTimeoutError::Timeout) => {}
                    _ => break,
                }
            }
        });
        Self { source, sound, steps, beat_line, hit_threshold, drum_beats, _stop: stop }
    }

    pub fn set_beat_line(&self, beat_line: Option<BeatLine>) {
        *self.beat_line.lock().unwrap() = beat_line;
    }

    pub fn set_hit_threshold(&self, hit_threshold: f32) {
        *self.hit_threshold.lock().unwrap() = corrected_hit_threshold(hit_threshold);
    }

    pub fn set_drum_beats(&self, drum_beats: bool) {
        *self.drum_beats.lock().unwrap() = drum_beats;
    }

    /// Takes every graph step since the last call, and the length of one step.
    pub fn take_steps(&self) -> (Vec<GraphStep>, f32) {
        self.steps.lock().unwrap().take()
    }
}

#[cfg(test)]
impl SoundInput {
    /// An input that hears nothing and opens no sound device.
    pub fn start_for_test() -> Self {
        Self {
            source: SoundSource::ThisComputer,
            sound: Default::default(),
            steps: Default::default(),
            beat_line: Arc::new(Mutex::new(None)),
            hit_threshold: Arc::new(Mutex::new(3.0)),
            drum_beats: Arc::new(Mutex::new(false)),
            _stop: channel().0,
        }
    }
}

fn corrected_hit_threshold(value: f32) -> f32 {
    if value.is_finite() { (value.clamp(1.5, 12.0) * 10.0).round() / 10.0 } else { 3.0 }
}

/// An open stream and what is known about it.
struct Listening {
    /// Which output it listens to, for This computer.
    output_id: Option<String>,
    failed: Arc<AtomicBool>,
    last_sound_at: Arc<Mutex<Instant>>,
    _stream: cpal::Stream,
}

fn report_problem(sound: &Mutex<LiveSound>, problem: String) {
    let mut sound = sound.lock().unwrap();
    if problem != sound.problem {
        log::info!("Sound input: {}", if problem.is_empty() { "hears sound" } else { &problem });
    }
    sound.problem = problem;
}

/// Opens the stream again when it failed or the default output changed, and reports silence.
fn keep_listening(
    listening: Option<Listening>,
    source: &SoundSource,
    sound: &Arc<Mutex<LiveSound>>,
    steps: &Arc<Mutex<SoundStepBuffer>>,
    beat_line: &Arc<Mutex<Option<BeatLine>>>,
    hit_threshold: &Arc<Mutex<f32>>,
    drum_beats: &Arc<Mutex<bool>>,
) -> Option<Listening> {
    let host = match sound_host() {
        Ok(host) => host,
        Err(problem) => {
            report_problem(sound, problem);
            return None;
        }
    };
    let current_output_id = match source {
        SoundSource::ThisComputer => host.default_output_device().as_ref().and_then(device_id),
        SoundSource::Room { .. } => None,
    };
    let is_usable = listening.as_ref()
        .is_some_and(|listening| !listening.failed.load(Ordering::SeqCst) && listening.output_id == current_output_id);
    let listening = if is_usable { listening } else {
        drop(listening);
        match open_stream(
            &host, source, current_output_id, sound.clone(), steps.clone(),
            beat_line.clone(), hit_threshold.clone(), drum_beats.clone(),
        ) {
            Ok(listening) => Some(listening),
            Err(problem) => {
                report_problem(sound, problem);
                return None;
            }
        }
    };

    let silent_for = listening.as_ref().map_or(Duration::ZERO, |listening| listening.last_sound_at.lock().unwrap().elapsed());
    let problem = match source {
        _ if silent_for < SILENT_MESSAGE_AFTER => String::new(),
        SoundSource::ThisComputer => "Nothing can be heard. Play some music on this computer.".to_string(),
        SoundSource::Room { .. } => "The microphone hears nothing. Check that it is connected and not muted.".to_string(),
    };
    report_problem(sound, problem);
    listening
}

fn find_device(host: &Host, source: &SoundSource) -> Result<Device, String> {
    match source {
        SoundSource::ThisComputer => {
            let output = host.default_output_device().ok_or("No sound output was found")?;
            output_listener(host, &output).ok_or_else(|| "The sound of this computer cannot be heard".to_string())
        }
        SoundSource::Room { microphone_id: None } => host.default_input_device().ok_or_else(|| "No microphone was found".to_string()),
        SoundSource::Room { microphone_id: Some(id) } => host.input_devices().ok()
            .and_then(|mut devices| devices.find(|device| device_id(device).as_ref() == Some(id)))
            .ok_or_else(|| "The chosen microphone was not found. Choose another one.".to_string()),
    }
}

fn open_stream(
    host: &Host,
    source: &SoundSource,
    output_id: Option<String>,
    sound: Arc<Mutex<LiveSound>>,
    steps: Arc<Mutex<SoundStepBuffer>>,
    beat_line: Arc<Mutex<Option<BeatLine>>>,
    hit_threshold: Arc<Mutex<f32>>,
    drum_beats: Arc<Mutex<bool>>,
) -> Result<Listening, String> {
    let device = find_device(host, source)?;
    // On Windows and macOS, This computer opens the output itself
    let config = device.default_input_config().or_else(|_| device.default_output_config())
        .map_err(|error| format!("The sound input cannot be used: {error}"))?.config();
    let channel_count = usize::from(config.channels.max(1));
    let sample_rate = config.sample_rate;

    let failed = Arc::new(AtomicBool::new(false));
    let last_sound_at = Arc::new(Mutex::new(Instant::now()));
    let mut analyzer = SoundAnalyzer::new(sample_rate);
    let mut spectrum_analyzer = SpectrumAnalyzer::new(sample_rate);
    let mut chroma_analyzer = ChromaAnalyzer::new(sample_rate);
    let mut key_tracker = KeyTracker::new(sample_rate);
    let mut live_chroma = ChromaStep::default();
    let mut live_key: Option<DetectedKey> = None;
    let mut live_mood = 0.0f32;
    let mut hit_detector = HitDetector::new(STEP_LENGTH as f64 / f64::from(sample_rate));
    let mut live_spectrum = [0.0; 16];
    let (callback_failed, callback_sound_at) = (failed.clone(), last_sound_at.clone());
    let step_seconds = STEP_LENGTH as f32 / sample_rate as f32;
    let step_milliseconds = step_seconds * 1000.0;
    let stream = device.build_input_stream::<f32, _, _>(
        config,
        move |samples, info| {
            let timestamp = info.timestamp();
            let taken_at = Instant::now().checked_sub(timestamp.callback.duration_since(timestamp.capture)).unwrap_or_else(Instant::now);
            let first_sample_seconds = analyzer.sample_count() as f64 / f64::from(sample_rate);
            let time_of = |seconds: f64| {
                let offset = Duration::from_secs_f64((seconds - first_sample_seconds).abs());
                if seconds >= first_sample_seconds { taken_at + offset } else { taken_at.checked_sub(offset).unwrap_or(taken_at) }
            };
            let mono: Vec<f32> = samples.chunks(channel_count)
                .map(|channels| channels.iter().sum::<f32>() / channel_count as f32)
                .collect();
            spectrum_analyzer.push(&mono, |new_spectrum| live_spectrum = new_spectrum);
            let spectrum = live_spectrum;
            chroma_analyzer.push(&mono, |step| {
                let (key, mood) = key_tracker.add(&step.chroma);
                live_chroma = step;
                live_key = key;
                live_mood = mood;
            });
            let beat_line = *beat_line.lock().unwrap();
            let hit_threshold = *hit_threshold.lock().unwrap();
            let drum_beats = *drum_beats.lock().unwrap();
            let mut sound = sound.lock().unwrap();
            analyzer.set_beat_line(beat_line);
            analyzer.set_drum_beats(drum_beats);
            analyzer.push(&mono, |step| {
                if !step.silent {
                    *callback_sound_at.lock().unwrap() = Instant::now();
                }
                let shown = sound.levels;
                sound.levels = SoundLevels {
                    volume: step.levels.volume,
                    bass: smooth_level(shown.bass, step.levels.bass, step_seconds),
                    middle: smooth_level(shown.middle, step.levels.middle, step_seconds),
                    high: smooth_level(shown.high, step.levels.high, step_seconds),
                };
                sound.spectrum = spectrum;
                sound.above_noise = step.above_noise;
                sound.tone = step.tone;
                sound.drums = smooth_level(sound.drums, step.drums, step_seconds);
                sound.melody = smooth_level(sound.melody, step.melody, step_seconds);
                sound.silent = step.silent;
                sound.tempo = step.tempo;
                sound.note = live_chroma.note;
                sound.note_clarity = live_chroma.clarity;
                sound.chroma = live_chroma.chroma;
                sound.key = live_key;
                sound.mood = live_mood;
                if let Some(beat_seconds) = step.beat_seconds {
                    sound.beat_count += 1;
                    sound.last_beat_at = Some(time_of(beat_seconds.max(0.0)));
                }
                let hit_onsets = if drum_beats {
                    [step.drum_onsets[1], step.drum_onsets[2], step.drum_onsets[3]]
                } else {
                    [step.bass_onset, step.middle_onset, step.high_onset]
                };
                for (band, hit_seconds) in hit_detector.add(
                    hit_onsets,
                    step.seconds,
                    hit_threshold,
                ).into_iter().enumerate() {
                    if let Some(hit_seconds) = hit_seconds {
                        sound.hits[band].count += 1;
                        let hit_at = (hit_seconds - (super::sound_analysis::WINDOW_LENGTH as f64 / 2.0) / f64::from(sample_rate)).max(0.0);
                        sound.hits[band].last_at = Some(time_of(hit_at));
                    }
                }
                steps.lock().unwrap().push(step.graph, step_milliseconds);
            });
        },
        move |error| {
            log::warn!("The sound input has a problem: {error}");
            if !matches!(error.kind(), cpal::ErrorKind::Xrun | cpal::ErrorKind::DeviceChanged) {
                callback_failed.store(true, Ordering::SeqCst);
            }
        },
        Some(Duration::from_secs(3)),
    ).map_err(|error| format!("The sound input could not be opened: {error}"))?;
    stream.play().map_err(|error| format!("The sound input could not be started: {error}"))?;
    Ok(Listening { output_id, failed, last_sound_at, _stream: stream })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::beat_detection::BeatSounds;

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

    #[test]
    fn a_new_beat_line_is_shared_with_the_listener() {
        let shared = Arc::new(Mutex::new(None));
        let input = SoundInput {
            source: SoundSource::ThisComputer,
            sound: Default::default(),
            steps: Default::default(),
            beat_line: shared.clone(),
            hit_threshold: Arc::new(Mutex::new(3.0)),
            drum_beats: Arc::new(Mutex::new(false)),
            _stop: channel().0,
        };
        let line = BeatLine { threshold: 3.5, shortest_gap_milliseconds: 600, sounds: BeatSounds::Bass };
        input.set_beat_line(Some(line));
        assert_eq!(*shared.lock().unwrap(), Some(line));
        input.set_beat_line(None);
        assert_eq!(*shared.lock().unwrap(), None);
        input.set_hit_threshold(8.4);
        assert_eq!(*input.hit_threshold.lock().unwrap(), 8.4);
        input.set_drum_beats(true);
        assert!(*input.drum_beats.lock().unwrap());
    }
}
