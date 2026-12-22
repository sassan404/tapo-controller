use serde::Serialize;

use crate::device::RawSegmentData;
use crate::saved_scenes::{SavedScene, SAVED_SCENE_KEY_PREFIX};
use crate::scenes::scenes;
use crate::segments::{build_segment_view, white_as_hue_saturation, SegmentColor, SegmentState};

/// The key for the colors of the earlier lights, each in its place.
pub const STRIP_COLORS: &str = "on_the_strip_now";
/// The key for the user's own colors.
pub const CUSTOM_COLORS: &str = "custom";
/// The key that lets the app pick colors when music starts.
pub const RANDOM_COLORS: &str = "random";
pub const MAXIMUM_CUSTOM_COLORS: usize = 8;
const SCENE_KEYS: [&str; 6] = ["disco", "rock", "jazz", "dancing", "electro_dance", "lyric"];
/// Color sets that are not scenes, after the scenes in the list.
const EXTRA_COLOR_SETS: [(&str, &str, [u16; 4]); 2] = [
    ("vivid", "Vivid", [0, 240, 120, 300]),
    ("neon", "Neon", [180, 330, 90, 270]),
];

#[derive(Debug, Serialize)]
pub struct ColorSet {
    pub key: String,
    pub name: String,
    pub colors: Vec<SegmentColor>,
}

/// The built-in scenes that suit music, which automatic shows also choose from.
pub fn color_sets() -> Vec<ColorSet> {
    let all_scenes = scenes();
    SCENE_KEYS.iter()
        .filter_map(|&key| all_scenes.iter().find(|scene| scene.key == key))
        .map(|scene| ColorSet { key: scene.key.clone(), name: scene.name.clone(), colors: scene.colors.clone() })
        .collect()
}

/// All color sets for music, including the ones that are not scenes.
pub fn all_color_sets() -> Vec<ColorSet> {
    let mut sets = color_sets();
    sets.extend(EXTRA_COLOR_SETS.iter().map(|&(key, name, hues)| ColorSet {
        key: key.to_string(),
        name: name.to_string(),
        colors: hues.iter().map(|&hue| SegmentColor::Color { hue, saturation: 100, brightness: 100 }).collect(),
    }));
    sets
}

/// The colors of any listed scene, by its key.
pub fn scene_colors(key: &str) -> Option<Vec<SegmentColor>> {
    scenes().into_iter().find(|scene| scene.key == key && !scene.colors.is_empty()).map(|scene| scene.colors)
}

/// The colors of a scene or one of the extra color sets that are not scenes.
pub fn color_set_colors(key: &str) -> Option<Vec<SegmentColor>> {
    if let Some(colors) = scene_colors(key) {
        return Some(colors);
    }
    EXTRA_COLOR_SETS.iter()
        .find(|&&(set_key, _, _)| set_key == key)
        .map(|&(_, _, hues)| hues.iter().map(|&hue| SegmentColor::Color { hue, saturation: 100, brightness: 100 }).collect())
}

/// Limits the colors that the interface or a file sends.
pub fn corrected_custom_colors(colors: Vec<SegmentColor>) -> Vec<SegmentColor> {
    colors.into_iter().take(MAXIMUM_CUSTOM_COLORS).map(|color| match color {
        SegmentColor::Color { hue, saturation, brightness } => SegmentColor::Color {
            hue: hue.min(360), saturation: saturation.min(100), brightness: brightness.min(100),
        },
        SegmentColor::White { color_temp, brightness } => SegmentColor::White {
            color_temp: color_temp.clamp(2500, 6500), brightness: brightness.min(100),
        },
    }).collect()
}

/// The unscaled state of a color, with a white as a hue and saturation.
pub fn color_state(color: &SegmentColor) -> SegmentState {
    match *color {
        SegmentColor::Color { hue, saturation, brightness } => [hue, saturation, brightness, 0],
        SegmentColor::White { color_temp, brightness } => {
            let (hue, saturation) = white_as_hue_saturation(color_temp);
            [hue, saturation, brightness, 0]
        }
    }
}

