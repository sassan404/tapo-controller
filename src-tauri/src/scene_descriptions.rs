//! Plain descriptions of scenes: their kind, colors, layout, motion and speed.
use serde::Serialize;
use tapo::requests::SegmentEffectType;

use crate::color_names::segment_color_name;
use crate::evolving_scenes::evolving_description::describe_evolving;
use crate::live_scenes::live_scene_list::LiveScene;
use crate::scene_designs::{ColorChoice, Layout, SceneDesign};
use crate::scene_settings::SceneSettings;
use crate::segments::{SegmentColor, SegmentState};

/// More different colors are counted instead of named.
const MOST_NAMED_COLORS: usize = 6;
pub const BUILT_IN_MOTION: &str = "The strip animates this scene itself";

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneKind {
    /// One command, and the strip animates by itself.
    Strip,
    /// The app works out a new frame several times a second.
    Live,
    /// The app sends a new design every few seconds or minutes.
    Evolving,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NamedColor {
    pub color: SegmentColor,
    pub name: String,
}

/// Colors that a live scene can use, from another scene.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiveColorOption {
    /// The key of the scene that the colors come from.
    pub key: String,
    pub name: String,
    pub colors: Vec<NamedColor>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SceneDescription {
    pub kind: SceneKind,
    /// Whether the colors change by themselves. Always for a live or evolving scene.
    pub moves: bool,
    /// The different colors in their order on the strip.
    pub colors: Vec<NamedColor>,
    /// How many more different colors there are than `colors` names.
    pub more_color_count: usize,
    /// The names of all colors, for the search in the Gallery.
    pub color_names: Vec<String>,
    /// How the colors are spread over the strip, or `None` when the strip decides.
    pub layout: Option<String>,
    pub motion: String,
    /// `None` without a motion, or when the strip decides.
    pub speed: Option<String>,
    /// How a surprise chose its colors.
    pub color_choice: Option<String>,
    /// For an evolving scene: its steps and how long they take.
    pub timing: Option<String>,
}

/// Such as "Slow (2)".
pub fn speed_wording(speed: u8) -> String {
    let speed = speed.clamp(1, 10);
    let word = match speed {
        1..=3 => "Slow",
        4..=7 => "Medium",
        _ => "Fast",
    };
    format!("{word} ({speed})")
}

pub fn motion_wording(motion: &SegmentEffectType) -> &'static str {
    match motion {
        SegmentEffectType::None => "Still: the colors stay where they are",
        SegmentEffectType::Flicker => "Flicker: the colors blink on and off",
        SegmentEffectType::Breathe => "Breathe: the colors fade in and out together",
        SegmentEffectType::Circulating => "Circulating: the colors move along the strip in a loop",
        SegmentEffectType::Chasing => "Chasing: a lit stretch runs along the strip with a fading tail",
        SegmentEffectType::Bloom => "Bloom: the light grows outward from the middle of the strip",
        SegmentEffectType::Stacking => "Stacking: blocks of light slide to one end and pile up",
    }
}

pub fn layout_wording(design: &SceneDesign, different_color_count: usize) -> &'static str {
    match design.layout {
        _ if different_color_count == 1 => "One color over the whole strip",
        Layout::Gradient if design.motion == SegmentEffectType::Circulating => "Gradient that loops back to the start",
        Layout::Gradient => "Smooth gradient from one end to the other",
        Layout::Blocks => "Equal blocks",
        Layout::Painted => "Each segment in the color it was saved with",
    }
}

fn color_choice_wording(color_choice: ColorChoice) -> &'static str {
    match color_choice {
        ColorChoice::NeighboringHues => "Neighboring hues",
        ColorChoice::OppositeHues => "Opposite hues",
        ColorChoice::EvenlySpacedHues => "Three evenly spaced hues",
        ColorChoice::ShadesOfOneHue => "Shades of one hue",
    }
}

/// Each color once, in order, and how many there are.
pub fn named_colors(colors: &[SegmentColor]) -> (Vec<NamedColor>, usize) {
    let mut different: Vec<&SegmentColor> = Vec::new();
    for color in colors {
        if !different.contains(&color) {
            different.push(color);
        }
    }
    let named = different.iter().take(MOST_NAMED_COLORS)
        .map(|&color| NamedColor { color: color.clone(), name: segment_color_name(color) })
        .collect();
    (named, different.len())
}

