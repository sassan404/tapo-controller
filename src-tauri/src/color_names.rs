//! Short names for colors, such as "amber", "pale pink" or "dark blue".
use crate::segments::SegmentColor;

/// Names of saturated colors, by the hue at their center. The nearest center names a hue.
const VIVID_NAMES: [(u16, &str); 15] = [
    (0, "red"),
    (25, "orange"),
    (42, "amber"),
    (56, "yellow"),
    (85, "lime"),
    (120, "green"),
    (165, "teal"),
    (186, "cyan"),
    (205, "sky blue"),
    (236, "blue"),
    (258, "indigo"),
    (274, "violet"),
    (290, "purple"),
    (305, "magenta"),
    (330, "pink"),
];

/// Names of softer colors, each from its hue up to the next one.
const SOFT_NAMES: [(u16, &str); 9] = [
    (0, "coral"),
    (20, "peach"),
    (50, "light yellow"),
    (70, "mint"),
    (165, "aqua"),
    (195, "light blue"),
    (245, "lavender"),
    (295, "pink"),
    (345, "coral"),
];

/// Names of pale colors, each from its hue up to the next one.
const PALE_NAMES: [(u16, &str); 6] = [
    (0, "pale pink"),
    (15, "warm white"),
    (60, "mint"),
    (180, "light blue"),
    (260, "lavender"),
    (300, "pale pink"),
];

const VIVID_FROM_SATURATION: u16 = 60;
const SOFT_FROM_SATURATION: u16 = 30;
const PALE_FROM_SATURATION: u16 = 12;
/// Below this brightness, a color is called dark, or dim for a white.
const DARK_BELOW: u16 = 55;
/// Whites up to this temperature are warm.
const WARMEST_NEUTRAL_KELVIN: u16 = 3500;

fn hue_distance(first: u16, second: u16) -> u16 {
    let difference = first.abs_diff(second) % 360;
    difference.min(360 - difference)
}

fn vivid_name(hue: u16) -> &'static str {
    VIVID_NAMES.iter().min_by_key(|&&(center, _)| hue_distance(hue, center)).map_or("red", |&(_, name)| name)
}

/// The name of the last stretch that starts at or before the hue.
fn stretch_name(stretches: &[(u16, &'static str)], hue: u16) -> &'static str {
    stretches.iter().rev().find(|&&(start, _)| start <= hue).map_or("white", |&(_, name)| name)
}

/// The name of the nearest named color, with "dark" or "dim" for a dark one, or "off".
pub fn color_name(hue: u16, saturation: u16, brightness: u16) -> String {
    let hue = hue % 360;
    let name = match saturation {
        _ if brightness == 0 => return "off".to_string(),
        saturation if saturation < PALE_FROM_SATURATION => "white",
        saturation if saturation < SOFT_FROM_SATURATION => stretch_name(&PALE_NAMES, hue),
        saturation if saturation < VIVID_FROM_SATURATION => stretch_name(&SOFT_NAMES, hue),
        _ => vivid_name(hue),
    };
    match name {
        _ if brightness >= DARK_BELOW => name.to_string(),
        "white" | "warm white" => format!("dim {name}"),
        // Dark colors no longer look soft or pale, and "dark blue" says more than "dark sky blue"
        _ => format!("dark {}", match vivid_name(hue) { "sky blue" => "blue", vivid => vivid }),
    }
}

pub fn segment_color_name(color: &SegmentColor) -> String {
    match *color {
        SegmentColor::Color { hue, saturation, brightness } => color_name(hue, saturation, brightness),
        SegmentColor::White { brightness: 0, .. } => "off".to_string(),
        SegmentColor::White { color_temp, brightness } => {
            let name = if color_temp <= WARMEST_NEUTRAL_KELVIN { "warm white" } else { "white" };
            if brightness < DARK_BELOW { format!("dim {name}") } else { name.to_string() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_many_colors() {
        let expected = [
            ((0, 100, 100), "red"),
            ((358, 95, 100), "red"),
            ((12, 50, 100), "coral"),
            ((0, 51, 100), "coral"),
            ((18, 100, 100), "orange"),
            ((28, 100, 100), "orange"),
            ((39, 52, 100), "peach"),
            ((40, 100, 100), "amber"),
            ((45, 60, 100), "amber"),
            ((60, 100, 100), "yellow"),
            ((55, 40, 100), "light yellow"),
            ((90, 100, 100), "lime"),
            ((120, 100, 100), "green"),
            ((137, 57, 100), "mint"),
            ((165, 100, 100), "teal"),
            ((190, 100, 100), "cyan"),
            ((186, 50, 100), "aqua"),
            ((205, 100, 100), "sky blue"),
            ((202, 42, 100), "light blue"),
            ((240, 100, 100), "blue"),
            ((250, 100, 100), "indigo"),
            ((268, 100, 100), "violet"),
            ((281, 51, 100), "lavender"),
            ((290, 100, 100), "purple"),
            ((305, 100, 100), "magenta"),
            ((298, 58, 100), "pink"),
            ((330, 70, 100), "pink"),
            ((340, 20, 100), "pale pink"),
            ((30, 20, 100), "warm white"),
            ((0, 0, 100), "white"),
            ((35, 8, 100), "white"),
            ((235, 100, 50), "dark blue"),
            ((215, 90, 40), "dark blue"),
            ((5, 100, 40), "dark red"),
            ((120, 100, 25), "dark green"),
            ((130, 45, 30), "dark green"),
            ((250, 50, 70), "lavender"),
            ((30, 20, 30), "dim warm white"),
            ((0, 0, 54), "dim white"),
            ((0, 100, 55), "red"),
            ((240, 100, 0), "off"),
        ];
        for ((hue, saturation, brightness), name) in expected {
            assert_eq!(color_name(hue, saturation, brightness), name, "hue {hue}, saturation {saturation}, brightness {brightness}");
        }
    }

    #[test]
    fn values_out_of_range_still_get_a_name() {
        assert_eq!(color_name(360, 100, 100), "red");
        assert_eq!(color_name(720, 300, 300), "red");
    }

    #[test]
    fn neighboring_hues_get_neighboring_names() {
        for (saturation, fewest_names) in [(100, 15), (50, 8), (20, 5)] {
            let names: Vec<String> = (0..360).map(|hue| color_name(hue, saturation, 100)).collect();
            let changes = (0..360).filter(|&hue| names[hue] != names[(hue + 1) % 360]).count();
            let mut different = names.clone();
            different.sort();
            different.dedup();
            // Each name covers one stretch of the wheel, so it changes exactly once per name
            assert_eq!(changes, different.len(), "saturation {saturation}: {different:?}");
            assert!(different.len() >= fewest_names, "saturation {saturation}: {different:?}");
        }
    }

    #[test]
    fn whites_are_named_by_their_temperature() {
        let white = |color_temp, brightness| segment_color_name(&SegmentColor::White { color_temp, brightness });
        assert_eq!(white(2700, 100), "warm white");
        assert_eq!(white(6500, 100), "white");
        assert_eq!(white(2700, 20), "dim warm white");
        assert_eq!(white(2700, 0), "off");
        let color = SegmentColor::Color { hue: 236, saturation: 100, brightness: 100 };
        assert_eq!(segment_color_name(&color), "blue");
    }
}
