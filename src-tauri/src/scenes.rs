use serde::Serialize;
use tapo::requests::{LightingEffect, LightingEffectPreset, SegmentEffect, SegmentEffectPreset};

use crate::device::RawSegmentData;
use crate::evolving_scenes::evolving_scene_list::EvolvingScene;
use crate::live_scenes::live_scene_list::LiveScene;
use crate::saved_scenes::SavedScene;
use crate::scene_descriptions::{
    colors_of, describe_built_in, describe_design, describe_live, describe_settings, named_colors, LiveColorOption, SceneDescription,
};
use crate::scene_designs::{design_effect, extra_scenes, ExtraScene, SceneDesign};
use crate::scene_settings::{SceneOptions, SceneSettings};
use crate::segments::{build_segment_view, SegmentColor};

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneGroup {
    /// Saved by the user.
    Mine,
    /// Drawn by the app several times a second.
    Live,
    /// Changed by the app every few seconds or minutes.
    Evolving,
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
    pub description: SceneDescription,
    /// Only for a live scene. The first is the default.
    pub color_options: Vec<LiveColorOption>,
    /// Only for Sunrise and Sunset: the lengths to choose from.
    pub minute_choices: Vec<u32>,
    /// Only for Sunset.
    pub can_turn_off_at_end: bool,
    #[serde(skip)]
    recipe: SceneRecipe,
}

#[derive(Debug, Clone)]
enum SceneRecipe {
    /// Built into the strip.
    Effect(SceneEffect),
    /// Built for the strip's number of segments when it starts.
    Design(SceneDesign),
    /// Drawn by the app, which `start_scene_settings` starts.
    Drawn,
}

impl Scene {
    /// Returns what starts the scene at the strip's current brightness.
    fn start(&self, raw: &RawSegmentData) -> Result<SceneEffect, String> {
        match &self.recipe {
            SceneRecipe::Effect(effect) => Ok(effect.clone().with_brightness(build_segment_view(raw).brightness)),
            SceneRecipe::Design(design) => design_effect(raw, design, &self.id, &self.name).map(SceneEffect::Segment),
            SceneRecipe::Drawn => Err(format!("{} is drawn by the app", self.name)),
        }
    }
}

/// The key of the scene that the app invents each time it starts.
pub const SURPRISE_KEY: &str = "surprise";

/// A scene that the strip runs, as the interface chose it.
pub enum SceneChoice {
    /// One of `scenes`, by its key.
    Listed(String),
    /// Such as a surprise or a saved scene, with the id and name that the strip reports.
    Design { design: SceneDesign, id: String, name: String },
}

