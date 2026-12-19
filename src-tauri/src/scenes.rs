use serde::Serialize;
use tapo::requests::{LightingEffect, LightingEffectPreset, SegmentEffect, SegmentEffectPreset};

use crate::device::RawSegmentData;
use crate::saved_scenes::SavedScene;
use crate::scene_designs::{design_effect, extra_scenes, surprise, ExtraScene, SceneDesign, SURPRISE_ID, SURPRISE_NAME};
use crate::segments::{build_segment_view, SegmentColor, SegmentState};

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneGroup {
    /// Saved by the user.
    Mine,
    /// Built by the app as designs.
    Extra,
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
    recipe: SceneRecipe,
}

#[derive(Debug, Clone)]
enum SceneRecipe {
    /// Built into the strip.
    Effect(SceneEffect),
    /// Built for the strip's number of segments when it starts.
    Design(SceneDesign),
}

impl Scene {
    /// Returns what starts the scene at the strip's current brightness.
    fn start(&self, raw: &RawSegmentData) -> Result<SceneEffect, String> {
        match &self.recipe {
            SceneRecipe::Effect(effect) => Ok(effect.clone().with_brightness(build_segment_view(raw).brightness)),
            SceneRecipe::Design(design) => design_effect(raw, design, &self.id, &self.name).map(SceneEffect::Segment),
        }
    }
}

/// The key of the scene that the app invents each time it starts.
pub const SURPRISE_KEY: &str = "surprise";

/// A scene to start, as the interface chose it.
pub enum SceneChoice {
    /// One of `scenes`, by its key.
    Listed(String),
    /// A new surprise from these random bytes.
    Surprise([u8; 16]),
    Saved(SavedScene),
}

fn colors_of(states: &[SegmentState]) -> Vec<SegmentColor> {
    states.iter().map(|&[hue, saturation, brightness, _]| SegmentColor::Color { hue, saturation, brightness }).collect()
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
    newer_scenes.into_iter().map(newer_scene)
        .chain(classic_scenes.into_iter().map(classic_scene))
        .chain(extra_scenes().into_iter().map(extra_scene))
        .collect()
}

fn extra_scene(ExtraScene { name, design }: ExtraScene) -> Scene {
    Scene {
        key: scene_key(name),
        id: format!("TapoController_{}", name.replace(' ', "")),
        name: name.to_string(),
        group: SceneGroup::Extra,
        colors: colors_of(&design.colors),
        recipe: SceneRecipe::Design(design),
    }
}

