use std::f32::consts::TAU;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use super::sound_devices::sound_host;

pub const CLICK_INTERVAL: Duration = Duration::from_secs(2);
const CLICK_SECONDS: f32 = 0.03;
const CLICK_FREQUENCY: f32 = 1500.0;
const CLICK_VOLUME: f32 = 0.4;

/// Returns the loudness of one moment, with a click at the start of every interval.
fn click_sample(position: u64, sample_rate: u32) -> f32 {
    let seconds = (position % (CLICK_INTERVAL.as_secs() * u64::from(sample_rate))) as f32 / sample_rate as f32;
    if seconds >= CLICK_SECONDS {
        return 0.0;
    }
    (seconds * CLICK_FREQUENCY * TAU).sin() * (1.0 - seconds / CLICK_SECONDS) * CLICK_VOLUME
}

/// Plays a click every 2 seconds while it exists.
pub struct ClickPlayer {
    /// Dropping it ends the thread, which owns the sound stream.
    _stop: Sender<()>,
}

impl ClickPlayer {
    /// Blocks until the sound plays. `on_click` gets the moment when each click can be heard.
    pub fn start(on_click: impl FnMut(Instant) + Send + 'static) -> Result<Self, String> {
        let (stop, stopped) = channel();
        let (report_start, started) = channel();
        std::thread::spawn(move || match open_stream(on_click) {
            Ok(_stream) => {
                report_start.send(Ok(())).ok();
                wait_until_dropped(stopped);
            }
            Err(error) => {
                report_start.send(Err(error)).ok();
            }
        });
        started.recv().map_err(|_| "The sound output stopped unexpectedly".to_string())??;
        Ok(Self { _stop: stop })
    }
}

fn wait_until_dropped(stopped: Receiver<()>) {
    stopped.recv().ok();
}

fn open_stream(mut on_click: impl FnMut(Instant) + Send + 'static) -> Result<cpal::Stream, String> {
    let output = sound_host()?.default_output_device().ok_or("No sound output was found")?;
    let config = output.default_output_config()
        .map_err(|error| format!("The sound output cannot be used: {error}"))?.config();
    let channel_count = usize::from(config.channels);
    let click_length = CLICK_INTERVAL.as_secs() * u64::from(config.sample_rate);

    let mut position = 0;
    let stream = output.build_output_stream::<f32, _, _>(
        config,
        move |samples, info| {
            let timestamp = info.timestamp();
            let heard_at = Instant::now() + timestamp.playback.duration_since(timestamp.callback);
            for (offset, channels) in samples.chunks_mut(channel_count).enumerate() {
                if position % click_length == 0 {
                    on_click(heard_at + Duration::from_secs_f64(offset as f64 / f64::from(config.sample_rate)));
                }
                channels.fill(click_sample(position, config.sample_rate));
                position += 1;
            }
        },
        |error| log::warn!("The click sound has a problem: {error}"),
        Some(Duration::from_secs(3)),
    ).map_err(|error| format!("The sound output could not be opened: {error}"))?;
    stream.play().map_err(|error| format!("The sound output could not be started: {error}"))?;
    Ok(stream)
}
