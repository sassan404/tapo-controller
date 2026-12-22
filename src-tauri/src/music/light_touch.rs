//! What can be laid over any lights that the app draws: an echo of earlier colors, colors that are
//! played by hand, and vibration. Music and Play share it, and the flash limiter still comes last.
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::time::Duration;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use crate::live_scenes::color_mixing::mix;
use crate::segments::SegmentState;

const SHORTEST_ECHO_SECONDS: f32 = 0.4;
const LONGEST_ECHO_SECONDS: f32 = 4.0;
/// An echo that is younger than this is not replaced, so that a blend leaves one echo and not many.
const ECHO_KEPT: Duration = Duration::from_millis(300);
/// How much of the light the earlier color gets at first, where colors may be mixed.
const ECHO_SHARE: f32 = 0.55;
/// Below this the earlier color counts as gone.
const ECHO_GONE: f32 = 0.05;
/// Where colors must not be mixed, every second segment keeps the earlier color down to this level.
const ECHO_GIVES_WAY: f32 = 0.25;
/// How far the hue trembles to each side at full depth.
const TREMBLE_DEGREES: f32 = 25.0;
/// Below the change that the flash limiter counts, so trembling alone is never a flash.
const TREMBLE_DIMMING: f32 = 0.18;
/// Trembling moves along the strip, one round about every 8 segments.
const TREMBLE_ROUNDS_PER_SEGMENT: f32 = 0.13;
const LEAST_VIVID: f32 = 0.3;
/// Below this saturation a color counts as white, which has no hue to change.
const WHITE_SATURATION: u16 = 8;
const MOST_NOTES: usize = 24;
/// A key that is never released, as when the window loses the keyboard, lets go by itself.
const LONGEST_HELD: Duration = Duration::from_secs(30);
/// A short tap is at full strength for at least this long, so that a frame shows it.
const SHORTEST_SHOWN_SECONDS: f32 = 0.15;

pub const VIVIDNESS_AS_PICKED: u8 = 50;

fn default_tremble_speed() -> u8 { 12 }
fn default_vividness() -> u8 { VIVIDNESS_AS_PICKED }

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct LightTouch {
    /// How long an earlier color stays, from 0 (no echo) to 100.
    #[serde(default)]
    pub echo: u8,
    /// How far the colors tremble, from 0 to 100.
    #[serde(default)]
    pub tremble: u8,
    /// In tenths of a round per second, from 5 to 25, as the strip shows about 7 frames per second.
    #[serde(default = "default_tremble_speed")]
    pub tremble_speed: u8,
    /// From 0 (pale) over 50 (as picked) to 100 (as strong as possible).
    #[serde(default = "default_vividness")]
    pub vividness: u8,
}

impl Default for LightTouch {
    fn default() -> Self {
        Self { echo: 0, tremble: 0, tremble_speed: default_tremble_speed(), vividness: VIVIDNESS_AS_PICKED }
    }
}

impl LightTouch {
    pub fn corrected(self) -> Self {
        Self {
            echo: self.echo.min(100),
            tremble: self.tremble.min(100),
            tremble_speed: self.tremble_speed.clamp(5, 25),
            vividness: self.vividness.min(100),
        }
    }

    pub fn echo_seconds(&self) -> Option<f32> {
        (self.echo > 0).then(|| {
            SHORTEST_ECHO_SECONDS + (LONGEST_ECHO_SECONDS - SHORTEST_ECHO_SECONDS) * f32::from(self.echo.min(100)) / 100.0
        })
    }
}

/// Fades from one light to another. The brighter one gives more of the color, so that a dark
/// segment does not tint the other.
pub fn cross_fade(from: SegmentState, to: SegmentState, share: f32) -> SegmentState {
    let share = if share.is_finite() { share.clamp(0.0, 1.0) } else { 1.0 };
    let (from_light, to_light) = (f32::from(from[2]) * (1.0 - share), f32::from(to[2]) * share);
    if to_light <= 0.0 && from_light <= 0.0 {
        return if share < 0.5 { from } else { to };
    }
    let [hue, saturation, _, _] = mix(&[(from, from_light), (to, to_light)]);
    [hue, saturation, ((from_light + to_light).round() as u16).clamp(1, 100), 0]
}

/// Like `cross_fade`, but with one of the two colors, never one in between.
fn cross_fade_unmixed(from: SegmentState, to: SegmentState, share: f32) -> SegmentState {
    let share = share.clamp(0.0, 1.0);
    let (from_light, to_light) = (f32::from(from[2]) * (1.0 - share), f32::from(to[2]) * share);
    let color = if to_light >= from_light { to } else { from };
    let light = (from_light + to_light).round() as u16;
    [color[0], color[1], if color[2] == 0 { 0 } else { light.clamp(1, 100) }, 0]
}

