use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, Host};
use serde::{Deserialize, Serialize};

use super::beat_detection::GraphStep;
use super::detect_settings::ListenSettings;
use super::sound_devices::{device_id, output_listener, sound_host};
use super::sound_listener::{LiveSound, SoundListener, SoundStepBuffer, GRAPH_COUNT};
use super::stereo::Sides;

/// How often the default output is checked, and a stream that failed is opened again.
const CHECK_INTERVAL: Duration = Duration::from_secs(2);
/// How long it has to stay silent before the user is told.
const SILENT_MESSAGE_AFTER: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum SoundSource {
    /// What the default output plays.
    ThisComputer,
    /// A microphone, or the default one without an id.
    Room { microphone_id: Option<String> },
}

/// A beat that the user marked, with the moment it was marked.
#[derive(Debug, Clone, Copy)]
struct MarkedBeat {
    at: Instant,
    is_first_of_bar: bool,
}

/// What the audio callback shares with the rest of the app.
#[derive(Clone, Default)]
struct Shared {
    sound: Arc<Mutex<LiveSound>>,
    steps: Arc<Mutex<SoundStepBuffer>>,
    /// A change takes effect without reopening the stream.
    settings: Arc<Mutex<ListenSettings>>,
    marked_beat: Arc<Mutex<Option<MarkedBeat>>>,
}

/// Listens while it exists. Dropping it closes the sound stream.
pub struct SoundInput {
    pub source: SoundSource,
    pub sound: Arc<Mutex<LiveSound>>,
    shared: Shared,
    _stop: Sender<()>,
}

impl SoundInput {
    pub fn start(source: SoundSource, settings: ListenSettings) -> Self {
        let shared = Shared { settings: Arc::new(Mutex::new(settings)), ..Default::default() };
        let (stop, stopped) = channel::<()>();
        let (thread_source, thread_shared) = (source.clone(), shared.clone());
        std::thread::spawn(move || {
            let mut listening = None;
            loop {
                listening = keep_listening(listening, &thread_source, &thread_shared);
                match stopped.recv_timeout(CHECK_INTERVAL) {
                    Err(RecvTimeoutError::Timeout) => {}
                    _ => break,
                }
            }
        });
        Self { source, sound: shared.sound.clone(), shared, _stop: stop }
    }

    pub fn change_settings(&self, settings: ListenSettings) {
        *self.shared.settings.lock().unwrap() = settings;
    }

    /// The user says that a beat is now, and whether it is the first of a bar.
    pub fn mark_beat(&self, is_first_of_bar: bool) {
        *self.shared.marked_beat.lock().unwrap() = Some(MarkedBeat { at: Instant::now(), is_first_of_bar });
    }

    /// Takes every graph step since the last call, and the length of one step.
    pub fn take_steps(&self) -> (Vec<[GraphStep; GRAPH_COUNT]>, f32) {
        self.shared.steps.lock().unwrap().take()
    }
}

#[cfg(test)]
impl SoundInput {
    /// An input that hears nothing and opens no sound device.
    pub fn start_for_test() -> Self {
        let shared = Shared::default();
        Self { source: SoundSource::ThisComputer, sound: shared.sound.clone(), shared, _stop: channel().0 }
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
fn keep_listening(
    listening: Option<Listening>,
    source: &SoundSource,
    shared: &Shared,
) -> Option<Listening> {
    let sound = &shared.sound;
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
        match open_stream(&host, source, current_output_id, shared.clone()) {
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
    shared: Shared,
) -> Result<Listening, String> {
    let device = find_device(host, source)?;
    // On Windows and macOS, This computer opens the output itself
    let config = device.default_input_config().or_else(|_| device.default_output_config())
        .map_err(|error| format!("The sound input cannot be used: {error}"))?.config();
    let channel_count = usize::from(config.channels.max(1));
    let sample_rate = config.sample_rate;

    let has_center = *source == SoundSource::ThisComputer;
    let failed = Arc::new(AtomicBool::new(false));
    let last_sound_at = Arc::new(Mutex::new(Instant::now()));
    let mut listener = SoundListener::new(sample_rate);
    let (callback_failed, callback_sound_at) = (failed.clone(), last_sound_at.clone());
    let stream = device.build_input_stream::<f32, _, _>(
        config,
        move |samples, info| {
            let timestamp = info.timestamp();
            let taken_at = Instant::now().checked_sub(timestamp.callback.duration_since(timestamp.capture)).unwrap_or_else(Instant::now);
            let first_sample_seconds = listener.seconds();
            let time_of = |seconds: f64| {
                let offset = Duration::from_secs_f64((seconds - first_sample_seconds).abs());
                if seconds >= first_sample_seconds { taken_at + offset } else { taken_at.checked_sub(offset).unwrap_or(taken_at) }
            };
            if let Some(beat) = shared.marked_beat.lock().unwrap().take() {
                let seconds = if beat.at >= taken_at {
                    first_sample_seconds + (beat.at - taken_at).as_secs_f64()
                } else {
                    first_sample_seconds - (taken_at - beat.at).as_secs_f64()
                };
                listener.mark_beat(seconds, beat.is_first_of_bar);
            }
            let mono: Vec<f32> = samples.chunks(channel_count)
                .map(|channels| channels.iter().sum::<f32>() / channel_count as f32)
                .collect();
            let channel = |number: usize| samples.iter().skip(number).step_by(channel_count).copied().collect::<Vec<f32>>();
            let (left, right) = (channel(0), channel(1.min(channel_count - 1)));
            let settings = *shared.settings.lock().unwrap();
            let heard = listener.hear(
                &mono, &Sides { left: &left, right: &right, has_center }, &settings, time_of,
                &mut shared.sound.lock().unwrap(), &mut shared.steps.lock().unwrap(),
            );
            if heard {
                *callback_sound_at.lock().unwrap() = Instant::now();
            }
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
    use crate::music::beat_detection::{BeatLine, BeatSounds};

    #[test]
    fn new_settings_are_shared_with_the_listener() {
        let input = SoundInput::start_for_test();
        let shared = input.shared.settings.clone();
        let line = BeatLine { threshold: 3.5, shortest_gap_milliseconds: 600, sounds: BeatSounds::Bass };
        let settings = ListenSettings { beat_line: Some(line), hit_threshold: 8.4, drum_beats: true, ..Default::default() };
        input.change_settings(settings);
        assert_eq!(*shared.lock().unwrap(), settings);
    }
}
