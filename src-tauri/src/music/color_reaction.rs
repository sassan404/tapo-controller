use std::time::Duration;
use serde::{Deserialize, Serialize};

use super::note_analysis::{circle_of_fifths_target, move_hue, note_light, shortest_hue_delta};
use crate::live_scenes::color_mixing::mix;
use crate::segments::SegmentState;

/// Below the second that hits are remembered, so that a change always finishes.
const LONGEST_COLOR_CHANGE_SECONDS: f32 = 0.9;

/// How the colors react to the music, before the style draws them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorReaction {
    #[default]
    Off,
    NextColorOnBeat,
    FollowTone,
    FollowLoudness,
    NotesAsLight,
    NotesFromColors,
    FollowMood,
}

/// Values for one moment of the color reaction.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ReactionMoment {
    /// How many visible pulses have passed, already counted in beats per color.
    pub pulse_steps: u64,
    /// From 0 to 1, for following the tone or the loudness.
    pub target: f32,
    /// From 0 to 1, with the presence of music already included.
    pub amount: f32,
    /// The strongest note that is heard, C = 0.
    pub note: Option<u8>,
    /// From -1 (cool) to 1 (warm).
    pub mood: f32,
    /// How far the next color change has progressed. `None` keeps the instant change.
    pub color_progress: Option<f32>,
    /// Keep the spread of a next-color change to the selected palette.
    pub strict_colors: bool,
}

pub fn corrected_beats_per_color(beats_per_color: u8) -> u8 {
    match beats_per_color {
        1 | 2 | 4 => beats_per_color,
        _ => 1,
    }
}

/// Returns the palette after the reaction, with dark segments left alone.
pub fn apply(reaction: ColorReaction, palette: &[SegmentState], moment: &ReactionMoment) -> Vec<SegmentState> {
    match reaction {
        ColorReaction::Off => palette.to_vec(),
        ColorReaction::NextColorOnBeat => match moment.color_progress {
            Some(progress) => next_on_beat_transition(palette, moment.pulse_steps, progress, moment.strict_colors),
            None => next_on_beat(palette, moment.pulse_steps),
        },
        ColorReaction::FollowTone | ColorReaction::FollowLoudness => follow(palette, moment.target, moment.amount),
        ColorReaction::NotesAsLight => notes_as_light(palette, moment.note, moment.amount),
        ColorReaction::NotesFromColors => notes_from_colors(palette, moment.note, moment.amount),
        ColorReaction::FollowMood => follow_mood(palette, moment.mood, moment.amount),
    }
}

/// Tints every lit segment with the light colour of the note, along the shortest hue arc.
pub fn notes_as_light(palette: &[SegmentState], note: Option<u8>, amount: f32) -> Vec<SegmentState> {
    let amount = if amount.is_finite() { amount.clamp(0.0, 1.0) } else { 0.0 };
    let Some(note) = note else { return palette.to_vec() };
    if amount <= 0.0 {
        return palette.to_vec();
    }
    let light = note_light(note);
    palette.iter().map(|&[hue, saturation, brightness, _]| {
        if brightness == 0 {
            return [hue, saturation, brightness, 0];
        }
        let new_hue = move_hue(hue, light.hue, amount);
        let new_saturation = (f32::from(saturation)
            + (f32::from(light.saturation) - f32::from(saturation)) * amount)
            .round().clamp(0.0, 100.0) as u16;
        [new_hue, new_saturation, brightness, 0]
    }).collect()
}

/// Palette-only note reaction: moves along the selected colors towards the note's light hue.
pub fn notes_as_light_in_palette(palette: &[SegmentState], note: Option<u8>, amount: f32) -> Vec<SegmentState> {
    let Some(note) = note else { return palette.to_vec() };
    let target = f32::from(note_light(note).hue) / 360.0;
    follow(palette, target, amount)
}

