use std::sync::{Arc, Mutex};
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use super::beat_clock::BeatClock;
use super::frame::{keep_short_flashes, Frame};
use super::frame_writer::FrameSource;
use super::live_activity::{ActivityReader, LiveActivity, LiveSource};
use super::music_styles::{render, MusicStyle, StyleMoment};
use super::sound_input::{LiveSound, SoundInput};
use crate::segments::SegmentState;

/// How fast the lights settle in silence and wake up with music.
const WAKING_SECONDS: f32 = 0.3;
const SETTLING_SECONDS: f32 = 2.0;
/// How many times louder than the background noise music has to be, at the lowest and highest
/// sensitivity.
const LEAST_SENSITIVE_RATIO: f32 = 4.0;
const MOST_SENSITIVE_RATIO: f32 = 1.3;
/// How fast Flow drifts in silence, and how much faster with loud music, in segments per second.
const CALM_DRIFT_SPEED: f32 = 0.5;
const LIVELY_DRIFT_SPEED: f32 = 6.0;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct MusicSettings {
    pub style: MusicStyle,
    /// A color set from `color_sets`, `STRIP_COLORS` or the key of a saved scene.
    pub colors: String,
    /// From 0 to 1. Higher reacts to quieter music, and also to more noise.
    pub sensitivity: f32,
    /// From 0 to 1. Higher makes the lights change more.
    pub strength: f32,
}

/// What the interface can change while the music plays.
pub struct MusicChoices {
    pub settings: MusicSettings,
    pub palette: Vec<SegmentState>,
    pub input: Arc<SoundInput>,
}

/// Turns what the input hears into frames.
pub struct MusicSource {
    pub choices: Arc<Mutex<MusicChoices>>,
    clock: BeatClock,
    last_beat_count: u64,
    presence: f32,
    drift: f32,
    last_moment: Option<Instant>,
}

impl MusicSource {
    pub fn new(choices: Arc<Mutex<MusicChoices>>) -> Self {
        Self { choices, clock: BeatClock::default(), last_beat_count: 0, presence: 0.0, drift: 0.0, last_moment: None }
    }

    /// The next frame from what was heard, for tests without a sound device.
    pub fn frame_from(&mut self, sound: &LiveSound, settings: &MusicSettings, palette: &[SegmentState], from: Instant, until: Instant) -> Frame {
        let elapsed = self.last_moment.map_or(Duration::ZERO, |last| until.saturating_duration_since(last))
            .min(Duration::from_millis(500)).as_secs_f32();
        self.last_moment = Some(until);

        let sensitivity = settings.sensitivity.clamp(0.0, 1.0);
        let needed_ratio = LEAST_SENSITIVE_RATIO * (MOST_SENSITIVE_RATIO / LEAST_SENSITIVE_RATIO).powf(sensitivity);
        let hears_music = !sound.silent && sound.above_noise >= needed_ratio;
        let (target, seconds) = if hears_music { (1.0, WAKING_SECONDS) } else { (0.0, SETTLING_SECONDS) };
        self.presence += (target - self.presence) * (1.0 - (-elapsed / seconds).exp());
        if !hears_music && self.presence < 0.5 {
            self.clock.forget();
        }

        if sound.beat_count != self.last_beat_count {
            self.last_beat_count = sound.beat_count;
            if let (true, Some(heard_at)) = (hears_music, sound.last_beat_at) {
                self.clock.add_beat(Instant::from_std(heard_at));
            }
        }

        let drift_speed = CALM_DRIFT_SPEED + LIVELY_DRIFT_SPEED * sound.levels.volume * self.presence;
        let (drift_at_until, presence) = (self.drift + drift_speed * elapsed, self.presence);
        let tempo = sound.tempo;
        let clock = &self.clock;
        let colors = keep_short_flashes(from, until, |moment| {
            let seconds_before_until = until.saturating_duration_since(moment).as_secs_f32();
            render(settings.style, &StyleMoment {
                palette,
                levels: sound.levels,
                pulse: clock.pulse(moment, tempo),
                presence,
                strength: settings.strength,
                drift: drift_at_until - drift_speed * seconds_before_until,
            })
        });
        self.drift = drift_at_until % palette.len().max(1) as f32;
        Frame::still(colors)
    }
}

impl FrameSource for MusicSource {
    fn next_frame(&mut self, from: Instant, until: Instant) -> Option<Frame> {
        let (sound, settings, palette) = {
            let choices = self.choices.lock().unwrap();
            let sound = choices.input.sound.lock().unwrap().clone();
            (sound, choices.settings.clone(), choices.palette.clone())
        };
        Some(self.frame_from(&sound, &settings, &palette, from, until))
    }
}

