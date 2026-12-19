use serde::Serialize;

use crate::device::RawSegmentData;
use crate::saved_scenes::{SavedScene, SAVED_SCENE_KEY_PREFIX};
use crate::scenes::scenes;
use crate::segments::{build_segment_view, white_as_hue_saturation, SegmentColor, SegmentState};

/// The key for the colors of the earlier lights, each in its place.
pub const STRIP_COLORS: &str = "on_the_strip_now";
const SCENE_KEYS: [&str; 6] = ["disco", "rock", "jazz", "dancing", "electro_dance", "lyric"];

#[derive(Debug, Serialize)]
pub struct ColorSet {
    pub key: String,
    pub name: String,
    pub colors: Vec<SegmentColor>,
}

/// The built-in scenes that suit music.
pub fn color_sets() -> Vec<ColorSet> {
    let all_scenes = scenes();
    SCENE_KEYS.iter()
        .filter_map(|&key| all_scenes.iter().find(|scene| scene.key == key))
        .map(|scene| ColorSet { key: scene.key.clone(), name: scene.name.clone(), colors: scene.colors.clone() })
        .collect()
}

fn state(color: &SegmentColor) -> SegmentState {
    match *color {
        SegmentColor::Color { hue, saturation, brightness } => [hue, saturation, brightness, 0],
        SegmentColor::White { color_temp, brightness } => {
            let (hue, saturation) = white_as_hue_saturation(color_temp);
            [hue, saturation, brightness, 0]
        }
    }
}

/// The unscaled colors of the earlier lights, as they look with the strip on.
fn earlier_colors(earlier: &RawSegmentData) -> Vec<SegmentState> {
    let mut full_brightness = earlier.clone();
    full_brightness.device.device_on = true;
    full_brightness.device.brightness = 100;
    full_brightness.segment_effect_rule.iter_mut().for_each(|rule| rule.brightness = Some(100));
    full_brightness.lighting_effect.iter_mut().for_each(|effect| effect.brightness = Some(100));
    build_segment_view(&full_brightness).segments.iter().map(state).collect()
}

/// Gives every segment its color. Falls back to the first set when the strip was dark or the saved
/// scene is gone. A saved scene keeps its colors in their places.
pub fn palette(key: &str, segment_count: usize, earlier: &RawSegmentData, saved_scenes: &[SavedScene]) -> Result<Vec<SegmentState>, String> {
    if key == STRIP_COLORS {
        let colors = earlier_colors(earlier);
        if colors.len() == segment_count && colors.iter().any(|color| color[2] > 0) {
            return Ok(colors);
        }
        return palette(SCENE_KEYS[0], segment_count, earlier, saved_scenes);
    }
    if let Some(id) = key.strip_prefix(SAVED_SCENE_KEY_PREFIX) {
        return match saved_scenes.iter().find(|saved| saved.id == id) {
            Some(saved) => Ok(saved.design().segment_colors(segment_count)),
            None => palette(SCENE_KEYS[0], segment_count, earlier, saved_scenes),
        };
    }
    let set = color_sets().into_iter().find(|set| set.key == key).ok_or_else(|| format!("Unknown colors: {key}"))?;
    let colors: Vec<SegmentState> = set.colors.iter().map(state).collect();
    Ok((0..segment_count).map(|position| colors[position * colors.len() / segment_count]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use crate::music::fake_strip::strip_data;
    use crate::saved_scenes::tests::{look, TestFolder};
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
        let saved = library.save("Mine", Look { colors: colors.clone(), ..look(0) }).unwrap();
        let solid = strip_data(true, 0, Value::Null, Value::Null);
        assert_eq!(palette(&saved.key(), 50, &solid, &library.list().unwrap()), Ok(colors));
        assert_eq!(palette(&saved.key(), 25, &solid, &library.list().unwrap()).unwrap()[5], [240, 100, 60, 0]);

        library.delete(&saved.id).unwrap();
        assert_eq!(palette(&saved.key(), 50, &solid, &library.list().unwrap()), palette("disco", 50, &solid, &[]));
    }
}