/// Palette-only mood reaction: moves towards the warmest or coolest selected color.
pub fn follow_mood_in_palette(palette: &[SegmentState], mood: f32, amount: f32) -> Vec<SegmentState> {
    let mood = if mood.is_finite() { mood.clamp(-1.0, 1.0) } else { 0.0 };
    let amount = if amount.is_finite() { amount.clamp(0.0, 1.0) } else { 0.0 };
    if mood.abs() <= f32::EPSILON || amount <= 0.0 {
        return palette.to_vec();
    }
    let lit: Vec<SegmentState> = palette.iter().copied().filter(|color| color[2] > 0).collect();
    if lit.is_empty() {
        return palette.to_vec();
    }
    let target_hue: u16 = if mood > 0.0 { 30 } else { 220 };
    let mut closest = 0usize;
    let mut closest_distance = f32::MAX;
    for (index, color) in lit.iter().enumerate() {
        let distance = shortest_hue_delta(color[0], target_hue).abs();
        if distance < closest_distance {
            closest_distance = distance;
            closest = index;
        }
    }
    let target = if lit.len() <= 1 { 0.0 } else { closest as f32 / (lit.len() - 1) as f32 };
    follow(palette, target, amount * mood.abs())
}

/// How bright a color stays while another one is closer to the note.
const FARTHER_FROM_THE_NOTE: f32 = 0.45;

/// Shows the notes with the selected colors alone: the color closest to the note's light stays
/// bright and the others dim. `weights` has how strongly each note counts, C = 0, up to 1 together.
pub fn dim_by_note(palette: &[SegmentState], weights: &[f32; 12]) -> Vec<SegmentState> {
    let mut colors: Vec<SegmentState> = Vec::new();
    for &color in palette.iter().filter(|color| color[2] > 0) {
        if !colors.contains(&color) {
            colors.push(color);
        }
    }
    let mut dimming = vec![0.0f32; colors.len()];
    for (note, &weight) in weights.iter().enumerate().filter(|(_, weight)| **weight > 0.0) {
        let light = note_light(note as u8).hue;
        let distance = |color: &SegmentState| shortest_hue_delta(color[0], light).abs();
        let closest = colors.iter().map(distance).fold(f32::MAX, f32::min);
        for (color, dimming) in colors.iter().zip(&mut dimming) {
            if distance(color) > closest + 0.5 {
                *dimming += weight.min(1.0) * (1.0 - FARTHER_FROM_THE_NOTE);
            }
        }
    }
    palette.iter().map(|&color| {
        let Some(index) = colors.iter().position(|&listed| listed == color) else { return color };
        let level = 1.0 - dimming[index].min(1.0 - FARTHER_FROM_THE_NOTE);
        [color[0], color[1], ((f32::from(color[2]) * level).round() as u16).max(1), 0]
    }).collect()
}

/// Moves each lit segment along the palette towards the note's place in the circle of fifths.
pub fn notes_from_colors(palette: &[SegmentState], note: Option<u8>, amount: f32) -> Vec<SegmentState> {
    let Some(note) = note else { return palette.to_vec() };
    follow(palette, circle_of_fifths_target(note), amount)
}

/// Shifts lit segments towards warm or cool for the mood, and changes their brightness a little.
pub fn follow_mood(palette: &[SegmentState], mood: f32, amount: f32) -> Vec<SegmentState> {
    let mood = if mood.is_finite() { mood.clamp(-1.0, 1.0) } else { 0.0 };
    let amount = if amount.is_finite() { amount.clamp(0.0, 1.0) } else { 0.0 };
    if mood.abs() <= f32::EPSILON || amount <= 0.0 {
        return palette.to_vec();
    }
    let target: u16 = if mood > 0.0 { 30 } else { 220 };
    let largest_shift = 60.0 * mood.abs() * amount;
    let brightness_factor = 1.0 + 0.15 * mood * amount;
    palette.iter().map(|&[hue, saturation, brightness, _]| {
        if brightness == 0 {
            return [hue, saturation, brightness, 0];
        }
        let delta = shortest_hue_delta(hue, target);
        let distance = delta.abs();
        let shift = largest_shift.min(distance);
        let shifted = if delta >= 0.0 { f32::from(hue) + shift } else { f32::from(hue) - shift };
        let new_hue = (shifted.rem_euclid(360.0).round() as u16) % 360;
        let new_brightness = (f32::from(brightness) * brightness_factor)
            .round().clamp(1.0, 100.0) as u16;
        [new_hue, saturation, new_brightness, 0]
    }).collect()
}

