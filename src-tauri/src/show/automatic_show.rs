use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::light_show::{thin_busy_moments, Action, Moment, Show, StripPart};
use super::song_analysis::{Intensity, Section, SongAnalysis};
use crate::music::color_sets::{
    color_set_colors, color_sets, corrected_custom_colors, CUSTOM_COLORS, RANDOM_COLORS,
};
use crate::music::note_analysis::{move_hue, note_light};
use crate::segments::{white_as_hue_saturation, SegmentColor, SegmentState};

const WHOLE: StripPart = StripPart { start: 0.0, end: 1.0 };
const WHITE: SegmentState = [0, 0, 100, 0];

/// The colors and accents chosen for an automatic show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShowDesignOptions {
    /// `custom`, `random`, or the key of a color set.
    pub colors: String,
    /// The colors of the custom palette.
    pub custom_colors: Vec<SegmentColor>,
    /// Flash white on strong moments, and fade to white at the end.
    pub white_flash: bool,
    /// Move beat colors halfway towards the note's light color.
    pub note_tint: bool,
}

impl Default for ShowDesignOptions {
    fn default() -> Self {
        Self { colors: RANDOM_COLORS.to_string(), custom_colors: Vec::new(), white_flash: true, note_tint: true }
    }
}

impl ShowDesignOptions {
    pub fn corrected(self) -> Self {
        let custom_colors = corrected_custom_colors(self.custom_colors);
        let colors = if self.colors == CUSTOM_COLORS && custom_colors.is_empty() {
            RANDOM_COLORS.to_string()
        } else {
            self.colors
        };
        Self { colors, custom_colors, ..self }
    }
}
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

