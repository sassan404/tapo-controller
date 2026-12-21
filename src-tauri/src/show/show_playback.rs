use std::io::Cursor;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use cpal::traits::HostTrait;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};
use tokio::time::Instant;

use super::light_show::{Show, ShowRenderer};
use crate::music::frame::{keep_short_flashes, Frame};
use crate::music::frame_writer::FrameSource;
use crate::music::live_activity::{ActivityReader, LiveActivity, LiveSource};
use crate::music::sound_devices::sound_host;

/// A small output buffer, as everything in it is heard later than the player reports.
const OUTPUT_BUFFER_FRAMES: u32 = 1024;

/// Where the song was heard when it was asked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaybackSnapshot {
    pub heard_seconds: f64,
    pub paused: bool,
    pub finished: bool,
}

impl PlaybackSnapshot {
    /// Where the song is heard at `moment`, for a snapshot taken at `taken_at`.
    pub fn seconds_at(&self, taken_at: Instant, moment: Instant) -> f64 {
        if self.paused {
            return self.heard_seconds;
        }
        let offset = if moment >= taken_at { (moment - taken_at).as_secs_f64() } else { -(taken_at - moment).as_secs_f64() };
        (self.heard_seconds + offset).max(0.0)
    }
}

/// The player counts the samples that it has handed on, which are heard after the output buffer.
/// While paused, the buffer has been heard.
fn heard_seconds(position: Duration, paused: bool, output_latency: Duration) -> f64 {
    if paused { position } else { position.saturating_sub(output_latency) }.as_secs_f64()
}

/// Plays a song while it exists.
pub struct ShowPlayback {
    player: Mutex<Player>,
    output_latency: Duration,
    pub length_seconds: f64,
    /// Dropping it ends the thread, which owns the sound output.
    _stop: Sender<()>,
}

impl ShowPlayback {
    /// Blocks until the song is ready. It waits paused at `from_seconds`.
    pub fn start(song: Arc<[u8]>, song_kind: String, from_seconds: f64, volume: f32, length_seconds: f64) -> Result<Self, String> {
        let (stop, stopped) = channel::<()>();
        let (report, started) = channel();
        std::thread::spawn(move || match open_output(song, &song_kind, from_seconds, volume) {
            Ok((output, player, output_latency)) => {
                report.send(Ok((player, output_latency))).ok();
                stopped.recv().ok();
                drop(output);
            }
            Err(error) => {
                report.send(Err(error)).ok();
            }
        });
        let (player, output_latency) = started.recv().map_err(|_| "The sound output stopped unexpectedly".to_string())??;
        Ok(Self { player: Mutex::new(player), output_latency, length_seconds, _stop: stop })
    }

    pub fn snapshot(&self) -> PlaybackSnapshot {
        let player = self.player.lock().unwrap();
        let paused = player.is_paused();
        PlaybackSnapshot { heard_seconds: heard_seconds(player.get_pos(), paused, self.output_latency), paused, finished: player.empty() }
    }

    pub fn pause(&self) {
        self.player.lock().unwrap().pause();
    }

    pub fn resume(&self) {
        self.player.lock().unwrap().play();
    }

    pub fn seek(&self, seconds: f64) -> Result<(), String> {
        self.player.lock().unwrap().try_seek(Duration::from_secs_f64(seconds.max(0.0)))
            .map_err(|error| format!("Moving in the song failed: {error}"))
    }

    pub fn set_volume(&self, volume: f32) {
        self.player.lock().unwrap().set_volume(volume.clamp(0.0, 1.0));
    }
}