fn fade(from: SegmentState, to: SegmentState, share: f32, strict_colors: bool) -> SegmentState {
    if strict_colors { cross_fade_unmixed(from, to, share) } else { cross_fade(from, to, share) }
}

fn is_another_color(first: SegmentState, second: SegmentState) -> bool {
    let both_pale = first[1] < 15 && second[1] < 15;
    let hue_distance = (i32::from(first[0]) - i32::from(second[0])).rem_euclid(360);
    !both_pale && (hue_distance.min(360 - hue_distance) > 20 || first[1].abs_diff(second[1]) > 25)
}

#[derive(Clone, Copy)]
struct EchoSegment {
    /// The color that shows now, with the most light it recently had.
    current: SegmentState,
    peak: f32,
    earlier: Option<(SegmentState, Instant)>,
}

/// Lets the color that a segment had before fade slowly while the new one shows.
#[derive(Default)]
pub struct ColorEcho {
    segments: Vec<EchoSegment>,
    last_at: Option<Instant>,
}

impl ColorEcho {
    pub fn apply(&mut self, segments: &mut [SegmentState], at: Instant, touch: &LightTouch, strict_colors: bool) {
        let Some(echo_seconds) = touch.echo_seconds() else {
            self.segments.clear();
            return;
        };
        if self.segments.len() != segments.len() {
            self.segments = segments.iter()
                .map(|&current| EchoSegment { current, peak: f32::from(current[2]), earlier: None })
                .collect();
        }
        let elapsed = self.last_at.map_or(0.0, |last| at.saturating_duration_since(last).as_secs_f32());
        self.last_at = Some(at);
        for (position, (echo, shown)) in self.segments.iter_mut().zip(segments.iter_mut()).enumerate() {
            let color = *shown;
            // Dark segments stay dark, and a white flash passes without an echo
            if color[2] == 0 || color[1] == 0 {
                continue;
            }
            if echo.current[2] > 0 && is_another_color(echo.current, color) {
                let is_kept = echo.earlier.is_some_and(|(_, since)| at.saturating_duration_since(since) < ECHO_KEPT);
                if !is_kept {
                    let light = echo.peak.round().clamp(1.0, 100.0) as u16;
                    echo.earlier = Some(([echo.current[0], echo.current[1], light, 0], at));
                }
                (echo.current, echo.peak) = (color, f32::from(color[2]));
            } else {
                if echo.current[2] == 0 {
                    echo.current = color;
                }
                echo.peak = (echo.peak * (-elapsed).exp()).max(f32::from(color[2]));
            }

            let Some((earlier, since)) = echo.earlier else { continue };
            let level = (-3.0 * at.saturating_duration_since(since).as_secs_f32() / echo_seconds).exp();
            if level < ECHO_GONE {
                echo.earlier = None;
            } else if !strict_colors {
                *shown = cross_fade(color, earlier, ECHO_SHARE * level);
            } else if position % 2 == 1 && level > ECHO_GIVES_WAY {
                let light = (f32::from(earlier[2]) * level).round().max(1.0) as u16;
                *shown = [earlier[0], earlier[1], light, 0];
            }
        }
    }
}

/// One color played by hand on a part of the strip, from 0 (its start) to 1 (its end).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightNote {
    /// The key or pad that holds it.
    pub id: u32,
    pub color: SegmentState,
    pub from: f32,
    pub to: f32,
    pub pressed_at: Instant,
    pub released_at: Option<Instant>,
    /// Becomes the light of the strip instead of fading after the release.
    pub stays: bool,
}

/// How notes come and go.
#[derive(Debug, Clone, Copy)]
struct NoteTiming {
    spread_seconds: f32,
    attack_seconds: f32,
    release_seconds: f32,
    echo_seconds: Option<f32>,
}

impl NoteTiming {
    fn new(touch: &LightTouch, smoothness: u8) -> Self {
        let smooth = f32::from(smoothness.min(100)) / 100.0;
        let echo_seconds = touch.echo_seconds();
        Self {
            spread_seconds: 0.25 + 0.75 * smooth,
            attack_seconds: 0.02 + 0.6 * smooth,
            release_seconds: echo_seconds.unwrap_or(0.0).max(0.15 + 0.6 * smooth),
            echo_seconds,
        }
    }
}

