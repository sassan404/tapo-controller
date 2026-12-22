use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use crate::music::color_sets::{color_state, corrected_custom_colors};
use crate::music::frame::Frame;
use crate::music::frame_writer::FrameSource;
use crate::music::light_touch::{cross_fade, vibrate, ColorEcho, LightNotes, LightTouch};
use crate::music::live_activity::{ActivityReader, LiveActivity, LiveSource};
use crate::segments::{SegmentColor, SegmentState};

const SLOWEST_CHANGES_PER_MINUTE: u16 = 6;
/// 2.5 per second, which stays below the 3 flashes per second of the flash limiter.
const FASTEST_CHANGES_PER_MINUTE: u16 = 150;
/// How steep the sharpest blink is. 1 is an even swell.
const SHARPEST_BLINK: f32 = 20.0;
/// The share of the time between colors that the sharpest blend takes.
const SHARPEST_BLEND: f32 = 0.08;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayMode {
    /// The colors change only when they are played.
    Hold,
    /// The light goes off and comes back with the next color.
    Blink,
    /// Each color turns into the next.
    Blend,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayLayout {
    /// The whole strip has one color at a time.
    OneColor,
    /// All colors side by side, which move on by one with every change.
    SideBySide,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PlaySettings {
    pub colors: Vec<SegmentColor>,
    pub mode: PlayMode,
    pub layout: PlayLayout,
    pub changes_per_minute: u16,
    /// From 0 sharp to 100 smooth.
    pub smoothness: u8,
    #[serde(default)]
    pub touch: LightTouch,
}

impl PlaySettings {
    pub fn corrected(self) -> Self {
        let mut colors = corrected_custom_colors(self.colors);
        if colors.is_empty() {
            colors.push(SegmentColor::Color { hue: 0, saturation: 100, brightness: 100 });
        }
        Self {
            colors,
            changes_per_minute: self.changes_per_minute.clamp(SLOWEST_CHANGES_PER_MINUTE, FASTEST_CHANGES_PER_MINUTE),
            smoothness: self.smoothness.min(100),
            touch: self.touch.corrected(),
            ..self
        }
    }
}

/// What the interface can change while it plays.
pub struct PlayChoices {
    pub settings: PlaySettings,
    pub notes: LightNotes,
}

impl PlayChoices {
    /// Whether a color that is played on the whole strip stays there.
    pub fn colors_stay(&self) -> bool {
        self.settings.mode == PlayMode::Hold
    }
}

pub struct PlaySource {
    choices: Arc<Mutex<PlayChoices>>,
    segment_count: usize,
    started_at: Instant,
    last_at: Option<Instant>,
    /// How many color changes have passed. It adds up, so that another speed never jumps.
    changes: f64,
    /// The color that was played or picked last and stays, in Hold.
    held: Option<SegmentState>,
    /// The colors and layout of the last frame.
    shown: Option<(Vec<SegmentColor>, PlayLayout)>,
    echo: ColorEcho,
}

impl PlaySource {
    pub fn new(choices: Arc<Mutex<PlayChoices>>, segment_count: usize) -> Self {
        Self {
            choices,
            segment_count,
            started_at: Instant::now(),
            last_at: None,
            changes: 0.0,
            held: None,
            shown: None,
            echo: ColorEcho::default(),
        }
    }
}

/// The color that was changed or added, if any.
fn picked_color(before: &[SegmentColor], now: &[SegmentColor]) -> Option<SegmentState> {
    if now.len() < before.len() {
        return None;
    }
    now.iter().enumerate().find(|(index, color)| before.get(*index) != Some(color)).map(|(_, color)| color_state(color))
}

/// The lights before anything is played over them, after this many color changes.
fn lights_at(settings: &PlaySettings, changes: f64, segment_count: usize) -> Vec<SegmentState> {
    let colors: Vec<SegmentState> = settings.colors.iter().map(color_state).collect();
    let smooth = f32::from(settings.smoothness) / 100.0;
    let (step, part) = match settings.mode {
        PlayMode::Hold => (0, 0.0),
        _ => (changes.floor() as usize, changes.fract() as f32),
    };
    // The light on, and how far the next color has come
    let (light, blended) = match settings.mode {
        PlayMode::Hold => (1.0, 0.0),
        PlayMode::Blink => {
            let swell = 0.5 - 0.5 * (TAU * part).cos();
            let steepness = SHARPEST_BLINK + (1.0 - SHARPEST_BLINK) * smooth;
            (((swell - 0.5) * steepness + 0.5).clamp(0.0, 1.0), 0.0)
        }
        PlayMode::Blend => {
            let width = SHARPEST_BLEND + (1.0 - SHARPEST_BLEND) * smooth;
            (1.0, ((part - (1.0 - width)) / width).clamp(0.0, 1.0))
        }
    };
    (0..segment_count).map(|position| {
        let place = match settings.layout {
            PlayLayout::OneColor => 0,
            PlayLayout::SideBySide => position * colors.len() / segment_count,
        };
        let (now, next) = (colors[(place + step) % colors.len()], colors[(place + step + 1) % colors.len()]);
        let [hue, saturation, brightness, _] = if blended > 0.0 { cross_fade(now, next, blended) } else { now };
        let brightness = if brightness == 0 { 0 } else { ((f32::from(brightness) * light).round() as u16).max(1) };
        [hue, saturation, brightness, 0]
    }).collect()
}

impl FrameSource for PlaySource {
    fn next_frame(&mut self, _from: Instant, until: Instant) -> Option<Frame> {
        let mut choices = self.choices.lock().unwrap();
        let settings = choices.settings.clone();
        // A pause of the strip must not skip many colors at once
        let elapsed = self.last_at.map_or(Duration::ZERO, |last| until.saturating_duration_since(last)).min(Duration::from_secs(1));
        self.last_at = Some(until);
        self.changes += elapsed.as_secs_f64() * f64::from(settings.changes_per_minute) / 60.0;

        let shown = self.shown.replace((settings.colors.clone(), settings.layout));
        if settings.mode != PlayMode::Hold {
            self.held = None;
        } else if let Some((colors, layout)) = shown.filter(|shown| shown.0 != settings.colors || shown.1 != settings.layout) {
            // A color that is picked shows at once, and its echo is the one before
            self.held = (layout == settings.layout && layout == PlayLayout::OneColor)
                .then(|| picked_color(&colors, &settings.colors))
                .flatten();
        }
        let mut segments = match &self.held {
            Some(color) => vec![*color; self.segment_count],
            None => lights_at(&settings, self.changes, self.segment_count),
        };
        self.echo.apply(&mut segments, until, &settings.touch, false);
        if let Some(color) = choices.notes.play(&mut segments, until, &settings.touch, settings.smoothness, false) {
            if settings.mode == PlayMode::Hold {
                self.held = Some(color);
                // The color faded in with its own echo
                self.echo = ColorEcho::default();
            }
        }
        let seconds = until.saturating_duration_since(self.started_at).as_secs_f32();
        vibrate(&mut segments, seconds, &settings.touch, false);
        Some(Frame::still(segments))
    }
}

impl LiveSource for PlaySource {
    fn activity_reader(&self) -> ActivityReader {
        let choices = Arc::downgrade(&self.choices);
        Arc::new(move || {
            let choices = choices.upgrade()?;
            let choices = choices.lock().unwrap();
            Some(LiveActivity::Play {
                mode: choices.settings.mode,
                colors: choices.settings.colors.iter().map(color_state).collect(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::flash_limit::FlashLimiter;
    use crate::music::light_touch::LightNote;

    const RED: SegmentState = [0, 100, 100, 0];
    const BLUE: SegmentState = [240, 100, 100, 0];
    const GREEN: SegmentState = [120, 100, 100, 0];
    const FRAME: Duration = Duration::from_millis(130);

    fn settings(mode: PlayMode, smoothness: u8) -> PlaySettings {
        PlaySettings {
            colors: [0, 240].map(|hue| SegmentColor::Color { hue, saturation: 100, brightness: 100 }).to_vec(),
            mode,
            layout: PlayLayout::OneColor,
            changes_per_minute: 60,
            smoothness,
            touch: LightTouch::default(),
        }
    }

    fn source(settings: PlaySettings) -> (PlaySource, Arc<Mutex<PlayChoices>>) {
        let choices = Arc::new(Mutex::new(PlayChoices { settings, notes: LightNotes::default() }));
        (PlaySource::new(choices.clone(), 50), choices)
    }

    fn note(id: u32, color: SegmentState, pressed_at: Instant, stays: bool) -> LightNote {
        LightNote { id, color, from: 0.0, to: 1.0, pressed_at, released_at: None, stays }
    }

    #[test]
    fn blinking_goes_dark_between_the_colors_and_the_slider_makes_it_soft() {
        let lights = |smoothness: u8, changes: f64| lights_at(&settings(PlayMode::Blink, smoothness), changes, 50)[10];
        assert_eq!([lights(0, 0.5), lights(0, 1.5), lights(0, 2.5)], [RED, BLUE, RED]);
        assert_eq!((lights(0, 0.05)[2], lights(0, 0.95)[2]), (1, 1));
        assert_eq!(lights(0, 0.35)[2], 100, "a sharp blink is fully on at once");
        assert!((20..80).contains(&lights(100, 0.3)[2]) || lights(100, 0.2)[2] < 50, "a smooth one swells");
        assert_eq!(lights(100, 0.5), RED);
    }

    #[test]
    fn blending_never_goes_dark_and_reaches_every_color() {
        for smoothness in [0, 50, 100] {
            for number in 0..100 {
                let color = lights_at(&settings(PlayMode::Blend, smoothness), f64::from(number) / 25.0, 50)[10];
                assert_eq!(color[2], 100);
                if number % 25 == 0 {
                    assert_eq!(color, if number / 25 % 2 == 0 { RED } else { BLUE });
                }
            }
        }
        let halfway = |smoothness| lights_at(&settings(PlayMode::Blend, smoothness), 0.5, 50)[10];
        assert_eq!(halfway(0), RED);
        assert_ne!(halfway(100), RED);
    }

    #[test]
    fn side_by_side_shows_all_colors_and_moves_them_on() {
        let mut side_by_side = settings(PlayMode::Blend, 0);
        side_by_side.layout = PlayLayout::SideBySide;
        let first = lights_at(&side_by_side, 0.0, 50);
        let second = lights_at(&side_by_side, 1.0, 50);
        assert_eq!((first[0], first[49], second[0], second[49]), (RED, BLUE, BLUE, RED));
    }

    #[test]
    fn a_played_color_stays_in_hold_and_passes_while_the_colors_blend() {
        let (mut playing, choices) = source(settings(PlayMode::Hold, 0));
        let start = Instant::now();
        assert_eq!(playing.next_frame(start, start).unwrap().segments, vec![RED; 50]);
        choices.lock().unwrap().notes.press(note(1, GREEN, start, true));
        let mut last = Vec::new();
        for number in 1..=40 {
            last = playing.next_frame(start, start + FRAME * number).unwrap().segments;
        }
        assert_eq!(last, vec![GREEN; 50]);
        choices.lock().unwrap().settings.touch.vividness = 40;
        assert_eq!(playing.next_frame(start, start + FRAME * 41).unwrap().segments[0][0], 120, "a slider does not take the color away");

        let (mut playing, choices) = source(settings(PlayMode::Blend, 0));
        playing.next_frame(start, start);
        choices.lock().unwrap().notes.press(note(1, GREEN, start, false));
        choices.lock().unwrap().notes.release(1, start + FRAME);
        assert_eq!(playing.next_frame(start, start + FRAME).unwrap().segments[25], GREEN);
        for number in 2..=40 {
            last = playing.next_frame(start, start + FRAME * number).unwrap().segments;
        }
        assert!(last.iter().all(|segment| segment[0] != 120));
    }

    #[test]
    fn a_picked_color_shows_in_hold_while_the_one_before_fades() {
        let (mut playing, choices) = source(settings(PlayMode::Hold, 0));
        let start = Instant::now();
        choices.lock().unwrap().settings.touch.echo = 50;
        playing.next_frame(start, start);
        choices.lock().unwrap().settings.colors[1] = SegmentColor::Color { hue: 120, saturation: 100, brightness: 100 };
        let first = playing.next_frame(start, start + FRAME).unwrap().segments[25];
        assert!((10..110).contains(&first[0]), "red and green together at first: {first:?}");
        for number in 2..=40 {
            playing.next_frame(start, start + FRAME * number);
        }
        assert_eq!(playing.next_frame(start, start + FRAME * 41).unwrap().segments, vec![GREEN; 50]);
        choices.lock().unwrap().settings.colors.pop();
        for number in 42..=90 {
            playing.next_frame(start, start + FRAME * number);
        }
        assert_eq!(playing.next_frame(start, start + FRAME * 91).unwrap().segments, vec![RED; 50]);
    }

    #[test]
    fn a_played_color_that_settles_does_not_bring_the_old_one_back() {
        let (mut playing, choices) = source(settings(PlayMode::Hold, 0));
        let start = Instant::now();
        choices.lock().unwrap().settings.touch.echo = 40;
        playing.next_frame(start, start);
        choices.lock().unwrap().notes.press(note(1, BLUE, start, true));
        let mut last = 0.0;
        for number in 1..=80 {
            let hue = f32::from(playing.next_frame(start, start + FRAME * number).unwrap().segments[25][0]);
            let distance = (hue - 240.0).abs().min(360.0 - (hue - 240.0).abs());
            assert!(number == 1 || distance <= last + 1.0, "frame {number}: {distance} after {last}");
            last = distance;
        }
        assert_eq!(last, 0.0);
    }

    #[test]
    fn another_speed_goes_on_from_the_same_color() {
        let (mut playing, choices) = source(settings(PlayMode::Blend, 0));
        let start = Instant::now();
        for number in 0..=81 {
            playing.next_frame(start, start + FRAME * number);
        }
        let before = playing.changes;
        choices.lock().unwrap().settings.changes_per_minute = 150;
        playing.next_frame(start, start + FRAME * 82);
        assert!(playing.changes - before < 0.5);
    }

    #[test]
    fn the_fastest_blinking_stays_within_the_flash_limit() {
        for smoothness in [0, 50, 100] {
            let mut fastest = settings(PlayMode::Blink, smoothness);
            fastest.changes_per_minute = 150;
            let (mut playing, _choices) = source(fastest);
            let (start, mut limiter, mut held_back) = (Instant::now(), FlashLimiter::default(), 0);
            for number in 0..200 {
                let mut segments = playing.next_frame(start, start + FRAME * number).unwrap().segments;
                let before = segments.clone();
                limiter.limit(&mut segments, start + FRAME * number);
                held_back += usize::from(before != segments);
            }
            assert!(held_back <= 4, "smoothness {smoothness}: {held_back} of 200 frames were held back");
        }
    }

    #[test]
    fn settings_from_the_interface_are_limited() {
        let request = serde_json::json!({
            "colors": [], "mode": "blink", "layout": "side_by_side", "changes_per_minute": 9000, "smoothness": 200,
            "touch": { "echo": 250, "tremble": 101, "tremble_speed": 0, "vividness": 200 },
        });
        let settings = serde_json::from_value::<PlaySettings>(request).unwrap().corrected();
        assert_eq!((settings.colors.len(), settings.changes_per_minute, settings.smoothness), (1, 150, 100));
        assert_eq!(settings.touch, LightTouch { echo: 100, tremble: 100, tremble_speed: 5, vividness: 100 });
    }
}
