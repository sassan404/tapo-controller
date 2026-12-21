use std::path::PathBuf;

use super::light_show::{thin_busy_moments, Action, Moment, Show, StripPart};
use super::song_analysis::{Intensity, Section, SongAnalysis};
use crate::music::color_sets::color_sets;
use crate::segments::{white_as_hue_saturation, SegmentColor, SegmentState};

const WHOLE: StripPart = StripPart { start: 0.0, end: 1.0 };
const WHITE: SegmentState = [0, 0, 100, 0];
const BEATS_PER_BAR: usize = 4;
/// How many beats lead up to a strong moment.
const BUILD_UP_BEATS: usize = 8;
/// Up to this tempo the build-up also flashes between beats, which keeps it within what the strip
/// can show.
const FASTEST_HALF_BEAT_TEMPO: f64 = 120.0;

/// How a kind of section lights the strip.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pattern {
    /// The colors blend into each other once per bar.
    Glow,
    /// Every beat flashes the whole strip.
    Pulse,
    /// The halves take turns.
    Halves,
    /// A light runs along the fifths of the strip.
    Chase,
    /// Each bar spreads from the center to the ends.
    Spread,
}

const QUIET_PATTERNS: [Pattern; 2] = [Pattern::Glow, Pattern::Chase];
const MEDIUM_PATTERNS: [Pattern; 3] = [Pattern::Halves, Pattern::Chase, Pattern::Pulse];
const LOUD_PATTERNS: [Pattern; 3] = [Pattern::Pulse, Pattern::Spread, Pattern::Halves];

/// Numbers that depend only on the seed, so that a song and a variation always give the same show.
struct Choices(u64);

impl Choices {
    fn next(&mut self) -> u64 {
        // SplitMix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() % count.max(1) as u64) as usize
    }
}

/// How one kind of section looks, the same every time it comes back.
#[derive(Debug, Clone, Copy)]
struct Look {
    pattern: Pattern,
    first_color: SegmentState,
    second_color: SegmentState,
}

fn state(color: &SegmentColor) -> SegmentState {
    match *color {
        SegmentColor::Color { hue, saturation, brightness } => [hue, saturation, brightness.max(60), 0],
        SegmentColor::White { color_temp, .. } => {
            let (hue, saturation) = white_as_hue_saturation(color_temp);
            [hue, saturation, 100, 0]
        }
    }
}

fn fifth(number: usize) -> StripPart {
    StripPart { start: number as f32 / 5.0, end: (number + 1) as f32 / 5.0 }
}

fn half(second: bool) -> StripPart {
    if second { StripPart { start: 0.5, end: 1.0 } } else { StripPart { start: 0.0, end: 0.5 } }
}

/// Collects the moments of a show.
struct Designer<'analysis> {
    analysis: &'analysis SongAnalysis,
    moments: Vec<Moment>,
}

