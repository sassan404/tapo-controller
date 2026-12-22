use std::path::PathBuf;
use serde::{Deserialize, Serialize};

use crate::segments::{SegmentState, OFF};

/// How close two moments on one part of the strip may follow, as the L930 takes about 7.6 changes
/// per second.
pub const BUSIEST_GAP_SECONDS: f64 = 0.13;
/// How bright a light that is on shows, so that a flash can be brighter.
const ON_LEVEL: f32 = 0.7;
/// How long a flash takes to settle to the on level, to about a third.
const FLASH_SECONDS: f32 = 0.25;
const FADE_SECONDS: f32 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    On,
    Off,
    /// Bright, then settles to on.
    Flash,
    /// Bright, then fades to off.
    Fade,
    /// Changes to this color gradually, starting at the moment before.
    Blend,
}

/// From 0 (the start of the strip) to 1 (its end), so that a show fits any number of segments.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StripPart {
    pub start: f32,
    pub end: f32,
}

impl StripPart {
    pub fn contains(&self, position: usize, segment_count: usize) -> bool {
        let middle = (position as f32 + 0.5) / segment_count as f32;
        middle >= self.start && middle < self.end
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    /// From the start of the song.
    pub seconds: f64,
    pub part: StripPart,
    pub action: Action,
    /// Hue, saturation, brightness and 0, as the strip takes it.
    pub color: SegmentState,
    /// How bright the color shows, from 0. Above 1 an on light is brighter, up to the full color.
    pub strength: f32,
    /// Wins over a lower priority at the same moment, and when moments have to be left out.
    pub priority: u8,
}

/// Lights timed to a song.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Show {
    pub title: String,
    pub song_file: PathBuf,
    /// The song's file inside `song_file`, when that is an archive.
    pub song_in_archive: Option<String>,
    pub length_seconds: f64,
    /// The colors the show uses.
    pub colors: Vec<SegmentState>,
    /// When each beat is heard, for snapping moments to them.
    pub beats: Vec<f64>,
    pub moments: Vec<Moment>,
}

/// Limits for a show from a file, which may hold anything.
const MOST_MOMENTS: usize = 1_000_000;
const MOST_BEATS: usize = 200_000;
const MOST_COLORS: usize = 512;
const LONGEST_SECONDS: f64 = 3.0 * 60.0 * 60.0;
/// The brightest a moment may be, as a strength above 1 brightens an on light.
const STRONGEST: f32 = 2.0;

fn is_valid_color(&[hue, saturation, brightness, _]: &SegmentState) -> bool {
    hue <= 360 && saturation <= 100 && brightness <= 100
}

impl Moment {
    fn is_valid(&self, length_seconds: f64) -> bool {
        self.seconds.is_finite() && (0.0..=length_seconds).contains(&self.seconds)
            && self.part.start.is_finite() && self.part.end.is_finite()
            && 0.0 <= self.part.start && self.part.start < self.part.end && self.part.end <= 1.0
            && is_valid_color(&self.color) && self.strength.is_finite()
    }
}

impl Show {
    /// Checks a show that came from a file or the interface. Values that make no sense are left
    /// out, and too much of anything is refused.
    pub fn validated(mut self) -> Result<Self, String> {
        if !(self.length_seconds.is_finite() && self.length_seconds > 0.0 && self.length_seconds <= LONGEST_SECONDS) {
            return Err("The show has no valid length".to_string());
        }
        if self.moments.len() > MOST_MOMENTS || self.beats.len() > MOST_BEATS || self.colors.len() > MOST_COLORS {
            return Err("The show is too large".to_string());
        }
        let length_seconds = self.length_seconds;
        self.moments.retain(|moment| moment.is_valid(length_seconds));
        for moment in &mut self.moments {
            moment.strength = moment.strength.clamp(0.0, STRONGEST);
        }
        self.beats.retain(|beat| beat.is_finite() && (0.0..=length_seconds).contains(beat));
        self.beats.sort_by(f64::total_cmp);
        self.colors.retain(is_valid_color);
        self.title = self.title.chars().take(200).collect();
        Ok(self)
    }
}

/// Turns a show and a time into the color of every segment.
pub struct ShowRenderer {
    moments: Vec<Moment>,
    /// For each segment, the moments that reach it, by time and then by priority.
    by_segment: Vec<Vec<usize>>,
}

