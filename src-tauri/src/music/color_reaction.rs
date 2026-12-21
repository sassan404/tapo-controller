use serde::{Deserialize, Serialize};

use crate::segments::SegmentState;

/// How the colors react to the music, before the style draws them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorReaction {
    #[default]
    Off,
    NextColorOnBeat,
    FollowTone,
    FollowLoudness,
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
        ColorReaction::NextColorOnBeat => next_on_beat(palette, moment.pulse_steps),
        ColorReaction::FollowTone | ColorReaction::FollowLoudness => follow(palette, moment.target, moment.amount),
    }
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
        let off = ReactionMoment { pulse_steps: 2, target: 1.0, amount: 1.0 };
        assert_eq!(apply(ColorReaction::Off, &palette, &off), palette);
        assert_eq!(apply(ColorReaction::NextColorOnBeat, &palette, &off), next_on_beat(&palette, 2));
        assert_eq!(apply(ColorReaction::FollowTone, &palette, &off), follow(&palette, 1.0, 1.0));
        assert_eq!(apply(ColorReaction::FollowLoudness, &palette, &off), follow(&palette, 1.0, 1.0));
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
        ];
        for palette in &palette_choices {
            for reaction in reactions {
                for amount in [0.0, 0.5, 1.0] {
                    let moment = ReactionMoment { pulse_steps: 1, target: 0.75, amount };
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
}
