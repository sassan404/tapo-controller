use serde::Serialize;
use tapo::requests::{LightingEffect, LightingEffectPreset, SegmentEffect, SegmentEffectPreset};

use crate::device::RawSegmentData;
use crate::segments::{build_segment_view, SegmentColor};

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneGroup {
    /// Newer scenes with several colors.
    Animated,
    /// Newer scenes with one color.
    SingleColor,
    /// The older lighting effects.
    Classic,
}

/// What the strip is sent to start a scene.
#[derive(Debug, Clone)]
pub enum SceneEffect {
    Segment(SegmentEffect),
    Lighting(LightingEffect),
}

impl SceneEffect {
    fn with_brightness(self, brightness: u8) -> Self {
        match self {
            SceneEffect::Segment(effect) => SceneEffect::Segment(effect.with_brightness(brightness)),
            SceneEffect::Lighting(effect) => SceneEffect::Lighting(effect.with_brightness(brightness)),
        }
    }
}

/// A scene that is built into the strip.
#[derive(Debug, Clone, Serialize)]
pub struct Scene {
    pub key: String,
    /// The strip reports this id while the scene runs.
    pub id: String,
    pub name: String,
    pub group: SceneGroup,
    pub colors: Vec<SegmentColor>,
    #[serde(skip)]
    effect: SceneEffect,
}

pub fn scenes() -> Vec<Scene> {
    use LightingEffectPreset::*;
    use SegmentEffectPreset::*;

    let newer_scenes = [
        Birthday, Blue, Bonfire, Candlelight, Carnival, Cyan, Dancing, Dating, Disco, Dreamland, ElectroDance,
        Energetic, Excited, Fall, Family, Fireworks, FlowerField, Forest, Game, Green, Halloween, Happy, Jazz,
        Lake, LightGreen, Lyric, Moonlight, Morning, Movie, NewYear, Night, Orange, Pink, Purple, Quiet, Red,
        Relaxed, Rock, Siren, Sleep, Snow, Star, Study, Summer, Sunny, Sweet, Tense, Thinking, Universe, Volcano,
        Warm, White, Winter, Work, Yellow,
    ];
    let classic_scenes = [
        Aurora, BubblingCauldron, CandyCane, Christmas, Flicker, GrandmasChristmasLights, Hanukkah, HauntedMansion,
        Icicle, Lightning, Ocean, Rainbow, Raindrop, Spring, Sunrise, Sunset, Valentines,
    ];
    newer_scenes.into_iter().map(newer_scene).chain(classic_scenes.into_iter().map(classic_scene)).collect()
}

fn newer_scene(preset: SegmentEffectPreset) -> Scene {
    let effect = SegmentEffect::from(preset);
    Scene {
        key: scene_key(&effect.name),
        id: effect.id.clone(),
        name: readable_name(&effect.name),
        group: if effect.display_colors.len() == 1 { SceneGroup::SingleColor } else { SceneGroup::Animated },
        colors: effect.display_colors.iter()
            .map(|&[hue, saturation, brightness, _]| SegmentColor::Color { hue, saturation, brightness })
            .collect(),
        effect: SceneEffect::Segment(effect),
    }
}

fn classic_scene(preset: LightingEffectPreset) -> Scene {
    let effect = LightingEffect::from(preset);
    Scene {
        key: scene_key(&effect.name),
        id: effect.id.clone(),
        name: readable_name(&effect.name),
        group: SceneGroup::Classic,
        colors: effect.display_colors.iter()
            .map(|&[hue, saturation, brightness]| SegmentColor::Color { hue, saturation, brightness })
            .collect(),
        effect: SceneEffect::Lighting(effect),
    }
}

/// Turns "Candy Cane" into "candy_cane". The newer scenes already have such a name.
fn scene_key(library_name: &str) -> String {
    library_name.to_lowercase().replace(' ', "_").replace('\'', "")
}