/// A fresh palette of colors that suit each other, for the Random choice.
pub fn random_palette() -> Vec<SegmentColor> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static DRAWS: AtomicU64 = AtomicU64::new(0);
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map(|duration| duration.as_nanos() as u64).unwrap_or(0);
    let draw = DRAWS.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    random_palette_from(time ^ draw ^ u64::from(std::process::id()).rotate_left(17))
}

/// The Random palette for a seed, so that it can be tested.
pub fn random_palette_from(seed: u64) -> Vec<SegmentColor> {
    use crate::live_scenes::color_mixing::random;
    use crate::surprise_generator::scheme_hue_offsets;
    use crate::scene_designs::ColorChoice;
    let draw = |first: u64| random(seed, first, 0);
    let base_hue = (draw(1) * 360.0).floor() as u16 % 360;
    let scheme = match (draw(2) * 4.0).floor() as u8 {
        0 => ColorChoice::NeighboringHues,
        1 => ColorChoice::EvenlySpacedHues,
        2 => ColorChoice::ShadesOfOneHue,
        _ => ColorChoice::OppositeHues,
    };
    scheme_hue_offsets(scheme).iter().map(|&offset| SegmentColor::Color {
        hue: (base_hue + offset) % 360,
        saturation: 85 + ((draw(3 + u64::from(offset % 7)) * 16.0) as u16).min(15),
        brightness: 85 + ((draw(20 + u64::from(offset % 7)) * 16.0) as u16).min(15),
    }).collect()
}

fn spread(colors: &[SegmentColor], segment_count: usize) -> Vec<SegmentState> {
    let states: Vec<SegmentState> = colors.iter().map(color_state).collect();
    (0..segment_count).map(|position| states[position * states.len() / segment_count]).collect()
}

/// The unscaled colors of the earlier lights, as they look with the strip on.
fn earlier_colors(earlier: &RawSegmentData) -> Vec<SegmentState> {
    let mut full_brightness = earlier.clone();
    full_brightness.device.device_on = true;
    full_brightness.device.brightness = 100;
    full_brightness.segment_effect_rule.iter_mut().for_each(|rule| rule.brightness = Some(100));
    full_brightness.lighting_effect.iter_mut().for_each(|effect| effect.brightness = Some(100));
    build_segment_view(&full_brightness).segments.iter().map(color_state).collect()
}

/// Gives every segment its color. Falls back to the first set when the strip was dark or the saved
/// scene is gone. A saved design keeps its colors in their places, and a saved live or evolving
/// scene gives its main colors.
pub fn palette(key: &str, segment_count: usize, earlier: &RawSegmentData, saved_scenes: &[SavedScene]) -> Result<Vec<SegmentState>, String> {
    palette_with(key, &[], segment_count, earlier, saved_scenes)
}