/// Keeps the exact color of a custom palette, including its brightness.
fn exact_state(color: &SegmentColor) -> SegmentState {
    match *color {
        SegmentColor::Color { hue, saturation, brightness } => [hue.min(360), saturation.min(100), brightness.min(100), 0],
        SegmentColor::White { color_temp, brightness } => {
            let (hue, saturation) = white_as_hue_saturation(color_temp);
            [hue, saturation, brightness.min(100), 0]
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
    white_flash: bool,
    note_tint: bool,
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

    fn beat_color(&self, color: SegmentState, beat: usize) -> SegmentState {
        if !self.note_tint {
            return color;
        }
        let Some(note) = self.analysis.beat_notes.get(beat).copied().flatten() else {
            return color;
        };
        let light = note_light(note);
        [move_hue(color[0], light.hue, 0.5), color[1], color[2], color[3]]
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
            let color = self.beat_color(color, beat);
            // The first beat of a bar leads
            let priority = if beat_in_bar == 0 { 3 } else { 2 };
            let strength = 0.6 + 0.6 * loudness;
            match pattern {
                Pattern::Glow => {
                    if in_section == 0 {
                        self.add(seconds, WHOLE, Action::On, color, 0.5 + 0.4 * loudness, priority);
                    } else if beat_in_bar == 0 {
                        self.add(seconds, WHOLE, Action::Blend, color, 0.5 + 0.4 * loudness, priority);
                    }
                }
                Pattern::Pulse => {
                    let pulse_color = if beat_in_bar % 2 == 0 { first_color } else { second_color };
                    let pulse_color = self.beat_color(pulse_color, beat);
                    self.add(seconds, WHOLE, Action::Flash, pulse_color, strength, priority);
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
            let color = self.beat_color(color, beat);
            self.add(self.beat_seconds(beat), WHOLE, Action::Flash, color, strength, 4);
            // The last bar also flashes between the beats
            if with_half_beats && strong_beat - beat <= BEATS_PER_BAR {
                self.add(self.half_beat_seconds(beat), WHOLE, Action::Flash, color, strength, 4);
            }
        }
        let strong_color = if self.white_flash { WHITE } else { self.beat_color(color, strong_beat) };
        self.add(self.beat_seconds(strong_beat), WHOLE, Action::Flash, strong_color, 1.4, 5);
    }
}

/// The warmth of a color set, from -1 (cool) to 1 (warm).
fn set_warmth(colors: &[SegmentColor]) -> f32 {
    if colors.is_empty() {
        return 0.0;
    }
    let warm_hue = 30.0f32.to_radians();
    colors.iter().map(|color| {
        let hue = state(color)[0] as f32;
        (hue.to_radians() - warm_hue).cos()
    }).sum::<f32>() / colors.len() as f32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MoodChoice {
    Warm,
    Neutral,
    Cool,
}

fn mood_choice(mood: f32) -> MoodChoice {
    if mood > 0.2 {
        MoodChoice::Warm
    } else if mood < -0.2 {
        MoodChoice::Cool
    } else {
        MoodChoice::Neutral
    }
}

fn candidate_sets(ranked: &[usize], choice: MoodChoice, set_count: usize) -> Vec<usize> {
    let warmest: Vec<usize> = ranked.iter().copied().take(3.min(ranked.len())).collect();
    let coolest: Vec<usize> = ranked.iter().rev().copied().take(3.min(ranked.len())).collect();
    match choice {
        MoodChoice::Warm => warmest,
        MoodChoice::Cool => coolest,
        MoodChoice::Neutral => (0..set_count).collect(),
    }
}

/// Designs a show from what the song was found to be. The same analysis and variation always give
/// the same show.
#[cfg(test)]
pub fn design_show(analysis: &SongAnalysis, variation: u32, title: &str, song_file: PathBuf) -> Show {
    design_show_with(analysis, variation, title, song_file, &ShowDesignOptions::default())
}

/// Designs a show with the chosen colors and accents.
pub fn design_show_with(
    analysis: &SongAnalysis,
    variation: u32,
    title: &str,
    song_file: PathBuf,
    options: &ShowDesignOptions,
) -> Show {
    let options = options.clone().corrected();
    let mut choices = Choices(analysis.fingerprint ^ u64::from(variation).wrapping_mul(0x2545_f491_4f6c_dd1d));
    let sets = color_sets();
    let random_palettes: Vec<Vec<SegmentState>> = sets.iter()
        .map(|set| set.colors.iter().map(state).collect())
        .collect();
    let mut ranked: Vec<usize> = (0..sets.len()).collect();
    ranked.sort_by(|&first, &second| set_warmth(&sets[second].colors).total_cmp(&set_warmth(&sets[first].colors)));
    let single_palette = match options.colors.as_str() {
        CUSTOM_COLORS if !options.custom_colors.is_empty() => {
            Some(options.custom_colors.iter().map(exact_state).collect::<Vec<_>>())
        }
        RANDOM_COLORS => None,
        key => color_set_colors(key).map(|colors| colors.iter().map(state).collect()),
    };
    let (set_palettes, fixed_palette) = match single_palette {
        Some(palette) => (vec![palette], true),
        None => (random_palettes, false),
    };

    let mut chosen_looks: Vec<((usize, MoodChoice), Look)> = Vec::new();
    let mut used_sets: Vec<usize> = Vec::new();
    let mut looks: Vec<Look> = Vec::with_capacity(analysis.sections.len());
    for section in &analysis.sections {
        let choice = mood_choice(section.mood);
        let key = (section.kind, choice);
        let look = if let Some(&(_, look)) = chosen_looks.iter().find(|&&(look_key, _)| look_key == key) {
            look
        } else {
            let patterns: &[Pattern] = match section.intensity {
                Intensity::Quiet => &QUIET_PATTERNS,
                Intensity::Medium => &MEDIUM_PATTERNS,
                Intensity::Loud => &LOUD_PATTERNS,
            };
            let pattern = patterns[choices.below(patterns.len())];
            let candidates = if fixed_palette { vec![0] } else { candidate_sets(&ranked, choice, set_palettes.len()) };
            let set_index = candidates[choices.below(candidates.len())];
            if !used_sets.contains(&set_index) {
                used_sets.push(set_index);
            }
            let palette = &set_palettes[set_index];
            let first = choices.below(palette.len());
            let second = choices.below(palette.len());
            let first_color = palette[first];
            let mut second_color = palette[second];
            if second_color == first_color {
                second_color = palette[(first + 1) % palette.len()];
            }
            let look = Look { pattern, first_color, second_color };
            chosen_looks.push((key, look));
            look
        };
        looks.push(look);
    }

    let mut designer = Designer { analysis, moments: Vec::new(), white_flash: options.white_flash, note_tint: options.note_tint };
    for (section, &look) in analysis.sections.iter().zip(&looks) {
        designer.light_section(section, look);
    }
    let fallback_color = set_palettes.first().and_then(|palette| palette.first()).copied().unwrap_or(WHITE);
    for &strong_beat in &analysis.strong_beats {
        let section_index = analysis.sections.iter()
            .position(|section| (section.start_beat..section.end_beat).contains(&strong_beat));
        let color = section_index.map_or(if options.white_flash { WHITE } else { fallback_color }, |index| looks[index].first_color);
        designer.build_up_to(strong_beat, color);
    }
    if let Some(&last_beat) = analysis.beats.last() {
        let end_color = if options.white_flash {
            WHITE
        } else {
            looks.last().map_or(fallback_color, |look| look.first_color)
        };
        designer.add(last_beat + 0.5, WHOLE, Action::Fade, end_color, 0.6, 5);
    }
    let moments = thin_busy_moments(designer.moments);
    let mut colors: Vec<SegmentState> = Vec::new();
    for &set_index in &used_sets {
        for &color in &set_palettes[set_index] {
            if !colors.contains(&color) {
                colors.push(color);
            }
        }
    }
    for moment in &moments {
        if moment.color != WHITE && !colors.contains(&moment.color) {
            colors.push(moment.color);
        }
    }

    Show {
        title: title.to_string(),
        song_file,
        song_in_archive: None,
        length_seconds: analysis.length_seconds,
        colors,
        beats: analysis.beats.clone(),
        moments,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use crate::show::light_show::ShowRenderer;
    use crate::show::song_analysis::tests::{analyze, chord_song, test_song};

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
    fn automatic_shows_only_use_the_six_sets_or_a_tint_of_one() {
        let sets = crate::music::color_sets::color_sets();
        let keys: Vec<&str> = sets.iter().map(|set| set.key.as_str()).collect();
        assert_eq!(keys, ["disco", "rock", "jazz", "dancing", "electro_dance", "lyric"]);
        let base_colors: Vec<SegmentState> = sets.iter().flat_map(|set| set.colors.iter().map(state)).collect();
        let note_hues: Vec<u16> = (0..12).map(|note| note_light(note).hue).collect();
        let analysis = analysis();
        for variation in 0..4 {
            let show = show(&analysis, variation);
            assert!(!show.colors.is_empty(), "variation {variation}");
            for &color in &show.colors {
                let from_set = base_colors.contains(&color);
                let tinted = base_colors.iter().any(|base| note_hues.iter().any(|&hue| {
                    color == [move_hue(base[0], hue, 0.5), base[1], base[2], 0]
                }));
                assert!(from_set || tinted, "variation {variation}: {color:?}");
            }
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

    fn warmth_of(colors: &[SegmentState]) -> f32 {
        colors.iter().map(|&color| {
            let hue = f32::from(color[0]).to_radians();
            (hue - 30.0f32.to_radians()).cos()
        }).sum::<f32>() / colors.len().max(1) as f32
    }

    #[test]
    fn a_major_chord_song_gets_warmer_sets_than_a_minor_one() {
        let major_analysis = analyze(chord_song(&[261.63, 329.63, 392.0], 3.0), &AtomicBool::new(false), &mut |_| {}).unwrap();
        let minor_analysis = analyze(chord_song(&[261.63, 311.13, 392.0], 3.0), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert!(major_analysis.sections.iter().all(|section| section.mood > 0.2), "{:?}", major_analysis.sections);
        assert!(minor_analysis.sections.iter().all(|section| section.mood < -0.2), "{:?}", minor_analysis.sections);
        let sets = color_sets();
        let base_colors: Vec<SegmentState> = sets.iter().flat_map(|set| set.colors.iter().map(state)).collect();
        let base_warmth = |colors: &[SegmentState]| {
            warmth_of(&colors.iter().copied().filter(|color| base_colors.contains(color)).collect::<Vec<_>>())
        };
        let mut major_warmth = 0.0f32;
        let mut minor_warmth = 0.0f32;
        for variation in 0..4 {
            let major = show(&major_analysis, variation);
            let minor = show(&minor_analysis, variation);
            assert!(!major.colors.is_empty() && !minor.colors.is_empty());
            major_warmth += base_warmth(&major.colors);
            minor_warmth += base_warmth(&minor.colors);
        }
        assert!(major_warmth > minor_warmth, "major warmth {major_warmth}, minor warmth {minor_warmth}");
    }

    fn analysis_with_notes(beat_notes: Vec<Option<u8>>) -> SongAnalysis {
        let beats: Vec<f64> = (0..8).map(|number| 0.25 + number as f64 * 0.5).collect();
        SongAnalysis {
            length_seconds: 4.25,
            beats_per_minute: Some(120.0),
            beats,
            beat_loudness: vec![0.8; 8],
            beat_strength: vec![1.0; 8],
            sections: vec![Section {
                start_beat: 0,
                end_beat: 8,
                intensity: Intensity::Loud,
                kind: 0,
                key: Some((0, false)),
                mood: 0.5,
            }],
            strong_beats: Vec::new(),
            beat_notes,
            fingerprint: 42,
        }
    }

    #[test]
    fn beat_colors_are_tinted_halfway_towards_the_beat_note() {
        let plain = design_show(&analysis_with_notes(vec![None; 8]), 0, "Test", PathBuf::from("song.ogg"));
        let tinted = design_show(&analysis_with_notes(vec![Some(9); 8]), 0, "Test", PathBuf::from("song.ogg"));
        assert_eq!(plain.moments.len(), tinted.moments.len());
        let note_hue = note_light(9).hue;
        let mut changed = 0usize;
        for (plain_moment, tinted_moment) in plain.moments.iter().zip(&tinted.moments) {
            if plain_moment.color == WHITE {
                assert_eq!(tinted_moment.color, WHITE, "white flashes stay white");
                continue;
            }
            let on_beat = plain.beats.iter().any(|beat| (beat - plain_moment.seconds).abs() < 1e-6);
            if on_beat {
                let base = plain_moment.color;
                let expected = [move_hue(base[0], note_hue, 0.5), base[1], base[2], base[3]];
                assert_eq!(tinted_moment.color, expected, "at {}", plain_moment.seconds);
                changed += usize::from(expected != base);
                assert!(tinted.colors.contains(&expected), "used color {:?} missing from show.colors", expected);
            } else {
                assert_eq!(tinted_moment.color, plain_moment.color);
            }
        }
        assert!(changed > 0, "no beat was tinted");
        for moment in &plain.moments {
            assert!(moment.color == WHITE || plain.colors.contains(&moment.color), "moment color {:?} missing", moment.color);
        }
    }

    fn custom_options(white_flash: bool, note_tint: bool) -> ShowDesignOptions {
        ShowDesignOptions {
            colors: CUSTOM_COLORS.to_string(),
            custom_colors: vec![
                SegmentColor::Color { hue: 10, saturation: 90, brightness: 80 },
                SegmentColor::Color { hue: 200, saturation: 70, brightness: 60 },
            ],
            white_flash,
            note_tint,
        }
    }

    #[test]
    fn a_custom_palette_uses_only_its_colors_without_the_extras() {
        let analysis = analysis();
        let palette = vec![[10, 90, 80, 0], [200, 70, 60, 0]];
        for variation in 0..4 {
            let show = design_show_with(&analysis, variation, "Test", PathBuf::from("song.ogg"), &custom_options(false, false));
            assert!(show.moments.iter().all(|moment| palette.contains(&moment.color)), "variation {variation}: outside palette");
            assert!(show.moments.iter().any(|moment| moment.color == palette[0]));
            assert!(show.moments.iter().any(|moment| moment.color == palette[1]));
            assert!(palette.iter().all(|color| show.colors.contains(color)), "the whole palette is listed");
            assert!(!show.colors.contains(&WHITE), "no white is listed");
        }
    }

    #[test]
    fn the_white_flash_and_note_tint_can_be_enabled_separately() {
        let analysis = analysis_with_notes(vec![Some(9); 8]);
        let palette = vec![[10, 90, 80, 0], [200, 70, 60, 0]];
        let note_hue = note_light(9).hue;

        let extras = design_show_with(&analysis, 0, "Test", PathBuf::from("song.ogg"), &custom_options(true, true));
        assert!(extras.moments.iter().any(|moment| moment.color == WHITE), "a white strong moment is present");
        assert!(extras.moments.iter().any(|moment| {
            palette.iter().any(|base| moment.color == [move_hue(base[0], note_hue, 0.5), base[1], base[2], 0])
        }), "a beat is tinted");
        assert!(extras.colors.iter().any(|color| *color != WHITE && !palette.contains(color)), "tinted colors are listed");

        let white_only = design_show_with(&analysis, 0, "Test", PathBuf::from("song.ogg"), &custom_options(true, false));
        assert!(white_only.moments.iter().any(|moment| moment.color == WHITE));
        assert!(white_only.moments.iter().all(|moment| moment.color == WHITE || palette.contains(&moment.color)));

        let tint_only = design_show_with(&analysis, 0, "Test", PathBuf::from("song.ogg"), &custom_options(false, true));
        assert!(!tint_only.moments.iter().any(|moment| moment.color == WHITE));
        assert!(tint_only.moments.iter().any(|moment| {
            palette.iter().any(|base| moment.color == [move_hue(base[0], note_hue, 0.5), base[1], base[2], 0])
        }));
    }

    #[test]
    fn a_preset_uses_only_that_sets_colors() {
        let analysis = analysis();
        let options = ShowDesignOptions {
            colors: "neon".to_string(),
            custom_colors: Vec::new(),
            white_flash: false,
            note_tint: false,
        };
        let set = color_set_colors("neon").unwrap();
        let palette: Vec<SegmentState> = set.iter().map(state).collect();
        let show = design_show_with(&analysis, 2, "Test", PathBuf::from("song.ogg"), &options);
        assert!(show.moments.iter().all(|moment| palette.contains(&moment.color)));
        assert!(set.iter().all(|color| show.colors.contains(&state(color))));
    }

    #[test]
    fn show_design_options_are_corrected() {
        let options = ShowDesignOptions {
            colors: CUSTOM_COLORS.to_string(),
            custom_colors: (0..10).map(|number| SegmentColor::Color { hue: 400 + number, saturation: 200, brightness: 300 }).collect(),
            white_flash: true,
            note_tint: false,
        }.corrected();
        assert_eq!(options.custom_colors.len(), crate::music::color_sets::MAXIMUM_CUSTOM_COLORS);
        assert!(options.custom_colors.iter().all(|color| *color == SegmentColor::Color { hue: 360, saturation: 100, brightness: 100 }));
        let empty = ShowDesignOptions { colors: CUSTOM_COLORS.to_string(), custom_colors: Vec::new(), ..ShowDesignOptions::default() }.corrected();
        assert_eq!(empty.colors, RANDOM_COLORS, "an empty custom palette falls back to Random");
    }
}