impl ShowRenderer {
    pub fn new(show: &Show, segment_count: usize) -> Self {
        let moments = show.moments.clone();
        let mut order: Vec<usize> = (0..moments.len()).collect();
        // Stable, so that of two equal moments the later one in the show wins
        order.sort_by(|&first, &second| {
            let (first, second) = (&moments[first], &moments[second]);
            first.seconds.total_cmp(&second.seconds).then(first.priority.cmp(&second.priority))
        });
        let by_segment = (0..segment_count)
            .map(|position| order.iter().copied().filter(|&index| moments[index].part.contains(position, segment_count)).collect())
            .collect();
        Self { moments, by_segment }
    }

    pub fn render(&self, seconds: f64) -> Vec<SegmentState> {
        self.by_segment.iter()
            .map(|indexes| {
                let reached = indexes.partition_point(|&index| self.moments[index].seconds <= seconds);
                let current = reached.checked_sub(1).map(|number| &self.moments[indexes[number]]);
                let next = indexes.get(reached).map(|&index| &self.moments[index]);
                segment_color(current, next, seconds)
            })
            .collect()
    }
}

fn scaled([hue, saturation, brightness, _]: SegmentState, share: f32) -> SegmentState {
    let scaled = (f32::from(brightness) * share.clamp(0.0, 1.0)).round() as u16;
    if scaled == 0 { OFF } else { [hue, saturation, scaled, 0] }
}

fn light(moment: &Moment, seconds: f64) -> SegmentState {
    let since = (seconds - moment.seconds).max(0.0) as f32;
    let level = match moment.action {
        Action::On | Action::Blend => ON_LEVEL,
        Action::Off => 0.0,
        Action::Flash => ON_LEVEL + (1.0 - ON_LEVEL) * (-since / FLASH_SECONDS).exp(),
        Action::Fade => (1.0 - since / FADE_SECONDS).max(0.0),
    };
    scaled(moment.color, level * moment.strength.max(0.0))
}

fn blend(from: SegmentState, to: SegmentState, progress: f32) -> SegmentState {
    let progress = progress.clamp(0.0, 1.0);
    // From dark, only the brightness changes
    let from = if from[2] == 0 { [to[0], to[1], 0, 0] } else { from };
    let mut hue_step = f32::from(to[0]) - f32::from(from[0]);
    if hue_step > 180.0 { hue_step -= 360.0 }
    if hue_step < -180.0 { hue_step += 360.0 }
    let between = |first: u16, second: u16| (f32::from(first) + (f32::from(second) - f32::from(first)) * progress).round() as u16;
    let hue = (f32::from(from[0]) + hue_step * progress).rem_euclid(360.0).round() as u16 % 360;
    let brightness = between(from[2], to[2]);
    if brightness == 0 { OFF } else { [hue, between(from[1], to[1]), brightness, 0] }
}

fn segment_color(current: Option<&Moment>, next: Option<&Moment>, seconds: f64) -> SegmentState {
    let Some(current) = current else { return OFF };
    match next {
        Some(next) if next.action == Action::Blend && next.seconds > current.seconds => {
            let progress = ((seconds - current.seconds) / (next.seconds - current.seconds)) as f32;
            blend(light(current, seconds), light(next, next.seconds), progress)
        }
        _ => light(current, seconds),
    }
}