/// Moves every lit segment to the next distinct lit color, or rotates a gradient by a quarter.
pub fn next_on_beat(palette: &[SegmentState], pulse_steps: u64) -> Vec<SegmentState> {
    if pulse_steps == 0 {
        return palette.to_vec();
    }
    let lit_colors: Vec<SegmentState> = palette.iter().copied().filter(|segment| segment[2] > 0).collect();
    if lit_colors.is_empty() {
        return palette.to_vec();
    }
    let mut distinct_colors: Vec<SegmentState> = Vec::new();
    for &color in &lit_colors {
        if !distinct_colors.contains(&color) {
            distinct_colors.push(color);
        }
    }
    if distinct_colors.len() <= 8 {
        let color_count = distinct_colors.len();
        let steps = pulse_steps % color_count as u64;
        palette.iter()
            .map(|&segment| {
                if segment[2] == 0 {
                    segment
                } else {
                    let position = distinct_colors.iter().position(|&color| color == segment).unwrap_or(0);
                    distinct_colors[(position + steps as usize) % color_count]
                }
            })
            .collect()
    } else {
        let lit_count = lit_colors.len();
        let shift = ((u128::from(pulse_steps) * lit_count as u128 / 4) % lit_count as u128) as usize;
        let mut lit_position = 0;
        palette.iter()
            .map(|&segment| {
                if segment[2] == 0 {
                    segment
                } else {
                    let color = lit_colors[(lit_position + shift) % lit_count];
                    lit_position += 1;
                    color
                }
            })
            .collect()
    }
}

/// How far a color change has come. It takes up to 0.6 of the time between changes, so that it
/// finishes before the next one, and never longer than a short time.
pub fn color_change_progress(smoothness: u8, since: Duration, between_changes: Duration) -> f32 {
    let longest = (0.6 * between_changes.as_secs_f32()).min(LONGEST_COLOR_CHANGE_SECONDS);
    let duration = f32::from(smoothness.min(100)) / 100.0 * longest;
    if duration <= f32::EPSILON { 1.0 } else { (since.as_secs_f32() / duration).min(1.0) }
}

/// Moves from the previous colors to the next colors over time. With Only my colors off it blends
/// as light mixes; with Only my colors on the new color spreads from the center and every segment
/// stays one of the palette colors.
pub fn next_on_beat_transition(palette: &[SegmentState], pulse_steps: u64, progress: f32, strict_colors: bool) -> Vec<SegmentState> {
    if pulse_steps == 0 {
        return palette.to_vec();
    }
    let progress = if progress.is_finite() { progress.clamp(0.0, 1.0) } else { 1.0 };
    if progress >= 1.0 {
        return next_on_beat(palette, pulse_steps);
    }
    let previous = next_on_beat(palette, pulse_steps - 1);
    if progress <= 0.0 {
        return previous;
    }
    let next = next_on_beat(palette, pulse_steps);
    if strict_colors {
        let center = (palette.len().saturating_sub(1)) as f32 / 2.0;
        let radius = progress * center.max(1.0);
        palette.iter().enumerate().map(|(position, &original)| {
            if original[2] == 0 {
                original
            } else if (position as f32 - center).abs() <= radius + 0.001 {
                next[position]
            } else {
                previous[position]
            }
        }).collect()
    } else {
        palette.iter().enumerate().map(|(position, &original)| {
            if original[2] == 0 {
                original
            } else {
                mix(&[(previous[position], 1.0 - progress), (next[position], progress)])
            }
        }).collect()
    }
}

