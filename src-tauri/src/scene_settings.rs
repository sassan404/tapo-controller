//! What a scene of any kind needs to start, as a saved scene keeps it.
use serde::{Deserialize, Serialize};

use crate::evolving_scenes::evolution::EvolvingSettings;
use crate::scene_designs::{Layout, SceneDesign};
use crate::segments::{spread_evenly, Look, SegmentState};

/// What the user chose for a scene of the app: the colors of a live scene, or how Sunrise and
/// Sunset run.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SceneOptions {
    /// For a live scene, the key of the scene whose colors it uses.
    #[serde(default)]
    pub colors: Option<String>,
    #[serde(default)]
    pub minutes: Option<u32>,
    #[serde(default)]
    pub turn_off_at_end: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SceneSettings {
    /// One color per segment, as read from the strip. Every scene saved before version 2 is one.
    Look(Look),
    /// A design that the strip animates, such as a surprise.
    Design(SceneDesign),
    /// A live scene, by its key, in these colors.
    Live { scene: String, colors: Vec<SegmentState> },
    Evolving(EvolvingSettings),
}

/// Limits values that a file changed by hand could have.
fn checked_colors(colors: &[SegmentState]) -> Vec<SegmentState> {
    colors.iter().map(|&[hue, saturation, brightness, _]| [hue.min(360), saturation.min(100), brightness.min(100), 0]).collect()
}

impl SceneSettings {
    /// What the strip runs by itself, or `None` for a scene that the app draws.
    pub fn strip_design(&self) -> Option<SceneDesign> {
        match self {
            SceneSettings::Look(look) => Some(SceneDesign {
                colors: checked_colors(&look.colors),
                layout: Layout::Painted,
                motion: look.motion.clone(),
                speed: look.speed,
                color_choice: None,
            }),
            SceneSettings::Design(design) => Some(SceneDesign { colors: checked_colors(&design.colors), ..design.clone() }),
            SceneSettings::Live { .. } | SceneSettings::Evolving(_) => None,
        }
    }

    /// The colors that stand for the scene, such as on its button and in the Music tab.
    pub fn main_colors(&self) -> Vec<SegmentState> {
        match self {
            SceneSettings::Look(_) | SceneSettings::Design(_) => self.strip_design().map(|design| design.colors).unwrap_or_default(),
            SceneSettings::Live { colors, .. } => checked_colors(colors),
            SceneSettings::Evolving(evolving) => evolving.main_colors(),
        }
    }

    /// One color per segment, for the Music tab: a design in its places, otherwise the main colors.
    pub fn segment_colors(&self, segment_count: usize) -> Vec<SegmentState> {
        match self.strip_design() {
            Some(design) if !design.colors.is_empty() => design.segment_colors(segment_count),
            _ => {
                let colors = self.main_colors();
                if colors.is_empty() { Vec::new() } else { spread_evenly(&colors, segment_count) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tapo::requests::SegmentEffectType;

    #[test]
    fn every_kind_is_saved_with_its_kind() {
        let look = SceneSettings::Look(Look { colors: vec![[0, 100, 100, 0]], motion: SegmentEffectType::Breathe, speed: 3 });
        assert_eq!(serde_json::to_value(&look).unwrap(),
            serde_json::json!({ "kind": "look", "colors": [[0, 100, 100, 0]], "motion": "breathe", "speed": 3 }));
        let evolving = SceneSettings::Evolving(EvolvingSettings::Sunrise { minutes: 10 });
        assert_eq!(serde_json::to_value(&evolving).unwrap(), serde_json::json!({ "kind": "evolving", "pattern": "sunrise", "minutes": 10 }));
        let live = SceneSettings::Live { scene: "live:rain".to_string(), colors: vec![[200, 80, 100, 0]] };
        let design = SceneSettings::Design(SceneDesign {
            colors: vec![[0, 100, 100, 0], [40, 90, 80, 0]], layout: Layout::Gradient, motion: SegmentEffectType::Circulating,
            speed: 2, color_choice: Some(crate::scene_designs::ColorChoice::NeighboringHues),
        });
        for settings in [look, evolving, live, design] {
            let saved = serde_json::to_string(&settings).unwrap();
            assert_eq!(serde_json::from_str::<SceneSettings>(&saved).unwrap(), settings, "{saved}");
        }
    }

    #[test]
    fn main_colors_and_segment_colors_of_every_kind() {
        let live = SceneSettings::Live { scene: "live:rain".to_string(), colors: vec![[200, 80, 100, 0], [400, 200, 300, 0]] };
        assert_eq!(live.main_colors(), [[200, 80, 100, 0], [360, 100, 100, 0]]);
        assert_eq!(live.segment_colors(4), [[200, 80, 100, 0], [200, 80, 100, 0], [360, 100, 100, 0], [360, 100, 100, 0]]);
        assert!(live.strip_design().is_none());

        let sunrise = SceneSettings::Evolving(EvolvingSettings::Sunrise { minutes: 10 });
        assert!(sunrise.main_colors().len() > 1 && sunrise.main_colors().iter().all(|color| color[2] == 100));
        assert_eq!(sunrise.segment_colors(50).len(), 50);

        let look = SceneSettings::Look(Look { colors: [vec![[0, 100, 100, 0]; 10], vec![[240, 100, 60, 0]; 40]].concat(), motion: SegmentEffectType::None, speed: 0 });
        assert_eq!(look.segment_colors(50)[10], [240, 100, 60, 0]);
        assert_eq!(look.strip_design().unwrap().layout, Layout::Painted);
    }
}