/// The different names of all colors, in order.
pub fn color_names(colors: &[SegmentColor]) -> Vec<String> {
    let mut names = Vec::new();
    for color in colors {
        let name = segment_color_name(color);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// A still scene that the strip runs, unless the caller changes that.
pub fn description_of(colors: &[SegmentColor], layout: Option<String>, motion: String, speed: Option<String>, color_choice: Option<String>) -> SceneDescription {
    let color_names = color_names(colors);
    let (colors, different_count) = named_colors(colors);
    SceneDescription {
        color_names,
        kind: SceneKind::Strip,
        moves: false,
        more_color_count: different_count - colors.len(),
        colors,
        layout,
        motion,
        speed,
        color_choice,
        timing: None,
    }
}

pub fn colors_of(states: &[SegmentState]) -> Vec<SegmentColor> {
    states.iter().map(|&[hue, saturation, brightness, _]| SegmentColor::Color { hue, saturation, brightness }).collect()
}

/// For a scene of any kind, from its settings. An unknown live scene is described by its colors.
pub fn describe_settings(settings: &SceneSettings) -> SceneDescription {
    match settings {
        SceneSettings::Look(_) | SceneSettings::Design(_) =>
            describe_design(&settings.strip_design().expect("Looks and designs run on the strip")),
        SceneSettings::Live { scene, colors } => match LiveScene::from_key(scene) {
            Some(scene) => describe_live(scene, &colors_of(colors)),
            None => description_of(&colors_of(colors), None, format!("An unknown ever-changing scene: {scene}"), None, None),
        },
        SceneSettings::Evolving(evolving) => describe_evolving(evolving),
    }
}

/// For a scene that the app builds: an extra scene, a surprise or a saved scene.
pub fn describe_design(design: &SceneDesign) -> SceneDescription {
    let colors: Vec<SegmentColor> = design.colors.iter()
        .map(|&[hue, saturation, brightness, _]| SegmentColor::Color { hue, saturation, brightness })
        .collect();
    let different_count = named_colors(&colors).1;
    let is_moving = design.motion != SegmentEffectType::None;
    SceneDescription {
        moves: is_moving,
        ..description_of(
            &colors,
            Some(layout_wording(design, different_count).to_string()),
            motion_wording(&design.motion).to_string(),
            is_moving.then(|| speed_wording(design.speed)),
            design.color_choice.map(|choice| color_choice_wording(choice).to_string()),
        )
    }
}

/// For a scene from the phone app, which reports only its colors.
pub fn describe_built_in(colors: &[SegmentColor], moves: bool) -> SceneDescription {
    let motion = if moves { BUILT_IN_MOTION } else { motion_wording(&SegmentEffectType::None) };
    SceneDescription { moves, ..description_of(colors, None, motion.to_string(), None, None) }
}

/// For a live scene with the colors of its default choice.
pub fn describe_live(scene: LiveScene, colors: &[SegmentColor]) -> SceneDescription {
    let frames_per_second = scene.frames_per_second();
    SceneDescription {
        kind: SceneKind::Live,
        moves: true,
        ..description_of(colors, None, scene.motion().to_string(), Some(format!("Calm, {frames_per_second} changes per second")), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design(colors: &[[u16; 4]], layout: Layout, motion: SegmentEffectType, speed: u8) -> SceneDesign {
        SceneDesign { colors: colors.to_vec(), layout, motion, speed, color_choice: None }
    }

    fn names(description: &SceneDescription) -> Vec<&str> {
        description.colors.iter().map(|color| color.name.as_str()).collect()
    }

    #[test]
    fn speeds_are_slow_medium_or_fast_with_the_number() {
        let wordings: Vec<String> = (1..=10).map(speed_wording).collect();
        assert_eq!(wordings, [
            "Slow (1)", "Slow (2)", "Slow (3)", "Medium (4)", "Medium (5)", "Medium (6)", "Medium (7)",
            "Fast (8)", "Fast (9)", "Fast (10)",
        ]);
        assert_eq!(speed_wording(0), "Slow (1)");
    }

    #[test]
    fn a_design_is_described_with_its_colors_layout_motion_and_speed() {
        let lava = describe_design(&design(
            &[[0, 100, 100, 0], [28, 100, 100, 0], [42, 100, 100, 0], [0, 100, 100, 0], [3, 100, 70, 0]],
            Layout::Gradient, SegmentEffectType::Breathe, 3,
        ));
        assert_eq!(lava.kind, SceneKind::Strip);
        // Different colors with the same name are both listed, but a repeated color only once
        assert_eq!(names(&lava), ["red", "orange", "amber", "red"]);
        assert_eq!(lava.layout.as_deref(), Some("Smooth gradient from one end to the other"));
        assert_eq!(lava.motion, "Breathe: the colors fade in and out together");
        assert_eq!(lava.speed.as_deref(), Some("Slow (3)"));
        assert_eq!(lava.color_choice, None);

        let looping = describe_design(&design(&[[0, 100, 100, 0], [240, 100, 100, 0]], Layout::Gradient, SegmentEffectType::Circulating, 9));
        assert_eq!(looping.layout.as_deref(), Some("Gradient that loops back to the start"));
        assert_eq!(looping.speed.as_deref(), Some("Fast (9)"));

        let blocks = describe_design(&design(&[[0, 100, 100, 0], [240, 100, 40, 0]], Layout::Blocks, SegmentEffectType::None, 0));
        assert_eq!(blocks.layout.as_deref(), Some("Equal blocks"));
        assert_eq!(names(&blocks), ["red", "dark blue"]);
        assert_eq!(blocks.motion, "Still: the colors stay where they are");
        assert_eq!(blocks.speed, None, "a still design has no speed");
    }

    #[test]
    fn every_motion_has_its_own_sentence() {
        let motions = [
            SegmentEffectType::None, SegmentEffectType::Flicker, SegmentEffectType::Breathe, SegmentEffectType::Circulating,
            SegmentEffectType::Chasing, SegmentEffectType::Bloom, SegmentEffectType::Stacking,
        ];
        let mut sentences: Vec<&str> = motions.iter().map(motion_wording).collect();
        assert!(sentences.iter().all(|sentence| sentence.contains(": ")));
        sentences.dedup();
        assert_eq!(sentences.len(), motions.len());
    }

    #[test]
    fn a_saved_scene_names_each_different_color_once_and_counts_the_rest() {
        let mut colors = vec![[0, 100, 100, 0]; 20];
        colors.extend((0..30).map(|position| [position * 12, 100, 100, 0]));
        let saved = describe_design(&design(&colors, Layout::Painted, SegmentEffectType::Chasing, 5));
        assert_eq!(saved.colors.len(), 6);
        assert_eq!(saved.more_color_count, 29 - 5);
        assert_eq!(saved.colors[0].name, "red");
        assert_eq!(saved.layout.as_deref(), Some("Each segment in the color it was saved with"));

        let plain = describe_design(&design(&[[120, 100, 100, 0]; 50], Layout::Painted, SegmentEffectType::None, 0));
        assert_eq!((names(&plain), plain.more_color_count), (vec!["green"], 0));
        assert_eq!(plain.layout.as_deref(), Some("One color over the whole strip"));
    }

    #[test]
    fn a_surprise_says_how_its_colors_were_chosen() {
        use crate::surprise_generator::{surprise_scene_of_kind, SurpriseColors, SurpriseKind, SurpriseOptions};
        let mut wordings = std::collections::HashSet::new();
        for scheme in [ColorChoice::NeighboringHues, ColorChoice::OppositeHues, ColorChoice::EvenlySpacedHues, ColorChoice::ShadesOfOneHue] {
            let options = SurpriseOptions { colors: SurpriseColors::Scheme { scheme }, ..SurpriseOptions::default() };
            let description = describe_settings(&surprise_scene_of_kind(&[9; 16], &options, SurpriseKind::Still));
            wordings.insert(description.color_choice.clone().unwrap());
            assert!(description.layout.is_some() && !description.colors.is_empty());
        }
        let mut wordings: Vec<String> = wordings.into_iter().collect();
        wordings.sort();
        assert_eq!(wordings, ["Neighboring hues", "Opposite hues", "Shades of one hue", "Three evenly spaced hues"]);
    }

    #[test]
    fn a_built_in_scene_shows_its_colors_and_claims_no_motion() {
        let colors = [
            SegmentColor::Color { hue: 0, saturation: 87, brightness: 100 },
            SegmentColor::Color { hue: 182, saturation: 94, brightness: 100 },
        ];
        let description = describe_built_in(&colors, true);
        assert_eq!(names(&description), ["red", "cyan"]);
        assert_eq!(description.motion, BUILT_IN_MOTION);
        assert_eq!((description.layout, description.speed, description.color_choice), (None, None, None));
        assert!(description.moves);
        let one_color = describe_built_in(&colors[..1], false);
        assert_eq!((one_color.moves, one_color.motion.as_str()), (false, "Still: the colors stay where they are"));
    }
}