/// Like `palette`, with the user's own colors for the Custom choice.
pub fn palette_with(
    key: &str,
    custom_colors: &[SegmentColor],
    segment_count: usize,
    earlier: &RawSegmentData,
    saved_scenes: &[SavedScene],
) -> Result<Vec<SegmentState>, String> {
    if key == CUSTOM_COLORS {
        let colors = corrected_custom_colors(custom_colors.to_vec());
        if !colors.is_empty() {
            return Ok(spread(&colors, segment_count));
        }
        return palette(SCENE_KEYS[0], segment_count, earlier, saved_scenes);
    }
    if key == RANDOM_COLORS {
        return Ok(spread(&random_palette(), segment_count));
    }
    if key == STRIP_COLORS {
        let colors = earlier_colors(earlier);
        if colors.len() == segment_count && colors.iter().any(|color| color[2] > 0) {
            return Ok(colors);
        }
        return palette(SCENE_KEYS[0], segment_count, earlier, saved_scenes);
    }
    if let Some(id) = key.strip_prefix(SAVED_SCENE_KEY_PREFIX) {
        let colors = saved_scenes.iter().find(|saved| saved.id == id)
            .map(|saved| saved.settings.segment_colors(segment_count))
            .filter(|colors| colors.len() == segment_count);
        return match colors {
            Some(colors) => Ok(colors),
            None => palette(SCENE_KEYS[0], segment_count, earlier, saved_scenes),
        };
    }
    let scene_colors = color_set_colors(key).ok_or_else(|| format!("Unknown colors: {key}"))?;
    let colors: Vec<SegmentState> = scene_colors.iter().map(color_state).collect();
    Ok((0..segment_count).map(|position| colors[position * colors.len() / segment_count]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use crate::music::fake_strip::strip_data;
    use crate::evolving_scenes::evolution::EvolvingSettings;
    use crate::saved_scenes::tests::{look, TestFolder};
    use crate::scene_settings::SceneSettings;
    use crate::segments::Look;

    #[test]
    fn offers_six_scenes_with_several_colors() {
        let sets = color_sets();
        assert_eq!(sets.iter().map(|set| set.key.as_str()).collect::<Vec<_>>(), SCENE_KEYS);
        assert!(sets.iter().all(|set| set.colors.len() > 1), "{sets:?}");
    }

    #[test]
    fn spreads_a_scene_and_keeps_the_strip_colors_in_place() {
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        let disco = palette("disco", 50, &solid, &[]).unwrap();
        assert_eq!(disco.len(), 50);
        assert_ne!(disco[0], disco[49]);

        let design = json!({
            "id": "TapoController_PaintedSegments", "name": "Painted segments", "enable": 1, "custom": 1,
            "brightness": 20, "display_colors": [], "type": "none", "segments": [9, 49],
            "states": [[0, 100, 80, 0], [240, 100, 100, 0]]
        });
        let colors = palette(STRIP_COLORS, 50, &strip_data(false, 0, design, Value::Null), &[]).unwrap();
        assert_eq!((colors[9], colors[10]), ([0, 100, 80, 0], [240, 100, 100, 0]));
        assert_eq!(palette(STRIP_COLORS, 50, &solid, &[]).unwrap()[0], [31, 61, 100, 0]);
    }

    #[test]
    fn a_dark_strip_falls_back_to_a_scene() {
        let design = json!({
            "id": "TapoController_PaintedSegments", "name": "Painted segments", "enable": 1, "custom": 1,
            "brightness": 20, "display_colors": [], "type": "none", "segments": [49], "states": [[0, 0, 0, 0]]
        });
        let raw = strip_data(true, 0, design, Value::Null);
        assert_eq!(palette(STRIP_COLORS, 50, &raw, &[]), palette("disco", 50, &raw, &[]));
        assert!(palette("unknown", 50, &raw, &[]).is_err());
    }

    #[test]
    fn a_saved_scene_gives_its_colors_in_their_places_until_it_is_deleted() {
        let folder = TestFolder::new();
        let library = folder.library();
        let colors = [vec![[0, 100, 100, 0]; 10], vec![[240, 100, 60, 0]; 40]].concat();
        let saved = library.save("Mine", SceneSettings::Look(Look { colors: colors.clone(), ..look(0) })).unwrap();
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        assert_eq!(palette(&saved.key(), 50, &solid, &library.list().unwrap()), Ok(colors));
        assert_eq!(palette(&saved.key(), 25, &solid, &library.list().unwrap()).unwrap()[5], [240, 100, 60, 0]);

        library.delete(&saved.id).unwrap();
        assert_eq!(palette(&saved.key(), 50, &solid, &library.list().unwrap()), palette("disco", 50, &solid, &[]));
    }

    #[test]
    fn any_listed_scene_works_as_music_colors() {
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        for key in ["new_year", "live:candle", "evolving:sunrise"] {
            let scene = scenes().into_iter().find(|scene| scene.key == key).unwrap();
            let expected: Vec<SegmentState> = (0..50)
                .map(|position| color_state(&scene.colors[position * scene.colors.len() / 50]))
                .collect();
            assert_eq!(palette(key, 50, &solid, &[]), Ok(expected), "{key}");
        }
    }

    #[test]
    fn vivid_and_neon_resolve_without_being_scenes() {
        let sets = all_color_sets();
        let keys: Vec<&str> = sets.iter().map(|set| set.key.as_str()).collect();
        assert_eq!(&keys[6..], &["vivid", "neon"]);
        assert!(!color_sets().iter().any(|set| set.key == "vivid" || set.key == "neon"));
        assert!(scene_colors("vivid").is_none() && scene_colors("neon").is_none());
        assert!(!scenes().iter().any(|scene| scene.key == "vivid" || scene.key == "neon"));

        let solid = strip_data(true, 0, Value::Null, Value::Null);
        let vivid = palette("vivid", 50, &solid, &[]).unwrap();
        assert_eq!((vivid[0], vivid[13], vivid[25], vivid[49]), ([0, 100, 100, 0], [240, 100, 100, 0], [120, 100, 100, 0], [300, 100, 100, 0]));
        let neon = palette("neon", 50, &solid, &[]).unwrap();
        assert_eq!((neon[0], neon[13], neon[25], neon[49]), ([180, 100, 100, 0], [330, 100, 100, 0], [90, 100, 100, 0], [270, 100, 100, 0]));
    }

    #[test]
    fn saved_live_and_evolving_scenes_give_their_main_colors() {
        let folder = TestFolder::new();
        let library = folder.library();
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        let candle = library.save("Candle", SceneSettings::Live {
            scene: "live:candle".to_string(), colors: vec![[18, 100, 100, 0], [30, 100, 90, 0]],
        }).unwrap();
        let sunrise = library.save("Morning", SceneSettings::Evolving(EvolvingSettings::Sunrise { minutes: 10 })).unwrap();
        let saved = library.list().unwrap();
        let candle_colors = palette(&candle.key(), 50, &solid, &saved).unwrap();
        assert_eq!((candle_colors[0], candle_colors[49]), ([18, 100, 100, 0], [30, 100, 90, 0]));
        let sunrise_colors = palette(&sunrise.key(), 50, &solid, &saved).unwrap();
        assert_eq!(sunrise_colors.len(), 50);
        assert!(sunrise_colors.iter().all(|color| color[2] == 100), "bright, unlike the dim first step");
    }

    #[test]
    fn custom_colors_spread_exactly_and_random_picks_several_valid_colors() {
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        let custom = vec![
            SegmentColor::Color { hue: 15, saturation: 80, brightness: 40 },
            SegmentColor::Color { hue: 210, saturation: 60, brightness: 70 },
        ];
        let colors = palette_with(CUSTOM_COLORS, &custom, 50, &solid, &[]).unwrap();
        assert_eq!((colors[0], colors[49]), ([15, 80, 40, 0], [210, 60, 70, 0]));
        assert!(colors.iter().all(|color| color[2] == 40 || color[2] == 70), "the selected brightness is kept");
        assert_eq!(palette_with(CUSTOM_COLORS, &[], 50, &solid, &[]).unwrap(), palette("disco", 50, &solid, &[]).unwrap());

        let random = random_palette_from(7);
        assert_eq!(random.len(), 4);
        assert_eq!(random, random_palette_from(7));
        assert_ne!(random, random_palette_from(8));
        assert!(random.iter().all(|color| matches!(*color, SegmentColor::Color { hue, saturation, brightness } if hue < 360 && (85..=100).contains(&saturation) && (85..=100).contains(&brightness))));
        let random_palette = palette_with(RANDOM_COLORS, &[], 50, &solid, &[]).unwrap();
        assert_eq!(random_palette.len(), 50);
        assert!(random_palette.iter().all(|color| color[2] >= 85));
    }

    #[test]
    fn custom_colors_are_limited_and_corrected() {
        let colors = (0..12).map(|number| SegmentColor::Color { hue: 400 + number, saturation: 200, brightness: 300 }).collect();
        let corrected = corrected_custom_colors(colors);
        assert_eq!(corrected.len(), MAXIMUM_CUSTOM_COLORS);
        assert!(corrected.iter().all(|color| matches!(*color, SegmentColor::Color { hue: 360, saturation: 100, brightness: 100 })));
    }
}
