use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, Host};
use serde::{Deserialize, Serialize};

use super::beat_detection::Tempo;
use super::sound_analysis::{SoundAnalyzer, SoundLevels, STEP_LENGTH};
use super::sound_devices::{device_id, output_listener, sound_host};

/// How often the default output is checked, and a stream that failed is opened again.
const CHECK_INTERVAL: Duration = Duration::from_secs(2);
/// How long it has to stay silent before the user is told.
const SILENT_MESSAGE_AFTER: Duration = Duration::from_secs(5);
/// How fast the levels follow louder and quieter sound, so that slow frames do not pick single peaks.
const RISING_SECONDS: f32 = 0.03;
const FALLING_SECONDS: f32 = 0.25;

fn smooth(shown: f32, heard: f32, step_seconds: f32) -> f32 {
    let seconds = if heard > shown { RISING_SECONDS } else { FALLING_SECONDS };
    shown + (heard - shown) * (1.0 - (-step_seconds / seconds).exp())
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum SoundSource {
    /// What the default output plays.
    ThisComputer,
    /// A microphone, or the default one without an id.
    Room { microphone_id: Option<String> },
}

/// What the sound is like now. Holds no sound.
#[derive(Debug, Clone, Default)]
pub struct LiveSound {
    pub levels: SoundLevels,
    pub silent: bool,
    pub beat_count: u64,
    /// When the sound of the last beat was taken.
    pub last_beat_at: Option<Instant>,
    pub tempo: Option<Tempo>,
    /// How many times louder than the background noise the sound is.
    pub above_noise: f32,
    /// From 0 to 1, low for deep sounds and high for bright ones.
    pub tone: f32,
    /// Why nothing can be heard, if so.
    pub problem: String,
}

/// Listens while it exists. Dropping it closes the sound stream.
pub struct SoundInput {
    pub source: SoundSource,
    pub sound: Arc<Mutex<LiveSound>>,
    _stop: Sender<()>,
}

impl SoundInput {
    pub fn start(source: SoundSource) -> Self {
        let sound = Arc::new(Mutex::new(LiveSound::default()));
        let (stop, stopped) = channel::<()>();
        let (thread_source, thread_sound) = (source.clone(), sound.clone());
        std::thread::spawn(move || {
            let mut listening = None;
            loop {
                listening = keep_listening(listening, &thread_source, &thread_sound);
                match stopped.recv_timeout(CHECK_INTERVAL) {
                    Err(RecvTimeoutError::Timeout) => {}
                    _ => break,
                }
            }
        });
        Self { source, sound, _stop: stop }
    }
}

#[cfg(test)]
impl SoundInput {
    /// An input that hears nothing and opens no sound device.
    pub fn start_for_test() -> Self {
        Self { source: SoundSource::ThisComputer, sound: Default::default(), _stop: channel().0 }
    }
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
fn keep_listening(listening: Option<Listening>, source: &SoundSource, sound: &Arc<Mutex<LiveSound>>) -> Option<Listening> {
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
        match open_stream(&host, source, current_output_id, sound.clone()) {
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

fn open_stream(host: &Host, source: &SoundSource, output_id: Option<String>, sound: Arc<Mutex<LiveSound>>) -> Result<Listening, String> {
    let device = find_device(host, source)?;
    // On Windows and macOS, This computer opens the output itself
    let config = device.default_input_config().or_else(|_| device.default_output_config())
        .map_err(|error| format!("The sound input cannot be used: {error}"))?.config();
    let channel_count = usize::from(config.channels.max(1));
    let sample_rate = config.sample_rate;

    let failed = Arc::new(AtomicBool::new(false));
    let last_sound_at = Arc::new(Mutex::new(Instant::now()));
    let mut analyzer = SoundAnalyzer::new(sample_rate);
    let (callback_failed, callback_sound_at) = (failed.clone(), last_sound_at.clone());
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
            let mut sound = sound.lock().unwrap();
            analyzer.push(&mono, |step| {
                if !step.silent {
                    *callback_sound_at.lock().unwrap() = Instant::now();
                }
                let step_seconds = STEP_LENGTH as f32 / sample_rate as f32;
                let shown = sound.levels;
                sound.levels = SoundLevels {
                    volume: smooth(shown.volume, step.levels.volume, step_seconds),
                    bass: smooth(shown.bass, step.levels.bass, step_seconds),
                    middle: smooth(shown.middle, step.levels.middle, step_seconds),
                    high: smooth(shown.high, step.levels.high, step_seconds),
                };
                sound.above_noise = step.above_noise;
                sound.tone = step.tone;
                sound.silent = step.silent;
                sound.tempo = step.tempo;
                if let Some(beat_seconds) = step.beat_seconds {
                    sound.beat_count += 1;
                    sound.last_beat_at = Some(time_of(beat_seconds.max(0.0)));
                }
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