fn strip_scenes() -> Vec<Scene> {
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

/// The scenes that the strip runs, then the live scenes, which use their colors, and the evolving ones.
pub fn scenes() -> Vec<Scene> {
    let strip_scenes = strip_scenes();
    let live = LiveScene::ALL.into_iter().map(|scene| live_scene(scene, &strip_scenes)).collect::<Vec<_>>();
    let evolving = EvolvingScene::ALL.into_iter().map(evolving_scene);
    strip_scenes.into_iter().chain(live).chain(evolving).collect()
}

fn evolving_scene(scene: EvolvingScene) -> Scene {
    let settings = SceneSettings::Evolving(scene.settings(&SceneOptions::default()));
    Scene {
        key: scene.key(),
        id: scene.strip_id(),
        name: scene.name().to_string(),
        group: SceneGroup::Evolving,
        colors: colors_of(&settings.main_colors()),
        description: describe_settings(&settings),
        color_options: Vec::new(),
        minute_choices: scene.minute_choices().to_vec(),
        can_turn_off_at_end: scene.can_turn_off_at_end(),
        recipe: SceneRecipe::Drawn,
    }
}

/// The colors of the scene with this key, for a live scene. Empty for an unknown key.
pub fn live_scene_colors(scene_key: &str) -> Vec<SegmentColor> {
    strip_scenes().into_iter().find(|scene| scene.key == scene_key).map(|scene| scene.colors).unwrap_or_default()
}

fn live_scene(scene: LiveScene, strip_scenes: &[Scene]) -> Scene {
    let color_options: Vec<LiveColorOption> = scene.color_scene_keys().iter()
        .filter_map(|&key| strip_scenes.iter().find(|strip_scene| strip_scene.key == key))
        .map(|strip_scene| LiveColorOption {
            key: strip_scene.key.clone(),
            name: strip_scene.name.clone(),
            colors: named_colors(&strip_scene.colors).0,
        })
        .collect();
    let colors = strip_scenes.iter().find(|strip_scene| strip_scene.key == scene.color_scene_keys()[0])
        .map(|strip_scene| strip_scene.colors.clone())
        .unwrap_or_default();
    Scene {
        key: scene.key(),
        id: scene.strip_id(),
        name: scene.name().to_string(),
        group: SceneGroup::Live,
        description: describe_live(scene, &colors),
        colors,
        color_options,
        minute_choices: Vec::new(),
        can_turn_off_at_end: false,
        recipe: SceneRecipe::Drawn,
    }
}

fn extra_scene(ExtraScene { name, design }: ExtraScene) -> Scene {
    Scene {
        key: scene_key(name),
        id: format!("TapoController_{}", name.replace(' ', "")),
        name: name.to_string(),
        group: SceneGroup::Extra,
        colors: colors_of(&design.colors),
        description: describe_design(&design),
        color_options: Vec::new(),
        minute_choices: Vec::new(),
        can_turn_off_at_end: false,
        recipe: SceneRecipe::Design(design),
    }
}

/// Shows a saved scene of any kind like the others.
pub fn saved_scene(saved: &SavedScene) -> Scene {
    Scene {
        key: saved.key(),
        id: saved.strip_id(),
        name: saved.name.clone(),
        group: SceneGroup::Mine,
        colors: colors_of(&saved.settings.main_colors()),
        description: describe_settings(&saved.settings),
        color_options: Vec::new(),
        minute_choices: Vec::new(),
        can_turn_off_at_end: false,
        recipe: saved.settings.strip_design().map_or(SceneRecipe::Drawn, SceneRecipe::Design),
    }
}

fn newer_scene(preset: SegmentEffectPreset) -> Scene {
    let effect = SegmentEffect::from(preset);
    let colors: Vec<SegmentColor> = effect.display_colors.iter()
        .map(|&[hue, saturation, brightness, _]| SegmentColor::Color { hue, saturation, brightness })
        .collect();
    Scene {
        key: scene_key(&effect.name),
        id: effect.id.clone(),
        name: readable_name(&effect.name),
        group: if effect.display_colors.len() == 1 { SceneGroup::SingleColor } else { SceneGroup::Animated },
        description: describe_built_in(&colors, effect.display_colors.len() > 1),
        colors,
        color_options: Vec::new(),
        minute_choices: Vec::new(),
        can_turn_off_at_end: false,
        recipe: SceneRecipe::Effect(SceneEffect::Segment(effect)),
    }
}

fn classic_scene(preset: LightingEffectPreset) -> Scene {
    let effect = LightingEffect::from(preset);
    let colors: Vec<SegmentColor> = effect.display_colors.iter()
        .map(|&[hue, saturation, brightness]| SegmentColor::Color { hue, saturation, brightness })
        .collect();
    Scene {
        key: scene_key(&effect.name),
        id: effect.id.clone(),
        name: readable_name(&effect.name),
        group: SceneGroup::Classic,
        description: describe_built_in(&colors, true),
        colors,
        color_options: Vec::new(),
        minute_choices: Vec::new(),
        can_turn_off_at_end: false,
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
        SceneRecipe::Design(_) | SceneRecipe::Drawn => None,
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

/// Like `start_scene`, also for a design such as a surprise or a saved scene.
pub fn start_chosen_scene(raw: &RawSegmentData, choice: &SceneChoice) -> Result<SceneEffect, String> {
    match choice {
        SceneChoice::Listed(key) => start_scene(raw, key),
        SceneChoice::Design { design, id, name } => {
            if raw.segment_count.unwrap_or(0) == 0 {
                return Err("This strip has no segment support".to_string());
            }
            design_effect(raw, design, id, name).map(SceneEffect::Segment)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_designs::{SURPRISE_ID, SURPRISE_NAME};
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
        assert_eq!(all_scenes.len(), 101);
        assert!(extra.iter().all(|scene| scene.id.starts_with("TapoController_") && matches!(scene.recipe, SceneRecipe::Design(_))));
        let count_different = |property: fn(&Scene) -> String| all_scenes.iter().map(property).collect::<HashSet<_>>().len();
        assert_eq!(count_different(|scene| scene.key.clone()), 101);
        assert_eq!(count_different(|scene| scene.id.clone()), 101);
        // The live Aurora, Sunrise and Sunset share their names with classic scenes, but have other keys and ids
        assert_eq!(count_different(|scene| scene.name.to_lowercase()), 98);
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
    fn every_scene_describes_its_colors_and_motion() {
        use crate::scene_descriptions::BUILT_IN_MOTION;
        for scene in scenes() {
            let description = &scene.description;
            assert!(!description.colors.is_empty() && description.colors.iter().all(|color| !color.name.is_empty()), "{}", scene.name);
            match scene.recipe {
                SceneRecipe::Effect(_) => {
                    let is_still = scene.group == SceneGroup::SingleColor;
                    assert_eq!((description.motion == BUILT_IN_MOTION, description.moves), (!is_still, !is_still), "{}", scene.name);
                    assert_eq!((&description.layout, &description.speed), (&None, &None), "{}", scene.name);
                }
                SceneRecipe::Design(ref design) => {
                    assert!(description.layout.is_some(), "{}", scene.name);
                    assert_eq!(description.speed.is_some(), design.motion != SegmentEffectType::None, "{}", scene.name);
                }
                SceneRecipe::Drawn if scene.group == SceneGroup::Live => {
                    assert_eq!(description.kind, crate::scene_descriptions::SceneKind::Live);
                    assert_eq!(description.speed.as_deref(), Some("Calm, 4 changes per second"));
                }
                SceneRecipe::Drawn => {
                    assert_eq!(description.kind, crate::scene_descriptions::SceneKind::Evolving);
                    assert!(description.timing.is_some(), "{}", scene.name);
                }
            }
        }
        let northern_lights = scenes().into_iter().find(|scene| scene.key == "northern_lights").unwrap().description;
        assert_eq!(northern_lights.layout.as_deref(), Some("Gradient that loops back to the start"));
        assert_eq!(northern_lights.speed.as_deref(), Some("Slow (3)"));
    }

    #[test]
    fn six_live_scenes_offer_colors_of_other_scenes() {
        let live: Vec<Scene> = scenes().into_iter().filter(|scene| scene.group == SceneGroup::Live).collect();
        let names: Vec<&str> = live.iter().map(|scene| scene.name.as_str()).collect();
        assert_eq!(names, ["Waves", "Twinkle", "Candle", "Lava Lamp", "Aurora", "Rain"]);
        for scene in &live {
            let live_scene = LiveScene::from_key(&scene.key).unwrap();
            let option_keys: Vec<&str> = scene.color_options.iter().map(|option| option.key.as_str()).collect();
            assert_eq!(option_keys, live_scene.color_scene_keys(), "{}", scene.name);
            for key in option_keys {
                assert!(live_scene_colors(key).len() > 1 || key == "ember", "{}: {key}", scene.name);
            }
            assert_eq!(scene.id, live_scene.strip_id());
            assert!(start_scene(&strip(true, Value::Null), &scene.key).is_err(), "a live scene is not sent as one effect");
            assert!(scene_effect(&scene.id, 50).is_none());
        }
        assert_eq!(scene_name("TapoController_LiveLavaLamp").as_deref(), Some("Lava Lamp"));
        assert!(live_scene_colors("unknown").is_empty());
        assert!(scenes().iter().filter(|scene| scene.group != SceneGroup::Live).all(|scene| scene.color_options.is_empty()));
    }

    #[test]
    fn a_surprise_runs_as_surprise() {
        let choice = SceneChoice::Design {
            design: crate::surprise_generator::surprise(&[7; 16]),
            id: SURPRISE_ID.to_string(),
            name: SURPRISE_NAME.to_string(),
        };
        let surprise = started_design(&strip(true, Value::Null), &choice);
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
            settings: SceneSettings::Look(crate::segments::Look { colors, motion: SegmentEffectType::Chasing, speed: 7 }),
        };
        let mut raw = strip(true, Value::Null);
        for (segment_count, band_ends) in [(50, vec![24, 49]), (30, vec![14, 29]), (80, vec![39, 79])] {
            raw.segment_count = Some(segment_count);
            let choice = SceneChoice::Design { design: saved.settings.strip_design().unwrap(), id: saved.strip_id(), name: saved.name.clone() };
            let started = started_design(&raw, &choice);
            assert_eq!(started.segments, Some(band_ends));
            assert_eq!(started.states, Some(vec![[0, 100, 100, 0], [240, 100, 60, 0]]));
            assert_eq!((started.id.as_str(), started.name.as_str()), ("TapoController_0123456789abcdef", "Mine"));
            assert_eq!((started.speed, started.brightness), (Some(7), 30));
        }
        let shown = saved_scene(&saved);
        assert_eq!((shown.key.as_str(), shown.group, shown.colors.len()), ("saved:0123456789abcdef", SceneGroup::Mine, 50));
    }

    #[test]
    fn three_evolving_scenes_with_their_choices() {
        let evolving: Vec<Scene> = scenes().into_iter().filter(|scene| scene.group == SceneGroup::Evolving).collect();
        let names: Vec<&str> = evolving.iter().map(|scene| scene.name.as_str()).collect();
        assert_eq!(names, ["Sunrise", "Sunset", "Drift"]);
        let choices: Vec<(&[u32], bool)> = evolving.iter().map(|scene| (scene.minute_choices.as_slice(), scene.can_turn_off_at_end)).collect();
        assert_eq!(choices, [(&[10, 20, 30][..], false), (&[10, 20, 30][..], true), (&[][..], false)]);
        for scene in &evolving {
            assert!(start_scene(&strip(true, Value::Null), &scene.key).is_err(), "the app sends its steps");
            assert!(scene.id.starts_with("TapoController_Evolving"));
        }
    }

    #[test]
    fn saved_live_and_evolving_scenes_are_shown_with_their_kind_and_main_colors() {
        use crate::evolving_scenes::evolution::EvolvingSettings;
        use crate::scene_descriptions::SceneKind;
        let saved = |settings| SavedScene { id: "id".to_string(), name: "Mine".to_string(), saved_at: String::new(), settings };
        let candle = saved_scene(&saved(SceneSettings::Live { scene: "live:candle".to_string(), colors: vec![[18, 100, 100, 0], [30, 100, 90, 0]] }));
        assert_eq!((candle.description.kind, candle.colors.len()), (SceneKind::Live, 2));
        assert!(start_scene(&strip(true, Value::Null), "saved:id").is_err());
        let sunset = saved_scene(&saved(SceneSettings::Evolving(EvolvingSettings::Sunset { minutes: 10, turn_off_at_end: true })));
        assert_eq!(sunset.description.kind, SceneKind::Evolving);
        assert!(sunset.description.timing.unwrap().ends_with("then the strip turns off"));
    }
}