impl LightNote {
    /// From 0 to 1 at a place along the strip. The note spreads from the middle of its part.
    fn level(&self, along: f32, at: Instant, timing: &NoteTiming) -> f32 {
        if along < self.from || along > self.to {
            return 0.0;
        }
        let delay = (along - (self.from + self.to) / 2.0).abs() * 2.0 * timing.spread_seconds;
        let since = at.saturating_duration_since(self.pressed_at).as_secs_f32() - delay;
        if since < 0.0 || at < self.pressed_at {
            return 0.0;
        }
        let rise = (since / timing.attack_seconds).min(1.0);
        if self.stays {
            // The light from before fades for as long as the echo lasts
            return timing.echo_seconds.map_or(rise, |seconds| 1.0 - (-3.0 * since / seconds).exp());
        }
        let Some(released_at) = self.released_at else { return rise };
        let held = released_at.saturating_duration_since(self.pressed_at).as_secs_f32() - delay;
        let fades_from = held.max(timing.attack_seconds + SHORTEST_SHOWN_SECONDS);
        if since <= fades_from { rise } else { (-3.0 * (since - fades_from) / timing.release_seconds).exp() }
    }

    /// Whether it no longer changes: gone, or for one that stays, fully there.
    fn is_finished(&self, at: Instant, timing: &NoteTiming) -> bool {
        let since = at.saturating_duration_since(self.pressed_at).as_secs_f32();
        if self.stays {
            return since > timing.spread_seconds + timing.attack_seconds.max(timing.echo_seconds.unwrap_or(0.0) * 1.7);
        }
        self.released_at.is_some_and(|released_at| {
            let held = released_at.saturating_duration_since(self.pressed_at).as_secs_f32();
            let longest = held.max(timing.spread_seconds + timing.attack_seconds + SHORTEST_SHOWN_SECONDS);
            since > longest + timing.release_seconds * 1.7
        })
    }
}

/// The notes that are held or still fading, the newest last.
#[derive(Debug, Default)]
pub struct LightNotes {
    notes: VecDeque<LightNote>,
}

impl LightNotes {
    pub fn press(&mut self, note: LightNote) {
        self.release(note.id, note.pressed_at);
        self.notes.push_back(note);
        while self.notes.len() > MOST_NOTES {
            self.notes.pop_front();
        }
    }

    pub fn release(&mut self, id: u32, at: Instant) {
        for note in self.notes.iter_mut().filter(|note| note.id == id && note.released_at.is_none()) {
            note.released_at = Some(at);
        }
    }

    /// Lays the notes over the lights. Returns the color that has become the light of the strip, if
    /// a note that stays is complete.
    pub fn play(
        &mut self,
        segments: &mut [SegmentState],
        at: Instant,
        touch: &LightTouch,
        smoothness: u8,
        strict_colors: bool,
    ) -> Option<SegmentState> {
        let timing = NoteTiming::new(touch, smoothness);
        for note in &mut self.notes {
            if note.released_at.is_none() && at.saturating_duration_since(note.pressed_at) > LONGEST_HELD {
                note.released_at = Some(at);
            }
        }
        let count = segments.len().max(1) as f32;
        for (position, segment) in segments.iter_mut().enumerate() {
            let along = (position as f32 + 0.5) / count;
            for note in &self.notes {
                let level = note.level(along, at, &timing);
                if level > 0.0 {
                    *segment = fade(*segment, note.color, level, strict_colors);
                }
            }
        }
        let settled = self.notes.iter().rposition(|note| note.stays && note.is_finished(at, &timing));
        let settled_color = settled.map(|index| self.notes[index].color);
        let mut index = 0;
        self.notes.retain(|note| {
            let is_covered = settled.is_some_and(|settled| index <= settled && (note.stays || note.released_at.is_some()));
            index += 1;
            !is_covered && !note.is_finished(at, &timing)
        });
        settled_color
    }
}