impl LiveSource for MusicSource {
    /// Holds the choices weakly, as they keep the sound input open.
    fn activity_reader(&self) -> ActivityReader {
        let choices = Arc::downgrade(&self.choices);
        Arc::new(move || {
            let choices = choices.upgrade()?;
            let choices = choices.lock().unwrap();
            Some(LiveActivity::Music { style: choices.settings.style, colors: choices.palette.clone(), source: choices.input.source.clone() })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::beat_detection::Tempo;
    use crate::music::sound_analysis::SoundLevels;

    const FRAME: Duration = Duration::from_millis(130);

    fn settings(style: MusicStyle) -> MusicSettings {
        MusicSettings { style, colors: "disco".to_string(), sensitivity: 0.5, strength: 0.8 }
    }

    fn palette() -> Vec<SegmentState> {
        (0..50).map(|position| [(position * 7) as u16, 100, 100, 0]).collect()
    }

    /// Plays 20 seconds of sound and returns the frames.
    fn frames(style: MusicStyle, sound_at: impl Fn(f64, std::time::Instant) -> LiveSound) -> Vec<Frame> {
        let (start, standard_start) = (Instant::now(), std::time::Instant::now());
        let mut source = MusicSource::new_for_test();
        let mut from = start;
        (1..=(20_000 / FRAME.as_millis() as u32))
            .map(|number| {
                let until = start + FRAME * number;
                let sound = sound_at((until - start).as_secs_f64(), standard_start);
                let frame = source.frame_from(&sound, &settings(style), &palette(), from, until);
                from = until;
                frame
            })
            .collect()
    }

    impl MusicSource {
        fn new_for_test() -> Self {
            Self { choices: Arc::new(Mutex::new(MusicChoices {
                settings: settings(MusicStyle::Pulse),
                palette: palette(),
                input: Arc::new(SoundInput::start_for_test()),
            })), clock: BeatClock::default(), last_beat_count: 0, presence: 0.0, drift: 0.0, last_moment: None }
        }
    }

    /// Noise with a random beat now and then, which must not show.
    fn noise(seconds: f64, start: std::time::Instant) -> LiveSound {
        let beat_count = (seconds * 1.7) as u64;
        LiveSound {
            levels: SoundLevels { volume: 0.7 + 0.3 * (seconds * 13.0).sin() as f32, bass: 0.5, middle: 0.8, high: 0.9 },
            above_noise: 1.2,
            beat_count,
            last_beat_at: Some(start + Duration::from_secs_f64(beat_count as f64 / 1.7)),
            ..Default::default()
        }
    }

    /// Music at 120 BPM, with the beats heard 50 milliseconds late.
    fn music(seconds: f64, start: std::time::Instant) -> LiveSound {
        let beat_count = (seconds * 2.0 - 0.1).max(0.0) as u64;
        LiveSound {
            levels: SoundLevels { volume: 0.8, bass: 0.9, middle: 0.5, high: 0.3 },
            above_noise: 8.0,
            beat_count,
            last_beat_at: Some(start + Duration::from_secs_f64(beat_count as f64 / 2.0)),
            tempo: (seconds > 4.0).then_some(Tempo { beats_per_minute: 120.0, steady: true }),
            ..Default::default()
        }
    }

    #[test]
    fn noise_settles_into_calm_dim_colors_without_flicker() {
        for style in [MusicStyle::Pulse, MusicStyle::Level, MusicStyle::Spectrum] {
            let frames = frames(style, noise);
            let calm = &frames[frames.len() / 2..];
            assert!(calm.windows(2).all(|pair| pair[0] == pair[1]), "{style:?} flickers on noise");
            assert!(calm[0].segments.iter().all(|segment| segment[2] == 15), "{style:?}");
        }
        let silence = frames(MusicStyle::Pulse, |_, _| LiveSound { silent: true, ..Default::default() });
        assert!(silence.last().unwrap().segments.iter().all(|segment| segment[2] == 15));
    }

    #[test]
    fn the_activity_follows_the_choices_and_does_not_keep_the_sound_open() {
        let source = MusicSource::new_for_test();
        let read_activity = source.activity_reader();
        source.choices.lock().unwrap().settings.style = MusicStyle::Flow;
        let expected = LiveActivity::Music { style: MusicStyle::Flow, colors: palette(), source: crate::music::sound_input::SoundSource::ThisComputer };
        assert_eq!(read_activity(), Some(expected));
        assert_eq!(Arc::strong_count(&source.choices), 1);
        drop(source);
        assert_eq!(read_activity(), None);
    }

    #[test]
    fn music_pulses_with_every_beat() {
        let frames = frames(MusicStyle::Pulse, music);
        let brightness: Vec<u16> = frames.iter().map(|frame| frame.segments[0][2]).collect();
        let pulse_count = brightness[frames.len() / 2..].windows(2).filter(|pair| pair[1] >= pair[0] + 30).count();
        // 10 seconds at 120 BPM
        assert!((18..=21).contains(&pulse_count), "{pulse_count} pulses: {brightness:?}");
    }

    #[test]
    fn flow_drifts_slowly_in_silence_and_faster_with_music() {
        let moved = |sound_at: fn(f64, std::time::Instant) -> LiveSound| {
            let frames = frames(MusicStyle::Flow, sound_at);
            frames.windows(2).filter(|pair| pair[0] != pair[1]).count()
        };
        assert!(moved(music) > 2 * moved(noise));
    }
}