/// Leaves out moments that follow too closely on one part of the strip. Of each busy group the
/// strongest stays, and the last one too when it changes what remains, a little later.
pub fn thin_busy_moments(mut moments: Vec<Moment>) -> Vec<Moment> {
    moments.sort_by(|first, second| {
        first.part.start.total_cmp(&second.part.start)
            .then(first.part.end.total_cmp(&second.part.end))
            .then(first.seconds.total_cmp(&second.seconds))
    });
    let mut kept = Vec::with_capacity(moments.len());
    for part_moments in moments.chunk_by(|first, second| first.part == second.part) {
        let mut start = 0;
        while start < part_moments.len() {
            let busy_until = part_moments[start].seconds + BUSIEST_GAP_SECONDS;
            let end = part_moments[start..].iter().position(|moment| moment.seconds >= busy_until)
                .map_or(part_moments.len(), |offset| start + offset);
            let group = &part_moments[start..end];
            // The first of equally strong ones
            let (strongest, _) = group.iter().enumerate()
                .min_by(|(_, first), (_, second)| {
                    second.priority.cmp(&first.priority).then(second.strength.total_cmp(&first.strength))
                })
                .expect("a group has at least one moment");
            kept.push(group[strongest].clone());
            let last = &group[group.len() - 1];
            let strongest = &group[strongest];
            let changes_the_end = (last.action, last.color, last.strength) != (strongest.action, strongest.color, strongest.strength);
            if last.seconds > strongest.seconds && changes_the_end {
                kept.push(Moment { seconds: last.seconds.max(strongest.seconds + BUSIEST_GAP_SECONDS), ..last.clone() });
            }
            start = end;
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show::tempo_map::TempoMap;

    const RED: SegmentState = [0, 100, 100, 0];
    const BLUE: SegmentState = [240, 100, 100, 0];
    const WHOLE: StripPart = StripPart { start: 0.0, end: 1.0 };
    const FIRST_HALF: StripPart = StripPart { start: 0.0, end: 0.5 };

    fn moment(seconds: f64, part: StripPart, action: Action, color: SegmentState) -> Moment {
        Moment { seconds, part, action, color, strength: 1.0, priority: 1 }
    }

    fn show(moments: Vec<Moment>) -> Show {
        Show {
            title: "Test".to_string(),
            song_file: PathBuf::from("test.zip"),
            song_in_archive: None,
            length_seconds: 600.0,
            colors: vec![RED, BLUE],
            beats: Vec::new(),
            moments,
        }
    }

    fn first_brightness(renderer: &ShowRenderer, seconds: f64) -> u16 {
        renderer.render(seconds)[0][2]
    }

    #[test]
    fn every_action_lights_the_strip_as_described() {
        let renderer = ShowRenderer::new(&show(vec![
            moment(1.0, WHOLE, Action::On, RED),
            moment(2.0, WHOLE, Action::Flash, RED),
            moment(4.0, WHOLE, Action::Fade, RED),
            moment(6.0, WHOLE, Action::Off, RED),
            moment(7.0, WHOLE, Action::On, RED),
            moment(8.0, WHOLE, Action::Blend, BLUE),
        ]), 50);
        assert_eq!(renderer.render(0.5), vec![OFF; 50]);
        assert_eq!(renderer.render(1.5), vec![[0, 100, 70, 0]; 50]);
        assert_eq!([2.0, 2.25, 3.9].map(|seconds| first_brightness(&renderer, seconds)), [100, 81, 70]);
        assert_eq!([4.0, 4.5, 5.5].map(|seconds| first_brightness(&renderer, seconds)), [100, 50, 0]);
        assert_eq!(renderer.render(6.5), vec![OFF; 50]);
        // Halfway between red and blue, and blue once it is reached
        assert_eq!(renderer.render(7.5)[0], [300, 100, 70, 0]);
        assert_eq!(renderer.render(9.0)[0], [240, 100, 70, 0]);
    }

    #[test]
    fn parts_strengths_and_priorities_decide_which_segments_light() {
        let mut quiet = moment(1.0, FIRST_HALF, Action::On, BLUE);
        quiet.strength = 0.5;
        let mut important = moment(1.0, WHOLE, Action::On, RED);
        important.priority = 2;
        let renderer = ShowRenderer::new(&show(vec![important, quiet]), 50);
        let colors = renderer.render(1.0);
        assert_eq!((colors[0], colors[49]), ([0, 100, 70, 0], [0, 100, 70, 0]));

        let renderer = ShowRenderer::new(&show(vec![moment(1.0, FIRST_HALF, Action::On, BLUE)]), 50);
        let colors = renderer.render(1.0);
        assert_eq!((colors[24], colors[25]), ([240, 100, 70, 0], OFF));
    }

    #[test]
    fn seeking_shows_the_same_as_playing_up_to_that_moment() {
        let moments = (0..100).map(|number| moment(number as f64 * 0.5, WHOLE, Action::Flash, if number % 2 == 0 { RED } else { BLUE })).collect();
        let show = show(moments);
        let renderer = ShowRenderer::new(&show, 50);
        let after_seeking: Vec<_> = [40.0, 3.3, 12.71, 0.0].iter().map(|&seconds| renderer.render(seconds)).collect();
        let fresh: Vec<_> = [40.0, 3.3, 12.71, 0.0].iter().map(|&seconds| ShowRenderer::new(&show, 50).render(seconds)).collect();
        assert_eq!(after_seeking, fresh);
    }

    #[test]
    fn a_song_of_ten_minutes_stays_on_the_beat() {
        // A flash on every beat at 128 BPM, alternating between both halves
        let tempo = TempoMap::constant(128.0).unwrap();
        let halves = [FIRST_HALF, StripPart { start: 0.5, end: 1.0 }];
        let beat_count = 128 * 10;
        let moments = (0..beat_count).map(|beat| moment(tempo.seconds(beat as f64), halves[beat % 2], Action::Fade, RED)).collect();
        let renderer = ShowRenderer::new(&show(moments), 50);
        for beat in [1, 640, beat_count - 1] {
            let at = tempo.seconds(beat as f64);
            let lit_half = (beat % 2) * 25;
            assert_eq!(renderer.render(at + 0.0005)[lit_half][2], 100, "beat {beat}");
            assert!(renderer.render(at - 0.0005)[lit_half][2] < 100, "beat {beat} came early");
        }
        assert!((tempo.seconds((beat_count - 1) as f64) - 599.53125).abs() < 1e-9);
    }

    #[test]
    fn busy_moments_keep_the_strongest_and_how_they_end() {
        let mut moments: Vec<Moment> = (0..20).map(|number| {
            let mut flash = moment(10.0 + number as f64 * 0.005, FIRST_HALF, Action::Flash, BLUE);
            flash.priority = if number == 7 { 4 } else { 3 };
            flash
        }).collect();
        let mut off = moment(10.12, FIRST_HALF, Action::Off, BLUE);
        off.priority = 0;
        moments.push(off);
        moments.push(moment(10.01, WHOLE, Action::On, RED));
        let kept = thin_busy_moments(moments);
        let first_half: Vec<_> = kept.iter().filter(|moment| moment.part == FIRST_HALF).collect();
        assert_eq!(first_half.len(), 2);
        assert_eq!((first_half[0].seconds, first_half[0].priority), (10.035, 4));
        assert_eq!(first_half[1].action, Action::Off);
        assert!((first_half[1].seconds - (10.035 + BUSIEST_GAP_SECONDS)).abs() < 1e-9);
        assert_eq!(kept.iter().filter(|moment| moment.part == WHOLE).count(), 1);
    }

    #[test]
    fn a_show_from_a_file_is_checked() {
        let mut odd_moments = vec![moment(1.0, WHOLE, Action::On, RED); 6];
        odd_moments[1].seconds = f64::NAN;
        odd_moments[2].seconds = 700.0;
        odd_moments[3].part = StripPart { start: 0.8, end: 0.2 };
        odd_moments[4].color = [400, 100, 100, 0];
        odd_moments[5].strength = 1e9;
        let mut checked = show(odd_moments);
        checked.beats = vec![3.0, f64::INFINITY, 1.0, -2.0];
        let checked = checked.validated().unwrap();
        assert_eq!(checked.moments.len(), 2);
        assert_eq!(checked.moments[1].strength, STRONGEST);
        assert_eq!(checked.beats, [1.0, 3.0]);

        let mut endless = show(Vec::new());
        endless.length_seconds = f64::INFINITY;
        assert!(endless.validated().is_err());
        let crowded = show(vec![moment(1.0, WHOLE, Action::On, RED); MOST_MOMENTS + 1]);
        assert_eq!(crowded.validated().unwrap_err(), "The show is too large");
    }

    #[test]
    fn a_show_survives_saving_and_loading() {
        let mut original = show(vec![moment(1.5, FIRST_HALF, Action::Blend, BLUE), moment(2.0, WHOLE, Action::Fade, RED)]);
        original.beats = vec![0.5, 1.0];
        original.song_in_archive = Some("song.egg".to_string());
        let saved = serde_json::to_string(&original).unwrap();
        assert!(saved.contains(r#""action":"blend""#));
        let loaded: Show = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded.validated().unwrap(), original);
    }

    #[test]
    fn calm_moments_stay_as_they_are() {
        let moments: Vec<Moment> = (0..10).map(|number| moment(number as f64 * 0.5, WHOLE, Action::Flash, RED)).collect();
        assert_eq!(thin_busy_moments(moments.clone()), moments);
    }
}