/// Looks up a palette color along the strip, moving it towards one target with the amount.
pub fn follow(palette: &[SegmentState], target: f32, amount: f32) -> Vec<SegmentState> {
    let amount = if amount.is_finite() { amount.clamp(0.0, 1.0) } else { 0.0 };
    let target = if target.is_finite() { target.clamp(0.0, 1.0) } else { 0.0 };
    let lit_colors: Vec<SegmentState> = palette.iter().copied().filter(|segment| segment[2] > 0).collect();
    let lit_count = lit_colors.len();
    if lit_count == 0 {
        return palette.to_vec();
    }
    let mut lit_position = 0usize;
    palette.iter()
        .map(|&segment| {
            if segment[2] == 0 {
                return segment;
            }
            let own = if lit_count == 1 {
                0.0
            } else {
                lit_position as f32 / (lit_count - 1) as f32
            };
            lit_position += 1;
            let place = own * (1.0 - amount) + target * amount;
            let index = (place * (lit_count - 1) as f32).round().clamp(0.0, (lit_count - 1) as f32) as usize;
            lit_colors[index]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: SegmentState = [0, 100, 100, 0];
    const GREEN: SegmentState = [120, 100, 100, 0];
    const BLUE: SegmentState = [240, 100, 100, 0];
    const DARK: SegmentState = [30, 100, 0, 0];

    fn blocks() -> Vec<SegmentState> {
        [RED, RED, BLUE, BLUE, GREEN, GREEN].into_iter().chain(std::iter::repeat(DARK).take(2)).collect()
    }

    fn gradient() -> Vec<SegmentState> {
        (0..20).map(|position| [(position * 17) as u16, 100, 100, 0]).collect()
    }

    fn single() -> Vec<SegmentState> {
        [RED, RED, RED, DARK].to_vec()
    }

    #[test]
    fn next_color_cycles_the_distinct_lit_colors_and_keeps_dark_segments_dark() {
        let palette = blocks();
        let first = next_on_beat(&palette, 1);
        for (position, &segment) in first.iter().enumerate() {
            if position >= 6 {
                assert_eq!(segment, DARK);
            }
        }
        assert_eq!(&first[..6], &[BLUE, BLUE, GREEN, GREEN, RED, RED]);
        let second = next_on_beat(&first, 1);
        assert_eq!(&second[..6], &[GREEN, GREEN, RED, RED, BLUE, BLUE]);
        assert_eq!(next_on_beat(&palette, 3), palette, "wraps around after three colors");
        assert_eq!(next_on_beat(&palette, 0), palette);
    }

    #[test]
    fn next_color_rotates_gradients_by_a_quarter_and_leaves_single_colors() {
        let palette = gradient();
        let rotated = next_on_beat(&palette, 1);
        let shift = palette.len() / 4;
        for position in 0..palette.len() {
            assert_eq!(rotated[position], palette[(position + shift) % palette.len()]);
        }
        assert_eq!(next_on_beat(&single(), 1), single());
        let dark_gradient: Vec<SegmentState> = palette.iter().enumerate()
            .map(|(position, &color)| if position == 4 { DARK } else { color })
            .collect();
        assert_eq!(next_on_beat(&dark_gradient, 1)[4], DARK);
    }

    #[test]
    fn follow_moves_lit_segments_towards_one_color_without_mixing() {
        let palette = blocks();
        assert_eq!(follow(&palette, 0.0, 0.0), palette, "amount 0 changes nothing");
        assert_eq!(follow(&palette, 1.0, 0.0), palette);

        let whole_blue = follow(&palette, 0.5, 1.0);
        for (position, &segment) in whole_blue.iter().enumerate() {
            assert_eq!(segment, if position >= 6 { DARK } else { BLUE }, "position {position}");
        }
        let whole_red = follow(&palette, 0.0, 1.0);
        assert!(whole_red[..6].iter().all(|&segment| segment == RED));
        let whole_green = follow(&palette, 1.0, 1.0);
        assert!(whole_green[..6].iter().all(|&segment| segment == GREEN));

        let partial = follow(&palette, 0.0, 0.5);
        assert!(partial.iter().all(|segment| palette.contains(segment) || *segment == DARK));
        assert_eq!(partial[6], DARK, "dark segments stay dark");

        let gradient = gradient();
        let moved = follow(&gradient, 0.5, 0.5);
        assert!(moved.iter().all(|color| gradient.contains(color)), "colors are looked up, not mixed");
    }

    #[test]
    fn follow_moves_through_the_palette_from_first_to_last() {
        let palette = blocks();
        let target_at = |target: f32| follow(&palette, target, 1.0)[0];
        assert_eq!((target_at(0.0), target_at(1.0)), (RED, GREEN));
        assert_ne!(target_at(0.0), target_at(0.5));
        assert_ne!(target_at(0.5), target_at(1.0));
    }

    #[test]
    fn apply_dispatches_each_reaction() {
        let palette = blocks();
        let off = ReactionMoment { pulse_steps: 2, target: 1.0, amount: 1.0, note: Some(9), mood: 0.5, color_progress: None, strict_colors: false };
        assert_eq!(apply(ColorReaction::Off, &palette, &off), palette);
        assert_eq!(apply(ColorReaction::NextColorOnBeat, &palette, &off), next_on_beat(&palette, 2));
        assert_eq!(apply(ColorReaction::FollowTone, &palette, &off), follow(&palette, 1.0, 1.0));
        assert_eq!(apply(ColorReaction::FollowLoudness, &palette, &off), follow(&palette, 1.0, 1.0));
        assert_eq!(apply(ColorReaction::NotesAsLight, &palette, &off), notes_as_light(&palette, Some(9), 1.0));
        assert_eq!(apply(ColorReaction::NotesFromColors, &palette, &off), notes_from_colors(&palette, Some(9), 1.0));
        assert_eq!(apply(ColorReaction::FollowMood, &palette, &off), follow_mood(&palette, 0.5, 1.0));
    }

    #[test]
    fn every_reaction_handles_blocks_gradients_single_colors_and_dark_segments() {
        let dark_gradient: Vec<SegmentState> = gradient().into_iter().enumerate()
            .map(|(position, color)| if position == 4 { DARK } else { color })
            .collect();
        let palette_choices = [blocks(), dark_gradient, single()];
        let reactions = [
            ColorReaction::Off,
            ColorReaction::NextColorOnBeat,
            ColorReaction::FollowTone,
            ColorReaction::FollowLoudness,
            ColorReaction::NotesAsLight,
            ColorReaction::NotesFromColors,
            ColorReaction::FollowMood,
        ];
        for palette in &palette_choices {
            for reaction in reactions {
                for amount in [0.0, 0.5, 1.0] {
                    let moment = ReactionMoment { pulse_steps: 1, target: 0.75, amount, note: Some(0), mood: 0.75, color_progress: None, strict_colors: false };
                    let result = apply(reaction, palette, &moment);
                    for (position, &segment) in palette.iter().enumerate() {
                        if segment[2] == 0 {
                            assert_eq!(result[position][2], 0, "{reaction:?} lit a dark segment");
                        }
                    }
                }
            }
            let single_result = next_on_beat(palette, 1);
            if palette.iter().filter(|segment| segment[2] > 0).all(|segment| *segment == palette[0]) {
                assert_eq!(single_result, *palette, "a single color cannot change");
            }
        }
        assert_eq!(follow(&single(), 1.0, 1.0), single());
        let gradient_result = follow(&gradient(), 0.5, 1.0);
        assert!(gradient_result.windows(2).all(|pair| pair[0] == pair[1]), "amount 1 makes the whole strip one color");
    }

    #[test]
    fn notes_as_light_tints_lit_segments_and_keeps_dark_ones_dark() {
        let palette = blocks();
        assert_eq!(notes_as_light(&palette, None, 1.0), palette, "no note yet keeps the palette");
        assert_eq!(notes_as_light(&palette, Some(9), 0.0), palette, "amount 0 keeps the palette");
        let colored = notes_as_light(&palette, Some(9), 1.0);
        let light = note_light(9);
        for (position, &segment) in colored.iter().enumerate() {
            if palette[position][2] == 0 {
                assert_eq!(segment, DARK, "dark segment {position} stayed dark");
            } else {
                assert_eq!((segment[0], segment[1], segment[2]), (light.hue, light.saturation, palette[position][2]),
                    "lit segment {position} took the note colour and kept its brightness");
            }
        }
        let red = [0, 100, 80, 0];
        let half = notes_as_light(&[red], Some(9), 0.5);
        assert_eq!(half[0][0], move_hue(0, light.hue, 0.5));
        assert_eq!(half[0][2], 80, "brightness stays");
    }

    #[test]
    fn notes_from_my_colours_follow_the_circle_of_fifths_and_keep_dark_segments_dark() {
        let palette: Vec<SegmentState> = (0..12).map(|position| [position * 30, 100, 100, 0]).collect();
        let mut with_dark = palette.clone();
        with_dark[5] = DARK;
        // A (=9) sits at circle position 3, so amount 1 picks a segment around 3/11 along the lit strip
        let moved = notes_from_colors(&palette, Some(9), 1.0);
        let expected_index = ((circle_of_fifths_target(9) * 11.0).round()) as usize;
        assert_eq!(moved[0], palette[expected_index]);
        assert_eq!(moved[11], palette[expected_index]);
        assert_eq!(notes_from_colors(&with_dark, Some(9), 1.0)[5], DARK);
        assert_eq!(notes_from_colors(&with_dark, None, 1.0), with_dark);
        assert_eq!(notes_from_colors(&palette, Some(9), 0.0), palette);
    }

    #[test]
    fn palette_only_note_and_mood_reactions_stay_within_the_selected_colors() {
        let palette = blocks();
        let note = notes_as_light_in_palette(&palette, Some(9), 1.0);
        assert!(note.iter().all(|color| palette.contains(color)), "{note:?}");
        assert_eq!(notes_as_light_in_palette(&palette, None, 1.0), palette);
        assert_eq!(notes_as_light_in_palette(&palette, Some(9), 0.0), palette);
        for mood in [1.0, -1.0, 0.5, -0.5] {
            let moved = follow_mood_in_palette(&palette, mood, 1.0);
            assert!(moved.iter().all(|color| palette.contains(color)), "{mood}: {moved:?}");
            assert_eq!(moved[6], DARK, "dark stays dark");
        }
        assert_eq!(follow_mood_in_palette(&palette, 0.0, 1.0), palette);
        assert_eq!(follow_mood_in_palette(&palette, 1.0, 0.0), palette);
        let single = single();
        assert!(follow_mood_in_palette(&single, 1.0, 1.0).iter().all(|color| single.contains(color)));
    }

    #[test]
    fn follow_mood_shifts_warm_and_cool_and_nothing_at_zero_amount() {
        let palette = blocks();
        assert_eq!(follow_mood(&palette, 1.0, 0.0), palette, "amount 0 changes nothing");
        assert_eq!(follow_mood(&palette, 0.0, 1.0), palette, "mood 0 changes nothing");

        let starting_hue = 180u16;
        let warm = follow_mood(&[[starting_hue, 100, 100, 0], DARK], 1.0, 1.0);
        let warm_delta = shortest_hue_delta(starting_hue, 30);
        let warm_shift = 60.0f32.min(warm_delta.abs());
        let expected_warm = (f32::from(starting_hue) + warm_shift * warm_delta.signum()).rem_euclid(360.0) as u16;
        assert!((warm[0][0] as i32 - expected_warm as i32).abs() <= 1, "warm hue {} expected {expected_warm}", warm[0][0]);
        assert_eq!(warm[0][2], 100, "brightness is clamped to 100");
        assert_eq!(warm[1], DARK, "dark stays dark");

        let cool = follow_mood(&[[starting_hue, 100, 80, 0], DARK], -1.0, 1.0);
        let cool_delta = shortest_hue_delta(starting_hue, 220);
        let cool_shift = 60.0f32.min(cool_delta.abs());
        let expected_cool = (f32::from(starting_hue) + cool_shift * cool_delta.signum()).rem_euclid(360.0) as u16;
        assert!((cool[0][0] as i32 - expected_cool as i32).abs() <= 1, "cool hue {} expected {expected_cool}", cool[0][0]);
        assert_eq!(cool[0][2], 68, "cool dims by 15% at full amount (80 * 0.85)");
        assert_eq!(cool[1], DARK);
    }
}
