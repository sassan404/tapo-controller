//! Small pure helpers for drawing live scenes.
use crate::scene_designs::blend;
use crate::segments::SegmentState;

/// A number from 0 to 1 that depends only on the seed and the two numbers.
pub fn random(seed: u64, first: u64, second: u64) -> f32 {
    // SplitMix64, applied to the three numbers in turn
    let mut value = seed;
    for number in [first, second] {
        value = value.wrapping_add(number).wrapping_add(0x9e37_79b9_7f4a_7c15);
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^= value >> 31;
    }
    (value >> 40) as f32 / (1u64 << 24) as f32
}

/// The color at a place along the palette, counted in colors, where the last one blends back
/// into the first.
pub fn palette_at(colors: &[SegmentState], place: f32) -> SegmentState {
    let count = colors.len() as f32;
    let place = place.rem_euclid(count);
    let index = (place.floor() as usize).min(colors.len() - 1);
    blend(colors[index], colors[(index + 1) % colors.len()], place - index as f32)
}

/// The color with its brightness scaled by `level`, from 0 to 1.
pub fn scaled(color: SegmentState, level: f32) -> SegmentState {
    let brightness = (f32::from(color[2]) * level.clamp(0.0, 1.0)).round() as u16;
    [color[0] % 360, color[1].min(100), brightness.min(100), 0]
}

/// Red, green and blue from 0 to 1.
pub fn to_rgb([hue, saturation, brightness, _]: SegmentState) -> [f32; 3] {
    let (saturation, brightness) = (f32::from(saturation.min(100)) / 100.0, f32::from(brightness.min(100)) / 100.0);
    let channel = |offset: f32| {
        let place = (offset + f32::from(hue % 360) / 60.0) % 6.0;
        brightness * (1.0 - saturation * place.min(4.0 - place).clamp(0.0, 1.0))
    };
    [channel(5.0), channel(3.0), channel(1.0)]
}

fn from_rgb([red, green, blue]: [f32; 3]) -> SegmentState {
    let highest = red.max(green).max(blue);
    let lowest = red.min(green).min(blue);
    let range = highest - lowest;
    let hue = if range <= f32::EPSILON {
        0.0
    } else if highest == red {
        60.0 * ((green - blue) / range).rem_euclid(6.0)
    } else if highest == green {
        60.0 * ((blue - red) / range + 2.0)
    } else {
        60.0 * ((red - green) / range + 4.0)
    };
    let saturation = if highest <= f32::EPSILON { 0.0 } else { range / highest };
    [hue.round() as u16 % 360, (saturation * 100.0).round() as u16, (highest * 100.0).round() as u16, 0]
}

/// Mixes colors by weight as light mixes, so that the result changes smoothly with the weights,
/// also between opposite hues, which meet in a paler color. The brightness is the weighted
/// average, so that mixing does not darken.
pub fn mix(parts: &[(SegmentState, f32)]) -> SegmentState {
    let total: f32 = parts.iter().map(|&(_, weight)| weight.max(0.0)).sum();
    if total <= 0.0 {
        return parts.first().map_or([0, 0, 0, 0], |&(color, _)| color);
    }
    let mut mixed = [0.0; 3];
    let mut brightness = 0.0;
    for &(color, weight) in parts {
        let share = weight.max(0.0) / total;
        // At full brightness, so that the brightness does not change the mix of hues
        for (channel, value) in mixed.iter_mut().zip(to_rgb([color[0], color[1], 100, 0])) {
            *channel += value * share;
        }
        brightness += f32::from(color[2].min(100)) * share;
    }
    let [hue, saturation, _, _] = from_rgb(mixed);
    [hue, saturation, brightness.round() as u16, 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_numbers_repeat_for_the_same_input_and_spread_out() {
        assert_eq!(random(7, 1, 2), random(7, 1, 2));
        assert_ne!(random(7, 1, 2), random(8, 1, 2));
        assert_ne!(random(7, 1, 2), random(7, 2, 1));
        let numbers: Vec<f32> = (0..10_000).map(|number| random(3, number, 0)).collect();
        assert!(numbers.iter().all(|number| (0.0..1.0).contains(number)));
        let average = numbers.iter().sum::<f32>() / numbers.len() as f32;
        assert!((0.48..0.52).contains(&average), "{average}");
    }

    #[test]
    fn the_palette_blends_and_loops() {
        let colors = [[0, 100, 100, 0], [120, 100, 100, 0]];
        assert_eq!(palette_at(&colors, 0.0), colors[0]);
        assert_eq!(palette_at(&colors, 1.0), colors[1]);
        assert_eq!(palette_at(&colors, 0.5)[0], 60);
        assert_eq!(palette_at(&colors, 2.0), colors[0]);
        assert_eq!(palette_at(&colors, -1.0), colors[1]);
        assert_eq!(palette_at(&[[200, 50, 50, 0]], 0.7), [200, 50, 50, 0]);
    }

    #[test]
    fn mixing_works_like_light() {
        for color in [[0, 100, 100, 0], [120, 100, 100, 0], [240, 50, 70, 0], [0, 0, 40, 0]] {
            assert_eq!(mix(&[(color, 1.0)]), color);
            assert_eq!(mix(&[(color, 2.0), ([300, 100, 100, 0], 0.0)]), color);
        }
        // Neighbors keep their hues in between
        let mixed = mix(&[([350, 100, 100, 0], 1.0), ([10, 100, 100, 0], 1.0)]);
        assert!(mixed[0] <= 2 || mixed[0] >= 358, "{mixed:?}");
        // Opposite hues meet in a paler color, and a slightly different weight changes little
        let pale = mix(&[([60, 100, 100, 0], 1.0), ([240, 100, 100, 0], 1.0)]);
        assert!(pale[1] <= 5, "{pale:?}");
        let tipped = mix(&[([60, 100, 100, 0], 1.0), ([240, 100, 100, 0], 1.05)]);
        assert!(tipped[1] <= 10, "{tipped:?}");
        assert_eq!(mix(&[]), [0, 0, 0, 0]);
        assert_eq!(scaled([400, 120, 80, 0], 0.5), [40, 100, 40, 0]);
    }
}