/// Lets the colors tremble and makes them paler or stronger. With only the selected colors, their
/// brightness trembles instead of their hue.
pub fn vibrate(segments: &mut [SegmentState], seconds: f32, touch: &LightTouch, strict_colors: bool) {
    let depth = f32::from(touch.tremble.min(100)) / 100.0;
    let vividness = f32::from(touch.vividness.min(100)) / f32::from(VIVIDNESS_AS_PICKED);
    if depth <= 0.0 && touch.vividness == VIVIDNESS_AS_PICKED {
        return;
    }
    let rounds = seconds * f32::from(touch.tremble_speed) / 10.0;
    for (position, segment) in segments.iter_mut().enumerate() {
        let [hue, saturation, brightness, _] = *segment;
        if brightness == 0 {
            continue;
        }
        let is_white = saturation < WHITE_SATURATION;
        let mut changed = [hue, saturation, brightness, 0];
        if depth > 0.0 {
            let wave = (TAU * (rounds + position as f32 * TREMBLE_ROUNDS_PER_SEGMENT)).sin();
            if strict_colors || is_white {
                let level = 1.0 - TREMBLE_DIMMING * depth * (0.5 + 0.5 * wave);
                changed[2] = ((f32::from(brightness) * level).round() as u16).max(1);
            } else {
                changed[0] = (f32::from(hue) + TREMBLE_DEGREES * depth * wave).rem_euclid(360.0).round() as u16 % 360;
            }
        }
        if !is_white {
            let saturation = f32::from(saturation);
            changed[1] = if vividness < 1.0 {
                saturation * (LEAST_VIVID + (1.0 - LEAST_VIVID) * vividness)
            } else {
                saturation + (100.0 - saturation) * (vividness - 1.0)
            }.round().clamp(0.0, 100.0) as u16;
        }
        *segment = changed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::flash_limit::FlashLimiter;

    const RED: SegmentState = [0, 100, 100, 0];
    const BLUE: SegmentState = [240, 100, 100, 0];
    const GREEN: SegmentState = [120, 100, 100, 0];
    const FRAME: Duration = Duration::from_millis(130);

    fn milliseconds(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    fn with_echo(echo: u8) -> LightTouch {
        LightTouch { echo, ..Default::default() }
    }

    fn note(id: u32, color: SegmentState, from: f32, to: f32, pressed_at: Instant) -> LightNote {
        LightNote { id, color, from, to, pressed_at, released_at: None, stays: false }
    }

    #[test]
    fn nothing_changes_by_default() {
        let start = Instant::now();
        let mut echo = ColorEcho::default();
        for (number, color) in [RED, BLUE, GREEN].into_iter().enumerate() {
            let mut segments = vec![color; 50];
            echo.apply(&mut segments, start + FRAME * number as u32, &LightTouch::default(), false);
            LightNotes::default().play(&mut segments, start, &LightTouch::default(), 0, false);
            vibrate(&mut segments, 3.3, &LightTouch::default(), false);
            assert_eq!(segments, vec![color; 50]);
        }
        let old: LightTouch = serde_json::from_str("{}").unwrap();
        assert_eq!(old, LightTouch::default());
    }

    #[test]
    fn an_earlier_color_fades_while_the_new_one_shows() {
        let start = Instant::now();
        let mut echo = ColorEcho::default();
        let mut shown = |color: SegmentState, after: u64| {
            let mut segments = vec![color; 50];
            echo.apply(&mut segments, start + milliseconds(after), &with_echo(50), false);
            segments[20]
        };
        assert_eq!(shown(RED, 0), RED);
        let first = shown(BLUE, 130);
        assert!((250..350).contains(&first[0]), "red and blue mix at first: {first:?}");
        let later = shown(BLUE, 1500);
        assert!(later[0] < first[0], "the red fades: {later:?}");
        assert_eq!(shown(BLUE, 4000), BLUE);
    }

    #[test]
    fn with_only_my_colors_the_echo_never_mixes_and_dark_segments_stay_dark() {
        let start = Instant::now();
        let mut echo = ColorEcho::default();
        let (mut saw_both, dark) = (false, [0, 0, 0, 0]);
        for number in 0..60u32 {
            let color = [RED, BLUE, GREEN][(number / 10) as usize % 3];
            let mut segments = vec![color; 49];
            segments.push(dark);
            echo.apply(&mut segments, start + FRAME * number, &with_echo(60), true);
            assert_eq!(segments[49], dark);
            assert!(segments[..49].iter().all(|segment| [0, 120, 240].contains(&segment[0]) && segment[1] == 100));
            saw_both |= segments[0][0] != segments[1][0];
        }
        assert!(saw_both, "the earlier color should show beside the new one");
    }

    #[test]
    fn a_white_flash_leaves_no_echo() {
        let start = Instant::now();
        let mut echo = ColorEcho::default();
        for (number, color) in [RED, [0, 0, 100, 0], RED].into_iter().enumerate() {
            let mut segments = vec![color; 50];
            echo.apply(&mut segments, start + FRAME * number as u32, &with_echo(100), false);
            assert_eq!(segments, vec![color; 50]);
        }
    }

    #[test]
    fn a_note_lights_only_its_part_and_fades_after_the_release() {
        let start = Instant::now();
        let mut notes = LightNotes::default();
        notes.press(note(1, RED, 0.0, 0.2, start));
        let mut at = |after: u64, release: bool| {
            if release {
                notes.release(1, start + milliseconds(after));
            }
            let mut segments = vec![BLUE; 50];
            notes.play(&mut segments, start + milliseconds(after), &LightTouch::default(), 0, false);
            segments
        };
        let held = at(500, false);
        assert!(held[..10].iter().all(|&segment| segment == RED) && held[10..].iter().all(|&segment| segment == BLUE), "{held:?}");
        assert_eq!(at(5000, false)[5], RED, "it lasts while it is held");
        assert_eq!(at(5000, true)[5], RED);
        assert_ne!(at(5150, false)[5], RED);
        assert_eq!(at(6500, false), vec![BLUE; 50]);
    }

    #[test]
    fn a_short_tap_is_seen_and_a_forgotten_key_lets_go() {
        let start = Instant::now();
        let mut notes = LightNotes::default();
        notes.press(note(1, RED, 0.0, 1.0, start));
        notes.release(1, start + milliseconds(5));
        let mut segments = vec![BLUE; 50];
        notes.play(&mut segments, start + FRAME, &LightTouch::default(), 0, false);
        assert_eq!(segments[25], RED);

        let mut notes = LightNotes::default();
        notes.press(note(1, RED, 0.0, 1.0, start));
        for seconds in [31, 40] {
            let mut segments = vec![BLUE; 50];
            notes.play(&mut segments, start + Duration::from_secs(seconds), &LightTouch::default(), 0, false);
            if seconds == 40 {
                assert_eq!(segments, vec![BLUE; 50]);
            }
        }
        assert!(notes.notes.is_empty());
    }

    #[test]
    fn a_note_that_stays_spreads_from_the_middle_and_becomes_the_light() {
        let start = Instant::now();
        let mut notes = LightNotes::default();
        notes.press(LightNote { stays: true, ..note(1, RED, 0.0, 1.0, start) });
        let mut segments = vec![BLUE; 50];
        assert_eq!(notes.play(&mut segments, start + milliseconds(130), &with_echo(50), 0, false), None);
        assert_ne!(segments[25], BLUE);
        assert_eq!(segments[0], BLUE, "the ends still show the earlier color");
        let mut segments = vec![BLUE; 50];
        assert_eq!(notes.play(&mut segments, start + milliseconds(8000), &with_echo(50), 0, false), Some(RED));
        assert!(notes.notes.is_empty());
        assert_eq!(segments[0][0], 0);
    }

    #[test]
    fn unmixed_notes_show_only_the_two_colors() {
        let start = Instant::now();
        let mut notes = LightNotes::default();
        notes.press(note(1, RED, 0.0, 1.0, start));
        for number in 0..30 {
            if number == 10 {
                notes.release(1, start + FRAME * number);
            }
            let mut segments = vec![BLUE; 50];
            notes.play(&mut segments, start + FRAME * number, &with_echo(80), 60, true);
            assert!(segments.iter().all(|segment| [0, 240].contains(&segment[0]) && segment[1] == 100 && segment[2] > 0));
        }
    }

    #[test]
    fn trembling_is_gentle_and_keeps_selected_colors_when_asked() {
        let touch = LightTouch { tremble: 100, tremble_speed: 25, ..Default::default() };
        let start = Instant::now();
        for strict_colors in [false, true] {
            let mut limiter = FlashLimiter::default();
            let mut different = std::collections::HashSet::new();
            for number in 0..100u32 {
                let mut segments = vec![RED; 50];
                vibrate(&mut segments, 0.13 * number as f32, &touch, strict_colors);
                let before = segments.clone();
                limiter.limit(&mut segments, start + FRAME * number);
                assert_eq!(segments, before, "trembling alone must not count as flashing");
                assert!(segments.iter().all(|segment| segment[2] >= 82));
                if strict_colors {
                    assert!(segments.iter().all(|segment| segment[0] == 0 && segment[1] == 100));
                } else {
                    assert!(segments.iter().all(|segment| segment[0] <= 25 || segment[0] >= 335));
                }
                different.insert(segments[10]);
            }
            assert!(different.len() > 5);
        }
    }

    #[test]
    fn vividness_makes_colors_paler_or_stronger_and_keeps_white() {
        let shown = |vividness: u8, color: SegmentState| {
            let mut segments = vec![color];
            vibrate(&mut segments, 0.0, &LightTouch { vividness, ..Default::default() }, false);
            segments[0][1]
        };
        let pastel = [200, 50, 100, 0];
        assert_eq!([0, 50, 75, 100].map(|vividness| shown(vividness, pastel)), [15, 50, 75, 100]);
        assert_eq!([0, 100].map(|vividness| shown(vividness, [0, 0, 100, 0])), [0, 0]);
    }
}