fn open_output(song: Arc<[u8]>, song_kind: &str, from_seconds: f64, volume: f32) -> Result<(MixerDeviceSink, Player, Duration), String> {
    let device = sound_host()?.default_output_device().ok_or("No sound output was found")?;
    let mut output = DeviceSinkBuilder::from_device(device)
        .and_then(|builder| builder.with_buffer_size(cpal::BufferSize::Fixed(OUTPUT_BUFFER_FRAMES)).open_stream())
        .or_else(|_| DeviceSinkBuilder::open_default_sink())
        .map_err(|error| format!("The sound output could not be opened: {error}"))?;
    output.log_on_drop(false);
    let samples_per_second = f64::from(u32::from(output.config().sample_rate()));
    let output_latency = Duration::from_secs_f64(2.0 * f64::from(OUTPUT_BUFFER_FRAMES) / samples_per_second);

    let player = Player::connect_new(output.mixer());
    player.pause();
    let byte_length = song.len() as u64;
    let decoder = Decoder::builder()
        .with_data(Cursor::new(song))
        .with_byte_len(byte_length)
        .with_hint(song_kind)
        .build()
        .map_err(|error| format!("The song cannot be played: {error}"))?;
    player.append(decoder);
    if from_seconds > 0.0 {
        if let Err(error) = player.try_seek(Duration::from_secs_f64(from_seconds)) {
            log::warn!("The song could not start at {from_seconds} s: {error}");
        }
    }
    player.set_volume(volume.clamp(0.0, 1.0));
    Ok((output, player, output_latency))
}

/// The show to play, which can be replaced while it plays.
pub type ShownShow = Arc<Mutex<Arc<Show>>>;

/// Lights the strip at the song's heard position.
pub struct ShowSource {
    playback: Arc<ShowPlayback>,
    shown: ShownShow,
    rendered: Arc<Show>,
    renderer: ShowRenderer,
    segment_count: usize,
}

impl ShowSource {
    pub fn new(playback: Arc<ShowPlayback>, shown: ShownShow, segment_count: usize) -> Self {
        let rendered = shown.lock().unwrap().clone();
        let renderer = ShowRenderer::new(&rendered, segment_count);
        Self { playback, shown, rendered, renderer, segment_count }
    }
}

impl FrameSource for ShowSource {
    fn next_frame(&mut self, from: Instant, until: Instant) -> Option<Frame> {
        let snapshot = self.playback.snapshot();
        if snapshot.finished {
            return None;
        }
        let current = self.shown.lock().unwrap().clone();
        if !Arc::ptr_eq(&current, &self.rendered) {
            self.renderer = ShowRenderer::new(&current, self.segment_count);
            self.rendered = current;
        }
        let taken_at = Instant::now();
        Some(Frame::still(keep_short_flashes(from, until, |moment| self.renderer.render(snapshot.seconds_at(taken_at, moment)))))
    }
}

impl LiveSource for ShowSource {
    /// Holds the playback weakly, as it plays the song while it exists.
    fn activity_reader(&self) -> ActivityReader {
        let (playback, shown) = (Arc::downgrade(&self.playback), self.shown.clone());
        Arc::new(move || {
            let playback = playback.upgrade()?;
            let snapshot = playback.snapshot();
            let show = shown.lock().unwrap().clone();
            Some(LiveActivity::Show {
                title: show.title.clone(),
                colors: show.colors.clone(),
                seconds: snapshot.heard_seconds,
                length_seconds: playback.length_seconds,
                paused: snapshot.paused,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heard_position_follows_the_clock_until_paused() {
        let taken_at = Instant::now();
        let playing = PlaybackSnapshot { heard_seconds: 60.0, paused: false, finished: false };
        assert_eq!(playing.seconds_at(taken_at, taken_at + Duration::from_millis(70)), 60.07);
        assert_eq!(playing.seconds_at(taken_at + Duration::from_millis(250), taken_at), 59.75);
        let paused = PlaybackSnapshot { paused: true, ..playing };
        assert_eq!(paused.seconds_at(taken_at, taken_at + Duration::from_secs(5)), 60.0);
    }

    #[test]
    fn the_output_buffer_is_heard_later_while_playing() {
        let latency = Duration::from_millis(43);
        assert_eq!(heard_seconds(Duration::from_millis(10_043), false, latency), 10.0);
        assert_eq!(heard_seconds(Duration::from_millis(10_043), true, latency), 10.043);
        assert_eq!(heard_seconds(Duration::from_millis(20), false, latency), 0.0);
    }

    #[test]
    fn hours_of_playing_lose_no_time() {
        // The player counts samples, so the position after three hours is exact
        let position = Duration::from_secs(3 * 3600) + Duration::from_micros(250);
        assert_eq!(heard_seconds(position, true, Duration::ZERO), 10800.00025);
    }
}