impl Designer<'_> {
    fn add(&mut self, seconds: f64, part: StripPart, action: Action, color: SegmentState, strength: f32, priority: u8) {
        self.moments.push(Moment { seconds, part, action, color, strength, priority });
    }

    fn beat_seconds(&self, beat: usize) -> f64 {
        self.analysis.beats[beat]
    }

    /// Between this beat and the next one, or half a typical beat at the end.
    fn half_beat_seconds(&self, beat: usize) -> f64 {
        let beats = &self.analysis.beats;
        match beats.get(beat + 1) {
            Some(next) => (beats[beat] + next) / 2.0,
            None => beats[beat] + 0.25,
        }
    }

    fn light_section(&mut self, section: &Section, look: Look) {
        let Look { pattern, first_color, second_color } = look;
        for beat in section.start_beat..section.end_beat {
            let in_section = beat - section.start_beat;
            let beat_in_bar = in_section % BEATS_PER_BAR;
            let bar = in_section / BEATS_PER_BAR;
            let seconds = self.beat_seconds(beat);
            let loudness = self.analysis.beat_loudness[beat];
            let color = if bar % 2 == 0 { first_color } else { second_color };
            // The first beat of a bar leads
            let priority = if beat_in_bar == 0 { 3 } else { 2 };
            let strength = 0.6 + 0.6 * loudness;
            match pattern {
                Pattern::Glow => {
                    if in_section == 0 {
                        self.add(seconds, WHOLE, Action::On, first_color, 0.5 + 0.4 * loudness, priority);
                    } else if beat_in_bar == 0 {
                        self.add(seconds, WHOLE, Action::Blend, color, 0.5 + 0.4 * loudness, priority);
                    }
                }
                Pattern::Pulse => {
                    let color = if beat_in_bar % 2 == 0 { first_color } else { second_color };
                    self.add(seconds, WHOLE, Action::Flash, color, strength, priority);
                }
                Pattern::Halves => {
                    self.add(seconds, half(beat_in_bar % 2 == 1), Action::Fade, color, strength, priority);
                }
                Pattern::Chase => {
                    self.add(seconds, fifth(in_section % 5), Action::Fade, color, strength, priority);
                }
                Pattern::Spread => {
                    let parts: &[usize] = match beat_in_bar {
                        0 => &[2],
                        1 => &[1, 3],
                        2 => &[0, 4],
                        _ => &[0, 1, 2, 3, 4],
                    };
                    for &number in parts {
                        self.add(seconds, fifth(number), Action::Flash, color, strength, priority);
                    }
                }
            }
        }
    }

    /// Faster and brighter flashes up to the strong moment, which flashes white.
    fn build_up_to(&mut self, strong_beat: usize, color: SegmentState) {
        let first = strong_beat.saturating_sub(BUILD_UP_BEATS);
        let with_half_beats = self.analysis.beats_per_minute.is_some_and(|tempo| tempo <= FASTEST_HALF_BEAT_TEMPO);
        for beat in first..strong_beat {
            let progress = (beat - first + 1) as f32 / (strong_beat - first) as f32;
            let strength = 0.3 + 0.9 * progress;
            self.add(self.beat_seconds(beat), WHOLE, Action::Flash, color, strength, 4);
            // The last bar also flashes between the beats
            if with_half_beats && strong_beat - beat <= BEATS_PER_BAR {
                self.add(self.half_beat_seconds(beat), WHOLE, Action::Flash, color, strength, 4);
            }
        }
        self.add(self.beat_seconds(strong_beat), WHOLE, Action::Flash, WHITE, 1.4, 5);
    }
}

