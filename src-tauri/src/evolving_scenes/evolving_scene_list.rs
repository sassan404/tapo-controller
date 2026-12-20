//! The evolving scenes of the Evolving group and their choices.
use tapo::requests::SegmentEffectType;

use super::evolution::EvolvingSettings;
use crate::scene_designs::{extra_scenes, Layout};
use crate::scene_settings::SceneOptions;

pub const EVOLVING_SCENE_KEY_PREFIX: &str = "evolving:";
pub const SUN_MINUTE_CHOICES: [u32; 3] = [10, 20, 30];
const DEFAULT_SUN_MINUTES: u32 = 20;
pub const DRIFT_SECONDS_PER_STEP: u32 = 120;
/// Extra scenes in an order in which each palette suits the next, and the last one the first.
const DRIFT_PALETTES: [&str; 13] = [
    "Lava", "Ember", "Fireplace", "Golden Hour", "Citrus", "Forest Morning", "Mint Tea", "Ice Cave", "Deep Ocean",
    "Midnight", "Lavender Field", "Cotton Candy", "Sakura",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EvolvingScene {
    Sunrise,
    Sunset,
    Drift,
}

impl EvolvingScene {
    pub const ALL: [EvolvingScene; 3] = [EvolvingScene::Sunrise, EvolvingScene::Sunset, EvolvingScene::Drift];

    pub fn name(self) -> &'static str {
        match self {
            EvolvingScene::Sunrise => "Sunrise",
            EvolvingScene::Sunset => "Sunset",
            EvolvingScene::Drift => "Drift",
        }
    }

    pub fn key(self) -> String {
        format!("{EVOLVING_SCENE_KEY_PREFIX}{}", self.name().to_lowercase())
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scene| scene.key() == key)
    }

    /// The strip reports this id while the scene runs, and after it stops.
    pub fn strip_id(self) -> String {
        format!("TapoController_Evolving{}", self.name())
    }

    /// The lengths the user can choose, in minutes.
    pub fn minute_choices(self) -> &'static [u32] {
        match self {
            EvolvingScene::Sunrise | EvolvingScene::Sunset => &SUN_MINUTE_CHOICES,
            EvolvingScene::Drift => &[],
        }
    }

    pub fn can_turn_off_at_end(self) -> bool {
        self == EvolvingScene::Sunset
    }

    /// Takes a length only from the choices, and turns off only where that is offered.
    pub fn settings(self, options: &SceneOptions) -> EvolvingSettings {
        let minutes = options.minutes.filter(|minutes| self.minute_choices().contains(minutes)).unwrap_or(DEFAULT_SUN_MINUTES);
        match self {
            EvolvingScene::Sunrise => EvolvingSettings::Sunrise { minutes },
            EvolvingScene::Sunset => EvolvingSettings::Sunset { minutes, turn_off_at_end: options.turn_off_at_end.unwrap_or(false) },
            EvolvingScene::Drift => {
                let extra = extra_scenes();
                EvolvingSettings::Drift {
                    palettes: DRIFT_PALETTES.iter()
                        .filter_map(|&name| extra.iter().find(|scene| scene.name == name))
                        .map(|scene| scene.design.colors.clone())
                        .collect(),
                    layout: Layout::Gradient,
                    motion: SegmentEffectType::Breathe,
                    speed: 1,
                    seconds_per_step: DRIFT_SECONDS_PER_STEP,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_scenes_with_their_choices() {
        let keys: Vec<String> = EvolvingScene::ALL.iter().map(|scene| scene.key()).collect();
        assert_eq!(keys, ["evolving:sunrise", "evolving:sunset", "evolving:drift"]);
        for scene in EvolvingScene::ALL {
            assert_eq!(EvolvingScene::from_key(&scene.key()), Some(scene));
        }
        let options = |minutes, turn_off_at_end| SceneOptions { minutes, turn_off_at_end, colors: None };
        assert_eq!(EvolvingScene::Sunrise.settings(&options(Some(30), Some(true))), EvolvingSettings::Sunrise { minutes: 30 });
        assert_eq!(EvolvingScene::Sunrise.settings(&options(Some(7), None)), EvolvingSettings::Sunrise { minutes: 20 });
        assert_eq!(EvolvingScene::Sunset.settings(&options(Some(10), Some(true))), EvolvingSettings::Sunset { minutes: 10, turn_off_at_end: true });
        assert_eq!(EvolvingScene::Sunset.settings(&SceneOptions::default()), EvolvingSettings::Sunset { minutes: 20, turn_off_at_end: false });
    }

    #[test]
    fn drift_moves_to_a_neighboring_palette_every_two_minutes_with_a_slow_breathe() {
        let evolution = EvolvingScene::Drift.settings(&SceneOptions::default()).evolution();
        assert_eq!(evolution.steps.len(), DRIFT_PALETTES.len(), "every palette was found");
        assert!(evolution.repeats);
        for step in &evolution.steps {
            assert_eq!((step.seconds, step.design.motion.clone(), step.design.speed), (120, SegmentEffectType::Breathe, 1));
        }
        // Neighbors are close in hue: the first colors of two neighbors differ by less than 100 degrees
        let hue_distance = |first: u16, second: u16| { let difference = first.abs_diff(second) % 360; difference.min(360 - difference) };
        for (index, step) in evolution.steps.iter().enumerate() {
            let next = &evolution.steps[(index + 1) % evolution.steps.len()];
            assert!(hue_distance(step.design.colors[0][0], next.design.colors[0][0]) < 100, "{index}");
        }
    }
}