/// Turns "new_year" into "New Year". The classic scenes already have such a name.
fn readable_name(library_name: &str) -> String {
    library_name.split('_')
        .map(|word| {
            let (first_letter, other_letters) = word.split_at(1);
            first_letter.to_uppercase() + other_letters
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Returns the readable name of the built-in scene with this id.
pub fn scene_name(id: &str) -> Option<String> {
    scenes().into_iter().find(|scene| scene.id == id).map(|scene| scene.name)
}

/// Returns the built-in scene with this id.
pub fn scene_effect(id: &str, brightness: u8) -> Option<SceneEffect> {
    scenes().into_iter().find(|scene| scene.id == id).map(|scene| scene.effect.with_brightness(brightness))
}

/// Returns the scene as the library defines it, but with the strip's current brightness.
pub fn start_scene(raw: &RawSegmentData, key: &str) -> Result<SceneEffect, String> {
    if raw.segment_count.unwrap_or(0) == 0 {
        return Err("This strip has no segment support".to_string());
    }
    let scene = scenes().into_iter().find(|scene| scene.key == key)
        .ok_or_else(|| format!("Unknown scene: {}", key))?;
    Ok(scene.effect.with_brightness(build_segment_view(raw).brightness))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::collections::HashSet;

    /// The strip's own brightness is 30.
    fn strip(device_on: bool, segment_effect_rule: Value) -> RawSegmentData {
        serde_json::from_value(json!({
            "device": {
                "model": "L930", "firmware": "1.4.3 Build 260430 Rel.163123", "device_on": device_on,
                "brightness": 30, "hue": 31, "saturation": 61, "color_temp": 0
            },
            "segment_count": 50, "segment_effect_rule": segment_effect_rule, "lighting_effect": null
        })).unwrap()
    }

    fn request(effect: &SceneEffect) -> Value {
        match effect {
            SceneEffect::Segment(effect) => serde_json::to_value(effect).unwrap(),
            SceneEffect::Lighting(effect) => serde_json::to_value(effect).unwrap(),
        }
    }

    #[test]
    fn lists_72_different_scenes() {
        let scenes = scenes();
        assert_eq!(scenes.len(), 72);
        let count_different = |property: fn(&Scene) -> &String| scenes.iter().map(property).collect::<HashSet<_>>().len();
        assert_eq!(count_different(|scene| &scene.key), 72);
        assert_eq!(count_different(|scene| &scene.name), 72);
        assert_eq!(count_different(|scene| &scene.id), 72);
        assert!(scenes.iter().all(|scene| !scene.colors.is_empty()));
    }

    #[test]
    fn scenes_are_in_the_right_groups() {
        let keys_in = |group: SceneGroup| -> Vec<String> {
            scenes().into_iter().filter(|scene| scene.group == group).map(|scene| scene.key).collect()
        };
        assert_eq!(keys_in(SceneGroup::SingleColor), [
            "blue", "cyan", "green", "light_green", "movie", "orange", "pink", "purple", "red", "study", "white", "yellow",
        ]);
        assert_eq!(keys_in(SceneGroup::Classic), [
            "aurora", "bubbling_cauldron", "candy_cane", "christmas", "flicker", "grandmas_christmas_lights", "hanukkah",
            "haunted_mansion", "icicle", "lightning", "ocean", "rainbow", "raindrop", "spring", "sunrise", "sunset",
            "valentines",
        ]);
        assert_eq!(keys_in(SceneGroup::Animated).len(), 43);
    }

    #[test]
    fn scenes_have_readable_names() {
        assert_eq!(scene_name("TapoStrip_0SPC7sLfhBFFpjPin9EjWi").as_deref(), Some("New Year"));
        assert_eq!(scene_name("TapoStrip_3Gk6CmXOXbjCiwz9iD543C").as_deref(), Some("Grandma's Christmas Lights"));
        assert_eq!(scene_name("TapoStrip_unknown"), None);
    }

    #[test]
    fn starting_a_scene_changes_only_its_brightness() {
        let running_rule = json!({
            "id": "TapoStrip_0SPC7sLfhBFFpjPin9EjWi", "name": "new_year", "enable": 1, "custom": 0, "brightness": 7,
            "display_colors": [[0, 87, 100, 0]]
        });
        for (raw, brightness) in [
            (strip(true, Value::Null), 30),
            (strip(true, running_rule), 7),
            (strip(false, Value::Null), 30),
        ] {
            for scene in scenes() {
                let mut expected = request(&scene.effect);
                expected["brightness"] = json!(brightness);
                let started = request(&start_scene(&raw, &scene.key).unwrap());
                assert_eq!(started, expected);
                assert_eq!(started["id"], json!(scene.id));
            }
        }
    }

    #[test]
    fn starting_rejects_an_unknown_key_and_a_strip_without_segments() {
        let mut raw = strip(true, Value::Null);
        assert_eq!(start_scene(&raw, "unknown").unwrap_err(), "Unknown scene: unknown");
        raw.segment_count = None;
        assert_eq!(start_scene(&raw, "new_year").unwrap_err(), "This strip has no segment support");
    }
}