/// Designs a show from what the song was found to be. The same analysis and variation always give
/// the same show.
pub fn design_show(analysis: &SongAnalysis, variation: u32, title: &str, song_file: PathBuf) -> Show {
    let mut choices = Choices(analysis.fingerprint ^ u64::from(variation).wrapping_mul(0x2545_f491_4f6c_dd1d));
    let sets = color_sets();
    let palette: Vec<SegmentState> = sets[choices.below(sets.len())].colors.iter().map(state).collect();
    let color_offset = choices.below(palette.len());

    let kind_count = analysis.sections.iter().map(|section| section.kind + 1).max().unwrap_or(0);
    let looks: Vec<(usize, usize, usize)> = (0..kind_count).map(|_| (choices.below(3), choices.below(palette.len()), choices.below(palette.len()))).collect();
    let look_of = |section: &Section| {
        let (pattern_choice, first, second) = looks[section.kind];
        let patterns: &[Pattern] = match section.intensity {
            Intensity::Quiet => &QUIET_PATTERNS,
            Intensity::Medium => &MEDIUM_PATTERNS,
            Intensity::Loud => &LOUD_PATTERNS,
        };
        let first_color = palette[(first + color_offset) % palette.len()];
        let mut second_color = palette[(second + color_offset) % palette.len()];
        if second_color == first_color {
            second_color = palette[(first + color_offset + 1) % palette.len()];
        }
        Look { pattern: patterns[pattern_choice % patterns.len()], first_color, second_color }
    };

    let mut designer = Designer { analysis, moments: Vec::new() };
    for section in &analysis.sections {
        designer.light_section(section, look_of(section));
    }
    for &strong_beat in &analysis.strong_beats {
        let section = analysis.sections.iter().find(|section| (section.start_beat..section.end_beat).contains(&strong_beat));
        let color = section.map_or(WHITE, |section| look_of(section).first_color);
        designer.build_up_to(strong_beat, color);
    }
    if let Some(&last_beat) = analysis.beats.last() {
        designer.add(last_beat + 0.5, WHOLE, Action::Fade, WHITE, 0.6, 5);
    }

    Show {
        title: title.to_string(),
        song_file,
        song_in_archive: None,
        length_seconds: analysis.length_seconds,
        colors: palette,
        beats: analysis.beats.clone(),
        moments: thin_busy_moments(designer.moments),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use crate::show::light_show::ShowRenderer;
    use crate::show::song_analysis::tests::{analyze, test_song};

    fn analysis() -> SongAnalysis {
        analyze(test_song(), &AtomicBool::new(false), &mut |_| {}).unwrap()
    }

    fn show(analysis: &SongAnalysis, variation: u32) -> Show {
        design_show(analysis, variation, "Test", PathBuf::from("song.ogg"))
    }

    /// The moments within a stretch of the song, without their times, to compare two stretches.
    fn pattern_between(show: &Show, start: f64, end: f64) -> Vec<(StripPart, Action, SegmentState)> {
        show.moments.iter()
            .filter(|moment| (start..end).contains(&moment.seconds))
            .map(|moment| (moment.part, moment.action, moment.color))
            .collect()
    }

    #[test]
    fn the_same_song_and_variation_give_the_same_show() {
        let analysis = analysis();
        assert_eq!(show(&analysis, 0), show(&analysis, 0));
        let variations: Vec<Show> = (0..4).map(|variation| show(&analysis, variation)).collect();
        assert!(variations.windows(2).any(|pair| pair[0].moments != pair[1].moments), "every variation is the same");
    }

    #[test]
    fn alike_sections_look_alike_and_different_ones_differ() {
        let analysis = analysis();
        for variation in 0..4 {
            let show = show(&analysis, variation);
            // The quiet sections and the loud ones without their build-up, from between two beats
            assert_eq!(pattern_between(&show, 1.25, 27.75), pattern_between(&show, 65.25, 91.75), "variation {variation}");
            assert_eq!(pattern_between(&show, 33.25, 59.75), pattern_between(&show, 97.25, 123.75), "variation {variation}");
            assert_ne!(pattern_between(&show, 1.25, 27.75), pattern_between(&show, 33.25, 59.75), "variation {variation}");
        }
    }

    #[test]
    fn the_lights_build_up_to_a_strong_moment() {
        let analysis = analysis();
        let show = show(&analysis, 0);
        let flashes_between = |start: f64, end: f64| show.moments.iter()
            .filter(|moment| (start..end).contains(&moment.seconds) && moment.part == WHOLE && moment.action == Action::Flash)
            .count();
        // The last two bars before the drop at 32 seconds
        assert!(flashes_between(28.0, 32.0) >= 10, "{} flashes", flashes_between(28.0, 32.0));
        let drop = show.moments.iter().find(|moment| (moment.seconds - 32.0).abs() < 0.1 && moment.color == WHITE).unwrap();
        assert_eq!((drop.action, drop.part, drop.priority), (Action::Flash, WHOLE, 5));
        // The build-up gets brighter
        let renderer = ShowRenderer::new(&show, 50);
        assert!(renderer.render(28.02)[0][2] < renderer.render(31.52)[0][2]);
    }

    #[test]
    fn automatic_shows_still_use_only_the_six_old_color_sets() {
        let old_sets = crate::music::color_sets::color_sets();
        let old_keys: Vec<&str> = old_sets.iter().map(|set| set.key.as_str()).collect();
        assert_eq!(old_keys, ["disco", "rock", "jazz", "dancing", "electro_dance", "lyric"]);
        let old_colors: Vec<SegmentState> = old_sets.iter().flat_map(|set| set.colors.iter().map(state)).collect();
        let analysis = analysis();
        for variation in 0..4 {
            let show = show(&analysis, variation);
            assert!(show.colors.iter().all(|color| old_colors.contains(color)), "variation {variation}");
        }
    }

    #[test]
    fn the_show_lasts_the_whole_song_and_follows_the_beats() {
        let analysis = analysis();
        let show = show(&analysis, 1);
        assert_eq!(show.length_seconds, analysis.length_seconds);
        assert!(show.moments.iter().all(|moment| (0.0..=analysis.length_seconds + 1.0).contains(&moment.seconds)));
        assert!(show.moments.len() > 200, "{} moments", show.moments.len());
        let on_beats = show.moments.iter()
            .filter(|moment| analysis.beats.iter().any(|beat| (beat - moment.seconds).abs() < 0.01))
            .count();
        assert!(on_beats * 10 >= show.moments.len() * 9, "{on_beats} of {} moments are on a beat", show.moments.len());
    }
}