/// Shows a saved scene like the others.
pub fn saved_scene(saved: &SavedScene) -> Scene {
    Scene {
        key: saved.key(),
        id: saved.strip_id(),
        name: saved.name.clone(),
        group: SceneGroup::Mine,
        colors: colors_of(&saved.look.colors),
        recipe: SceneRecipe::Design(saved.design()),
    }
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
        recipe: SceneRecipe::Effect(SceneEffect::Segment(effect)),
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
        recipe: SceneRecipe::Effect(SceneEffect::Lighting(effect)),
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

/// Returns the scene with this id that is built into the strip.
pub fn scene_effect(id: &str, brightness: u8) -> Option<SceneEffect> {
    scenes().into_iter().find(|scene| scene.id == id).and_then(|scene| match scene.recipe {
        SceneRecipe::Effect(effect) => Some(effect.with_brightness(brightness)),
        SceneRecipe::Design(_) => None,
    })
}

/// Returns the scene as the library defines it, but with the strip's current brightness.
pub fn start_scene(raw: &RawSegmentData, key: &str) -> Result<SceneEffect, String> {
    if raw.segment_count.unwrap_or(0) == 0 {
        return Err("This strip has no segment support".to_string());
    }
    let scene = scenes().into_iter().find(|scene| scene.key == key)
        .ok_or_else(|| format!("Unknown scene: {}", key))?;
    scene.start(raw)
}

/// Like `start_scene`, also for a surprise or a saved scene.
pub fn start_chosen_scene(raw: &RawSegmentData, choice: &SceneChoice) -> Result<SceneEffect, String> {
    match choice {
        SceneChoice::Listed(key) => start_scene(raw, key),
        SceneChoice::Surprise(random_bytes) =>
            design_effect(raw, &surprise(random_bytes), SURPRISE_ID, SURPRISE_NAME).map(SceneEffect::Segment),
        SceneChoice::Saved(saved) => saved_scene(saved).start(raw),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::collections::HashSet;
    use tapo::requests::SegmentEffectType;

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

    fn built_in_scenes() -> Vec<Scene> {
        scenes().into_iter().filter(|scene| matches!(scene.recipe, SceneRecipe::Effect(_))).collect()
    }

    #[test]
    fn lists_72_different_scenes() {
        let scenes = built_in_scenes();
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
            for scene in built_in_scenes() {
                let SceneRecipe::Effect(effect) = &scene.recipe else { unreachable!() };
                let mut expected = request(effect);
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

    #[test]
    fn lists_20_extra_scenes_that_differ_from_the_built_in_ones() {
        let all_scenes = scenes();
        let extra: Vec<&Scene> = all_scenes.iter().filter(|scene| scene.group == SceneGroup::Extra).collect();
        assert_eq!(extra.len(), 20);
        assert_eq!(all_scenes.len(), 92);
        assert!(extra.iter().all(|scene| scene.id.starts_with("TapoController_") && matches!(scene.recipe, SceneRecipe::Design(_))));
        let count_different = |property: fn(&Scene) -> String| all_scenes.iter().map(property).collect::<HashSet<_>>().len();
        assert_eq!(count_different(|scene| scene.key.clone()), 92);
        assert_eq!(count_different(|scene| scene.name.to_lowercase()), 92);
        assert_eq!(count_different(|scene| scene.id.clone()), 92);
        assert!(!all_scenes.iter().any(|scene| scene.key == SURPRISE_KEY || scene.id == SURPRISE_ID));
        assert_eq!(scene_name("TapoController_GoldenHour").as_deref(), Some("Golden Hour"));
        assert!(scene_effect("TapoController_GoldenHour", 50).is_none());
    }

    fn started_design(raw: &RawSegmentData, choice: &SceneChoice) -> tapo::requests::SegmentEffect {
        match start_chosen_scene(raw, choice).unwrap() {
            SceneEffect::Segment(effect) => effect,
            SceneEffect::Lighting(_) => panic!("A design is a segment effect"),
        }
    }

    #[test]
    fn an_extra_scene_keeps_the_overall_brightness_and_uses_its_own_id_name_and_speed() {
        let running_rule = json!({
            "id": "TapoStrip_0SPC7sLfhBFFpjPin9EjWi", "name": "new_year", "enable": 1, "custom": 0, "brightness": 7,
            "display_colors": [[0, 87, 100, 0]]
        });
        for (raw, brightness) in [(strip(true, Value::Null), 30), (strip(true, running_rule), 7), (strip(false, Value::Null), 30)] {
            let lava = started_design(&raw, &SceneChoice::Listed("lava".to_string()));
            assert_eq!((lava.brightness, lava.id.as_str(), lava.name.as_str()), (brightness, "TapoController_Lava", "Lava"));
            assert_eq!((&lava.r#type, lava.speed, lava.carousel), (&Some(SegmentEffectType::Breathe), Some(3), Some(false)));
            assert_eq!(lava.states.as_ref().unwrap()[0], [0, 100, 100, 0]);

            let golden_hour = started_design(&raw, &SceneChoice::Listed("golden_hour".to_string()));
            assert_eq!((&golden_hour.r#type, golden_hour.speed), (&Some(SegmentEffectType::None), Some(0)));
        }
    }

    #[test]
    fn a_running_extra_scene_is_named_and_can_be_painted() {
        let lava = started_design(&strip(true, Value::Null), &SceneChoice::Listed("lava".to_string()));
        let running = strip(true, serde_json::to_value(&lava).unwrap());
        let view = build_segment_view(&running);
        assert_eq!((view.effect_id.as_deref(), view.effect_name.as_deref()), (Some("TapoController_Lava"), Some("Lava")));
        assert!(view.design.is_some() && view.can_change_motion && view.save_problem.is_none());
    }

    #[test]
    fn a_surprise_runs_as_surprise() {
        let surprise = started_design(&strip(true, Value::Null), &SceneChoice::Surprise([7; 16]));
        assert_eq!((surprise.id.as_str(), surprise.name.as_str(), surprise.brightness), (SURPRISE_ID, "Surprise", 30));
        let view = build_segment_view(&strip(true, serde_json::to_value(&surprise).unwrap()));
        assert_eq!(view.effect_name.as_deref(), Some("Surprise"));
        assert!(view.save_problem.is_none());
    }

    #[test]
    fn a_saved_scene_is_spread_over_a_strip_with_another_number_of_segments() {
        let colors = [vec![[0, 100, 100, 0]; 25], vec![[240, 100, 60, 0]; 25]].concat();
        let saved = SavedScene {
            id: "0123456789abcdef".to_string(), name: "Mine".to_string(), saved_at: String::new(),
            look: crate::segments::Look { colors, motion: SegmentEffectType::Chasing, speed: 7 },
        };
        let mut raw = strip(true, Value::Null);
        for (segment_count, band_ends) in [(50, vec![24, 49]), (30, vec![14, 29]), (80, vec![39, 79])] {
            raw.segment_count = Some(segment_count);
            let started = started_design(&raw, &SceneChoice::Saved(saved.clone()));
            assert_eq!(started.segments, Some(band_ends));
            assert_eq!(started.states, Some(vec![[0, 100, 100, 0], [240, 100, 60, 0]]));
            assert_eq!((started.id.as_str(), started.name.as_str()), ("TapoController_0123456789abcdef", "Mine"));
            assert_eq!((started.speed, started.brightness), (Some(7), 30));
        }
        let shown = saved_scene(&saved);
        assert_eq!((shown.key.as_str(), shown.group, shown.colors.len()), ("saved:0123456789abcdef", SceneGroup::Mine, 50));
    }
}
